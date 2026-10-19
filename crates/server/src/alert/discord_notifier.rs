//! Posts a line of text to the Discord webhook.
//!
//! Callers are monitoring threads whose job is to keep sweeping, so the request never runs on
//! the calling thread and the queue is bounded: when Discord is slow or down, alerts are dropped
//! rather than allowed to pile up behind a scheduler. Delivery is therefore best effort by
//! design - the log, not this channel, is the record of what happened.

use std::time::Duration;

use tokio::sync::mpsc;

use crate::alert::config::alert_properties::AlertProperties;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const QUEUE_CAPACITY: usize = 16;

/// What the frame rate alerter needs from a notifier; a seam for tests.
pub trait AlertSink: Send + Sync {
    fn is_enabled(&self) -> bool;
    fn send(&self, content: &str);
}

#[derive(Debug)]
pub struct DiscordNotifier {
    enabled: bool,
    sender: Option<mpsc::Sender<String>>,
}

impl DiscordNotifier {
    /// Starts the sender task on the current tokio runtime when alerting is active.
    pub fn new(properties: &AlertProperties) -> DiscordNotifier {
        if !properties.active() {
            return DiscordNotifier {
                enabled: false,
                sender: None,
            };
        }
        let (sender, receiver) = mpsc::channel(QUEUE_CAPACITY);
        let client = reqwest::Client::builder()
            .connect_timeout(REQUEST_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .unwrap_or_default();
        tokio::spawn(run_sender(
            client,
            properties.discord_webhook_url.clone(),
            receiver,
        ));
        DiscordNotifier {
            enabled: true,
            sender: Some(sender),
        }
    }
}

impl AlertSink for DiscordNotifier {
    fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Queues `content`; dropped when the queue is full. Callable from any thread.
    fn send(&self, content: &str) {
        if let Some(sender) = &self.sender {
            let _ = sender.try_send(content.to_string());
        }
    }
}

async fn run_sender(
    client: reqwest::Client,
    webhook_url: String,
    mut receiver: mpsc::Receiver<String>,
) {
    while let Some(content) = receiver.recv().await {
        post(&client, &webhook_url, &content).await;
    }
}

async fn post(client: &reqwest::Client, webhook_url: &str, content: &str) {
    let result = client
        .post(webhook_url)
        .header("Content-Type", "application/json")
        .body(payload(content))
        .send()
        .await;
    match result {
        Ok(response) if !response.status().is_success() => {
            tracing::warn!(
                "[Alert] Discord webhook rejected the message; status: {}",
                response.status().as_u16()
            );
        }
        Ok(_) => {}
        Err(error) => tracing::warn!("[Alert] Discord webhook post failed: {error}"),
    }
}

fn payload(content: &str) -> String {
    serde_json::json!({ "content": content }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_inactive_notifier_sends_nothing() {
        let notifier =
            DiscordNotifier::new(&AlertProperties::new(Some(true), Some(""), None, None));
        assert!(!notifier.is_enabled());
        notifier.send("ignored");
    }

    #[test]
    fn payload_is_a_content_object() {
        assert_eq!(payload("a \"b\"\nc"), r#"{"content":"a \"b\"\nc"}"#);
    }
}
