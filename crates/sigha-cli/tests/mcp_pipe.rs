//! The whole connection, over a real pipe, to the real binary.
//!
//! A tool that arrives gets a test here rather than a test that calls the tool's
//! function. The framing, the envelope, the version, the table, the gate and the
//! work are only proved together when a request goes out of this process and an
//! answer comes back from another one.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};

use sigha_base::json::{self, Value};

struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: BufReader<ChildStdout>,
    errors: BufReader<ChildStderr>,
}

impl Server {
    /// Start the server with these roots. An empty list is the case the person
    /// started it without a folder, which is a thing to test, not to avoid.
    fn start(roots: &[PathBuf]) -> Server {
        Server::start_with(roots, &[])
    }

    /// Start it with other flags too, which is how `--allow-direct-writes` is
    /// proved to reach the policy rather than being parsed and dropped.
    fn start_with(roots: &[PathBuf], flags: &[&str]) -> Server {
        let mut command = Command::new(env!("CARGO_BIN_EXE_sigha"));
        command.arg("--mcp");
        for root in roots {
            command.arg("--root").arg(root);
        }
        for flag in flags {
            command.arg(flag);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the sigha binary should start");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("a pipe to read answers from");
        let stderr = child.stderr.take().expect("a pipe to read refusals from");
        Server { child, stdin, lines: BufReader::new(stdout), errors: BufReader::new(stderr) }
    }

    fn send(&mut self, request: &str) {
        let stdin = self.stdin.as_mut().expect("the pipe is open");
        stdin.write_all(request.as_bytes()).expect("write the request");
        stdin.write_all(b"\n").expect("end the line");
        stdin.flush().expect("flush it to the other process");
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        let n = self.lines.read_line(&mut line).expect("read an answer");
        assert!(n > 0, "the server closed the pipe without answering");
        assert_eq!(line.matches('\n').count(), 1, "one answer is one line: {line:?}");
        json::parse(line.trim_end()).unwrap_or_else(|e| panic!("the answer is not JSON: {e}: {line}"))
    }

    /// Close the input, let the server finish, and report its exit code and
    /// whatever it wrote for a person.
    fn finish(mut self) -> (i32, String) {
        drop(self.stdin.take());
        let status = self.child.wait().expect("the server should exit when its input closes");
        let mut written = String::new();
        let _ = self.errors.read_to_string(&mut written);
        (status.code().unwrap_or(-1), written)
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-mcp-pipe-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    std::fs::canonicalize(&dir).expect("a real path")
}

fn initialize(server: &mut Server) -> Value {
    server.send(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"sigha test","version":"1"}}}"#,
    );
    server.read()
}

fn result<'a>(answer: &'a Value) -> &'a Value {
    answer.get("result").unwrap_or_else(|| panic!("expected a result, got {answer:?}"))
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

fn refusal_kind(answer: &Value) -> Option<String> {
    answer
        .get("result")
        .and_then(|r| r.get("structuredContent"))
        .and_then(|s| s.get("refusal"))
        .and_then(Value::str)
        .map(|s| s.to_string())
}

