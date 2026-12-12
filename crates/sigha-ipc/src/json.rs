//! Writing JSON, which the tree could not do before.
//!
//! `sigha_base::json` reads JSON, because the glTF mesh importer needed a
//! reader and nothing in this tree may pull in a crate for one. Nothing needed
//! to write JSON until now, so there was no writer; this is it. It is the other
//! half of the same [`Value`], not a second representation of JSON.
//!
//! Two properties matter more than speed here:
//!
//! - **One message stays one line.** A string carrying a newline, a carriage
//!   return, or any other control character is escaped, so a value that came out
//!   of a document cannot break the framing on its way back to the agent.
//! - **An id comes back as it went in.** The reader holds every number as
//!   `f64`, so an id of `7` would print as `7.0` and the agent would not find
//!   its own request. Whole numbers inside the range `f64` can hold exactly are
//!   printed as integers, which is every id a client will ever send.

use sigha_base::json::Value;

/// The largest whole number an `f64` holds exactly, so the largest that can be
/// printed as an integer without inventing or losing a digit.
const EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;

/// Write one value as JSON text, with no newline of its own.
pub fn to_string(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Num(n) => write_number(*n, out),
        Value::Str(s) => write_string(s, out),
        Value::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Value::Obj(fields) => {
            out.push('{');
            for (i, (key, item)) in fields.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(item, out);
            }
            out.push('}');
        }
    }
}

fn write_number(n: f64, out: &mut String) {
    if !n.is_finite() {
        // The reader refuses these, so this only guards a value built in code.
        // `null` is the one thing JSON can say about a number that is not one.
        out.push_str("null");
    } else if n.fract() == 0.0 && n.abs() <= EXACT_INTEGER {
        out.push_str(&(n as i64).to_string());
    } else {
        out.push_str(&n.to_string());
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                sigha_base::law!(limits, unclassified);
                out.push_str("\\u");
                out.push_str(&format!("{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
