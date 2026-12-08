//! The envelope: one request in, at most one response out.
//!
//! This is the layer that decides what a line means. It is deliberately thin and
//! deliberately complete, because every tool sits on it: if the envelope is
//! wrong, each of the eight tools is wrong in the same way at the same time.
//!
//! What it does today:
//!
//! - checks the envelope (`jsonrpc` says `2.0`, `method` is a name);
//! - answers a notification with nothing, because a message with no id is not
//!   asking for an answer;
//! - refuses a response that arrives where a request was expected, which is what
//!   a confused client sends;
//! - answers every method with "no tool is named that", because the tools are
//!   not built yet. This sentence is the honest one for this build, and it is
//!   replaced by the tool table rather than by a stub that pretends to work.
//!
//! What it does not do yet: run anything. When a tool exists, its name is looked
//! up here, its arguments are checked against the schema the tool declares, and
//! its answer goes back as `result`. A refusal from a tool is a `result`, not an
//! `error`: the agent asked a fair question and the answer is "no", which is
//! information, not a protocol fault. Only a line that is not a message, or a
//! method that does not exist, is an `error`.
//!
//! The transport faults come from `crate::framing`. A line that ran past the
//! limit is answered and then ends the connection; every other fault keeps it.

use std::io::{BufRead, Write};

use sigha_base::json::Value;

use crate::framing::{self, Fault};

/// The line could not be read as JSON at all.
pub const PARSE_ERROR: i64 = -32700;
/// The line is JSON but not a request.
pub const INVALID_REQUEST: i64 = -32600;
/// The request is well formed and names something this side does not have.
pub const METHOD_NOT_FOUND: i64 = -32601;

/// Serve one line: read a message, answer it if it asks for an answer, write the
/// answer as one line, and flush.
///
/// `Ok(())` means the connection can carry on with the next line. `Err` means it
/// ends here, and the fault says why.
pub fn serve_one<R: BufRead, W: Write>(r: &mut R, w: &mut W) -> Result<(), Fault> {
    let request = match framing::read_message(r) {
        Ok(None) => return Ok(()),
        Ok(Some(request)) => request,
        Err(fault) => {
            if !fault.keeps_the_connection() {
                // Tell the other side before going, unless the pipe itself is
                // what failed: then there is nobody left to tell.
                if !matches!(fault, Fault::Io(_)) {
                    framing::write_message(w, &error(Value::Null, PARSE_ERROR, &fault.sentence()))?;
                }
                return Err(fault);
            }
            framing::write_message(w, &error(Value::Null, PARSE_ERROR, &fault.sentence()))?;
            return Ok(());
        }
    };
    match answer(&request) {
        Some(response) => framing::write_message(w, &response),
        None => Ok(()),
    }
}

/// What to answer a message with, or `None` when it asks for nothing back.
pub fn answer(request: &Value) -> Option<Value> {
    let id = request.get("id").cloned();
    match request.get("jsonrpc").and_then(Value::str) {
        Some("2.0") => {}
        _ => {
            return Some(error(
                id.unwrap_or(Value::Null),
                INVALID_REQUEST,
                "a message must carry \"jsonrpc\": \"2.0\"",
            ))
        }
    }
    let method = match request.get("method").and_then(Value::str) {
        Some(method) => method,
        None => {
            let sent_a_response = request.get("result").is_some() || request.get("error").is_some();
            let why = if sent_a_response {
                "a response arrived where a request was expected"
            } else {
                "a request must name its method"
            };
            return Some(error(id.unwrap_or(Value::Null), INVALID_REQUEST, why));
        }
    };
    let Some(id) = id else {
        // A notification: it asks for no answer, so none is written.
        return None;
    };
    Some(error(
        id,
        METHOD_NOT_FOUND,
        &format!("no tool is named \"{method}\": this build has the framing and the envelope, and no tools yet"),
    ))
}

