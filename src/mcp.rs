//! What an agent can ask this application to do, as data.
//!
//! One table, and one entry so far. A tool is a name, a description, the JSON
//! text of its schema, and a function; adding one is a line here and the body it
//! names. The protocol crate does not know any of these names, which is what
//! keeps the two lanes from drifting: the server's behaviour lives in
//! `sigha-ipc`, and the work lives here, next to the code that already does it.
//!
//! # Every path comes through the gate
//!
//! A body receives the gate and can only touch paths it admits. The input is
//! admitted for reading, the directory the output goes into is admitted for
//! writing, and the name the conversion claimed is confirmed inside that
//! directory afterwards. A body cannot build a path of its own: `Allowed` has no
//! constructor outside the gate module, so this is enforced by the compiler
//! rather than by remembering.
//!
//! The roots are the person's, given when the server starts. With none, every
//! path is refused with `no_root`, and the sentence says how to fix it.
//!
//! # The tools
//!
//! `convert` takes a path and a target format and runs the conversion this
//! program already runs, through `convert_detailed`, so an agent's call and the
//! window's button go down the same road. It answers with the path that was
//! written and how many bytes it is.
//!
//! The path is the one the conversion actually claimed, not the one it was asked
//! for: the converter frees a name that is already taken (`util::resolve_output`),
//! so `a.png` becomes `a-2.png` rather than overwriting a file the person still
//! has. `util::hold_last_claim` is how the application already asks which name
//! was claimed, and it is what the window uses to draw the same answer. When the
//! outcome lane starts filling `Done`, this reads `Done.output` first, which is
//! the same path with the numbers already separated.
//!
//! `review` is the other side of the shelf: it lists the changes this session
//! staged, shows one with the bytes it would write, and throws one away. It
//! cannot accept. Accept is the person's click in the window, and no method on
//! this surface reaches it, so an agent cannot approve its own change.
//!
//! A tool body is handed the shelf as well as the gate, and `Policy` decides in
//! one function whether a change to a file that already exists is written,
//! staged, or refused. `sigha --mcp` is headless, so it refuses with
//! `no_reviewer` unless the operator started it with `--allow-direct-writes`.
//!
//! # What a refusal looks like
//!
//! A path outside the roots, a file that is not there, a format this program
//! cannot write, a conversion that needs a tool the machine does not have: each
//! comes back as a refusal with a stable word to branch on, the sentence the
//! window would show, and the path and roots it was about. Every refusal is also
//! written as one line by the dispatcher, so the person can see what an agent
//! tried to touch.

use sigha_base::json::Value;
use sigha_base::refusal::RefusalKind;
use sigha_ipc::dispatch::Progress;
use sigha_ipc::gate::{Gate, Wanted};
use sigha_ipc::stage::{Policy, Shelf};
use sigha_ipc::tool::{Answer, Refusal, Tool};
use sigha_ipc::wire::Wire;

/// The tools this build offers, in the order an agent reads them.
pub static TOOLS: &[Tool] = &[
    Tool {
        name: "convert",
        description: "Convert one file to another format. Answers with the path that was written and how many bytes it is.",
        schema: CONVERT_SCHEMA,
        run: convert,
    },
    Tool {
        name: "review",
        description: "What is waiting for the person: list the changes this session staged, show one, or throw one away. There is no accept here: accepting is the person's click.",
        schema: REVIEW_SCHEMA,
        run: review,
    },
];

/// The arguments `convert` takes.
///
/// `format` is an extension and not a path, so an agent does not have to know
/// where the app puts a name that is already taken. `out_dir` exists because the
/// alternative is an agent guessing that a directory it names will be created.
const CONVERT_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "input": {
      "type": "string",
      "description": "the file to read, absolute or relative to the directory the server was started in"
    },
    "format": {
      "type": "string",
      "description": "the extension to write, without the dot: pdf, docx, png, md, txt, xlsx, epub and the rest of what this program writes"
    },
    "out_dir": {
      "type": "string",
      "description": "a directory to write into instead of beside the input; it is created if it is not there"
    }
  },
  "required": ["input", "format"],
  "additionalProperties": false
}"#;

/// The arguments `review` takes.
///
/// `action` defaults to `list`, because the question an agent asks first is
/// "what is waiting", and `change_id` is only meaningful for `show` and
/// `discard`. Accept is not an action here: it is the person's click in the
/// window, and no method on this surface reaches it.
const REVIEW_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "action": {
      "type": "string",
      "enum": ["list", "show", "discard"],
      "description": "what to do: list what is waiting, show one change, or throw one away"
    },
    "change_id": {
      "type": "string",
      "description": "the change to show or discard, as list names it"
    }
  },
  "additionalProperties": false
}"#;

