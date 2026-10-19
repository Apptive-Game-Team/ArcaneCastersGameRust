//! STOMP encoder, after Spring's `StompEncoder`.

use super::frame::{Frame, escape_header};

/// Serializes `frame` with `\n` line endings and a NUL terminator.
///
/// Both Unity transports need `\n`: the native one splits header and body on `"\n\n"` and
/// frames on NUL. A `content-length` header is appended for SEND, MESSAGE and ERROR when the
/// frame does not already carry one, as Spring does.
pub fn encode(frame: &Frame) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 + frame.body.len());
    out.extend_from_slice(frame.command.as_str().as_bytes());
    out.push(b'\n');
    let escape = frame.command.escapes_headers();
    for (name, value) in &frame.headers {
        if escape {
            escape_header(name, &mut out);
            out.push(b':');
            escape_header(value, &mut out);
        } else {
            out.extend_from_slice(name.as_bytes());
            out.push(b':');
            out.extend_from_slice(value.as_bytes());
        }
        out.push(b'\n');
    }
    if frame.command.requires_content_length() && frame.header("content-length").is_none() {
        out.extend_from_slice(format!("content-length:{}\n", frame.body.len()).as_bytes());
    }
    out.push(b'\n');
    out.extend_from_slice(&frame.body);
    out.push(0);
    out
}

/// A heart-beat is a single EOL.
pub fn encode_heartbeat() -> &'static [u8] {
    b"\n"
}

#[cfg(test)]
mod tests {
    use super::super::{Command, Decoded, StompDecoder};
    use super::*;

    #[test]
    fn encodes_a_message_the_native_client_can_split() {
        let frame = Frame::new(Command::Message)
            .with_header("destination", "/game/s1/frameInfos/7")
            .with_header("content-type", "application/json")
            .with_header("subscription", "frame-sub")
            .with_header("message-id", "abc-0")
            .with_body(b"{\"x\":1}".to_vec());
        let wire = String::from_utf8(encode(&frame)).unwrap();
        assert_eq!(
            wire,
            "MESSAGE\ndestination:/game/s1/frameInfos/7\ncontent-type:application/json\n\
             subscription:frame-sub\nmessage-id:abc-0\ncontent-length:7\n\n{\"x\":1}\0"
        );
        let header_end = wire.find("\n\n").unwrap();
        assert_eq!(&wire[header_end + 2..wire.len() - 1], "{\"x\":1}");
    }

    #[test]
    fn connected_headers_are_not_escaped_and_carry_no_content_length() {
        let frame = Frame::new(Command::Connected)
            .with_header("version", "1.2")
            .with_header("heart-beat", "0,0");
        assert_eq!(
            encode(&frame),
            b"CONNECTED\nversion:1.2\nheart-beat:0,0\n\n\0".to_vec()
        );
    }

    #[test]
    fn error_headers_are_escaped() {
        let frame = Frame::new(Command::Error).with_header("message", "a:b\nc");
        assert_eq!(
            encode(&frame),
            b"ERROR\nmessage:a\\cb\\nc\ncontent-length:0\n\n\0".to_vec()
        );
    }

    #[test]
    fn encode_then_decode_round_trips() {
        let frame = Frame::new(Command::Send)
            .with_header("destination", "/app/x:y")
            .with_body(b"payload".to_vec());
        let mut decoder = StompDecoder::default();
        let items = decoder.feed(&encode(&frame)).unwrap();
        let Decoded::Frame(decoded) = &items[0] else {
            panic!("expected a frame");
        };
        assert_eq!(decoded.destination(), Some("/app/x:y"));
        assert_eq!(decoded.header("content-length"), Some("7"));
        assert_eq!(decoded.body, b"payload");
    }
}
