//! One message per line, and a limit that refuses rather than guesses.
//!
//! The transport is a pipe between this program and one agent. Every message is
//! a single line of UTF-8 JSON, ended by a newline, and at most [`MAX_LINE`]
//! bytes before that newline. A reader that had no limit would be a reader that
//! a client can make allocate until the machine dies, so the limit is part of the
//! framing rather than a setting, and crossing it is answered rather than
//! ignored.
//!
//! Two rules make the boundary trustworthy:
//!
//! - The limit counts the line without its newline, so a message of exactly
//!   [`MAX_LINE`] bytes is read and a message one byte longer is not.
//! - A line that is over the limit ends the connection. The boundary of that
//!   line is past the point where we stopped reading, so the next bytes are not
//!   known to be the start of anything; carrying on would be reading the tail of
//!   one message as if it were the head of another.
//!
//! Everything else that goes wrong on a line keeps the connection: the line
//! boundary is intact, so a blank line, a line that is not JSON, a line that is
//! not UTF-8, or a line that ends at the end of the file without its newline is
//! answered with a parse error and the next line is read as usual.
//!
//! The parser is the tree's own, in `sigha_base::json`. It was written for
//! glTF and it is a complete JSON reader: escapes, surrogate pairs, a nesting
//! limit, and trailing characters refused. Nothing here duplicates it. The
//! writer it needs did not exist, and is in `crate::json`.

use std::io::{BufRead, Write};

use sigha_base::json::{self, Value};

/// The most bytes one message may take, not counting the newline that ends it.
///
/// One mebibyte is far more than any request in this protocol needs and far less
/// than a message that would hurt the process. A file's contents never travel
/// this way: a tool hands over a path, and text is bounded by the tool.
pub const MAX_LINE: usize = 1 << 20;

/// What stopped a line from becoming a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The line went past [`MAX_LINE`]. `seen` is how many bytes were read
    /// before the reader stopped, which is one more than the limit.
    TooLong { limit: usize, seen: usize },
    /// The file ended in the middle of a line: the newline never came, so the
    /// bytes may be half of a message the writer never finished.
    Unterminated,
    /// A line with nothing on it. Not a message, and not a keep-alive either.
    Blank,
    /// The bytes on the line are not UTF-8, so they are not JSON.
    NotUtf8,
    /// The line is text but not JSON. Carries the parser's own reason and where.
    NotJson(String),
    /// The line is JSON but not an object, so it cannot be a message.
    NotAnObject,
    /// The pipe itself failed.
    Io(String),
}

impl Fault {
    /// The sentence a person reads, and the one that goes in the error message.
    ///
    /// It is English here because this layer has no language yet: the window
    /// words its own sentences from a table, and a transport fault is reported
    /// to the agent rather than drawn.
    pub fn sentence(&self) -> String {
        match self {
            Fault::TooLong { limit, seen } => format!(
                "a message is one line of at most {limit} bytes; this line reached {seen} bytes, \
                 so it was not read and the connection is closed"
            ),
            Fault::Unterminated => {
                "the file ended in the middle of a line, so that line was not read as a message"
                    .to_string()
            }
            Fault::Blank => "an empty line is not a message".to_string(),
            Fault::NotUtf8 => "the line is not UTF-8, so it cannot be JSON".to_string(),
            Fault::NotJson(why) => format!("the line is not JSON: {why}"),
            Fault::NotAnObject => "the line is JSON but not an object, so it is not a message".to_string(),
            Fault::Io(why) => format!("the pipe failed: {why}"),
        }
    }

    /// Whether the connection can carry on after this fault.
    ///
    /// Only a line that ran past the limit cannot: its boundary is unknown, so
    /// the next bytes are not known to start a message. A pipe that failed
    /// cannot either, for the plainer reason that it is gone.
    pub fn keeps_the_connection(&self) -> bool {
        !matches!(self, Fault::TooLong { .. } | Fault::Io(_))
    }
}

/// Read one message, or `None` when the pipe closed cleanly before a line began.
///
/// The reader never holds more than [`MAX_LINE`] bytes of a line: it asks the
/// buffer for what is there, stops the moment the line would be longer than the
/// limit, and does not look for the newline after that.
pub fn read_message<R: BufRead>(r: &mut R) -> Result<Option<Value>, Fault> {
    let mut line: Vec<u8> = Vec::new();
    let mut saw_any = false;
    let mut ended = false;
    loop {
        let mut take = 0usize;
        let mut newline = false;
        let mut eof = false;
        {
            let buf = match r.fill_buf() {
                Ok(b) => b,
                Err(e) => return Err(Fault::Io(e.to_string())),
            };
            if buf.is_empty() {
                eof = true;
            } else {
                match buf.iter().position(|&b| b == b'\n') {
                    Some(i) => {
                        take = i;
                        newline = true;
                    }
                    None => take = buf.len(),
                }
                sigha_base::law!(limits, unclassified);
                if line.len() + take > MAX_LINE {
                    return Err(Fault::TooLong { limit: MAX_LINE, seen: line.len() + take });
                }
                line.extend_from_slice(&buf[..take]);
            }
        }
        if eof {
            if !saw_any {
                return Ok(None);
            }
            break;
        }
        saw_any = true;
        r.consume(take + usize::from(newline));
        if newline {
            ended = true;
            break;
        }
    }
    if !ended {
        return Err(Fault::Unterminated);
    }
    if line.is_empty() {
        return Err(Fault::Blank);
    }
    let text = std::str::from_utf8(&line).map_err(|_| Fault::NotUtf8)?;
    let value = json::parse(text).map_err(Fault::NotJson)?;
    match value {
        Value::Obj(_) => { sigha_base::law!(catchall); Ok(Some(value)) },
        _ => Err(Fault::NotAnObject),
    }
}

