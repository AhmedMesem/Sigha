//! What an agent can ask this application to do, as data.
//!
//! One table, and one entry so far. A tool is a name, a description, the JSON
//! text of its schema, and a function; adding one is a line here and the body it
//! names. The protocol crate does not know any of these names, which is what
//! keeps the two lanes from drifting: the server's behaviour lives in
//! `sigha-ipc`, and the work lives here, next to the code that already does it.
//!
//! # The one tool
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
//! # What a refusal looks like
//!
//! A file that is not there, a format this program cannot write, a conversion
//! that needs a tool the machine does not have: each comes back as a refusal with
//! a stable word to branch on and the sentence the window would show. The window
//! renders that kind in the reader's language from `src/wui/strings.rs`; an agent
//! reads the word.

use sigha_base::json::Value;
use sigha_base::refusal::RefusalKind;
use sigha_ipc::tool::{Answer, Tool};

/// The tools this build offers, in the order an agent reads them.
pub static TOOLS: &[Tool] = &[Tool {
    name: "convert",
    description: "Convert one file to another format. Answers with the path that was written and how many bytes it is.",
    schema: CONVERT_SCHEMA,
    run: convert,
}];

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

/// Run the tool server on stdin and stdout until the pipe closes.
///
/// The return value is the exit code: zero for a clean close, one for a
/// connection that ended on a fault. The fault has already been written to the
/// pipe as a parse error; the sentence also goes to stderr for whoever started
/// the server by hand and is watching a terminal.
pub fn serve_stdio() -> i32 {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = stdin.lock();
    let mut writer = stdout.lock();
    match sigha_ipc::dispatch::serve(TOOLS, &mut reader, &mut writer) {
        Ok(()) => 0,
        Err(fault) => {
            eprintln!("mcp: {}", fault.sentence());
            1
        }
    }
}

/// The body of `convert`.
fn convert(arguments: &Value) -> Answer {
    let Some(input) = text_argument(arguments, "input") else {
        return missing("input", "the path of the file to read");
    };
    let Some(format) = text_argument(arguments, "format") else {
        return missing("format", "the extension to write, such as pdf");
    };
    let format = crate::canon_ext(&format.trim_start_matches('.').to_ascii_lowercase()).to_string();
    if !crate::TARGET_EXTS.contains(&format.as_str()) {
        let writes: Vec<String> = crate::TARGET_EXTS.iter().map(|e| format!(".{e}")).collect();
        return Answer::Refused {
            kind: "unknown_format",
            sentence: format!("this program cannot write .{format}; it writes {}", writes.join(", ")),
        };
    }
    let target = target_for(&input, &format, arguments.get("out_dir").and_then(Value::str).unwrap_or(""));
    let args = crate::Args { input: input.clone(), target: target.clone(), ..crate::Args::default() };
    let outcome = match crate::convert_detailed(&args) {
        Ok(outcome) => outcome,
        Err(refusal) => {
            return Answer::Refused { kind: refusal_word(&refusal.kind), sentence: refusal.text };
        }
    };
    let output = outcome
        .typed
        .as_ref()
        .map(|done| done.output.clone())
        .or_else(crate::util::hold_last_claim)
        .unwrap_or_else(|| target.clone());
    let Ok(meta) = std::fs::metadata(&output) else {
        return Answer::Refused {
            kind: "output_missing",
            sentence: format!("the conversion said it wrote {output}, and that file is not there"),
        };
    };
    Answer::Done {
        text: outcome.sentence(),
        facts: Value::Obj(vec![
            ("input".to_string(), Value::Str(input)),
            ("output".to_string(), Value::Str(output)),
            ("bytes".to_string(), Value::Num(meta.len() as f64)),
        ]),
    }
}

/// Where a conversion of `input` to `format` would write, before the converter
/// frees the name if it is taken.
fn target_for(input: &str, format: &str, out_dir: &str) -> String {
    let path = std::path::Path::new(input);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("out");
    let name = format!("{stem}.{format}");
    let dir = out_dir.trim();
    if dir.is_empty() {
        return path
            .parent()
            .map(|parent| parent.join(&name))
            .unwrap_or_else(|| std::path::PathBuf::from(&name))
            .to_string_lossy()
            .into_owned();
    }
    std::path::Path::new(dir).join(&name).to_string_lossy().into_owned()
}