#[test]
fn one_request_gets_one_answer_over_a_pipe() {
    let root = scratch("hello");
    let mut server = Server::start(std::slice::from_ref(&root));
    let answer = initialize(&mut server);
    assert_eq!(answer.get("id").and_then(Value::f64), Some(1.0));
    assert_eq!(
        result(&answer).get("protocolVersion").and_then(Value::str),
        Some("2025-11-25"),
        "the version asked for is the version agreed"
    );
    assert_eq!(
        result(&answer).get("serverInfo").and_then(|s| s.get("name")).and_then(Value::str),
        Some("sigha")
    );
    let (code, _) = server.finish();
    assert_eq!(code, 0, "a closed pipe is a clean exit, not a fault");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_table_is_listed_over_the_pipe() {
    let root = scratch("list");
    let mut server = Server::start(std::slice::from_ref(&root));
    initialize(&mut server);
    server.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    server.send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    let answer = server.read();
    assert_eq!(answer.get("id").and_then(Value::f64), Some(2.0), "the notification took no id");
    let tools = result(&answer).get("tools").and_then(Value::arr).expect("a list of tools");
    let names: Vec<&str> = tools.iter().filter_map(|tool| tool.get("name").and_then(Value::str)).collect();
    assert_eq!(names, vec!["convert", "review"], "this build has two tools, in this order");
    assert_eq!(
        tools[0].get("inputSchema").and_then(|s| s.get("type")).and_then(Value::str),
        Some("object")
    );
    assert_eq!(server.finish().0, 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn review_over_the_pipe_says_nothing_is_waiting() {
    let root = scratch("review");
    let mut server = Server::start(std::slice::from_ref(&root));
    initialize(&mut server);
    server.send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"review","arguments":{}}}"#);
    let answer = server.read();
    let result = result(&answer);
    assert_eq!(result.get("isError"), Some(&Value::Bool(false)));
    let changes = result
        .get("structuredContent")
        .and_then(|facts| facts.get("changes"))
        .and_then(Value::arr)
        .expect("a list of changes");
    assert!(changes.is_empty(), "a fresh server has staged nothing");
    assert_eq!(text_of(result), "nothing is waiting for you");
    assert_eq!(server.finish().0, 0);
    let _ = std::fs::remove_dir_all(&root);
}

/// `--allow-direct-writes` is a decision about the tool server. Without `--mcp`
/// it decides nothing, and a flag that silently means nothing is worse than one
/// that says so.
#[test]
fn the_flag_that_lifts_the_review_belongs_to_the_tool_server() {
    let output = Command::new(env!("CARGO_BIN_EXE_sigha"))
        .arg("--allow-direct-writes")
        .output()
        .expect("the binary runs");
    assert_eq!(output.status.code(), Some(2), "it refuses to pretend the flag meant something");
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(said.contains("--mcp"), "it says what the flag belongs to: {said}");

    let root = scratch("direct");
    let mut server = Server::start_with(std::slice::from_ref(&root), &["--allow-direct-writes"]);
    initialize(&mut server);
    server.send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    let answer = server.read();
    assert_eq!(answer.get("id").and_then(Value::f64), Some(2.0), "the server serves with the flag on");
    assert_eq!(server.finish().0, 0);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_conversion_runs_over_the_pipe_and_answers_with_the_file_it_wrote() {
    let root = scratch("convert");
    let input = root.join("note.txt");
    std::fs::write(&input, "one line\nand another\n").expect("the input file");

    let mut server = Server::start(std::slice::from_ref(&root));
    initialize(&mut server);
    let path = input.to_string_lossy().replace('\\', "\\\\");
    server.send(&format!(
        r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{{"name":"convert","arguments":{{"input":"{path}","format":"md"}}}}}}"#
    ));
    let answer = server.read();
    assert_eq!(answer.get("id").and_then(Value::f64), Some(7.0), "the id comes back on work that took time");
    let result = result(&answer);
    assert_eq!(result.get("isError"), Some(&Value::Bool(false)));
    let facts = result.get("structuredContent").expect("the facts beside the sentence");
    let output = facts.get("output").and_then(Value::str).expect("the path it wrote");
    assert!(output.ends_with(".md"), "the format asked for is the format written: {output}");
    let on_disk = std::fs::metadata(output).expect("the file the answer names");
    assert_eq!(
        facts.get("bytes").and_then(Value::f64),
        Some(on_disk.len() as f64),
        "the size in the answer is the size on disk"
    );
    assert!(!text_of(result).is_empty(), "there is a sentence for a person");
    assert_eq!(server.finish().0, 0);
    let _ = std::fs::remove_dir_all(&root);
}

