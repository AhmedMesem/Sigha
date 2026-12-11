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
//! A row the scan cannot decide on its own - the guard is inside the loop body,
//! or on another value - can be written down in `gates/stream-scan/examined.txt`
//! with the test that holds the verdict. Such a row is printed as `limit:` and
//! counted apart from `needs-a-hand`, so the hand's reading stops being a note in
//! a report and becomes a line a test keeps true.
//!
//! Two questions, because they are different:
//!   - a value read from the stream, used before it is bounded;
//!   - a bit count taken from a variable rather than a literal.

use std::path::{Path, PathBuf};

const WINDOW: usize = 45;

/// Calls that bound the value they are given.
const GUARDS: [&str; 4] = ["chunks(", ".take(", "min(", "split_at("];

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

fn dangerous_use(var: &str, window: &[&str]) -> Option<(&'static str, usize)> {
    for (at, line) in window.iter().enumerate() {
        if line.contains(&format!("vec![") ) && line.contains(&format!("; {var}]")) {
            return Some(("alloc", at));
        }
        if line.contains(&format!("with_capacity({var})")) || line.contains(&format!("resize({var}")) {
            return Some(("alloc", at));
        }
        if line.contains(&format!("in 0..{var}")) {
            return Some(("loop", at));
        }
        for shift in ["1u32 << ", "1u64 << ", "1usize << ", "1 << "] {
            if line.contains(shift) && line[line.find(shift)?..].contains(var) {
                return Some(("shift", at));
            }
        }
        if line.contains(&format!("[{var}]")) || line.contains(&format!("get({var})")) {
            return Some(("index", at));
        }
    }
    None
}

/// Where the bound on this value was found, or that none was.
///
/// The four answers matter more than a yes or no: a scan that says "bounded"
/// for a guard it cannot see, and one that says "unbounded" for a guard on the
/// next line, are both wrong in a way that reads as a number.
fn bound_kind(var: &str, field: Option<&str>, line: &str, above: &[&str], window: &[&str]) -> &'static str {
    // A guard in the same expression: `data.chunks(255)`, `take(n)`, `min(n)`.
    for guard in GUARDS {
        if line.contains(guard) && line.contains(var) {
            return "limit-same-line";
        }
    }
    // A guard in the three lines above: an assert or an if naming the value, or
    // the same slicing calls one line up (`for chunk in data.chunks(n) {`).
    for l in above {
        let names = std::iter::once(var).chain(field);
        for name in names {
            let names_guard = l.contains("assert!")
                || l.contains("debug_assert!")
                || l.contains("if ")
                || GUARDS.iter().any(|g| l.contains(g));
            if names_guard && l.contains(name) {
                return "limit-above";
            }
        }
    }
    let names: Vec<&str> = std::iter::once(var).chain(field).collect();
    for l in window {
        // `.get(name)` is the bound: an out-of-range index is `None`, not a read.
        if l.contains(&format!("get({var})")) {
            return "limit-elsewhere";
        }
        for name in &names {
            for op in [">", "<", ">=", "<="] {
                if l.contains(&format!("{name} {op}")) || l.contains(&format!("{op} {name}")) {
                    return "limit-elsewhere";
                }
            }
            if l.contains(&format!("contains(&{name})"))
                || l.contains(&format!("{name}.checked_"))
                || l.contains(&format!("min({name}"))
            {
                return "limit-elsewhere";
            }
            if let Some(pos) = l.find(&format!("{name} +")) {
                let tail = &l[pos..];
                if tail.contains('>') || tail.contains('<') {
                    return "limit-elsewhere";
                }
            }
        }
    }
    "needs-a-hand"
}

