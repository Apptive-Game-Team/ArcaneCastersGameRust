//! Buffering STOMP decoder, after Spring's `StompDecoder` and `BufferingStompDecoder`.

use super::frame::{Command, Frame, unescape_header};
use super::{DEFAULT_BUFFER_SIZE_LIMIT, StompError};

/// One item read off the wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoded {
    Frame(Frame),
    /// A bare EOL between frames: a STOMP heart-beat.
    Heartbeat,
}

/// Accumulates WebSocket message payloads and yields complete frames.
///
/// A frame may arrive split over several messages and a message may carry several frames, so
/// bytes after the last complete frame stay buffered for the next [`StompDecoder::feed`].
#[derive(Debug)]
pub struct StompDecoder {
    buffer: Vec<u8>,
    buffer_size_limit: usize,
}

impl Default for StompDecoder {
    fn default() -> Self {
        StompDecoder::new(DEFAULT_BUFFER_SIZE_LIMIT)
    }
}

enum Step {
    Item(Decoded, usize),
    Incomplete,
}

impl StompDecoder {
    pub fn new(buffer_size_limit: usize) -> StompDecoder {
        StompDecoder {
            buffer: Vec::new(),
            buffer_size_limit,
        }
    }

    /// Appends `data` and returns every item it completed, in order. On an error the buffer is
    /// dropped, so the next message starts a fresh frame.
    pub fn feed(&mut self, data: &[u8]) -> Result<Vec<Decoded>, StompError> {
        self.buffer.extend_from_slice(data);
        let mut items = Vec::new();
        let mut offset = 0;
        loop {
            match decode_one(&self.buffer[offset..]) {
                Ok(Step::Item(item, consumed)) => {
                    items.push(item);
                    offset += consumed;
                }
                Ok(Step::Incomplete) => break,
                Err(error) => {
                    self.buffer.clear();
                    return Err(error);
                }
            }
        }
        self.buffer.drain(..offset);
        if self.buffer.len() > self.buffer_size_limit {
            let limit = self.buffer_size_limit;
            self.buffer.clear();
            return Err(StompError::BufferSizeExceeded { limit });
        }
        Ok(items)
    }

    /// Bytes held back waiting for the rest of a frame.
    pub fn buffered_len(&self) -> usize {
        self.buffer.len()
    }
}

fn decode_one(input: &[u8]) -> Result<Step, StompError> {
    if input.is_empty() {
        return Ok(Step::Incomplete);
    }
    if input[0] == b'\n' {
        return Ok(Step::Item(Decoded::Heartbeat, 1));
    }
    if input[0] == b'\r' {
        return match input.get(1) {
            Some(b'\n') => Ok(Step::Item(Decoded::Heartbeat, 2)),
            Some(_) => Err(StompError::UnknownCommand("\r".to_string())),
            None => Ok(Step::Incomplete),
        };
    }

    let mut cursor = 0;
    let Some(command_line) = read_line(input, &mut cursor) else {
        return Ok(Step::Incomplete);
    };
    let command_text = to_str(command_line)?;
    let command = Command::parse(command_text)
        .ok_or_else(|| StompError::UnknownCommand(command_text.to_string()))?;

    let mut headers = Vec::new();
    loop {
        let Some(line) = read_line(input, &mut cursor) else {
            return Ok(Step::Incomplete);
        };
        if line.is_empty() {
            break;
        }
        let text = to_str(line)?;
        let Some(colon) = text.find(':').filter(|&index| index > 0) else {
            return Err(StompError::IllegalHeader(text.to_string()));
        };
        let (raw_name, raw_value) = (&text[..colon], &text[colon + 1..]);
        let (name, value) = if command.escapes_headers() {
            (unescape_header(raw_name)?, unescape_header(raw_value)?)
        } else {
            (raw_name.to_string(), raw_value.to_string())
        };
        headers.push((name, value));
    }

    let content_length = headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .map(|(_, value)| {
            value
                .trim()
                .parse::<usize>()
                .map_err(|_| StompError::InvalidContentLength(value.clone()))
        })
        .transpose()?;

    let body_start = cursor;
    let (body_end, frame_end) = match content_length {
        Some(length) => {
            let end = body_start + length;
            match input.get(end) {
                None => return Ok(Step::Incomplete),
                Some(0) => (end, end + 1),
                Some(_) => return Err(StompError::MissingNullTerminator),
            }
        }
        None => match input[body_start..].iter().position(|&b| b == 0) {
            None => return Ok(Step::Incomplete),
            Some(position) => (body_start + position, body_start + position + 1),
        },
    };

    let frame = Frame {
        command,
        headers,
        body: input[body_start..body_end].to_vec(),
    };
    Ok(Step::Item(Decoded::Frame(frame), frame_end))
}

/// Reads one line ending in `\n` (an optional `\r` before it is dropped). `None` when the
/// terminating `\n` has not arrived yet.
fn read_line<'a>(input: &'a [u8], cursor: &mut usize) -> Option<&'a [u8]> {
    let rest = &input[*cursor..];
    let newline = rest.iter().position(|&b| b == b'\n')?;
    *cursor += newline + 1;
    let line = &rest[..newline];
    Some(line.strip_suffix(b"\r").unwrap_or(line))
}

