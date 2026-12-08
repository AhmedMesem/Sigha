//! The envelope: one request in, at most one response out.
//!
//! This is the layer that decides what a line means, and it is deliberately thin
//! and deliberately complete, because every tool sits on it: if the envelope is
//! wrong, each tool is wrong in the same way at the same time.
//!
//! What it does:
//!
//! - checks the envelope (`jsonrpc` says `2.0`, `method` is a name);
//! - answers a notification with nothing, because a message with no id is not
//!   asking for an answer;
//! - refuses a response that arrives where a request was expected, which is what
//!   a confused client sends;
//! - speaks the four methods this build has: `initialize`, `ping`, `tools/list`
//!   and `tools/call`. Everything else is refused by name, and the refusal says
//!   which methods exist, so a client that guessed wrong learns the list.
//!
//! The tool table comes in as an argument. This crate does not know a single
//! tool's name: it knows how to find one in a table and how to run it. That is
//! what makes adding a tool one line in the application instead of a change
//! here.
//!
//! A tool's refusal is a `result` with `isError`, not an `error`: the agent asked
//! a fair question and the answer is no, which is information. Only a line that
//! is not a message, a method that does not exist, or a broken envelope is an
//! `error`.
//!
//! # The version this build speaks
//!
//! `initialize` negotiates a version the way the specification requires: if the
//! client names a version in [`SUPPORTED`], the answer repeats it, and otherwise
//! the answer names the newest one this build speaks and the client decides
//! whether it can go on. Every version in that list is from the handshake era of
//! the protocol, which is the era this crate implements.
//!
//! The revision released on 2026-07-28 begins a different era: no `initialize`,
//! a `server/discover` advertisement instead, and a `_meta` envelope on every
//! request (https://ts.sdk.modelcontextprotocol.io/v2/protocol-versions and
//! https://github.com/modelcontextprotocol/modelcontextprotocol/releases). This
//! build does not speak it, and says so by refusing `server/discover` as a method
//! it does not have. Clients that negotiate automatically fall back to the
//! handshake, which is why that refusal is survivable; a client pinned to the
//! newer revision will not connect until this is written, and that is a decision
//! for the person, not a thing to guess at.

use std::io::{BufRead, Write};

use sigha_base::json::Value;

use crate::framing::{self, Fault};
use crate::tool::{self, Answer, Tool};

/// The line could not be read as JSON at all.
pub const PARSE_ERROR: i64 = -32700;
/// The line is JSON but not a request.
pub const INVALID_REQUEST: i64 = -32600;
/// The request is well formed and names something this side does not have.
pub const METHOD_NOT_FOUND: i64 = -32601;

/// The newest revision of the handshake era that this build speaks.
pub const LATEST: &str = "2025-11-25";

/// Every revision this build speaks. A client that asks for one of these is
/// answered with the same one, which is what the specification requires.
pub const SUPPORTED: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05", "2024-10-07"];

/// One sentence of orientation, sent with the `initialize` answer.
const INSTRUCTIONS: &str = "This server reads and writes files on the machine it runs on. Paths may be \
     absolute, or relative to the directory the server was started in. A tool that writes returns the \
     path it wrote.";

/// Whether a served line leaves the connection open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// The next line can be read as usual.
    Served,
    /// The pipe closed cleanly before a line began.
    Closed,
}

/// Serve lines until the pipe closes or a fault ends the connection.
pub fn serve<R: BufRead, W: Write>(table: &[Tool], r: &mut R, w: &mut W) -> Result<(), Fault> {
    loop {
        match serve_one(table, r, w)? {
            Flow::Served => {}
            Flow::Closed => return Ok(()),
        }
    }
}

/// Serve one line: read a message, answer it if it asks for an answer, write the
/// answer as one line, and flush.
///
/// `Err` means the connection ends here, and the fault says why. A transport
/// fault that keeps the connection is answered and returns `Ok(Flow::Served)`.
pub fn serve_one<R: BufRead, W: Write>(table: &[Tool], r: &mut R, w: &mut W) -> Result<Flow, Fault> {
    let request = match framing::read_message(r) {
        Ok(None) => return Ok(Flow::Closed),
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
            return Ok(Flow::Served);
        }
    };
    if let Some(response) = answer(table, &request) {
        framing::write_message(w, &response)?;
    }
    Ok(Flow::Served)
}