/// The gate over a real pipe: a path outside the root is refused, nothing is
/// written, and the refusal line names the path and the root for the person.
#[test]
fn a_path_outside_the_root_is_refused_over_the_pipe_and_written_for_the_person() {
    let root = scratch("gate-root");
    let elsewhere = scratch("gate-elsewhere");
    let input = elsewhere.join("note.txt");
    std::fs::write(&input, "text\n").expect("a file outside the root");

    let mut server = Server::start(std::slice::from_ref(&root));
    initialize(&mut server);
    let path = input.to_string_lossy().replace('\\', "\\\\");
    server.send(&format!(
        r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"convert","arguments":{{"input":"{path}","format":"md"}}}}}}"#
    ));
    let answer = server.read();
    assert_eq!(refusal_kind(&answer).as_deref(), Some("outside_root"));
    assert_eq!(result(&answer).get("isError"), Some(&Value::Bool(true)));
    assert!(!text_of(result(&answer)).is_empty(), "the answer carries a sentence a person can read");

    let (code, written) = server.finish();
    assert_eq!(code, 0, "a refusal is an answer, not a fault");
    assert!(
        written.contains("refused convert: outside_root"),
        "the refusal is written for the person: {written}"
    );
    assert!(written.contains("root="), "the line names the root: {written}");
    assert!(written.contains(&*root.to_string_lossy()), "the root it names is the one given: {written}");
    assert!(
        !elsewhere.join("note.md").exists() && !root.join("note.md").exists(),
        "nothing was written anywhere"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&elsewhere);
}

#[test]
fn with_no_root_the_server_touches_nothing_and_says_how_to_fix_it() {
    let dir = scratch("noroot");
    let input = dir.join("note.txt");
    std::fs::write(&input, "text\n").expect("the input file");

    let mut server = Server::start(&[]);
    initialize(&mut server);
    let path = input.to_string_lossy().replace('\\', "\\\\");
    server.send(&format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"convert","arguments":{{"input":"{path}","format":"md"}}}}}}"#
    ));
    let answer = server.read();
    assert_eq!(refusal_kind(&answer).as_deref(), Some("no_root"));
    assert!(text_of(result(&answer)).contains("--root"), "the sentence says how to fix it");

    let (_, written) = server.finish();
    assert!(written.contains("no_root"), "the refusal is written: {written}");
    assert!(!dir.join("note.md").exists(), "nothing was written");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A request for something that does not exist is answered, and the connection
/// carries on: the next request on the same pipe is served.
#[test]
fn an_unknown_method_is_answered_and_the_pipe_stays_open() {
    let root = scratch("unknown");
    let mut server = Server::start(std::slice::from_ref(&root));
    server.send(r#"{"jsonrpc":"2.0","id":1,"method":"resources/list"}"#);
    let first = server.read();
    let code = first.get("error").and_then(|e| e.get("code")).and_then(Value::f64);
    assert_eq!(code, Some(-32601.0));
    let message = first.get("error").and_then(|e| e.get("message")).and_then(Value::str).unwrap();
    assert!(message.contains("tools/list"), "the refusal names what does exist: {message}");

    server.send(r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#);
    let second = server.read();
    assert_eq!(second.get("id").and_then(Value::f64), Some(2.0), "the same pipe still works");
    assert!(second.get("result").is_some());
    assert_eq!(server.finish().0, 0);
    let _ = std::fs::remove_dir_all(&root);
}

/// A root that is not there is an error at startup, not a root that silently
/// never matches.
#[test]
fn a_root_that_is_not_there_stops_the_server_before_it_serves_anything() {
    let missing = std::env::temp_dir().join("sigha-mcp-pipe-not-a-real-folder");
    let server = Server::start(std::slice::from_ref(&missing));
    let (code, written) = server.finish();
    assert_eq!(code, 2, "it refuses to start");
    assert!(
        written.contains(&*missing.to_string_lossy()),
        "the error names the folder: {written}"
    );
}
