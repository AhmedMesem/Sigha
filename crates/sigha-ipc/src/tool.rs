//! A tool is data: a name, a description, a schema, and a function.
//!
//! The application keeps its tools in one `static` array of these. Adding a tool
//! is one entry there and the body it names; nothing in this crate changes, no
//! match arm is added, no second list is kept in step, and there is no place
//! where a tool's name is spelled twice. It is the shape the language table in
//! the window already has, for the same reason: a list written once cannot
//! disagree with itself.
//!
//! The schema is JSON text, not a value assembled at run time, because it is
//! written to be read by whoever edits the table and by an agent reading
//! `tools/list`. It is parsed when it is listed. A test in the application parses
//! every schema in the table, so a typo fails the build's tests rather than
//! reaching an agent as a schema it cannot use.

use sigha_base::json::{self, Value};

/// One thing an agent can ask the application to do.
pub struct Tool {
    /// The name the agent calls it by. This is the only name it has.
    pub name: &'static str,
    /// One sentence, so an agent can tell the tools apart.
    pub description: &'static str,
    /// The JSON text of the tool's `inputSchema`.
    pub schema: &'static str,
    /// The body. A plain function: no state, no registration, no trait object.
    pub run: fn(&Value) -> Answer,
}

/// What a tool did, or why it would not.
///
/// A refusal is not a protocol error. The agent asked a fair question and the
/// answer is no, with the sentence the application would show a person; that is
/// information, and it goes back as a result with `isError` set. A protocol
/// error is kept for a line that is not a message at all.
pub enum Answer {
    /// It did the work.
    ///
    /// `text` is the sentence a person reads. `facts` is the same outcome with
    /// the numbers still separate, so an agent does not have to read prose to
    /// learn a path or a size.
    Done { text: String, facts: Value },
    /// It would not. `kind` is a stable word to branch on; the sentence is what
    /// a person reads, and the window draws its own from the same kind.
    Refused { kind: &'static str, sentence: String },
}

impl Tool {
    /// This tool as `tools/list` reports it.
    pub fn listed(&self) -> Value {
        Value::Obj(vec![
            ("name".to_string(), Value::Str(self.name.to_string())),
            ("description".to_string(), Value::Str(self.description.to_string())),
            ("inputSchema".to_string(), json::parse(self.schema).unwrap_or_else(|_| Value::Obj(Vec::new()))),
        ])
    }
}

/// The names in a table, in the order they are written, for a sentence that has
/// to tell an agent what does exist.
pub fn names(table: &[Tool]) -> String {
    if table.is_empty() {
        return "no tools".to_string();
    }
    let mut out = String::new();
    for (i, tool) in table.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(tool.name);
    }
    out
}
