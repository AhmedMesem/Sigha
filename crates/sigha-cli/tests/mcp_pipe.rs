//! The whole connection, over a real pipe, to the real binary.
//!
//! A tool that arrives gets a test here rather than a test that calls the tool's
//! function. The framing, the envelope, the version, the table and the work are
//! only proved together when a request goes out of this process and an answer
//! comes back from another one.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use sigha_base::json::{self, Value};

struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: BufReader<ChildStdout>,
}

impl Server {
    fn start() -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_sigha"))
            .arg("--mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the sigha binary should start");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("a pipe to read answers from");
        Server { child, stdin, lines: BufReader::new(stdout) }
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

    fn close(mut self) -> i32 {
        drop(self.stdin.take());
        self.child.wait().expect("the server should exit when its input closes").code().unwrap_or(-1)
    }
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

#[test]
fn one_request_gets_one_answer_over_a_pipe() {
    let mut server = Server::start();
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
    assert_eq!(server.close(), 0, "a closed pipe is a clean exit, not a fault");
}

#[test]
fn the_table_is_listed_over_the_pipe() {
    let mut server = Server::start();
    initialize(&mut server);
    server.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    server.send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    let answer = server.read();
    assert_eq!(answer.get("id").and_then(Value::f64), Some(2.0), "the notification took no id");
    let tools = result(&answer).get("tools").and_then(Value::arr).expect("a list of tools");
    assert_eq!(tools.len(), 1, "this build has one tool");
    assert_eq!(tools[0].get("name").and_then(Value::str), Some("convert"));
    assert_eq!(
        tools[0].get("inputSchema").and_then(|s| s.get("type")).and_then(Value::str),
        Some("object")
    );
    assert_eq!(server.close(), 0);
}

#[test]
fn a_conversion_runs_over_the_pipe_and_answers_with_the_file_it_wrote() {
    let dir = std::env::temp_dir().join(format!("sigha-mcp-pipe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("note.txt");
    std::fs::write(&input, "one line\nand another\n").expect("the input file");

    let mut server = Server::start();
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
    let text = result
        .get("content")
        .and_then(Value::arr)
        .and_then(|c| c.first())
        .and_then(|c| c.get("text"))
        .and_then(Value::str);
    assert!(text.is_some_and(|t| !t.is_empty()), "there is a sentence for a person");
    assert_eq!(server.close(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A request for something that does not exist is answered, and the connection
/// carries on: the next request on the same pipe is served.
#[test]
fn an_unknown_method_is_answered_and_the_pipe_stays_open() {
    let mut server = Server::start();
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
    assert_eq!(server.close(), 0);
}