/// Run the tool server on stdin and stdout until the pipe closes.
///
/// `roots` are the folders this session may use, from `--root`. The gate is built
/// once, here, and never changes: a permission that can change itself is not a
/// permission, so there is no method, no argument and no path that reaches it.
///
/// `allow_direct_writes` is `--allow-direct-writes`: the operator saying they
/// have decided this server may replace a file that is already there without
/// asking. Without it there is nobody to accept a staged change, so such a
/// change is refused with `no_reviewer` rather than written.
///
/// The return value is the exit code: zero for a clean close, one for a
/// connection that ended on a fault, two for a root that could not be used. The
/// fault has already been written to the pipe as a parse error; the sentence also
/// goes to stderr for whoever started the server by hand and is watching a
/// terminal. Refusals are written to stderr for the same reason.
pub fn serve_stdio(roots: Vec<String>, allow_direct_writes: bool) -> i32 {
    let gate = match Gate::try_new(roots.into_iter().map(std::path::PathBuf::from).collect()) {
        Ok(gate) => gate,
        Err(error) => {
            eprintln!("mcp: {error}");
            return 2;
        }
    };
    let policy = if allow_direct_writes {
        Policy::headless().with_direct_writes()
    } else {
        Policy::headless()
    };
    let shelf = Shelf::new(policy, std::sync::Arc::new(replace_file));
    let wire = Wire::new(std::io::stdout());
    let refusals = Wire::new(std::io::stderr());
    let progress = Progress::watching(|| {
        let (done, stage) = crate::progress::get();
        stage_word(stage).map(|word| (done, word))
    });
    let reader = std::io::BufReader::new(std::io::stdin());
    match sigha_ipc::dispatch::serve(TOOLS, &gate, &shelf, &wire, &refusals, &progress, reader) {
        Ok(()) => 0,
        Err(fault) => {
            eprintln!("mcp: {}", fault.sentence());
            1
        }
    }
}

/// Replace a file with new bytes, the way the rest of the application does.
///
/// The write itself belongs to `util::write_atomic`, which is the one place a
/// file is replaced: a temporary beside it, the original's permissions, a sync,
/// and a rename. Nothing here writes bytes a second way.
fn replace_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
    crate::util::write_atomic(&path.to_string_lossy(), bytes)
}

/// What the progress cell's stage is called, in the words a client reads.
///
/// The window draws the same stage in the person's language; this is the word
/// that goes on the wire, and the two come from the same cell.
fn stage_word(stage: crate::progress::Stage) -> Option<String> {
    use crate::progress::Stage;
    match stage {
        Stage::None => None,
        Stage::Reading => Some("reading".to_string()),
        Stage::Cleaning => Some("cleaning".to_string()),
        Stage::Recognizing => Some("recognizing".to_string()),
        Stage::Assembling => Some("assembling".to_string()),
        Stage::Encoding => Some("encoding".to_string()),
        Stage::Page { n, of } => Some(format!("page {n} of {of}")),
    }
}

/// The body of `convert`.
fn convert(arguments: &Value, gate: &Gate, _shelf: &Shelf) -> Answer {
    let Some(input) = text_argument(arguments, "input") else {
        return missing("convert", "input", "the path of the file to read");
    };
    let Some(format) = text_argument(arguments, "format") else {
        return missing("convert", "format", "the extension to write, such as pdf");
    };
    let format = crate::canon_ext(&format.trim_start_matches('.').to_ascii_lowercase()).to_string();
    if !crate::TARGET_EXTS.contains(&format.as_str()) {
        let writes: Vec<String> = crate::TARGET_EXTS.iter().map(|e| format!(".{e}")).collect();
        return Answer::Refused(Refusal::new(
            "unknown_format",
            format!("this program cannot write .{format}; it writes {}", writes.join(", ")),
        ));
    }

    let admitted_input = match gate.read_file(&Wanted::new(&input)) {
        Ok(admitted) => admitted,
        Err(refusal) => return Answer::Refused(refusal),
    };

    let out_dir = arguments.get("out_dir").and_then(Value::str).unwrap_or("").trim().to_string();
    let dir_wanted = if out_dir.is_empty() {
        admitted_input
            .path()
            .parent()
            .map(|parent| parent.to_string_lossy().into_owned())
            .unwrap_or_else(|| ".".to_string())
    } else {
        out_dir
    };
    let dir = match gate.write_dir(&Wanted::new(&dir_wanted)) {
        Ok(admitted) => admitted,
        Err(refusal) => return Answer::Refused(refusal),
    };

    let stem = admitted_input.path().file_stem().and_then(|s| s.to_str()).unwrap_or("out");
    let target = match gate.confirm_write(&dir, &format!("{stem}.{format}")) {
        Ok(admitted) => admitted,
        Err(refusal) => return Answer::Refused(refusal),
    };

    let args = crate::Args {
        input: admitted_input.display(),
        target: target.display(),
        ..crate::Args::default()
    };
    let outcome = match crate::convert_detailed(&args) {
        Ok(outcome) => outcome,
        Err(refusal) => {
            return Answer::Refused(Refusal {
                kind: refusal_word(&refusal.kind),
                sentence: refusal.text,
                path: Some(input),
                root: None,
            });
        }
    };
    let claimed = outcome
        .typed
        .as_ref()
        .map(|done| done.output.clone())
        .or_else(crate::util::hold_last_claim)
        .unwrap_or_else(|| target.display());
    let output = match gate.confirm_write(&dir, &claimed) {
        Ok(admitted) => admitted,
        Err(refusal) => return Answer::Refused(refusal),
    };
    let Ok(meta) = std::fs::metadata(output.path()) else {
        return Answer::Refused(Refusal::new(
            "output_missing",
            format!("the conversion said it wrote {}, and that file is not there", output.display()),
        ));
    };
    Answer::Done {
        text: outcome.sentence(),
        facts: Value::Obj(vec![
            ("input".to_string(), Value::Str(input)),
            ("output".to_string(), Value::Str(output.display())),
            ("bytes".to_string(), Value::Num(meta.len() as f64)),
        ]),
    }
}

