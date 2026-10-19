//! The session object's `SimpMessagingTemplate` and `SpectatorSubscriptionRegistry`, as the
//! simulation's [`FrameSink`] and spectator registry traits.

use ac_sim::game::domain::session_object::{
    FrameSink, SpectatorSubscriptionRegistry as Spectators,
};
use ac_sim::game::dto::frame_message::FrameMessage;

use super::simple_broker::SimpMessagingTemplate;
use super::spectator_subscription_registry::SpectatorSubscriptionRegistry;

/// Serializes each payload to JSON and publishes it to the in-process broker. Callable from the
/// loop thread, the inbound threads and the bot executor alike.
#[derive(Debug, Clone)]
pub struct MessagingFrameSink {
    template: SimpMessagingTemplate,
}

impl MessagingFrameSink {
    pub fn new(template: SimpMessagingTemplate) -> Self {
        Self { template }
    }
}

impl FrameSink for MessagingFrameSink {
    fn convert_and_send(&self, destination: &str, message: FrameMessage<'_>) {
        if let Err(error) = self.template.convert_and_send(destination, &message) {
            tracing::error!("[STOMP] failed to serialize a message for {destination}: {error}");
        }
    }
}

impl Spectators for SpectatorSubscriptionRegistry {
    fn has_subscribers(&self, destination: &str) -> bool {
        SpectatorSubscriptionRegistry::has_subscribers(self, destination)
    }
}