/// What to answer a message with, or `None` when it asks for nothing back.
pub fn answer(table: &[Tool], request: &Value) -> Option<Value> {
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
        // A notification: it asks for no answer, so none is written. This is the
        // path `notifications/initialized` and `notifications/cancelled` take.
        return None;
    };
    Some(match method {
        "initialize" => result(id, initialize(request)),
        "ping" => result(id, Value::Obj(Vec::new())),
        "tools/list" => result(id, list(table)),
        "tools/call" => result(id, call(table, request)),
        other => error(
            id,
            METHOD_NOT_FOUND,
            &format!("no method is named \"{other}\": this build speaks initialize, ping, tools/list and tools/call"),
        ),
    })
}

/// The answer to `initialize`: the version agreed on, what this build can do, and
/// what it is.
fn initialize(request: &Value) -> Value {
    let asked = request
        .get("params")
        .and_then(|p| p.get("protocolVersion"))
        .and_then(Value::str)
        .unwrap_or("");
    let agreed = if SUPPORTED.contains(&asked) { asked } else { LATEST };
    Value::Obj(vec![
        ("protocolVersion".to_string(), Value::Str(agreed.to_string())),
        (
            "capabilities".to_string(),
            Value::Obj(vec![("tools".to_string(), Value::Obj(Vec::new()))]),
        ),
        (
            "serverInfo".to_string(),
            Value::Obj(vec![
                ("name".to_string(), Value::Str("sigha".to_string())),
                ("version".to_string(), Value::Str(env!("CARGO_PKG_VERSION").to_string())),
            ]),
        ),
        ("instructions".to_string(), Value::Str(INSTRUCTIONS.to_string())),
    ])
}

/// The answer to `tools/list`: the table, as the table says it is.
fn list(table: &[Tool]) -> Value {
    Value::Obj(vec![(
        "tools".to_string(),
        Value::Arr(table.iter().map(Tool::listed).collect()),
    )])
}

/// The answer to `tools/call`: run the named tool, or say why there is nothing to
/// run.
fn call(table: &[Tool], request: &Value) -> Value {
    let params = request.get("params");
    let name = params.and_then(|p| p.get("name")).and_then(Value::str).unwrap_or("");
    let arguments = params
        .and_then(|p| p.get("arguments"))
        .cloned()
        .unwrap_or_else(|| Value::Obj(Vec::new()));
    let Some(tool) = table.iter().find(|t| t.name == name) else {
        return tool_result(
            true,
            format!("no tool is named \"{name}\"; this build has {}", tool::names(table)),
            Value::Obj(vec![("refusal".to_string(), Value::Str("no_such_tool".to_string()))]),
        );
    };
    match (tool.run)(&arguments) {
        Answer::Done { text, facts } => tool_result(false, text, facts),
        Answer::Refused { kind, sentence } => tool_result(
            true,
            sentence,
            Value::Obj(vec![("refusal".to_string(), Value::Str(kind.to_string()))]),
        ),
    }
}

/// One tool result in the shape a client reads: a sentence for a person, and the
/// facts beside it so an agent does not have to parse the sentence.
fn tool_result(is_error: bool, text: String, facts: Value) -> Value {
    Value::Obj(vec![
        (
            "content".to_string(),
            Value::Arr(vec![Value::Obj(vec![
                ("type".to_string(), Value::Str("text".to_string())),
                ("text".to_string(), Value::Str(text)),
            ])]),
        ),
        ("isError".to_string(), Value::Bool(is_error)),
        ("structuredContent".to_string(), facts),
    ])
}

/// One answer that carries a result.
pub fn result(id: Value, value: Value) -> Value {
    Value::Obj(vec![
        ("jsonrpc".to_string(), Value::Str("2.0".to_string())),
        ("id".to_string(), id),
        ("result".to_string(), value),
    ])
}