/// A string argument, trimmed, or `None` when it is absent or empty.
fn text_argument(arguments: &Value, name: &str) -> Option<String> {
    arguments
        .get(name)
        .and_then(Value::str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn missing(name: &str, what: &str) -> Answer {
    Answer::Refused {
        kind: "bad_arguments",
        sentence: format!("convert needs \"{name}\": {what}"),
    }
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
        RefusalKind::EmptyDocument => "empty_document",
        RefusalKind::NoTextFound => "no_text_found",
        RefusalKind::ToolMissing { .. } => "tool_missing",
        RefusalKind::LanguageDataMissing { .. } => "language_data_missing",
        RefusalKind::Unreadable { .. } => "unreadable",
        RefusalKind::WriteFailed => "write_failed",
        RefusalKind::RepairFailed { .. } => "repair_failed",
        RefusalKind::Failed => "failed",
        RefusalKind::ConverterStopped { .. } => "converter_stopped",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(answer: &Answer) -> &Value {
        match answer {
            Answer::Done { facts, .. } => facts,
            Answer::Refused { sentence, .. } => panic!("expected a done answer, got {sentence}"),
        }
    }

    fn refusal(answer: &Answer) -> (&'static str, &str) {
        match answer {
            Answer::Refused { kind, sentence } => (kind, sentence.as_str()),
            Answer::Done { text, .. } => panic!("expected a refusal, got {text}"),
        }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-mcp-tool-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        dir
    }

    fn arguments(fields: Vec<(&str, &str)>) -> Value {
        Value::Obj(fields.into_iter().map(|(k, v)| (k.to_string(), Value::Str(v.to_string()))).collect())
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
            assert!(
                schema.get("properties").and_then(|p| p.get("input")).is_some(),
                "{} must say what it takes",
                tool.name
            );
        }
    }

    #[test]
    fn a_conversion_runs_and_answers_with_the_path_it_wrote() {
        let dir = scratch("convert");
        let input = dir.join("note.txt");
        std::fs::write(&input, "one line\nand another\n").expect("the input file");
        let answer = convert(&arguments(vec![
            ("input", input.to_str().unwrap()),
            ("format", "md"),
        ]));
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
        let answer = convert(&arguments(vec![
            ("input", input.to_str().unwrap()),
            ("format", "md"),
        ]));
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

    #[test]
    fn a_format_this_program_cannot_write_is_refused_by_name() {
        let dir = scratch("format");
        let input = dir.join("note.txt");
        std::fs::write(&input, "text\n").expect("the input file");
        let answer = convert(&arguments(vec![
            ("input", input.to_str().unwrap()),
            ("format", "psd"),
        ]));
        let (kind, sentence) = refusal(&answer);
        assert_eq!(kind, "unknown_format");
        assert!(sentence.contains(".psd") && sentence.contains(".pdf"), "it says what it writes: {sentence}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_there_is_refused_with_the_kind_the_window_uses() {
        let dir = scratch("missing");
        let input = dir.join("not-there.txt");
        let answer = convert(&arguments(vec![
            ("input", input.to_str().unwrap()),
            ("format", "md"),
        ]));
        let (kind, _) = refusal(&answer);
        assert_eq!(kind, "input_not_found");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arguments_that_are_missing_or_empty_are_refused_by_name() {
        let answer = convert(&arguments(vec![("format", "md")]));
        let (kind, sentence) = refusal(&answer);
        assert_eq!(kind, "bad_arguments");
        assert!(sentence.contains("\"input\""), "the refusal names the argument: {sentence}");
        let answer = convert(&arguments(vec![("input", "  "), ("format", "md")]));
        let (kind, sentence) = refusal(&answer);
        assert_eq!(kind, "bad_arguments");
        assert!(sentence.contains("\"input\""));
    }

    #[test]
    fn an_out_dir_is_where_the_file_lands() {
        let dir = scratch("outdir");
        let input = dir.join("note.txt");
        std::fs::write(&input, "text\n").expect("the input file");
        let out = dir.join("somewhere-else");
        let answer = convert(&arguments(vec![
            ("input", input.to_str().unwrap()),
            ("format", "md"),
            ("out_dir", out.to_str().unwrap()),
        ]));
        let facts = facts(&answer);
        let output = facts.get("output").and_then(Value::str).expect("an output path");
        assert!(
            std::path::Path::new(output).starts_with(&out),
            "the answer is where it was asked to write: {output}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