/// Write one message as one line, and flush it.
///
/// The flush is not an optimisation to leave out: a message that sits in a
/// buffer while the other side waits for it is a deadlock that looks like a slow
/// agent.
pub fn write_message<W: Write>(w: &mut W, message: &Value) -> Result<(), Fault> {
    let mut text = crate::json::to_string(message);
    text.push('\n');
    w.write_all(text.as_bytes()).map_err(|e| Fault::Io(e.to_string()))?;
    w.flush().map_err(|e| Fault::Io(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn reader(bytes: &[u8]) -> Cursor<Vec<u8>> {
        Cursor::new(bytes.to_vec())
    }

    fn message_of_exactly(bytes: usize) -> Vec<u8> {
        let head = "{\"jsonrpc\":\"2.0\",\"id\":\"ag-1\",\"method\":\"x\",\"params\":{\"pad\":\"";
        let tail = "\"}}";
        let pad = bytes - head.len() - tail.len();
        let mut out = Vec::with_capacity(bytes + 1);
        out.extend_from_slice(head.as_bytes());
        out.extend(std::iter::repeat_n(b'a', pad));
        out.extend_from_slice(tail.as_bytes());
        assert_eq!(out.len(), bytes);
        out
    }

    #[test]
    fn one_message_is_read_and_the_next_is_not_touched() {
        let mut r = reader(b"{\"jsonrpc\":\"2.0\",\"id\":\"ag-1\",\"method\":\"x\"}\n{\"a\":1}\n");
        let first = read_message(&mut r).unwrap().unwrap();
        assert_eq!(first.get("id").and_then(Value::str), Some("ag-1"));
        let second = read_message(&mut r).unwrap().unwrap();
        assert_eq!(second.get("a").and_then(Value::f64), Some(1.0));
        assert_eq!(read_message(&mut r).unwrap(), None);
    }

    #[test]
    fn a_clean_close_before_a_line_is_the_end() {
        let mut r = reader(b"");
        assert_eq!(read_message(&mut r).unwrap(), None);
    }

    #[test]
    fn a_line_of_exactly_the_limit_is_read() {
        let mut bytes = message_of_exactly(MAX_LINE);
        bytes.push(b'\n');
        let mut r = reader(&bytes);
        let value = read_message(&mut r).unwrap().expect("a message at the limit is a message");
        assert!(value.get("params").is_some());
    }

    #[test]
    fn a_line_one_byte_over_the_limit_is_refused_and_says_the_limit() {
        let mut bytes = message_of_exactly(MAX_LINE + 1);
        bytes.push(b'\n');
        let mut r = reader(&bytes);
        let fault = read_message(&mut r).unwrap_err();
        assert_eq!(fault, Fault::TooLong { limit: MAX_LINE, seen: MAX_LINE + 1 });
        assert!(!fault.keeps_the_connection());
        assert!(fault.sentence().contains(&MAX_LINE.to_string()));
    }

    #[test]
    fn a_blank_line_is_a_fault_that_keeps_the_connection() {
        let mut r = reader(b"\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"x\"}\n");
        let fault = read_message(&mut r).unwrap_err();
        assert_eq!(fault, Fault::Blank);
        assert!(fault.keeps_the_connection());
        assert!(read_message(&mut r).unwrap().is_some());
    }

    #[test]
    fn a_line_that_is_not_json_is_a_fault_that_keeps_the_connection() {
        let mut r = reader(b"{oops\n");
        match read_message(&mut r).unwrap_err() {
            Fault::NotJson(_) => {}
            other => panic!("expected a JSON fault, got {other:?}"),
        }
    }

    #[test]
    fn a_line_that_is_json_but_not_an_object_is_refused() {
        let mut r = reader(b"[1,2,3]\n");
        assert_eq!(read_message(&mut r).unwrap_err(), Fault::NotAnObject);
    }

    #[test]
    fn a_line_that_is_not_utf8_is_refused() {
        let mut r = reader(&[b'{', 0xff, b'}', b'\n']);
        assert_eq!(read_message(&mut r).unwrap_err(), Fault::NotUtf8);
    }

    #[test]
    fn a_line_that_ends_at_the_end_of_the_file_without_a_newline_is_refused() {
        let mut r = reader(b"{\"jsonrpc\":\"2.0\",\"id\":\"ag-1\",\"method\":\"x\"}");
        assert_eq!(read_message(&mut r).unwrap_err(), Fault::Unterminated);
    }

    #[test]
    fn a_written_message_is_one_line_and_flushed() {
        let mut out: Vec<u8> = Vec::new();
        let message = Value::Obj(vec![
            ("jsonrpc".to_string(), Value::Str("2.0".to_string())),
            ("id".to_string(), Value::Str("ag-1".to_string())),
        ]);
        write_message(&mut out, &message).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.matches('\n').count(), 1);
        assert!(text.ends_with('\n'));
        let back = json::parse(text.trim_end()).unwrap();
        assert_eq!(back, message);
    }
}
