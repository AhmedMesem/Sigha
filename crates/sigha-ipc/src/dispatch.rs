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
                    if request.get("method").and_then(Value::str) == Some("notifications/cancelled")
                        && let Some(id) = request.get("params").and_then(|p| p.get("requestId")) {
                            let key = json::to_string(id);
                            if let Ok(mut list) = reader_cancelled.lock() {
                                list.push(key);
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
