



























use std::collections::BTreeSet;


#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub rows: usize,
    pub skipped: usize,
    pub errors: usize,
    pub clippy: usize,
    pub unparsed: usize,
}

impl Summary {
    pub fn line(&self) -> String {
        let mut s = format!(
            "ra-diagnostics: {} rows, {} input lines not a diagnostic, {} errors and {} clippy lints counted and not recorded",
            self.rows, self.skipped, self.errors, self.clippy
        );
        if self.unparsed > 0 {
            s.push_str(&format!(
                ", {} diagnostics in a shape this parser does not know",
                self.unparsed
            ));
        }
        s
    }
}


const WRAPPERS: [&str; 4] = ["RaLint", "Ra", "Clippy", "RustcHardError"];



fn head(s: &str) -> Option<(&str, &str, &str)> {
    let sev_end = s
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(s.len());
    if sev_end == 0 {
        return None;
    }
    let (severity, rest) = s.split_at(sev_end);
    let rest = rest.strip_prefix(' ')?;
    let (wrapper, rest) = WRAPPERS
        .iter()
        .find_map(|w| rest.strip_prefix(w).map(|r| (*w, r)))
        .map(|(w, r)| (w, r))?;
    let rest = rest.strip_prefix("(\"")?;
    let code_end = rest.find('"')?;
    Some((severity, wrapper, &rest[..code_end]))
}



fn line_of(s: &str) -> Option<&str> {
    let at = s.find("from LineCol { line: ")? + "from LineCol { line: ".len();
    let rest = &s[at..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        Some(&rest[..end])
    }
}



pub fn parse(root: &str, text: &str) -> (Vec<String>, Summary) {
    let root = format!("{}/", root.trim_end_matches('/'));
    let mut rows: BTreeSet<(String, String, String, String)> = BTreeSet::new();
    let mut sum = Summary::default();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("at crate ") else {
            sum.skipped += 1;
            continue;
        };
        let Some((_, after)) = rest.split_once(", file ") else {
            sum.skipped += 1;
            continue;
        };
        let Some((path_part, after)) = after.split_once(": ") else {
            sum.skipped += 1;
            continue;
        };
        let Some((severity, wrapper, code)) = head(after) else {
            sum.unparsed += 1;
            continue;
        };
        let Some(line_no) = line_of(after) else {
            sum.unparsed += 1;
            continue;
        };
        if severity == "Error" {
            sum.errors += 1;
            continue;
        }
        if wrapper == "Clippy" {
            sum.clippy += 1;
            continue;
        }
        
        
        
        
        let message = match after.rsplit_once("}: ") {
            Some((_, m)) => m.trim(),
            None => after.trim(),
        };
        let rel = path_part.strip_prefix(&root).unwrap_or(path_part);
        rows.insert((
            severity.to_string(),
            code.to_string(),
            format!("{rel}:{line_no}"),
            message.to_string(),
        ));
    }
    sum.rows = rows.len();
    let out = rows
        .into_iter()
        .map(|(sev, code, at, msg)| format!("{sev}\t{code}\t{at}\t{msg}"))
        .collect();
    (out, sum)
}






#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ErrorRow {
    pub crate_name: String,
    pub path: String,
    pub line: usize,
    pub code: String,
    pub message: String,
}


pub fn errors(text: &str) -> BTreeSet<ErrorRow> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("at crate ") else { continue };
        let Some((crate_name, after)) = rest.split_once(", file ") else { continue };
        let Some((path_part, after)) = after.split_once(": ") else { continue };
        let Some((severity, _wrapper, code)) = head(after) else { continue };
        if severity != "Error" {
            continue;
        }
        let line_no: usize = line_of(after).and_then(|s| s.parse().ok()).unwrap_or(0);
        let message = match after.rsplit_once("}: ") {
            Some((_, m)) => m.trim(),
            None => after.trim(),
        };
        out.insert(ErrorRow {
            crate_name: crate_name.to_string(),
            path: path_part.to_string(),
            line: line_no,
            code: code.to_string(),
            message: message.to_string(),
        });
    }
    out
}

pub fn run(args: &[String]) -> i32 {
    if args.len() < 2 {
        eprintln!("usage: cargo xtask ra-diagnostics <workspace root> <captured file>");
        return 2;
    }
    let bytes = match std::fs::read(&args[1]) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("{}: {}", args[1], e);
            return 1;
        }
    };
    
    
    let text = String::from_utf8_lossy(&bytes);
    let (rows, sum) = parse(&args[0], &text);
    for row in &rows {
        println!("{row}");
    }
    eprintln!("{}", sum.line());
    0
}

