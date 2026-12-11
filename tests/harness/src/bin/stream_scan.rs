//! A stream value that reaches arithmetic, an index, an allocation, a loop count
//! or a shift before anything bounds it.
//!
//! This prints; it does not gate. Its precision is measured in the pull request
//! that added it, and a gate at that precision teaches people to ignore it. It is
//! honest; it is not a gate.
//!
//! The window is 45 lines and that is itself a source of false positives: a
//! function longer than the window puts its bound out of sight and the row is
//! reported open. Widening the window does not fix it - it pulls in bounds from
//! the next function - so those rows are a hand's work, not a constant's.
//!
//! A bound in another file cannot be seen from here. The SPS parsers bound the
//! fields they read, and the slice headers use them as bit counts; a line scan
//! reports that use as open whether the bound exists or not. Those rows need a
//! hand, and the note is printed with the numbers so nobody reads "open" as
//! "defect".
//!
//! Two questions, because they are different:
//!   - a value read from the stream, used before it is bounded;
//!   - a bit count taken from a variable rather than a literal.

use std::path::{Path, PathBuf};

const WINDOW: usize = 45;

/// Readers this tree uses. `bits`/`u` return `Option` in `src/` and `Result` in
/// the codecs, so the `?` is optional and both are matched.
fn read_at(line: &str) -> Option<(&str, String)> {
    let (name, rest) = line.trim().strip_prefix("let ")?.split_once('=')?;
    let name = name.trim().trim_start_matches("mut ");
    if !name.chars().all(|c| c.is_alphanumeric() || c == '_') || name.is_empty() {
        return None;
    }
    for reader in ["ue()", "se()", "flag()"] {
        if rest.contains(reader) {
            return Some((name, reader.to_string()));
        }
    }
    for reader in [".u(", ".bits("] {
        if let Some(at) = rest.find(reader) {
            // Only a bit reader's own method, so `to_bits()` is not a read.
            let receiver = rest[..at].rsplit(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("");
            if !["b", "r", "br", "rbsp", "bits", "bs", "rd", "reader"].contains(&receiver) {
                continue;
            }
            let tail = &rest[at + reader.len()..];
            if let Some(close) = tail.find(')') {
                return Some((name, format!("{reader}{})", &tail[..close])));
            }
        }
    }
    None
}

fn dangerous_use(var: &str, window: &[&str]) -> Option<&'static str> {
    for line in window {
        if line.contains(&format!("vec![") ) && line.contains(&format!("; {var}]")) {
            return Some("alloc");
        }
        if line.contains(&format!("with_capacity({var})")) || line.contains(&format!("resize({var}")) {
            return Some("alloc");
        }
        if line.contains(&format!("in 0..{var}")) {
            return Some("loop");
        }
        for shift in ["1u32 << ", "1u64 << ", "1usize << ", "1 << "] {
            if line.contains(shift) && line[line.find(shift)?..].contains(var) {
                return Some("shift");
            }
        }
        if line.contains(&format!("[{var}]")) || line.contains(&format!("get({var})")) {
            return Some("index");
        }
    }
    None
}

fn bounded(var: &str, field: Option<&str>, window: &[&str]) -> bool {
    let names: Vec<String> = std::iter::once(var.to_string())
        .chain(field.map(|f| f.to_string()))
        .collect();
    for line in window {
        // `.get(name)` is the bound: an out-of-range index is `None`, not a read.
        if line.contains(&format!("get({var})")) {
            return true;
        }
        for name in &names {
            for op in [">", "<", ">=", "<="] {
                if line.contains(&format!("{name} {op}")) || line.contains(&format!("{op} {name}")) {
                    return true;
                }
            }
            if line.contains(&format!("contains(&{name})"))
                || line.contains(&format!("{name}.checked_"))
                || line.contains(&format!("min({name}"))
            {
                return true;
            }
            // A check on a sum the variable is part of: `a + b > 16`.
            if let Some(pos) = line.find(&format!("{name} +")) {
                let tail = &line[pos..];
                if tail.contains('>') || tail.contains('<') {
                    return true;
                }
            }
        }
    }
    false
}

fn scan_file(path: &Path, rows: &mut Vec<(String, usize, String, &'static str, bool)>, counts: &mut Vec<(String, usize, String, bool)>) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        if let Some((name, _)) = read_at(line) {
            let window: Vec<&str> = lines[i..(i + WINDOW).min(lines.len())].to_vec();
            if let Some(use_kind) = dangerous_use(name, &window) {
                let field = line
                    .split_once("= ")
                    .and_then(|(_, rhs)| rhs.split_once('.'))
                    .map(|(lhs, _)| lhs.trim().to_string())
                    .filter(|lhs| lhs.chars().all(|c| c.is_alphanumeric() || c == '_'));
                let ok = bounded(name, field.as_deref(), &window);
                rows.push((path.display().to_string(), i + 1, name.to_string(), use_kind, ok));
            }
        }
        for reader in [".u(", ".bits("] {
            let mut rest = *line;
            while let Some(at) = rest.find(reader) {
                // `to_bits()` and `from_bits()` are float conversions, not reads.
                if rest[..at].ends_with("to") || rest[..at].ends_with("from") {
                    rest = &rest[at + reader.len()..];
                    continue;
                }
                // Only a bit reader's own method: `.u(n)` / `.bits(n)`, never a
                // function named `u` or `bits` that happens to take an argument.
                let receiver = rest[..at].rsplit(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("");
                if !["b", "r", "br", "rbsp", "bits", "bs", "rd", "reader"].contains(&receiver) {
                    rest = &rest[at + reader.len()..];
                    continue;
                }
                let tail = &rest[at + reader.len()..];
                let Some(close) = tail.find(')') else { break };
                let arg = tail[..close].trim();
                // A field path counts too: `u(sps.log2_max_poc_lsb)` is the same
                // question as `u(htps)`, and the read may be in another file.
                let is_path = arg
                    .split('.')
                    .all(|part| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '_'));
                if is_path && !arg.is_empty() && arg != "n" && !arg.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    let window: Vec<&str> = lines[i.saturating_sub(WINDOW)..(i + 5).min(lines.len())].to_vec();
                    let ok = bounded(arg, None, &window);
                    counts.push((path.display().to_string(), i + 1, arg.to_string(), ok));
                }
                rest = &tail[close..];
            }
        }
    }
}

