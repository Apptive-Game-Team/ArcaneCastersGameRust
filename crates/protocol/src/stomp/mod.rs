//! STOMP 1.2 frame codec used on the `/ws` endpoint.
//!
//! Follows what Spring's `StompDecoder`, `BufferingStompDecoder` and `StompEncoder` accept and
//! write, because the Unity client was built against them: a frame may span several WebSocket
//! messages (stomp.js splits frames at 16 KiB) and one message may carry several frames (the
//! native client splits on NUL).

mod decoder;
mod encoder;
mod frame;

pub use decoder::{Decoded, StompDecoder};
pub use encoder::{encode, encode_heartbeat};
pub use frame::{Command, Frame};

/// Spring's default inbound STOMP buffer limit (`WebSocketTransportRegistration`, 64 KiB).
pub const DEFAULT_BUFFER_SIZE_LIMIT: usize = 64 * 1024;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StompError {
    #[error("Unknown STOMP command: {0}")]
    UnknownCommand(String),
    #[error("Illegal header: '{0}'. A header must be of the form <name>:[<value>].")]
    IllegalHeader(String),
    #[error("Bogus escape sequence in header: {0}")]
    InvalidEscape(String),
    #[error("Invalid content-length header: {0}")]
    InvalidContentLength(String),
    #[error("Frame must be terminated with a null octet")]
    MissingNullTerminator,
    #[error("Invalid heart-beat header: {0}")]
    InvalidHeartbeat(String),
    #[error("The configured STOMP buffer size limit of {limit} bytes has been exceeded")]
    BufferSizeExceeded { limit: usize },
    #[error("Frame is not valid UTF-8")]
    InvalidUtf8,
}