fn to_str(bytes: &[u8]) -> Result<&str, StompError> {
    std::str::from_utf8(bytes).map_err(|_| StompError::InvalidUtf8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames(items: Vec<Decoded>) -> Vec<Frame> {
        items
            .into_iter()
            .filter_map(|item| match item {
                Decoded::Frame(frame) => Some(frame),
                Decoded::Heartbeat => None,
            })
            .collect()
    }

    #[test]
    fn decodes_the_native_client_connect_frame() {
        let mut decoder = StompDecoder::default();
        let items = decoder
            .feed(b"CONNECT\naccept-version:1.2\nAuthorization:Bearer a.b.c\n\n\0")
            .unwrap();
        let frame = &frames(items)[0];
        assert_eq!(frame.command, Command::Connect);
        assert_eq!(frame.header("Authorization"), Some("Bearer a.b.c"));
        assert_eq!(frame.accept_versions(), vec!["1.2"]);
        assert!(frame.body.is_empty());
    }

    #[test]
    fn decodes_a_stompjs_send_with_content_length_and_a_nul_in_the_body() {
        let body = b"{\"a\":\"\0\"}";
        let mut wire = format!(
            "SEND\ndestination:/app/game/input/s/1\ncontent-length:{}\n\n",
            body.len()
        )
        .into_bytes();
        wire.extend_from_slice(body);
        wire.push(0);
        let mut decoder = StompDecoder::default();
        let frame = &frames(decoder.feed(&wire).unwrap())[0];
        assert_eq!(frame.body, body);
        assert_eq!(frame.destination(), Some("/app/game/input/s/1"));
    }

    #[test]
    fn keeps_a_frame_split_over_several_messages() {
        let mut decoder = StompDecoder::default();
        assert!(decoder.feed(b"SUBSCRIBE\ndestin").unwrap().is_empty());
        assert!(
            decoder
                .feed(b"ation:/game/s/frameInfos/0\nid:frame-sub\n\n")
                .unwrap()
                .is_empty()
        );
        let items = decoder.feed(b"\0").unwrap();
        let frame = &frames(items)[0];
        assert_eq!(frame.command, Command::Subscribe);
        assert_eq!(frame.subscription_id(), Some("frame-sub"));
        assert_eq!(decoder.buffered_len(), 0);
    }

    #[test]
    fn splits_several_frames_in_one_message_and_reports_heartbeats() {
        let mut decoder = StompDecoder::default();
        let items = decoder
            .feed(b"\nUNSUBSCRIBE\nid:match-sub\n\n\0\r\nDISCONNECT\n\n\0\n")
            .unwrap();
        assert_eq!(items.len(), 5);
        assert_eq!(items[0], Decoded::Heartbeat);
        assert_eq!(items[2], Decoded::Heartbeat);
        assert_eq!(items[4], Decoded::Heartbeat);
        let frames = frames(items);
        assert_eq!(frames[0].command, Command::Unsubscribe);
        assert_eq!(frames[1].command, Command::Disconnect);
    }

    #[test]
    fn unescapes_headers_except_on_connect() {
        let mut decoder = StompDecoder::default();
        let items = decoder
            .feed(b"SEND\ndestination:/a\\cb\n\n\0CONNECT\nlogin:a\\cb\n\n\0")
            .unwrap();
        let frames = frames(items);
        assert_eq!(frames[0].destination(), Some("/a:b"));
        assert_eq!(frames[1].header("login"), Some("a\\cb"));
    }

    #[test]
    fn crlf_line_endings_are_accepted() {
        let mut decoder = StompDecoder::default();
        let items = decoder.feed(b"SEND\r\ndestination:/x\r\n\r\nhi\0").unwrap();
        let frame = &frames(items)[0];
        assert_eq!(frame.destination(), Some("/x"));
        assert_eq!(frame.body, b"hi");
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(
            StompDecoder::default().feed(b"HELLO\n\n\0"),
            Err(StompError::UnknownCommand("HELLO".to_string()))
        );
        assert!(matches!(
            StompDecoder::default().feed(b"SEND\nnocolon\n\n\0"),
            Err(StompError::IllegalHeader(_))
        ));
        assert_eq!(
            StompDecoder::default().feed(b"SEND\ncontent-length:1\n\nab\0"),
            Err(StompError::MissingNullTerminator)
        );
        assert!(matches!(
            StompDecoder::default().feed(b"SEND\ndestination:\\t\n\n\0"),
            Err(StompError::InvalidEscape(_))
        ));
    }

    #[test]
    fn enforces_the_buffer_limit() {
        let mut decoder = StompDecoder::new(16);
        assert_eq!(
            decoder.feed(b"SEND\ndestination:/a-very-long-destination"),
            Err(StompError::BufferSizeExceeded { limit: 16 })
        );
    }

    #[test]
    fn heartbeat_header_parses_like_spring() {
        let frame = Frame::new(Command::Connect).with_header("heart-beat", "10000,10000");
        assert_eq!(frame.heartbeat(), Ok((10000, 10000)));
        assert_eq!(Frame::new(Command::Connect).heartbeat(), Ok((0, 0)));
        let frame = Frame::new(Command::Connect).with_header("accept-version", "1.1,1.0");
        assert_eq!(frame.accept_versions(), vec!["1.1", "1.0"]);
    }
}