const SKIP: [&str; 3] = ["target", ".git", "fixtures"];

fn walk(dir: &Path, rows: &mut Vec<(String, usize, String, &'static str, bool)>, counts: &mut Vec<(String, usize, String, bool)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let path: PathBuf = entry.path();
        if path.is_dir() {
            if !path.file_name().is_some_and(|n| SKIP.contains(&n.to_string_lossy().as_ref())) {
                walk(&path, rows, counts);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            scan_file(&path, rows, counts);
        }
    }
}

fn main() {
    let roots: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    let roots = if roots.is_empty() {
        vec![
            PathBuf::from("crates/sigha-codecs/src/media"),
            PathBuf::from("src"),
        ]
    } else {
        roots
    };
    let (mut rows, mut counts) = (Vec::new(), Vec::new());
    for root in &roots {
        walk(root, &mut rows, &mut counts);
    }
    rows.sort();
    counts.sort();

    let open: Vec<_> = rows.iter().filter(|r| !r.4).collect();
    println!(
        "stream_scan: {} values read from a stream reach a dangerous use, {} of them with no bound \
         on the variable in {WINDOW} lines",
        rows.len(),
        open.len()
    );
    for r in &open {
        println!("  {}:{}  {}  {}", r.0, r.1, r.2, r.3);
    }
    let open_counts: Vec<_> = counts.iter().filter(|c| !c.3).collect();
    println!(
        "stream_scan: {} bit counts come from a variable, {} of them with no bound",
        counts.len(),
        open_counts.len()
    );
    for c in &open_counts {
        println!("  {}:{}  count={}", c.0, c.1, c.2);
    }
    println!(
        "stream_scan: a bound in another file cannot be seen from here. A row whose reader is \
         bounded in its parser - an SPS field checked where it is parsed and used where it is a \
         bit count - is reported open whether it is bounded or not. Those rows need a hand."
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(source: &str) -> Vec<(String, usize, String, &'static str, bool)> {
        let dir = std::env::temp_dir().join(format!("stream-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sample.rs");
        std::fs::write(&path, source).expect("write");
        let (mut rows, mut counts) = (Vec::new(), Vec::new());
        scan_file(&path, &mut rows, &mut counts);
        let _ = std::fs::remove_dir_all(&dir);
        rows
    }

    #[test]
    fn an_unbounded_stream_value_reaching_an_allocation_is_flagged() {
        let rows = scan(
            "fn f(b: &mut Bits) -> Result<()> {\n    let n = b.ue()?;\n    let v = vec![0u8; n];\n    Ok(())\n}\n",
        );
        assert_eq!(rows.len(), 1, "one site: {rows:?}");
        assert_eq!(rows[0].2, "n");
        assert_eq!(rows[0].3, "alloc");
        assert!(!rows[0].4, "nothing bounds it, so it is reported as open");
    }

    #[test]
    fn a_bound_on_the_line_before_clears_it() {
        let rows = scan(
            "fn f(b: &mut Bits) -> Result<()> {\n    let n = b.ue()?;\n    if n > 64 { return err(\"too many\"); }\n    let v = vec![0u8; n];\n    Ok(())\n}\n",
        );
        assert_eq!(rows.len(), 1);
        assert!(rows[0].4, "the bound is in the same function, so the row is closed");
    }

    #[test]
    fn a_bound_on_a_sum_the_value_is_part_of_clears_it() {
        let rows = scan(
            "fn f(b: &mut Bits) -> Result<()> {\n    let a = b.ue()?;\n    let c = b.ue()?;\n    if a + c > 16 { return err(\"too many\"); }\n    for _ in 0..a {}\n    Ok(())\n}\n",
        );
        let a: Vec<_> = rows.iter().filter(|r| r.2 == "a").collect();
        assert!(!a.is_empty(), "the loop over a is reported: {rows:?}");
        assert!(a.iter().all(|r| r.4), "the sum check closes it");
    }

    #[test]
    fn a_bit_count_from_a_field_path_is_flagged() {
        let dir = std::env::temp_dir().join(format!("stream-scan-count-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sample.rs");
        std::fs::write(
            &path,
            "fn f(b: &mut Bits, sps: &Sps) -> Result<()> {\n    let _ = b.u(sps.log2_max_poc_lsb)?;\n    Ok(())\n}\n",
        )
        .expect("write");
        let (mut rows, mut counts) = (Vec::new(), Vec::new());
        scan_file(&path, &mut rows, &mut counts);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            counts.iter().any(|c| c.2 == "sps.log2_max_poc_lsb" && !c.3),
            "the field path is reported as an unbounded bit count: {counts:?}"
        );
    }
}