/// One answer in the protocol's shape.
pub fn error(id: Value, code: i64, message: &str) -> Value {
    Value::Obj(vec![
        ("jsonrpc".to_string(), Value::Str("2.0".to_string())),
        ("id".to_string(), id),
        (
            "error".to_string(),
            Value::Obj(vec![
                ("code".to_string(), Value::Num(code as f64)),
                ("message".to_string(), Value::Str(message.to_string())),
            ]),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn request_line(id: &str, method: &str) -> String {
        format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\"}}\n")
    }

    fn code_of(response: &Value) -> Option<i64> {
        response.get("error").and_then(|e| e.get("code")).and_then(Value::f64).map(|c| c as i64)
    }

    /// The whole point of this step: one connection, one request, one response.
    #[test]
    fn one_request_gets_one_answer_and_it_is_the_answer_to_that_request() {
        let mut r = Cursor::new(request_line("\"ag-1\"", "tools/list").into_bytes());
        let mut w: Vec<u8> = Vec::new();
        serve_one(&mut r, &mut w).unwrap();

        let written = String::from_utf8(w).unwrap();
        assert_eq!(written.matches('\n').count(), 1, "one response, one line: {written:?}");
        let response = sigha_base::json::parse(written.trim_end()).unwrap();
        assert_eq!(response.get("jsonrpc").and_then(Value::str), Some("2.0"));
        assert_eq!(response.get("id").and_then(Value::str), Some("ag-1"));
        assert_eq!(code_of(&response), Some(METHOD_NOT_FOUND));
        let message = response
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(Value::str)
            .unwrap();
        assert!(message.contains("tools/list"), "the answer names what was asked: {message}");
    }

    #[test]
    fn a_numbered_id_comes_back_as_the_same_number() {
        let mut r = Cursor::new(request_line("7", "tools/list").into_bytes());
        let mut w: Vec<u8> = Vec::new();
        serve_one(&mut r, &mut w).unwrap();
        let written = String::from_utf8(w).unwrap();
        assert!(written.contains("\"id\":7,"), "an id of 7 must not come back as 7.0: {written}");
    }

    #[test]
    fn a_notification_gets_no_answer() {
        let mut r = Cursor::new(b"{\"jsonrpc\":\"2.0\",\"method\":\"progress\"}\n".to_vec());
        let mut w: Vec<u8> = Vec::new();
        serve_one(&mut r, &mut w).unwrap();
        assert!(w.is_empty(), "a message with no id asked for nothing: {w:?}");
    }

    #[test]
    fn a_response_where_a_request_was_expected_is_refused() {
        let mut r = Cursor::new(b"{\"jsonrpc\":\"2.0\",\"id\":\"ag-1\",\"result\":{}}\n".to_vec());
        let mut w: Vec<u8> = Vec::new();
        serve_one(&mut r, &mut w).unwrap();
        let written = String::from_utf8(w).unwrap();
        let response = sigha_base::json::parse(written.trim_end()).unwrap();
        assert_eq!(code_of(&response), Some(INVALID_REQUEST));
        assert_eq!(response.get("id").and_then(Value::str), Some("ag-1"));
    }

    #[test]
    fn a_message_that_does_not_say_2_0_is_refused() {
        let mut r = Cursor::new(b"{\"jsonrpc\":\"1.0\",\"id\":1,\"method\":\"x\"}\n".to_vec());
        let mut w: Vec<u8> = Vec::new();
        serve_one(&mut r, &mut w).unwrap();
        let response = sigha_base::json::parse(String::from_utf8(w).unwrap().trim_end()).unwrap();
        assert_eq!(code_of(&response), Some(INVALID_REQUEST));
    }

    /// A line over the limit is answered with a sentence naming the limit, and
    /// then the connection ends: the rest of that line is not read as a message.
    #[test]
    fn a_line_over_the_limit_is_answered_and_then_the_connection_ends() {
        let mut input = vec![b'{'; framing::MAX_LINE + 1];
        input.push(b'\n');
        let mut r = Cursor::new(input);
        let mut w: Vec<u8> = Vec::new();
        let fault = serve_one(&mut r, &mut w).unwrap_err();
        assert!(matches!(fault, Fault::TooLong { .. }));

        let written = String::from_utf8(w).unwrap();
        assert_eq!(written.matches('\n').count(), 1);
        let response = sigha_base::json::parse(written.trim_end()).unwrap();
        assert_eq!(code_of(&response), Some(PARSE_ERROR));
        assert!(written.contains(&framing::MAX_LINE.to_string()), "the limit is named: {written}");
    }

    /// A line that is not JSON is answered, and the connection carries on: the
    /// line boundary is intact, so the next line is a message as usual.
    #[test]
    fn a_bad_line_is_answered_and_the_next_request_is_still_served() {
        let mut input = Vec::new();
        input.extend_from_slice(b"{oops\n");
        input.extend_from_slice(request_line("\"ag-2\"", "tools/list").as_bytes());
        let mut r = Cursor::new(input);
        let mut w: Vec<u8> = Vec::new();

        serve_one(&mut r, &mut w).unwrap();
        serve_one(&mut r, &mut w).unwrap();

        let written = String::from_utf8(w).unwrap();
        assert_eq!(written.matches('\n').count(), 2, "one answer each: {written:?}");
        let lines: Vec<&str> = written.lines().collect();
        assert_eq!(code_of(&sigha_base::json::parse(lines[0]).unwrap()), Some(PARSE_ERROR));
        let second = sigha_base::json::parse(lines[1]).unwrap();
        assert_eq!(second.get("id").and_then(Value::str), Some("ag-2"));
    }

    #[test]
    fn a_closed_pipe_is_the_end_and_not_a_fault() {
        let mut r = Cursor::new(Vec::new());
        let mut w: Vec<u8> = Vec::new();
        assert_eq!(serve_one(&mut r, &mut w), Ok(()));
        assert!(w.is_empty());
    }
}
