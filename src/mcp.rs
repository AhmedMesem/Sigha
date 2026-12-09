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

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-mcp-tool-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        std::fs::canonicalize(&dir).expect("a real path")
    }

    fn gate(dir: &std::path::Path) -> Gate {
        Gate::try_new(vec![dir.to_path_buf()]).expect("a gate over the scratch directory")
    }

    fn shelf() -> Shelf {
        Shelf::new(
            Policy::headless(),
            std::sync::Arc::new(|path: &std::path::Path, bytes: &[u8]| {
                std::fs::write(path, bytes).map_err(|e| e.to_string())
            }),
        )
    }

    /// `convert` as the dispatcher calls it, which is the only shape that matters.
    fn convert_in(arguments: &Value, gate: &Gate) -> Answer {
        convert(arguments, gate, &shelf())
    }

    fn arguments(fields: Vec<(&str, &str)>) -> Value {
        Value::Obj(fields.into_iter().map(|(k, v)| (k.to_string(), Value::Str(v.to_string()))).collect())
    }

    fn facts(answer: &Answer) -> &Value {
        match answer {
            Answer::Done { facts, .. } => facts,
            Answer::Refused(refusal) => panic!("expected a done answer, got {}", refusal.sentence),
        }
    }

    fn refusal(answer: &Answer) -> (&'static str, &str) {
        match answer {
            Answer::Refused(refusal) => (refusal.kind, refusal.sentence.as_str()),
            Answer::Done { text, .. } => panic!("expected a refusal, got {text}"),
        }
    }

    /// Every schema in the table is JSON, and is an object schema, because an
    /// agent that receives a schema it cannot read has been handed nothing.
    #[test]
    fn every_schema_in_the_table_parses_and_describes_an_object() {
        for tool in TOOLS {
            let schema = sigha_base::json::parse(tool.schema)
                .unwrap_or_else(|e| panic!("{} has a schema that is not JSON: {e}", tool.name));
            assert_eq!(
                schema.get("type").and_then(Value::str),
                Some("object"),
                "{} must take an object",
                tool.name
            );
            match schema.get("properties") {
                Some(Value::Obj(fields)) => {
                    assert!(!fields.is_empty(), "{} must say what it takes", tool.name);
                    for (name, property) in fields {
                        assert!(
                            property.get("type").is_some() || property.get("enum").is_some(),
                            "{} must say what kind of thing {name} is",
                            tool.name
                        );
                    }
                }
                _ => panic!("{} must say what it takes", tool.name),
            }
        }

        let convert = TOOLS.iter().find(|tool| tool.name == "convert").expect("convert is in the table");
        let schema = sigha_base::json::parse(convert.schema).expect("its schema is JSON");
        assert!(
            schema.get("properties").and_then(|properties| properties.get("input")).is_some(),
            "convert takes the path of the file to read"
        );
        assert!(
            schema.get("required").is_some(),
            "convert says which arguments it cannot work without"
        );
    }

    #[test]
    fn a_conversion_runs_and_answers_with_the_path_it_wrote() {
        let dir = scratch("convert");
        let input = dir.join("note.txt");
        std::fs::write(&input, "one line\nand another\n").expect("the input file");
        let answer = convert_in(
            &arguments(vec![("input", input.to_str().unwrap()), ("format", "md")]),
            &gate(&dir),
        );
        let facts = facts(&answer);
        let output = facts.get("output").and_then(Value::str).expect("an output path");
        assert!(output.ends_with(".md"), "the path it wrote is the format asked for: {output}");
        let written = std::fs::metadata(output).expect("the file it says it wrote");
        assert_eq!(
            facts.get("bytes").and_then(Value::f64),
            Some(written.len() as f64),
            "the size it reports is the size on disk"
        );
        assert_eq!(facts.get("input").and_then(Value::str), Some(input.to_str().unwrap()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The name the conversion claimed, not the name it was asked for: a file
    /// already at the target is not overwritten.
    #[test]
    fn a_taken_name_is_numbered_and_the_answer_says_the_numbered_one() {
        let dir = scratch("taken");
        let input = dir.join("note.txt");
        std::fs::write(&input, "text\n").expect("the input file");
        let taken = dir.join("note.md");
        std::fs::write(&taken, "a file the person already had\n").expect("the file that is in the way");
        let answer = convert_in(
            &arguments(vec![("input", input.to_str().unwrap()), ("format", "md")]),
            &gate(&dir),
        );
        let facts = facts(&answer);
        let output = facts.get("output").and_then(Value::str).expect("an output path");
        assert_ne!(output, taken.to_str().unwrap(), "the answer must not name the file it did not write");
        assert!(std::path::Path::new(output).exists());
        assert_eq!(
            std::fs::read_to_string(&taken).expect("the file that was in the way"),
            "a file the person already had\n",
            "the file that was in the way is untouched"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The gate, not the tool body, decides what is reachable, and it says which
    /// folder it compared against.
    #[test]
    fn a_file_outside_the_roots_is_refused_by_the_gate_and_the_sentence_names_the_root() {
        let dir = scratch("outside");
        let elsewhere = scratch("elsewhere");
        let input = elsewhere.join("note.txt");
        std::fs::write(&input, "text\n").expect("a file outside the root");
        let answer = convert_in(
            &arguments(vec![("input", input.to_str().unwrap()), ("format", "md")]),
            &gate(&dir),
        );
        let (kind, sentence) = refusal(&answer);
        assert_eq!(kind, "outside_root");
        assert!(sentence.contains(dir.to_str().unwrap()), "the sentence names the root: {sentence}");
        assert!(
            !dir.join("note.md").exists(),
            "nothing was written anywhere, least of all inside the root"
        );
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    #[test]
    fn with_no_root_every_path_is_refused_and_the_sentence_says_how_to_fix_it() {
        let dir = scratch("noroot");
        let input = dir.join("note.txt");
        std::fs::write(&input, "text\n").expect("the input file");
        let no_roots = Gate::try_new(vec![]).expect("a gate with no roots");
        let answer = convert_in(
            &arguments(vec![("input", input.to_str().unwrap()), ("format", "md")]),
            &no_roots,
        );
        let (kind, sentence) = refusal(&answer);
        assert_eq!(kind, "no_root");
        assert!(sentence.contains("--root"), "it says how to fix it: {sentence}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_out_dir_outside_the_roots_is_refused_even_though_the_input_is_inside() {
        let dir = scratch("outdir-outside");
        let elsewhere = scratch("outdir-elsewhere");
        let input = dir.join("note.txt");
        std::fs::write(&input, "text\n").expect("the input file");
        let answer = convert_in(
            &arguments(vec![
                ("input", input.to_str().unwrap()),
                ("format", "md"),
                ("out_dir", elsewhere.to_str().unwrap()),
            ]),
            &gate(&dir),
        );
        let (kind, _) = refusal(&answer);
        assert_eq!(kind, "outside_root");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&elsewhere);
    }

    #[test]
    fn a_format_this_program_cannot_write_is_refused_by_name() {
        let dir = scratch("format");
        let input = dir.join("note.txt");
        std::fs::write(&input, "text\n").expect("the input file");
        let answer = convert_in(
            &arguments(vec![("input", input.to_str().unwrap()), ("format", "psd")]),
            &gate(&dir),
        );
        let (kind, sentence) = refusal(&answer);
        assert_eq!(kind, "unknown_format");
        assert!(sentence.contains(".psd") && sentence.contains(".pdf"), "it says what it writes: {sentence}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_there_is_refused_with_the_kind_the_window_uses() {
        let dir = scratch("missing");
        let input = dir.join("not-there.txt");
        let answer = convert_in(
            &arguments(vec![("input", input.to_str().unwrap()), ("format", "md")]),
            &gate(&dir),
        );
        let (kind, _) = refusal(&answer);
        assert_eq!(kind, "input_not_found");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arguments_that_are_missing_or_empty_are_refused_by_name() {
        let dir = scratch("arguments");
        let answer = convert_in(&arguments(vec![("format", "md")]), &gate(&dir));
        let (kind, sentence) = refusal(&answer);
        assert_eq!(kind, "bad_arguments");
        assert!(sentence.contains("\"input\""), "the refusal names the argument: {sentence}");
        let answer = convert_in(&arguments(vec![("input", "  "), ("format", "md")]), &gate(&dir));
        let (kind, sentence) = refusal(&answer);
        assert_eq!(kind, "bad_arguments");
        assert!(sentence.contains("\"input\""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The shelf is proved before anything can fill it: a change put on it
    /// directly comes back from `review`, and a session told to write directly
    /// writes instead of staging.
    #[test]
    fn a_change_put_on_the_shelf_is_reviewable_and_a_direct_session_writes_it() {
        use sigha_ipc::stage::Change;

        let dir = scratch("shelf-direct");
        let file = dir.join("note.txt");
        std::fs::write(&file, "as it is now\n").expect("the file");
        let gate = gate(&dir);
        let writer: std::sync::Arc<dyn Fn(&std::path::Path, &[u8]) -> Result<(), String> + Send + Sync> =
            std::sync::Arc::new(|path: &std::path::Path, bytes: &[u8]| {
                std::fs::write(path, bytes).map_err(|e| e.to_string())
            });

        let direct = Shelf::new(Policy::headless().with_direct_writes(), std::sync::Arc::clone(&writer));
        let allowed = gate.read_file(&Wanted::new(file.to_str().unwrap())).expect("admitted");
        assert!(
            matches!(direct.change(&allowed, b"new\n".to_vec(), "rewrite".to_string()), Change::Written),
            "--allow-direct-writes writes instead of staging"
        );
        assert_eq!(std::fs::read_to_string(&file).expect("the file"), "new\n");
        assert!(direct.list().is_empty(), "a direct write is not staged");

        let reviewed = Shelf::new(Policy { reviewer: true, allow_direct_writes: false }, writer);
        let id = match reviewed.change(&allowed, b"third\n".to_vec(), "rewrite again".to_string()) {
            Change::Staged(id) => id,
            other => panic!("expected a staged change, got {other:?}"),
        };
        let answer = review(&arguments(vec![("action", "list")]), &gate, &reviewed);
        let listed = facts(&answer);
        let changes = listed.get("changes").and_then(Value::arr).expect("a list");
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].get("change_id").and_then(Value::str), Some(id.as_str()));
        assert_eq!(
            std::fs::read_to_string(&file).expect("the file"),
            "new\n",
            "a staged change leaves the file alone"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn review_says_nothing_is_waiting_on_a_fresh_server() {
        let dir = scratch("review-empty");
        let answer = review(&arguments(Vec::new()), &gate(&dir), &shelf());
        let facts = facts(&answer);
        let changes = facts.get("changes").and_then(Value::arr).expect("a list");
        assert!(changes.is_empty(), "nothing was staged, so nothing is waiting");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ring C as the surface sees it: a change waits, it can be read, and it can
    /// be thrown away, and the file is untouched through all of it.
    #[test]
    fn a_staged_change_is_listed_shown_and_can_be_thrown_away() {
        let dir = scratch("review-staged");
        let file = dir.join("note.txt");
        std::fs::write(&file, "as it is now\n").expect("the file");
        let gate = gate(&dir);
        let shelf = Shelf::new(
            Policy { reviewer: true, allow_direct_writes: false },
            std::sync::Arc::new(|path: &std::path::Path, bytes: &[u8]| {
                std::fs::write(path, bytes).map_err(|e| e.to_string())
            }),
        );
        let allowed = gate.read_file(&Wanted::new(file.to_str().unwrap())).expect("admitted");
        let id = match shelf.stage(&allowed, b"new\n".to_vec(), "rewrite the note".to_string()) {
            Ok(id) => id,
            Err(refusal) => panic!("{}", refusal.sentence),
        };

        let answer = review(&arguments(vec![("action", "list")]), &gate, &shelf);
        let listed = facts(&answer);
        let changes = listed.get("changes").and_then(Value::arr).expect("a list");
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].get("change_id").and_then(Value::str), Some(id.as_str()));
        assert_eq!(changes[0].get("sentence").and_then(Value::str), Some("rewrite the note"));

        let answer = review(&arguments(vec![("action", "show"), ("change_id", id.as_str())]), &gate, &shelf);
        let shown = facts(&answer);
        assert_eq!(shown.get("preview").and_then(Value::str), Some("new\n"));
        assert_eq!(shown.get("bytes_before").and_then(Value::f64), Some(13.0));
        assert_eq!(shown.get("bytes_after").and_then(Value::f64), Some(4.0));
        assert_eq!(
            std::fs::read_to_string(&file).expect("the file"),
            "as it is now\n",
            "showing a change does not make it"
        );

        let answer = review(&arguments(vec![("action", "discard"), ("change_id", id.as_str())]), &gate, &shelf);
        assert!(matches!(answer, Answer::Done { .. }));
        assert!(shelf.list().is_empty(), "a discarded change leaves the shelf");

        let answer = review(&arguments(vec![("action", "discard"), ("change_id", id.as_str())]), &gate, &shelf);
        let (kind, _) = refusal(&answer);
        assert_eq!(kind, "no_such_change");
        assert_eq!(std::fs::read_to_string(&file).expect("the file"), "as it is now\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Accept is not on this surface, and asking for it is answered with the
    /// three actions that are.
    #[test]
    fn review_refuses_accept_and_names_the_actions_it_has() {
        let dir = scratch("review-action");
        let answer = review(&arguments(vec![("action", "accept")]), &gate(&dir), &shelf());
        let (kind, sentence) = refusal(&answer);
        assert_eq!(kind, "bad_arguments");
        assert!(sentence.contains("discard"), "it names what it can do: {sentence}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_out_dir_is_where_the_file_lands() {
        let dir = scratch("outdir");
        let input = dir.join("note.txt");
        std::fs::write(&input, "text\n").expect("the input file");
        let out = dir.join("somewhere-else");
        let answer = convert_in(
            &arguments(vec![
                ("input", input.to_str().unwrap()),
                ("format", "md"),
                ("out_dir", out.to_str().unwrap()),
            ]),
            &gate(&dir),
        );
        let facts = facts(&answer);
        let output = facts.get("output").and_then(Value::str).expect("an output path");
        assert!(
            std::path::Path::new(output).starts_with(&out),
            "the answer is where it was asked to write: {output}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