/// The body of `review`.
///
/// It can say what is waiting, show one change, and throw one away. It cannot
/// accept: accept is the person's click in the window, and it is not a method
/// an agent can call, which is the whole of ring C.
fn review(arguments: &Value, _gate: &Gate, shelf: &Shelf) -> Answer {
    let action = text_argument(arguments, "action").unwrap_or_else(|| "list".to_string());
    match action.as_str() {
        "list" => {
            let changes: Vec<Value> = shelf
                .list()
                .iter()
                .map(|change| Value::Obj(change.summary()))
                .collect();
            let count = changes.len();
            let text = match count {
                0 => "nothing is waiting for you".to_string(),
                1 => "1 change is waiting for you".to_string(),
                n => format!("{n} changes are waiting for you"),
            };
            Answer::Done {
                text,
                facts: Value::Obj(vec![("changes".to_string(), Value::Arr(changes))]),
            }
        }
        "show" => {
            let Some(id) = text_argument(arguments, "change_id") else {
                return missing("review", "change_id", "the id of the change to show");
            };
            match shelf.show(&id) {
                Some(change) => {
                    let mut facts = change.summary();
                    facts.push(("preview".to_string(), Value::Str(preview(&change.after))));
                    Answer::Done { text: change.sentence.clone(), facts: Value::Obj(facts) }
                }
                None => Answer::Refused(no_such_change(&id)),
            }
        }
        "discard" => {
            let Some(id) = text_argument(arguments, "change_id") else {
                return missing("review", "change_id", "the id of the change to throw away");
            };
            if shelf.discard(&id) {
                Answer::Done {
                    text: format!("{id} is thrown away, and the file is as it was"),
                    facts: Value::Obj(vec![
                        ("change_id".to_string(), Value::Str(id)),
                        ("discarded".to_string(), Value::Bool(true)),
                    ]),
                }
            } else {
                Answer::Refused(no_such_change(&id))
            }
        }
        other => Answer::Refused(Refusal::new(
            "bad_arguments",
            format!("review takes \"list\", \"show\" or \"discard\", not \"{other}\""),
        )),
    }
}

fn no_such_change(id: &str) -> Refusal {
    Refusal::new(
        "no_such_change",
        format!("there is no change called {id}; action \"list\" says what is waiting"),
    )
}

/// The first part of the bytes a change would write, for a person reading a card.
fn preview(bytes: &[u8]) -> String {
    const LIMIT: usize = 2000;
    match std::str::from_utf8(bytes) {
        Ok(text) => {
            let mut taken: String = text.chars().take(LIMIT).collect();
            if text.chars().count() > LIMIT {
                taken.push_str("...");
            }
            taken
        }
        Err(_) => format!("{} bytes that are not text", bytes.len()),
    }
}

/// A string argument, trimmed, or `None` when it is absent or empty.
fn text_argument(arguments: &Value, name: &str) -> Option<String> {
    arguments
        .get(name)
        .and_then(Value::str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn missing(tool: &str, name: &str, what: &str) -> Answer {
    Answer::Refused(Refusal::new(
        "bad_arguments",
        format!("{tool} needs \"{name}\": {what}"),
    ))
}

/// The stable word for a refusal kind.
///
/// It is a match with no wildcard arm on purpose: a kind added to the tree breaks
/// this build until someone decides what an agent should call it, which is the
/// only way a list of words stays as long as the list of kinds.
fn refusal_word(kind: &RefusalKind) -> &'static str {
    match kind {
        RefusalKind::InputNotFound => "input_not_found",
        RefusalKind::Unidentified { .. } => "unidentified",
        RefusalKind::NotImplemented { .. } => "not_implemented",
        RefusalKind::RecognisedNotCarried { .. } => "recognised_not_carried",
        RefusalKind::EmptyDocument => "empty_document",
        RefusalKind::NoTextFound => "no_text_found",
        RefusalKind::ToolMissing { .. } => "tool_missing",
        RefusalKind::LanguageDataMissing { .. } => "language_data_missing",
        RefusalKind::Unreadable { .. } => "unreadable",
        RefusalKind::WriteFailed => "write_failed",
        RefusalKind::RepairFailed { .. } => "repair_failed",
        RefusalKind::RepairNotWritten { .. } => "repair_not_written",
        RefusalKind::Failed => "failed",
        RefusalKind::ConverterStopped { .. } => "converter_stopped",
    }
}
