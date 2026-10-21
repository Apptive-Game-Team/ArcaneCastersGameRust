//! Port of `J/local/LocalProtocol.java`.

use std::io::Write;
use std::sync::Mutex;

use serde::Serialize;

use super::local_match_result::LocalMatchResult;
use super::local_match_stats::LocalMatchStats;

/// The stdout half of the control protocol between the desktop client and a locally hosted
/// server.
///
/// One JSON object per line, UTF-8, `\n` terminated. The client parses every stdout line as a
/// protocol message, so nothing else may ever reach this stream: the launcher hands this type
/// the real stdout and sends every log line to a file.
///
/// Every line goes through one lock, so a match result written from a loop thread cannot
/// interleave with a line written by the launcher.
pub struct LocalProtocol {
    out: Mutex<Box<dyn Write + Send>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Ready<'a> {
    #[serde(rename = "type")]
    message_type: &'static str,
    port: u16,
    server_version: &'a str,
    schema_version: i32,
    static_version: &'a str,
}

#[derive(Serialize)]
struct Error<'a> {
    #[serde(rename = "type")]
    message_type: &'static str,
    reason: &'a str,
}

impl LocalProtocol {
    pub fn new(out: Box<dyn Write + Send>) -> Self {
        Self {
            out: Mutex::new(out),
        }
    }

    pub fn ready(
        &self,
        port: u16,
        server_version: &str,
        schema_version: i32,
        static_version: &str,
    ) {
        self.send(&Ready {
            message_type: "ready",
            port,
            server_version,
            schema_version,
            static_version,
        });
    }

    pub fn error(&self, reason: &str) {
        self.send(&Error {
            message_type: "error",
            reason,
        });
    }

    pub fn match_stats(&self, stats: &LocalMatchStats) {
        self.send(stats);
    }

    pub fn match_result(&self, result: &LocalMatchResult) {
        self.send(result);
    }

    /// A line that cannot be written (the client closed stdout) is dropped: the client is gone
    /// and stdin end of input ends the process.
    pub fn send(&self, message: &impl Serialize) {
        let Ok(mut line) = serde_json::to_vec(message) else {
            tracing::error!("[Local] protocol message is not serializable");
            return;
        };
        line.push(b'\n');
        let mut out = self
            .out
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Err(error) = out.write_all(&line).and_then(|()| out.flush()) {
            tracing::warn!("[Local] cannot write a protocol line: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::local::local_match_result::Entry;

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    // The bytes Java's Jackson writes for the same messages.
    #[test]
    fn writes_the_lines_java_writes() {
        let output = Shared::default();
        let protocol = LocalProtocol::new(Box::new(output.clone()));
        protocol.ready(51234, "1.3.0", 1, "abc");
        protocol.error("static data has no staticVersion");
        protocol.match_stats(&LocalMatchStats::new("local-1".into(), 60, 59.9, 58.0));
        protocol.match_result(&LocalMatchResult {
            message_type: LocalMatchResult::TYPE,
            session_id: "local-1".into(),
            outcome: "DRAW",
            win_user_id: None,
            loss_user_id: None,
            duration_millis: 154000,
            frame_count: 9240,
            tick_rate: 60,
            local_server_version: "1.3.0".into(),
            decks: vec![Entry {
                user_id: 5,
                magic_id: 1,
                count: 3,
            }],
            magics: vec![],
        });

        let text = String::from_utf8(output.0.lock().unwrap().clone()).unwrap();
        assert_eq!(
            text,
            concat!(
                r#"{"type":"ready","port":51234,"serverVersion":"1.3.0","schemaVersion":1,"staticVersion":"abc"}"#,
                "\n",
                r#"{"type":"error","reason":"static data has no staticVersion"}"#,
                "\n",
                r#"{"type":"matchStats","sessionId":"local-1","targetTickRate":60,"meanFps":59.9,"p10Fps":58.0}"#,
                "\n",
                r#"{"type":"matchResult","sessionId":"local-1","outcome":"DRAW","winUserId":null,"lossUserId":null,"durationMillis":154000,"frameCount":9240,"tickRate":60,"localServerVersion":"1.3.0","decks":[{"userId":5,"magicId":1,"count":3}],"magics":[]}"#,
                "\n",
            )
        );
    }
}
