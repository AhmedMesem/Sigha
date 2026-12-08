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
//! `error`. Every refusal is also written as one line to the refusal wire, in
//! this one place, so a person can see what an agent tried to touch.
//!
//! # Reading while a tool runs
//!
//! A conversion takes time, and a pipe that stops being read while it runs cannot
//! hear a cancel. So the pipe is read on its own thread and the tool runs on the
//! serving thread:
//!
//! - the reader thread turns every line into a message and records a
//!   `notifications/cancelled` for a call id the moment it sees one, which is the
//!   only way that notification can arrive while a call is still running;
//! - the serving thread answers the fast methods inline and runs a tool call to
//!   completion, then checks whether a cancel arrived for it in the meantime;
//! - a call that was cancelled before it started is not run at all, and one that
//!   was cancelled while it ran answers `cancel_too_late` with whatever it
//!   produced, because this program cannot stop a conversion in the middle and a
//!   refusal that pretends otherwise is a lie;
//! - when a call asks for progress (`params._meta.progressToken`), a ticker
//!   thread reports what the application's progress cell says while the call
//!   runs. Progress nobody asked for is not sent.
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

use std::io::BufRead;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sigha_base::json::Value;

use crate::framing::{self, Fault};
use crate::gate::Gate;
use crate::json;
use crate::stage::Shelf;
use crate::tool::{self, Answer, Tool};
use crate::wire::Wire;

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
     path it wrote. Long conversions can exceed a client's default request timeout, so raise it for \
     large inputs; the server cannot negotiate that limit for you.";

/// How often a running call reports progress, when the client asked for it.
const PROGRESS_EVERY: Duration = Duration::from_millis(120);

/// Where progress comes from while a call runs.
///
/// It is a function and not a value because the number moves while the call is
/// running: this reads the application's own progress cell, which is the one the
/// window draws its bar from, so the wire and the window cannot disagree.
#[derive(Clone)]
pub struct Progress(Option<Arc<dyn Fn() -> Option<(f32, String)> + Send + Sync>>);

impl Progress {
    /// A server with no progress to report, which is what a test wants.
    pub fn none() -> Progress {
        Progress(None)
    }

    /// Report what this function says while a call runs.
    pub fn watching(source: impl Fn() -> Option<(f32, String)> + Send + Sync + 'static) -> Progress {
        Progress(Some(Arc::new(source)))
    }