/// One answer that carries an error.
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

    const ECHO_SCHEMA: &str = r#"{"type":"object","properties":{"say":{"type":"string"}}}"#;

    fn echo(arguments: &Value) -> Answer {
        let said = arguments.get("say").and_then(Value::str).unwrap_or("nothing").to_string();
        Answer::Done {
            text: format!("said {said}"),
            facts: Value::Obj(vec![("said".to_string(), Value::Str(said))]),
        }
    }

    fn refuse(_arguments: &Value) -> Answer {
        Answer::Refused {
            kind: "no_thanks",
            sentence: "the file is not there. Nothing was written.".to_string(),
        }
    }

    static TABLE: &[Tool] = &[
        Tool { name: "echo", description: "say it back", schema: ECHO_SCHEMA, run: echo },
        Tool { name: "refuse", description: "always says no", schema: ECHO_SCHEMA, run: refuse },
    ];

    fn request_line(id: &str, method: &str) -> String {
        format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"{method}\"}}\n")
    }

    fn code_of(response: &Value) -> Option<i64> {
        response.get("error").and_then(|e| e.get("code")).and_then(Value::f64).map(|c| c as i64)
    }

    fn served(input: &[u8]) -> (Vec<u8>, Result<Flow, Fault>) {
        let mut r = Cursor::new(input.to_vec());
        let mut w: Vec<u8> = Vec::new();
        let flow = serve_one(TABLE, &mut r, &mut w);
        (w, flow)
    }

    fn one_answer(input: &[u8]) -> Value {
        let (w, flow) = served(input);
        assert_eq!(flow, Ok(Flow::Served));
        let written = String::from_utf8(w).unwrap();
        assert_eq!(written.matches('\n').count(), 1, "one response, one line: {written:?}");
        sigha_base::json::parse(written.trim_end()).unwrap()
    }

    /// The whole point of this step: one connection, one request, one response.
    #[test]
    fn one_request_gets_one_answer_and_it_is_the_answer_to_that_request() {
        let response = one_answer(request_line("\"ag-1\"", "initialize").as_bytes());
        assert_eq!(response.get("jsonrpc").and_then(Value::str), Some("2.0"));
        assert_eq!(response.get("id").and_then(Value::str), Some("ag-1"));
        let version = response
            .get("result")
            .and_then(|r| r.get("protocolVersion"))
            .and_then(Value::str);
        assert_eq!(version, Some(LATEST));
        assert!(response.get("error").is_none());
    }

    #[test]
    fn a_numbered_id_comes_back_as_the_same_number() {
        let (w, _) = served(request_line("7", "ping").as_bytes());
        let written = String::from_utf8(w).unwrap();
        assert!(written.contains("\"id\":7,"), "an id of 7 must not come back as 7.0: {written}");
    }

    #[test]
    fn the_version_the_client_asks_for_is_echoed_when_it_is_one_we_speak() {
        let request = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\"}}\n";
        let response = one_answer(request.as_bytes());
        let version = response.get("result").and_then(|r| r.get("protocolVersion")).and_then(Value::str);
        assert_eq!(version, Some("2024-11-05"));
    }

    #[test]
    fn a_version_we_do_not_speak_is_answered_with_one_we_do() {
        let request = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"1999-01-01\"}}\n";
        let response = one_answer(request.as_bytes());
        let version = response.get("result").and_then(|r| r.get("protocolVersion")).and_then(Value::str);
        assert_eq!(version, Some(LATEST), "the client decides whether it can go on");
    }

    #[test]
    fn the_tool_table_is_listed_as_it_is_written() {
        let response = one_answer(request_line("1", "tools/list").as_bytes());
        let tools = response.get("result").and_then(|r| r.get("tools")).and_then(Value::arr).unwrap();
        assert_eq!(tools.len(), TABLE.len());
        assert_eq!(tools[0].get("name").and_then(Value::str), Some("echo"));
        assert_eq!(tools[0].get("description").and_then(Value::str), Some("say it back"));
        let schema = tools[0].get("inputSchema").unwrap();
        assert_eq!(schema.get("type").and_then(Value::str), Some("object"));
    }

    #[test]
    fn a_tool_call_runs_the_tool_and_returns_its_facts() {
        let request = "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"echo\",\"arguments\":{\"say\":\"hello\"}}}\n";
        let response = one_answer(request.as_bytes());
        let result = response.get("result").unwrap();
        assert_eq!(result.get("isError"), Some(&Value::Bool(false)));
        let facts = result.get("structuredContent").unwrap();
        assert_eq!(facts.get("said").and_then(Value::str), Some("hello"));
        let text = result
            .get("content")
            .and_then(Value::arr)
            .and_then(|c| c.first())
            .and_then(|c| c.get("text"))
            .and_then(Value::str);
        assert_eq!(text, Some("said hello"));
    }

    /// A tool saying no is an answer, not a protocol fault: no `error` object, and
    /// the sentence a person would read is in the result.
    #[test]
    fn a_tool_refusal_is_a_result_with_is_error_and_no_error_object() {
        let request = "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"refuse\",\"arguments\":{}}}\n";
        let response = one_answer(request.as_bytes());
        assert!(response.get("error").is_none());
        let result = response.get("result").unwrap();
        assert_eq!(result.get("isError"), Some(&Value::Bool(true)));
        let kind = result
            .get("structuredContent")
            .and_then(|s| s.get("refusal"))
            .and_then(Value::str);
        assert_eq!(kind, Some("no_thanks"));
    }

    #[test]
    fn an_unknown_tool_is_a_result_that_names_the_ones_that_exist() {
        let request = "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{\"name\":\"nope\",\"arguments\":{}}}\n";
        let response = one_answer(request.as_bytes());
        assert!(response.get("error").is_none());
        let result = response.get("result").unwrap();
        assert_eq!(result.get("isError"), Some(&Value::Bool(true)));
        let text = result
            .get("content")
            .and_then(Value::arr)
            .and_then(|c| c.first())
            .and_then(|c| c.get("text"))
            .and_then(Value::str)
            .unwrap();
        assert!(text.contains("echo") && text.contains("refuse"), "the answer lists the table: {text}");
    }

    #[test]
    fn an_unknown_method_is_an_error_that_names_the_methods_that_exist() {
        let response = one_answer(request_line("5", "resources/list").as_bytes());
        assert_eq!(code_of(&response), Some(METHOD_NOT_FOUND));
        let message = response.get("error").and_then(|e| e.get("message")).and_then(Value::str).unwrap();
        assert!(message.contains("tools/list"), "the answer lists the methods: {message}");
    }

    #[test]
    fn a_notification_gets_no_answer() {
        let (w, flow) = served(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
        assert_eq!(flow, Ok(Flow::Served));
        assert!(w.is_empty(), "a message with no id asked for nothing: {w:?}");
    }

    #[test]
    fn a_response_where_a_request_was_expected_is_refused() {
        let response = one_answer(b"{\"jsonrpc\":\"2.0\",\"id\":\"ag-1\",\"result\":{}}\n");
        assert_eq!(code_of(&response), Some(INVALID_REQUEST));
        assert_eq!(response.get("id").and_then(Value::str), Some("ag-1"));
    }

    #[test]
    fn a_message_that_does_not_say_2_0_is_refused() {
        let response = one_answer(b"{\"jsonrpc\":\"1.0\",\"id\":1,\"method\":\"ping\"}\n");
        assert_eq!(code_of(&response), Some(INVALID_REQUEST));
    }

    /// A line over the limit is answered with a sentence naming the limit, and
    /// then the connection ends: the rest of that line is not read as a message.
    #[test]
    fn a_line_over_the_limit_is_answered_and_then_the_connection_ends() {
        let mut input = vec![b'{'; framing::MAX_LINE + 1];
        input.push(b'\n');
        let (w, flow) = served(&input);
        assert!(matches!(flow, Err(Fault::TooLong { .. })));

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
        input.extend_from_slice(request_line("\"ag-2\"", "ping").as_bytes());
        let mut r = Cursor::new(input);
        let mut w: Vec<u8> = Vec::new();

        assert_eq!(serve_one(TABLE, &mut r, &mut w), Ok(Flow::Served));
        assert_eq!(serve_one(TABLE, &mut r, &mut w), Ok(Flow::Served));

        let written = String::from_utf8(w).unwrap();
        assert_eq!(written.matches('\n').count(), 2, "one answer each: {written:?}");
        let lines: Vec<&str> = written.lines().collect();
        assert_eq!(code_of(&sigha_base::json::parse(lines[0]).unwrap()), Some(PARSE_ERROR));
        let second = sigha_base::json::parse(lines[1]).unwrap();
        assert_eq!(second.get("id").and_then(Value::str), Some("ag-2"));
    }

    #[test]
    fn a_closed_pipe_is_the_end_and_not_a_fault() {
        let (w, flow) = served(b"");
        assert_eq!(flow, Ok(Flow::Closed));
        assert!(w.is_empty());
    }

    /// The loop a real connection takes: every request answered in the order it
    /// arrived, and the end of the pipe ends the loop without a fault.
    #[test]
    fn serve_answers_every_request_in_order_until_the_pipe_closes() {
        let mut input = Vec::new();
        input.extend_from_slice(request_line("1", "initialize").as_bytes());
        input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
        input.extend_from_slice(request_line("2", "tools/list").as_bytes());
        input.extend_from_slice(request_line("3", "ping").as_bytes());
        let mut r = Cursor::new(input);
        let mut w: Vec<u8> = Vec::new();
        assert_eq!(serve(TABLE, &mut r, &mut w), Ok(()));

        let written = String::from_utf8(w).unwrap();
        let ids: Vec<String> = written
            .lines()
            .map(|line| {
                let value = sigha_base::json::parse(line).unwrap();
                match value.get("id").unwrap() {
                    Value::Num(n) => (*n as i64).to_string(),
                    other => format!("{other:?}"),
                }
            })
            .collect();
        assert_eq!(ids, vec!["1".to_string(), "2".to_string(), "3".to_string()]);
    }
}
