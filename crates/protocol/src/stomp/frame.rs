//! STOMP frame model, after Spring's `StompCommand` and `StompHeaderAccessor`.

use std::fmt;

use super::StompError;

/// A STOMP 1.0 to 1.2 command, client and server side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Command {
    Stomp,
    Connect,
    Connected,
    Send,
    Subscribe,
    Unsubscribe,
    Ack,
    Nack,
    Begin,
    Commit,
    Abort,
    Disconnect,
    Message,
    Receipt,
    Error,
}

impl Command {
    pub fn parse(value: &str) -> Option<Command> {
        Some(match value {
            "STOMP" => Command::Stomp,
            "CONNECT" => Command::Connect,
            "CONNECTED" => Command::Connected,
            "SEND" => Command::Send,
            "SUBSCRIBE" => Command::Subscribe,
            "UNSUBSCRIBE" => Command::Unsubscribe,
            "ACK" => Command::Ack,
            "NACK" => Command::Nack,
            "BEGIN" => Command::Begin,
            "COMMIT" => Command::Commit,
            "ABORT" => Command::Abort,
            "DISCONNECT" => Command::Disconnect,
            "MESSAGE" => Command::Message,
            "RECEIPT" => Command::Receipt,
            "ERROR" => Command::Error,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Command::Stomp => "STOMP",
            Command::Connect => "CONNECT",
            Command::Connected => "CONNECTED",
            Command::Send => "SEND",
            Command::Subscribe => "SUBSCRIBE",
            Command::Unsubscribe => "UNSUBSCRIBE",
            Command::Ack => "ACK",
            Command::Nack => "NACK",
            Command::Begin => "BEGIN",
            Command::Commit => "COMMIT",
            Command::Abort => "ABORT",
            Command::Disconnect => "DISCONNECT",
            Command::Message => "MESSAGE",
            Command::Receipt => "RECEIPT",
            Command::Error => "ERROR",
        }
    }

    /// `STOMP` is the 1.2 spelling of `CONNECT`; Spring treats both the same.
    pub fn is_connect(self) -> bool {
        matches!(self, Command::Connect | Command::Stomp)
    }

    /// Spring's `StompCommand.requiresContentLength`: the encoder writes a `content-length`
    /// header for these even when the body is empty.
    pub fn requires_content_length(self) -> bool {
        matches!(self, Command::Send | Command::Message | Command::Error)
    }

    /// STOMP 1.2: header values of CONNECT and CONNECTED frames are not escaped, for
    /// compatibility with 1.0 clients.
    pub(crate) fn escapes_headers(self) -> bool {
        !matches!(self, Command::Connect | Command::Stomp | Command::Connected)
    }
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One STOMP frame. Headers keep their wire order; a repeated header keeps every occurrence
/// and [`Frame::header`] answers the first, as STOMP 1.2 requires.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub command: Command,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Frame {
    pub fn new(command: Command) -> Frame {
        Frame {
            command,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Frame {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn with_body(mut self, body: impl Into<Vec<u8>>) -> Frame {
        self.body = body.into();
        self
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn destination(&self) -> Option<&str> {
        self.header("destination")
    }

    pub fn subscription_id(&self) -> Option<&str> {
        self.header("id")
    }

    pub fn receipt(&self) -> Option<&str> {
        self.header("receipt")
    }

    /// `accept-version` split on commas; empty when the client sent none (STOMP 1.0).
    pub fn accept_versions(&self) -> Vec<&str> {
        self.header("accept-version")
            .map(|value| {
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// `heart-beat` as `(cx, cy)` milliseconds; `(0, 0)` when absent, like Spring.
    pub fn heartbeat(&self) -> Result<(u64, u64), StompError> {
        let Some(value) = self.header("heart-beat") else {
            return Ok((0, 0));
        };
        let mut parts = value.split(',');
        let (Some(cx), Some(cy), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(StompError::InvalidHeartbeat(value.to_string()));
        };
        let parse = |part: &str| {
            part.trim()
                .parse::<u64>()
                .map_err(|_| StompError::InvalidHeartbeat(value.to_string()))
        };
        Ok((parse(cx)?, parse(cy)?))
    }
}

/// STOMP 1.2 header escaping: `\\`, `\n`, `\r` and `:`.
pub(crate) fn escape_header(value: &str, out: &mut Vec<u8>) {
    for byte in value.bytes() {
        match byte {
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b':' => out.extend_from_slice(b"\\c"),
            other => out.push(other),
        }
    }
}

pub(crate) fn unescape_header(value: &str) -> Result<String, StompError> {
    if !value.contains('\\') {
        return Ok(value.to_string());
    }
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('c') => out.push(':'),
            _ => return Err(StompError::InvalidEscape(value.to_string())),
        }
    }
    Ok(out)
}