fn scan_file(path: &Path, rows: &mut Vec<(String, usize, String, &'static str, &'static str)>, counts: &mut Vec<(String, usize, String, &'static str)>) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let lines: Vec<&str> = text.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        if let Some((name, _)) = read_at(line) {
            let window: Vec<&str> = lines[i..(i + WINDOW).min(lines.len())].to_vec();
            if let Some((use_kind, at)) = dangerous_use(name, &window) {
                let field = line
                    .split_once("= ")
                    .and_then(|(_, rhs)| rhs.split_once('.'))
                    .map(|(lhs, _)| lhs.trim().to_string())
                    .filter(|lhs| lhs.chars().all(|c| c.is_alphanumeric() || c == '_'));
                // The guard is looked for around the use, not around the read:
                // `chunks(255)` sits beside the cast, three lines after the
                // read that produced the value.
                let use_at = i + at;
                let above: Vec<&str> = lines[use_at.saturating_sub(3)..use_at].to_vec();
                let kind = bound_kind(name, field.as_deref(), lines[use_at], &above, &window);
                rows.push((path.display().to_string(), i + 1, name.to_string(), use_kind, kind));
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
                    let kind = bound_kind(arg, None, line, &[], &window);
                    counts.push((path.display().to_string(), i + 1, arg.to_string(), kind));
                }
                rest = &tail[close..];
            }
        }
    }
}

const SKIP: [&str; 3] = ["target", ".git", "fixtures"];

fn walk(dir: &Path, rows: &mut Vec<(String, usize, String, &'static str, &'static str)>, counts: &mut Vec<(String, usize, String, &'static str)>) {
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

/// The rows a hand has examined, as `path|variable|use` and the test that holds
/// the verdict. Keyed without the line number on purpose: a bound does not stop
/// being the same bound when the file above it grows a line.
const EXAMINED: &str = "gates/stream-scan/examined.txt";

fn examined_rows(path: &Path) -> Vec<(String, String)> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let (key, note) = l.split_once('\t')?;
            Some((key.trim().to_string(), note.trim().to_string()))
        })
        .collect()
}