    fn start(&self, wire: &Wire, token: &Value) -> Ticker {
        let Some(source) = self.0.clone() else {
            return Ticker { stop: None, thread: None };
        };
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let wire = wire.clone();
        let token = token.clone();
        let thread = std::thread::spawn(move || {
            // What the cell said when the call started. A note that repeats it is
            // not progress: it tells the client nothing it did not already know,
            // and a conversion that never writes the cell would otherwise report
            // the same number a hundred times. The cell is the window's own, so a
            // bar that does not move here is a bar that does not move there.
            let mut last = source();
            loop {
                match stopped.recv_timeout(PROGRESS_EVERY) {
                    Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
                let Some((fraction, message)) = source() else { continue };
                if last.as_ref() == Some(&(fraction, message.clone())) {
                    continue;
                }
                last = Some((fraction, message.clone()));
                let note = Value::Obj(vec![
                    ("jsonrpc".to_string(), Value::Str("2.0".to_string())),
                    ("method".to_string(), Value::Str("notifications/progress".to_string())),
                    (
                        "params".to_string(),
                        Value::Obj(vec![
                            ("progressToken".to_string(), token.clone()),
                            ("progress".to_string(), Value::Num(f64::from(fraction))),
                            ("total".to_string(), Value::Num(1.0)),
                            ("message".to_string(), Value::Str(message)),
                        ]),
                    ),
                ]);
                let _ = wire.message(&note);
            }
        });
        Ticker { stop: Some(stop), thread: Some(thread) }
    }
}

/// Stops the progress ticker the moment a call is answered.
struct Ticker {
    stop: Option<std::sync::mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Ticker {
    fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// What the reader thread sends to the serving thread.
enum Heard {
    Request(Value),
    Fault(Fault),
    End,
}

/// Serve the pipe until it closes or a fault ends the connection.
pub fn serve<R: BufRead + Send + 'static>(
    table: &[Tool],
    gate: &Gate,
    shelf: &Shelf,
    wire: &Wire,
    refusals: &Wire,
    progress: &Progress,
    reader: R,
) -> Result<(), Fault> {
    let cancelled: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let (heard, hearing) = std::sync::mpsc::channel::<Heard>();
    let reader_cancelled = Arc::clone(&cancelled);
    std::thread::spawn(move || {
        let mut reader = reader;
        loop {
            match framing::read_message(&mut reader) {
                Ok(None) => {
                    let _ = heard.send(Heard::End);
                    return;
                }
                Ok(Some(request)) => {
                    // A cancel is recorded here, by the thread that is reading,
                    // because the serving thread may be busy with the very call
                    // it is meant to cancel.
                    if request.get("method").and_then(Value::str) == Some("notifications/cancelled") {
                        if let Some(id) = request.get("params").and_then(|p| p.get("requestId")) {
                            let key = json::to_string(id);
                            if let Ok(mut list) = reader_cancelled.lock() {
                                list.push(key);
                            }
                        }
                    }
                    if heard.send(Heard::Request(request)).is_err() {
                        return;
                    }
                }
                Err(fault) => {
                    let keeps = fault.keeps_the_connection();
                    if heard.send(Heard::Fault(fault)).is_err() {
                        return;
                    }
                    if !keeps {
                        return;
                    }
                }
            }
        }
    });

    while let Ok(message) = hearing.recv() {
        match message {
            Heard::End => return Ok(()),
            Heard::Fault(fault) => {
                if !matches!(fault, Fault::Io(_)) {
                    wire.message(&error(Value::Null, PARSE_ERROR, &fault.sentence()))?;
                }
                if !fault.keeps_the_connection() {
                    return Err(fault);
                }
            }
            Heard::Request(request) => {
                let is_call = request.get("method").and_then(Value::str) == Some("tools/call");
                let id = request.get("id").cloned().filter(|_| is_call);
                let Some(id) = id else {
                    if let Some(response) = answer(table, gate, shelf, refusals, &request) {
                        wire.message(&response)?;
                    }
                    continue;
                };
                let key = json::to_string(&id);
                if take_cancel(&cancelled, &key) {
                    let sentence = "the call was cancelled before it started, so nothing was run".to_string();
                    wire.message(&result(id, tool_result(true, sentence, refusal_facts("cancelled"))))?;
                    continue;
                }
                let ticker = progress_token(&request).map(|token| progress.start(wire, &token));
                let response = answer(table, gate, shelf, refusals, &request);
                if let Some(ticker) = ticker {
                    ticker.stop();
                }
                let response = match response {
                    Some(response) if take_cancel(&cancelled, &key) => Some(cancel_too_late(id, response)),
                    other => other,
                };
                if let Some(response) = response {
                    wire.message(&response)?;
                }
            }
        }
    }
    Ok(())
}

/// The progress token the client asked for, if it asked.
fn progress_token(request: &Value) -> Option<Value> {
    request
        .get("params")
        .and_then(|params| params.get("_meta"))
        .and_then(|meta| meta.get("progressToken"))
        .cloned()
}

fn take_cancel(cancelled: &Arc<Mutex<Vec<String>>>, key: &str) -> bool {
    match cancelled.lock() {
        Ok(mut list) => match list.iter().position(|k| k == key) {
            Some(at) => {
                list.remove(at);
                true
            }
            None => false,
        },
        Err(_) => false,
    }
}

/// A call that finished after it was cancelled: the work is done, and saying
/// otherwise would be a lie about a file that is on disk.
fn cancel_too_late(id: Value, previous: Value) -> Value {
    let facts = previous
        .get("result")
        .and_then(|r| r.get("structuredContent"))
        .cloned()
        .unwrap_or_else(|| Value::Obj(Vec::new()));
    let mut fields = match facts {
        Value::Obj(fields) => fields,
        other => vec![("result".to_string(), other)],
    };
    fields.push(("refusal".to_string(), Value::Str("cancel_too_late".to_string())));
    let sentence = "the call was cancelled while it was running, and this program cannot stop a \
                    conversion in the middle: it ran to the end, and what it produced is in the facts"
        .to_string();
    result(id, tool_result(true, sentence, Value::Obj(fields)))
}

/// What to answer a message with, or `None` when it asks for nothing back.
pub fn answer(table: &[Tool], gate: &Gate, shelf: &Shelf, refusals: &Wire, request: &Value) -> Option<Value> {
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
        "tools/call" => result(id, call(table, gate, shelf, refusals, request)),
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
fn call(table: &[Tool], gate: &Gate, shelf: &Shelf, refusals: &Wire, request: &Value) -> Value {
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
            refusal_facts("no_such_tool"),
        );
    };
    match (tool.run)(&arguments, gate, shelf) {
        Answer::Done { text, facts } => tool_result(false, text, facts),
        Answer::Refused(refusal) => {
            // Every refusal is written, in one place, before the answer goes out.
            // A refusal line that failed to write is not worth failing the call
            // over: the agent still gets its answer, and the sentence is in it.
            let _ = refusals.line(&refusal.line(tool.name));
            tool_result(true, refusal.sentence, refusal_facts(refusal.kind))
        }
    }
}

fn refusal_facts(kind: &str) -> Value {
    Value::Obj(vec![("refusal".to_string(), Value::Str(kind.to_string()))])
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
    use crate::gate::Wanted;
    use crate::stage::Policy;
    use crate::tool::Refusal;
    use std::io::Cursor;
    use std::sync::Mutex;

    const ECHO_SCHEMA: &str = r#"{"type":"object","properties":{"say":{"type":"string"}}}"#;

    fn obj(fields: Vec<(&str, Value)>) -> Value {
        Value::Obj(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    fn echo(arguments: &Value, _gate: &Gate, _shelf: &Shelf) -> Answer {
        let said = arguments.get("say").and_then(Value::str).unwrap_or("nothing").to_string();
        Answer::Done { text: format!("said {said}"), facts: obj(vec![("said", Value::Str(said))]) }
    }

    fn refuse(_arguments: &Value, _gate: &Gate, _shelf: &Shelf) -> Answer {
        Answer::Refused(Refusal::new("no_thanks", "the file is not there. Nothing was written.".to_string()))
    }

    /// A tool that can only do its work by asking the gate for a path, which is
    /// the shape every real tool has.
    fn peek(arguments: &Value, gate: &Gate, _shelf: &Shelf) -> Answer {
        let asked = arguments.get("path").and_then(Value::str).unwrap_or("");
        match gate.read_file(&Wanted::new(asked)) {
            Ok(allowed) => Answer::Done {
                text: allowed.display(),
                facts: obj(vec![("path", Value::Str(allowed.display()))]),
            },
            Err(refusal) => Answer::Refused(refusal),
        }
    }

    /// A tool that takes its time, so a cancel and a progress report have
    /// something to arrive during.
    fn slow(_arguments: &Value, _gate: &Gate, _shelf: &Shelf) -> Answer {
        std::thread::sleep(std::time::Duration::from_millis(400));
        Answer::Done { text: "it took a while".to_string(), facts: obj(vec![("did", Value::Str("the work".to_string()))]) }
    }

    static TABLE: &[Tool] = &[
        Tool { name: "echo", description: "say it back", schema: ECHO_SCHEMA, run: echo },
        Tool { name: "refuse", description: "always says no", schema: ECHO_SCHEMA, run: refuse },
        Tool { name: "peek", description: "admits a path and says it back", schema: ECHO_SCHEMA, run: peek },
        Tool { name: "slow", description: "takes its time", schema: ECHO_SCHEMA, run: slow },
    ];

    static SLOW: &[Tool] = &[Tool { name: "slow", description: "takes its time", schema: ECHO_SCHEMA, run: slow }];

    /// A writer two threads can share that a test can read afterwards.
    #[derive(Clone, Default)]
    struct Shared(std::sync::Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for Shared {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().map_err(|_| std::io::Error::other("poisoned"))?.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Shared {
        fn text(&self) -> String {
            match self.0.lock() {
                Ok(bytes) => String::from_utf8(bytes.clone()).unwrap_or_default(),
                Err(_) => String::new(),
            }
        }
    }

    fn gate() -> Gate {
        Gate::try_new(vec![std::env::temp_dir()]).expect("the temp directory as a root")
    }

    fn shelf() -> Shelf {
        Shelf::new(
            Policy::headless(),
            std::sync::Arc::new(|path: &std::path::Path, bytes: &[u8]| {
                std::fs::write(path, bytes).map_err(|e| e.to_string())
            }),
        )
    }

    fn line_of(request: Value) -> String {
        let mut text = crate::json::to_string(&request);
        text.push('\n');
        text
    }

    fn request(id: Option<i64>, method: &str, params: Option<Value>) -> String {
        let mut fields = vec![
            ("jsonrpc", Value::Str("2.0".to_string())),
            ("method", Value::Str(method.to_string())),
        ];
        if let Some(id) = id {
            fields.push(("id", Value::Num(id as f64)));
        }
        if let Some(params) = params {
            fields.push(("params", params));
        }
        line_of(obj(fields))
    }

    fn peek_request(id: i64, path: &str) -> String {
        request(
            Some(id),
            "tools/call",
            Some(obj(vec![
                ("name", Value::Str("peek".to_string())),
                ("arguments", obj(vec![("path", Value::Str(path.to_string()))])),
            ])),
        )
    }

    fn call_request(id: i64, tool: &str, meta: Option<Value>) -> String {
        let mut params = vec![("name", Value::Str(tool.to_string())), ("arguments", obj(vec![]))];
        if let Some(meta) = meta {
            params.push(("_meta", meta));
        }
        request(Some(id), "tools/call", Some(obj(params)))
    }

    fn cancel_notification(id: i64) -> String {
        request(
            None,
            "notifications/cancelled",
            Some(obj(vec![("requestId", Value::Num(id as f64))])),
        )
    }

    /// A reader that hands over one line at a time with a pause between them,
    /// so a test can put a cancel in the middle of a call instead of before it.
    struct Staged {
        lines: Vec<Vec<u8>>,
        next: usize,
        pause: std::time::Duration,
    }

    impl std::io::Read for Staged {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.next >= self.lines.len() {
                return Ok(0);
            }
            if self.next > 0 {
                std::thread::sleep(self.pause);
            }
            let line = self.lines[self.next].clone();
            self.next += 1;
            buf[..line.len()].copy_from_slice(&line);
            Ok(line.len())
        }
    }

    struct Run {
        wire: String,
        log: String,
        result: Result<(), Fault>,
    }

    fn run_with(table: &[Tool], input: &str) -> Run {
        run_with_progress(table, input, Progress::none())
    }

    fn run_with_progress(table: &[Tool], input: &str, progress: Progress) -> Run {
        let out = Shared::default();
        let log = Shared::default();
        let result = serve(
            table,
            &gate(),
            &shelf(),
            &Wire::new(out.clone()),
            &Wire::new(log.clone()),
            &progress,
            Cursor::new(input.as_bytes().to_vec()),
        );
        Run { wire: out.text(), log: log.text(), result }
    }

    fn run(input: &str) -> Run {
        run_with(TABLE, input)
    }

    fn parse_line(line: &str) -> Value {
        sigha_base::json::parse(line).unwrap_or_else(|e| panic!("not JSON: {e}: {line}"))
    }

    fn one_answer(input: &str) -> Value {
        let run = run(input);
        assert!(run.result.is_ok());
        assert_eq!(run.wire.matches('\n').count(), 1, "one response, one line: {:?}", run.wire);
        parse_line(run.wire.trim_end())
    }

    fn code_of(response: &Value) -> Option<i64> {
        response.get("error").and_then(|e| e.get("code")).and_then(Value::f64).map(|c| c as i64)
    }

    fn refusal_kind(response: &Value) -> Option<String> {
        response
            .get("result")
            .and_then(|r| r.get("structuredContent"))
            .and_then(|s| s.get("refusal"))
            .and_then(Value::str)
            .map(|s| s.to_string())
    }

    fn text_of(result: &Value) -> String {
        result
            .get("content")
            .and_then(Value::arr)
            .and_then(|c| c.first())
            .and_then(|c| c.get("text"))
            .and_then(Value::str)
            .unwrap_or("")
            .to_string()
    }

    fn outside_the_root() -> std::path::PathBuf {
        let temp = std::env::temp_dir();
        temp.parent()
            .map(|parent| parent.join("sigha-not-in-any-root.txt"))
            .unwrap_or_else(|| std::path::PathBuf::from("/sigha-not-in-any-root.txt"))
    }

    /// The whole point of this step: one connection, one request, one response.
    #[test]
    fn one_request_gets_one_answer_and_it_is_the_answer_to_that_request() {
        let response = one_answer(&request(Some(1), "initialize", None));
        assert_eq!(response.get("jsonrpc").and_then(Value::str), Some("2.0"));
        assert_eq!(response.get("id").and_then(Value::f64), Some(1.0));
        let version = response.get("result").and_then(|r| r.get("protocolVersion")).and_then(Value::str);
        assert_eq!(version, Some(LATEST));
        assert!(response.get("error").is_none());
    }

    #[test]
    fn a_numbered_id_comes_back_as_the_same_number() {
        let run = run(&request(Some(7), "ping", None));
        assert!(run.wire.contains("\"id\":7,"), "an id of 7 must not come back as 7.0: {}", run.wire);
    }

    #[test]
    fn the_version_the_client_asks_for_is_echoed_when_it_is_one_we_speak() {
        let asked = obj(vec![("protocolVersion", Value::Str("2024-11-05".to_string()))]);
        let response = one_answer(&request(Some(1), "initialize", Some(asked)));
        let version = response.get("result").and_then(|r| r.get("protocolVersion")).and_then(Value::str);
        assert_eq!(version, Some("2024-11-05"));
    }

    #[test]
    fn a_version_we_do_not_speak_is_answered_with_one_we_do() {
        let asked = obj(vec![("protocolVersion", Value::Str("1999-01-01".to_string()))]);
        let response = one_answer(&request(Some(1), "initialize", Some(asked)));
        let version = response.get("result").and_then(|r| r.get("protocolVersion")).and_then(Value::str);
        assert_eq!(version, Some(LATEST), "the client decides whether it can go on");
    }

    #[test]
    fn the_tool_table_is_listed_as_it_is_written() {
        let response = one_answer(&request(Some(1), "tools/list", None));
        let tools = response.get("result").and_then(|r| r.get("tools")).and_then(Value::arr).unwrap();
        assert_eq!(tools.len(), TABLE.len());
        assert_eq!(tools[0].get("name").and_then(Value::str), Some("echo"));
        assert_eq!(tools[0].get("description").and_then(Value::str), Some("say it back"));
        assert_eq!(tools[0].get("inputSchema").and_then(|s| s.get("type")).and_then(Value::str), Some("object"));
    }

    #[test]
    fn a_tool_call_runs_the_tool_and_returns_its_facts() {
        let asked = obj(vec![
            ("name", Value::Str("echo".to_string())),
            ("arguments", obj(vec![("say", Value::Str("hello".to_string()))])),
        ]);
        let response = one_answer(&request(Some(2), "tools/call", Some(asked)));
        let result = response.get("result").unwrap();
        assert_eq!(result.get("isError"), Some(&Value::Bool(false)));
        assert_eq!(result.get("structuredContent").and_then(|f| f.get("said")).and_then(Value::str), Some("hello"));
        assert_eq!(text_of(result), "said hello");
    }

    /// A tool saying no is an answer, not a protocol fault: no `error` object, and
    /// the sentence a person would read is in the result.
    #[test]
    fn a_tool_refusal_is_a_result_with_is_error_and_no_error_object() {
        let asked = obj(vec![("name", Value::Str("refuse".to_string()))]);
        let run = run(&request(Some(3), "tools/call", Some(asked)));
        let response = parse_line(run.wire.trim_end());
        assert!(response.get("error").is_none());
        let result = response.get("result").unwrap();
        assert_eq!(result.get("isError"), Some(&Value::Bool(true)));
        assert_eq!(refusal_kind(&response).as_deref(), Some("no_thanks"));
        assert!(run.log.contains("refused refuse: no_thanks"), "the refusal is written: {}", run.log);
    }

    /// The gate's refusal reaches the answer and the log with the path and the
    /// root beside each other, which is what lets a person see what was tried.
    #[test]
    fn a_gate_refusal_is_written_with_the_path_and_the_root() {
        let outside = outside_the_root();
        let run = run(&peek_request(4, &outside.to_string_lossy()));
        let response = parse_line(run.wire.trim_end());
        assert_eq!(refusal_kind(&response).as_deref(), Some("outside_root"));
        assert!(run.log.starts_with("refused peek: outside_root path="), "the log line starts with the kind: {}", run.log);
        assert!(run.log.contains("root="), "the log line names the root: {}", run.log);
        assert!(run.log.contains(&*outside.to_string_lossy()), "the log line names the path: {}", run.log);
        assert!(run.log.contains("outside the folder this server may use"), "the sentence says why: {}", run.log);
    }

    #[test]
    fn a_file_inside_the_root_is_admitted_through_the_same_door() {
        let inside = std::env::temp_dir().join(format!("sigha-dispatch-peek-{}.txt", std::process::id()));
        std::fs::write(&inside, "text").expect("a file inside the root");
        let response = one_answer(&peek_request(5, &inside.to_string_lossy()));
        let result = response.get("result").unwrap();
        assert_eq!(result.get("isError"), Some(&Value::Bool(false)));
        assert!(text_of(result).ends_with(".txt"));
        let _ = std::fs::remove_file(&inside);
    }

    /// The roots are set at startup. There is no method that reaches them, and a
    /// request that asks to change them changes nothing.
    #[test]
    fn a_request_to_change_the_roots_is_refused_and_the_roots_stay() {
        let asked = obj(vec![("path", Value::Str("/".to_string()))]);
        let response = one_answer(&request(Some(6), "roots/add", Some(asked)));
        assert_eq!(code_of(&response), Some(METHOD_NOT_FOUND));
        let response = one_answer(&peek_request(7, &outside_the_root().to_string_lossy()));
        assert_eq!(refusal_kind(&response).as_deref(), Some("outside_root"), "the roots did not move");
    }

    #[test]
    fn an_unknown_tool_is_a_result_that_names_the_ones_that_exist() {
        let asked = obj(vec![("name", Value::Str("nope".to_string()))]);
        let response = one_answer(&request(Some(4), "tools/call", Some(asked)));
        assert!(response.get("error").is_none());
        let result = response.get("result").unwrap();
        assert_eq!(result.get("isError"), Some(&Value::Bool(true)));
        let text = text_of(result);
        assert!(text.contains("echo") && text.contains("refuse"), "the answer lists the table: {text}");
    }

    #[test]
    fn an_unknown_method_is_an_error_that_names_the_methods_that_exist() {
        let response = one_answer(&request(Some(5), "resources/list", None));
        assert_eq!(code_of(&response), Some(METHOD_NOT_FOUND));
        let message = response.get("error").and_then(|e| e.get("message")).and_then(Value::str).unwrap();
        assert!(message.contains("tools/list"), "the answer lists the methods: {message}");
    }

    #[test]
    fn a_notification_gets_no_answer() {
        let run = run(&request(None, "notifications/initialized", None));
        assert!(run.result.is_ok());
        assert!(run.wire.is_empty(), "a message with no id asked for nothing: {:?}", run.wire);
    }

    #[test]
    fn a_response_where_a_request_was_expected_is_refused() {
        let sent = line_of(obj(vec![
            ("jsonrpc", Value::Str("2.0".to_string())),
            ("id", Value::Str("ag-1".to_string())),
            ("result", obj(vec![])),
        ]));
        let response = one_answer(&sent);
        assert_eq!(code_of(&response), Some(INVALID_REQUEST));
        assert_eq!(response.get("id").and_then(Value::str), Some("ag-1"));
    }

    #[test]
    fn a_message_that_does_not_say_2_0_is_refused() {
        let sent = line_of(obj(vec![
            ("jsonrpc", Value::Str("1.0".to_string())),
            ("id", Value::Num(1.0)),
            ("method", Value::Str("ping".to_string())),
        ]));
        assert_eq!(code_of(&one_answer(&sent)), Some(INVALID_REQUEST));
    }

    /// A line over the limit is answered with a sentence naming the limit, and
    /// then the connection ends: the rest of that line is not read as a message.
    #[test]
    fn a_line_over_the_limit_is_answered_and_then_the_connection_ends() {
        let mut input = vec![b'{'; framing::MAX_LINE + 1];
        input.push(b'\n');
        let out = Shared::default();
        let result = serve(
            TABLE,
            &gate(),
            &shelf(),
            &Wire::new(out.clone()),
            &Wire::new(Shared::default()),
            &Progress::none(),
            Cursor::new(input),
        );
        assert!(matches!(result, Err(Fault::TooLong { .. })));
        let response = parse_line(out.text().trim_end());
        assert_eq!(code_of(&response), Some(PARSE_ERROR));
        assert!(out.text().contains(&framing::MAX_LINE.to_string()), "the limit is named");
    }

    /// A line that is not JSON is answered, and the connection carries on: the
    /// line boundary is intact, so the next line is a message as usual.
    #[test]
    fn a_bad_line_is_answered_and_the_next_request_is_still_served() {
        let mut input = String::from("{oops\n");
        input.push_str(&request(Some(9), "ping", None));
        let run = run(&input);
        assert!(run.result.is_ok());
        assert_eq!(run.wire.matches('\n').count(), 2, "one answer each: {:?}", run.wire);
        let lines: Vec<&str> = run.wire.lines().collect();
        assert_eq!(code_of(&parse_line(lines[0])), Some(PARSE_ERROR));
        assert_eq!(parse_line(lines[1]).get("id").and_then(Value::f64), Some(9.0));
    }

    #[test]
    fn a_closed_pipe_is_the_end_and_not_a_fault() {
        let run = run("");
        assert!(run.result.is_ok());
        assert!(run.wire.is_empty());
    }

    /// The loop a real connection takes: every request answered in the order it
    /// arrived, and the end of the pipe ends the loop without a fault.
    #[test]
    fn serve_answers_every_request_in_order_until_the_pipe_closes() {
        let mut input = String::new();
        input.push_str(&request(Some(1), "initialize", None));
        input.push_str(&request(None, "notifications/initialized", None));
        input.push_str(&request(Some(2), "tools/list", None));
        input.push_str(&request(Some(3), "ping", None));
        let run = run(&input);
        assert!(run.result.is_ok());
        let ids: Vec<i64> = run
            .wire
            .lines()
            .map(|line| parse_line(line).get("id").and_then(Value::f64).map(|n| n as i64).unwrap())
            .collect();
        assert_eq!(ids, vec![1, 2, 3]);
    }

    /// A call that asked for progress is reported on while it runs, from the same
    /// cell the window reads.
    #[test]
    fn a_call_that_asked_for_progress_reports_it_while_it_runs() {
        let meta = obj(vec![("progressToken", Value::Str("tok-1".to_string()))]);
        let input = call_request(11, "slow", Some(meta));
        let step = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = std::sync::Arc::clone(&step);
        let moving = Progress::watching(move || {
            let n = counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Some((0.1 * (n as f32 + 1.0), format!("step {n}")))
        });
        let run = run_with_progress(SLOW, &input, moving);
        assert!(run.result.is_ok());
        let notes: Vec<&str> = run.wire.lines().filter(|line| line.contains("notifications/progress")).collect();
        assert!(!notes.is_empty(), "progress was reported while the call ran: {}", run.wire);
        let note = parse_line(notes[0]);
        assert_eq!(
            note.get("params").and_then(|p| p.get("progressToken")).and_then(Value::str),
            Some("tok-1")
        );
        let message = note.get("params").and_then(|p| p.get("message")).and_then(Value::str).unwrap_or("");
        assert!(message.starts_with("step "), "the note says what the cell says: {message}");
        let answer = run.wire.lines().filter(|line| line.contains("\"id\":11")).next().expect("the answer");
        assert_eq!(parse_line(answer).get("result").and_then(|r| r.get("isError")), Some(&Value::Bool(false)));
    }

    /// A cell that says the same thing all through a call is not progress. A real
    /// client showed why: a conversion that never writes the cell reported the
    /// same 5% "reading" a hundred times.
    #[test]
    fn a_progress_cell_that_never_moves_sends_nothing() {
        let meta = obj(vec![("progressToken", Value::Str("tok-2".to_string()))]);
        let still = Progress::watching(|| Some((0.05, "reading".to_string())));
        let run = run_with_progress(SLOW, &call_request(15, "slow", Some(meta)), still);
        assert!(run.result.is_ok());
        assert!(
            !run.wire.contains("notifications/progress"),
            "a note that repeats the starting value is noise: {}",
            run.wire
        );
    }

    /// Progress nobody asked for is not sent: a client that did not offer a token
    /// did not offer a place to put it.
    #[test]
    fn a_call_that_did_not_ask_for_progress_gets_none() {
        let run = run_with_progress(SLOW, &call_request(12, "slow", None), Progress::watching(|| Some((0.5, "reading".to_string()))));
        assert!(run.result.is_ok());
        assert!(!run.wire.contains("notifications/progress"), "no unsolicited progress: {}", run.wire);
    }

    /// A cancel that arrives while a call runs cannot stop it, so the answer says
    /// so and keeps the facts: the file is on disk either way.
    #[test]
    fn a_cancel_that_arrives_while_a_call_runs_is_answered_too_late_with_what_it_did() {
        let mut input = call_request(13, "slow", None);
        input.push_str(&cancel_notification(13));
        let out = Shared::default();
        let result = serve(
            SLOW,
            &gate(),
            &shelf(),
            &Wire::new(out.clone()),
            &Wire::new(Shared::default()),
            &Progress::none(),
            std::io::BufReader::new(Staged {
                lines: input.into_bytes().split_inclusive(|b| *b == b'\n').map(|l| l.to_vec()).collect(),
                next: 0,
                pause: std::time::Duration::from_millis(150),
            }),
        );
        let run = Run { wire: out.text(), log: String::new(), result };
        assert!(run.result.is_ok());
        let answer = run.wire.lines().filter(|line| line.contains("\"id\":13")).next().expect("the answer");
        let response = parse_line(answer);
        assert_eq!(refusal_kind(&response).as_deref(), Some("cancel_too_late"));
        assert_eq!(response.get("result").and_then(|r| r.get("isError")), Some(&Value::Bool(true)));
        assert_eq!(
            response.get("result").and_then(|r| r.get("structuredContent")).and_then(|f| f.get("did")).and_then(Value::str),
            Some("the work"),
            "what it did is still in the answer"
        );
    }

    /// A cancel for something this server never ran is ignored: it is not an
    /// error, and it does not disturb the next call.
    #[test]
    fn a_cancel_for_an_unknown_call_is_ignored_and_the_next_call_is_served() {
        let mut input = cancel_notification(99);
        input.push_str(&call_request(14, "echo", None));
        let run = run(&input);
        assert!(run.result.is_ok());
        assert_eq!(run.wire.matches('\n').count(), 1, "one answer, for the call: {:?}", run.wire);
        let response = parse_line(run.wire.trim_end());
        assert_eq!(response.get("id").and_then(Value::f64), Some(14.0));
        assert_eq!(response.get("result").and_then(|r| r.get("isError")), Some(&Value::Bool(false)));
    }
}