/// Move every row a hand has examined out of `needs-a-hand`, and say which rows
/// of the list the tree no longer has. A list that stopped being true is worse
/// than no list: it reads as a verdict about a site that moved.
fn apply_examined(
    rows: &mut [(String, usize, String, &'static str, &'static str)],
    examined: &[(String, String)],
) -> (Vec<String>, Vec<String>) {
    let mut recorded: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for row in rows.iter_mut() {
        if row.4 != "needs-a-hand" {
            continue;
        }
        let key = format!("{}|{}|{}", row.0, row.2, row.3);
        if let Some((_, note)) = examined.iter().find(|(k, _)| *k == key) {
            row.4 = "limit-by-hand";
            recorded.push(format!("  {}:{}  {}  {}  limit: {}", row.0, row.1, row.2, row.3, note));
            seen.push(key);
        }
    }
    let stale = examined
        .iter()
        .filter(|(k, _)| !seen.contains(k))
        .map(|(k, _)| k.clone())
        .collect();
    (recorded, stale)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--refusals") {
        let rows = args.get(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("gates/laws/casts.txt"));
        let root = args.get(2).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        refusals(&rows, &root);
        return;
    }
    let roots: Vec<PathBuf> = args.iter().map(PathBuf::from).collect();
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

    let (recorded, stale) = apply_examined(&mut rows, &examined_rows(Path::new(EXAMINED)));
    let open: Vec<_> = rows.iter().filter(|r| r.4 == "needs-a-hand").collect();
    println!(
        "stream_scan: {} values read from a stream reach a dangerous use, {} of them with no bound \
         on the variable in {WINDOW} lines",
        rows.len(),
        open.len()
    );
    for r in &open {
        println!("  {}:{}  {}  {}", r.0, r.1, r.2, r.3);
    }
    for line in &recorded {
        println!("{line}");
    }
    for key in &stale {
        println!("stream_scan: this row is in {EXAMINED} and the tree no longer has it: {key}");
    }
    let open_counts: Vec<_> = counts.iter().filter(|c| c.3 == "needs-a-hand").collect();
    let count_of = |kind: &str| rows.iter().filter(|r| r.4 == kind).count();
    println!(
        "stream_scan: bounds found - {} in the same expression, {} in the three lines above, {} \
         elsewhere in the function, {} recorded by a hand with a test, {} needing a hand",
        count_of("limit-same-line"),
        count_of("limit-above"),
        count_of("limit-elsewhere"),
        count_of("limit-by-hand"),
        count_of("needs-a-hand")
    );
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

    fn scan(source: &str) -> Vec<(String, usize, String, &'static str, &'static str)> {
        let dir = harness::tempdir::unique("stream-scan");
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("sample.rs");
        std::fs::write(&path, source).expect("write");
        let (mut rows, mut counts) = (Vec::new(), Vec::new());
        scan_file(&path, &mut rows, &mut counts);
        let _ = std::fs::remove_dir_all(&dir);
        rows
    }

    fn kinds(source: &str) -> Vec<&'static str> {
        scan(source).into_iter().map(|r| r.4).collect()
    }

    #[test]
    fn a_value_with_no_guard_anywhere_needs_a_hand() {
        // The negative test: if this one comes back as anything but
        // `needs-a-hand`, the scan is agreeing with the tree rather than
        // measuring it.
        assert_eq!(
            kinds("fn f(b: &mut Bits) -> Result<()> {\n    let n = b.ue()?;\n    let v = vec![0u8; n];\n    Ok(())\n}\n"),
            vec!["needs-a-hand"]
        );
    }

    #[test]
    fn a_guard_in_the_same_expression_is_seen() {
        // The `gif_write` shape: `chunks(255)` beside the cast.
        assert_eq!(
            kinds("fn f(data: &[u8]) -> Vec<u8> {\n    let mut out = Vec::new();\n    for chunk in data.chunks(255) {\n        out.push(chunk.len() as u8);\n    }\n    out\n}\n"),
            Vec::<&'static str>::new(),
            "a chunk length is not a stream read, so nothing is reported"
        );
        // The `gif_write` shape: `chunks(n)` in the same expression as the cast.
        let rows = scan("fn f(b: &mut Bits, data: &[u8]) -> Result<()> {\n    let n = b.ue()?;\n    for c in data.chunks(n) { let v = vec![0u8; n]; let _ = (c, v); }\n    Ok(())\n}\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].4, "limit-same-line");
    }

    #[test]
    fn a_guard_in_the_three_lines_above_is_seen() {
        // The `opus` shape: an assert on the line before the cast.
        let rows = scan("fn f(b: &mut Bits) -> Result<()> {\n    let n = b.ue()?;\n    assert!(n < 255);\n    let v = vec![0u8; n];\n    Ok(())\n}\n");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].4, "limit-above");
    }

    #[test]
    fn a_guard_further_down_the_function_is_seen() {
        // The guard sits four lines above the use, out of the three-line window.
        let rows = scan("fn f(b: &mut Bits) -> Result<()> {\n    let n = b.ue()?;\n    let a = b.ue()?;\n    if a + n > 16 { return err(\"too many\"); }\n    let p = 1u8;\n    let q = 2u8;\n    let r = 3u8;\n    let v = vec![0u8; n];\n    Ok(())\n}\n");
        let row = rows.iter().find(|r| r.2 == "n").expect("the allocation is reported");
        assert_eq!(row.4, "limit-elsewhere");
    }

    #[test]
    fn a_row_a_hand_recorded_moves_out_of_needs_a_hand() {
        let mut rows = scan("fn f(b: &mut Bits) -> Result<()> {\n    let n = b.ue()?;\n    let v = vec![0u8; n];\n    Ok(())\n}\n");
        assert_eq!(rows[0].4, "needs-a-hand");
        let key = format!("{}|{}|{}", rows[0].0, rows[0].2, rows[0].3);
        let (recorded, stale) = apply_examined(&mut rows, &[(key, "test: some::test".to_string())]);
        assert_eq!(rows[0].4, "limit-by-hand", "the hand's verdict replaces the scan's");
        assert_eq!(recorded.len(), 1);
        assert!(recorded[0].contains("limit: test: some::test"), "{}", recorded[0]);
        assert!(stale.is_empty(), "the row is in the tree, so it is not stale");

        // A row of the list the tree no longer has is reported, not ignored.
        let (_, stale) = apply_examined(&mut rows, &[("elsewhere.rs|gone|loop".to_string(), "test: x".to_string())]);
        assert_eq!(stale, vec!["elsewhere.rs|gone|loop".to_string()]);
    }

    #[test]
    fn a_bit_count_from_a_field_path_is_reported() {
        let dir = harness::tempdir::unique("stream-scan-count");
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
            counts.iter().any(|c| c.2 == "sps.log2_max_poc_lsb" && c.3 == "needs-a-hand"),
            "the field path is reported as needing a hand: {counts:?}"
        );
    }
}

// ------------------------------------------------------------------ refusals
//
// A `legacy` row in `gates/laws/casts.txt` says nobody has looked at a cast. Most
// of them are already bounded by a refusal a few lines above, and this mode points
// at that refusal so the row can be written by someone reading rather than
// searched for. It does not write the row: the refusal has to be on the same
// expression the cast converts, and a comparison of names alone would match a
// refusal on a different value and turn a row into a false statement.
//
// Usage: stream_scan --refusals [casts.txt] [root]

/// The expression a cast converts: the text before ` as `, cut back to the
/// `.len()` it ends with when there is one.
fn cast_operand(expr: &str) -> Option<String> {
    let at = expr.rfind(" as ")?;
    let before = expr[..at].trim();
    let end = match before.find(".len()") {
        Some(i) => i + ".len()".len(),
        None => return None,
    };
    let start = before[..end]
        .rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.' || c == '(' || c == ')'))
        .map(|i| i + 1)
        .unwrap_or(0);
    Some(before[start..end].trim_start_matches('(').to_string())
}

/// Lines of one function that refuse or check something.
fn refusal_lines(body: &[&str], operand: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in body {
        let t = line.trim();
        let refuses = t.contains("return Err")
            || t.contains("map_err")
            || t.contains("checked_")
            || t.contains("try_from(")
            || t.contains("> u32::MAX")
            || t.contains("> u64::MAX")
            || t.contains("Err(");
        // The same expression, not the same variable name: `bytes.len()` and
        // `data.len()` are different values and a row that mixed them would lie.
        if refuses && t.contains(operand) {
            out.push(t.to_string());
        }
    }
    out
}

fn refusals(rows_path: &Path, root: &Path) {
    let Ok(text) = std::fs::read_to_string(rows_path) else {
        println!("stream_scan: no {} to read", rows_path.display());
        return;
    };
    let (mut found, mut hand) = (0usize, 0usize);
    for line in text.lines() {
        if !line.contains("legacy:") || line.starts_with('#') {
            continue;
        }
        let Some((key, _)) = line.split_once('\t') else { continue };
        let Some((place, expr)) = key.split_once(" | ") else { continue };
        let Some((file, func)) = place.split_once("::") else { continue };
        let Some(operand) = cast_operand(expr) else {
            println!("needs-a-hand  {key}");
            hand += 1;
            continue;
        };
        let Ok(src) = std::fs::read_to_string(root.join(file)) else { continue };
        let lines: Vec<&str> = src.lines().collect();
        // The function's body: from its `fn` line to the line whose brace closes it.
        let Some(start) = lines.iter().position(|l| l.contains(&format!("fn {func}("))) else {
            continue;
        };
        let mut depth = 0i32;
        let mut end = lines.len();
        let mut opened = false;
        for (i, l) in lines.iter().enumerate().skip(start) {
            let code = l.split("//").next().unwrap_or("");
            depth += code.matches('{').count() as i32 - code.matches('}').count() as i32;
            if code.contains('{') {
                opened = true;
            }
            if opened && depth <= 0 {
                end = i;
                break;
            }
        }
        let body = &lines[start..end.min(lines.len())];
        let hits = refusal_lines(body, &operand);
        if hits.is_empty() {
            println!("needs-a-hand  {key}");
            hand += 1;
        } else {
            found += 1;
            println!("candidate     {key}");
            for h in hits.iter().take(2) {
                println!("              {h}");
            }
        }
    }
    println!("stream_scan: {found} rows have a refusal naming the same expression, {hand} need a hand");
}
