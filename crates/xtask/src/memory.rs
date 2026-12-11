//! `cargo xtask memory-graph`: the dependency diagram in MEMORY.md, generated
//! from a list of edges that is data, not prose.
//!
//! The diagram exists so a reader can see what is waiting on what without
//! opening a lane file. Written by hand it drifts the first time an edge is
//! added, and a stale diagram is worse than none: it looks like state. So the
//! edges live in `crates/xtask/data/memory-graph.edges`, one declaration or one
//! edge per line, and this module owns everything else: the parse, the checks,
//! the mermaid rendering, and the replacement of the marked block in MEMORY.md.
//!
//! The checks are the point. A node id outside `[A-Za-z0-9_]`, an arrow that is
//! not exactly one `->`, an edge naming a node nobody declared, a label that
//! would break the mermaid syntax, or a missing or doubled marker block is a
//! refusal with the offending line, not a diagram that renders as an error box.
//! Nothing is written when any of them fails.
//!
//! Two commands read the same rendering: `memory-graph` writes it into the file,
//! and `memory-graph --check` compares it and exits non-zero when they differ.
//! The second is what the gate runs, so the diagram cannot drift from the list
//! without a red gate.

use std::path::{Path, PathBuf};

/// The edge list, compiled in so the subcommand works from any directory and
/// the gate measures the list that is in the tree, not one lying next to it.
const EDGES: &str = include_str!("../data/memory-graph.edges");

/// The block MEMORY.md keeps for the diagram. Both markers must appear exactly
/// once, in this order; everything between them is the generator's to replace.
pub const BEGIN: &str = "<!-- memory-graph:begin -->";
pub const END: &str = "<!-- memory-graph:end -->";

/// One declared node: the id mermaid uses, and the words a person reads.
struct Node {
    id: String,
    display: String,
}

/// One edge: from a node to a node, with the reason it blocks written on it.
struct Edge {
    from: String,
    to: String,
    label: String,
    /// Drawn dotted: an ordering this list assumes rather than knows.
    guessed: bool,
}

/// A parsed edge list, ready to render.
pub struct Graph {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}

impl Graph {
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// The mermaid body, without the fence: the lines a reader would type.
    fn lines(&self) -> Vec<String> {
        let mut out = vec!["graph LR".to_string()];
        let mut seen: Vec<String> = Vec::new();
        for edge in &self.edges {
            let mut line = String::from("  ");
            line.push_str(&self.node_ref(&edge.from, &mut seen));
            line.push_str(if edge.guessed { " -.->|" } else { " -->|" });
            line.push_str(&edge.label);
            line.push_str("| ");
            line.push_str(&self.node_ref(&edge.to, &mut seen));
            out.push(line);
        }
        // A node declared with no edge would vanish from the diagram without a
        // word. Say so instead of drawing a graph that quietly lost it.
        let lonely: Vec<&str> = self
            .nodes
            .iter()
            .map(|n| n.id.as_str())
            .filter(|id| !seen.iter().any(|s| s == id))
            .collect();
        if !lonely.is_empty() {
            out.push(format!("  %% declared with no edge: {}", lonely.join(", ")));
        }
        out
    }

    fn node_ref(&self, id: &str, seen: &mut Vec<String>) -> String {
        let display = self
            .nodes
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.display.as_str())
            .unwrap_or(id);
        if seen.iter().any(|s| s == id) {
            return id.to_string();
        }
        seen.push(id.to_string());
        format!("{id}[\"{display}\"]")
    }

    /// The whole marked block, markers included, as it should appear in the file.
    pub fn block(&self) -> String {
        let mut out = String::new();
        out.push_str(BEGIN);
        out.push_str("\n```mermaid\n");
        for line in self.lines() {
            out.push_str(&line);
            out.push('\n');
        }
        out.push_str("```\n");
        out.push_str(END);
        out
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Parse and check the edge list. Every error names the line it came from.
pub fn parse(text: &str) -> Result<Graph, String> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("node ") {
            let (id, display) = rest
                .split_once(':')
                .ok_or_else(|| format!("line {number}: a node is `node ID : display text`: {line}"))?;
            let id = id.trim();
            let display = display.trim();
            if !valid_id(id) {
                return Err(format!(
                    "line {number}: node id {id:?} is not [A-Za-z0-9_]: {line}"
                ));
            }
            if display.is_empty() {
                return Err(format!("line {number}: node {id} has no display text: {line}"));
            }
            if display.contains('"') || display.contains('|') || display.contains(']') {
                return Err(format!(
                    "line {number}: display text for {id} contains a quote, a pipe or a bracket, which would break the mermaid label: {line}"
                ));
            }
            if nodes.iter().any(|n| n.id == id) {
                return Err(format!("line {number}: node {id} is declared twice"));
            }
            nodes.push(Node {
                id: id.to_string(),
                display: display.to_string(),
            });
            continue;
        }
        // An edge: an optional `?` for a guessed ordering, then `FROM -> TO : label`.
        let (guessed, rest) = match line.strip_prefix('?') {
            Some(rest) => (true, rest.trim_start()),
            None => (false, line),
        };
        let arrows = rest.matches("->").count();
        if arrows != 1 {
            return Err(format!(
                "line {number}: an edge carries exactly one `->`, found {arrows}: {line}"
            ));
        }
        let (from, after) = rest.split_once("->").ok_or_else(|| {
            format!("line {number}: an edge is `FROM -> TO : label`: {line}")
        })?;
        let (to, label) = after
            .split_once(':')
            .ok_or_else(|| format!("line {number}: an edge needs `: label` after the target: {line}"))?;
        let from = from.trim();
        let to = to.trim();
        let label = label.trim();
        for id in [from, to] {
            if !valid_id(id) {
                return Err(format!(
                    "line {number}: node id {id:?} is not [A-Za-z0-9_]: {line}"
                ));
            }
            if !nodes.iter().any(|n| n.id == id) {
                return Err(format!(
                    "line {number}: edge names node {id}, which no `node` line declares: {line}"
                ));
            }
        }
        if label.is_empty() {
            return Err(format!("line {number}: edge {from} -> {to} has no label: {line}"));
        }
        if label.contains('|') || label.contains('"') {
            return Err(format!(
                "line {number}: edge label contains a pipe or a quote, which would break the mermaid arrow: {line}"
            ));
        }
        edges.push(Edge {
            from: from.to_string(),
            to: to.to_string(),
            label: label.to_string(),
            guessed,
        });
    }
    if edges.is_empty() {
        return Err("the edge list has no edges".to_string());
    }
    Ok(Graph { nodes, edges })
}

/// The graph this tree's edge list describes.
pub fn graph() -> Result<Graph, String> {
    parse(EDGES)
}

/// Replace the marked block in `text` with `block`. Errors when a marker is
/// missing or appears more than once, so a file that lost its markers is a
/// refusal rather than a second diagram appended under the first.
fn replace_block(text: &str, block: &str) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let begins: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim() == BEGIN)
        .map(|(i, _)| i)
        .collect();
    let ends: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim() == END)
        .map(|(i, _)| i)
        .collect();
    if begins.len() != 1 || ends.len() != 1 {
        return Err(format!(
            "expected exactly one {BEGIN} and one {END}, found {} and {}",
            begins.len(),
            ends.len()
        ));
    }
    let (begin, end) = (begins[0], ends[0]);
    if begin > end {
        return Err(format!("{END} appears before {BEGIN}"));
    }
    let mut out = String::new();
    for line in &lines[..begin] {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(block);
    out.push('\n');
    for line in &lines[end + 1..] {
        out.push_str(line);
        out.push('\n');
    }
    Ok(out)
}

/// The block currently in `text`, if the markers are where they should be.
fn current_block(text: &str) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let begins: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim() == BEGIN)
        .map(|(i, _)| i)
        .collect();
    let ends: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim() == END)
        .map(|(i, _)| i)
        .collect();
    if begins.len() != 1 || ends.len() != 1 || begins[0] > ends[0] {
        return Err(format!(
            "expected exactly one {BEGIN} and one {END}, found {} and {}",
            begins.len(),
            ends.len()
        ));
    }
    Ok(lines[begins[0]..=ends[0]].join("\n"))
}

pub fn default_path() -> PathBuf {
    match crate::repo_root() {
        Some(root) => root.join("MEMORY.md"),
        None => PathBuf::from("MEMORY.md"),
    }
}

/// Compare the file's block with the rendered one. `Ok(None)` means there is no
/// file here to compare, which is not a failure: MEMORY.md lives on the state
/// branch, and the trees that carry it run this with `--file`.
pub fn check(path: &Path) -> Result<Option<usize>, String> {
    let graph = graph()?;
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    let current = current_block(&text)?;
    let wanted = graph.block();
    if current == wanted {
        Ok(Some(graph.edge_count()))
    } else {
        let first = current
            .lines()
            .zip(wanted.lines())
            .position(|(a, b)| a != b)
            .map(|i| i + 1);
        Err(format!(
            "{} does not match the edge list{}; run `cargo xtask memory-graph --file {}`",
            path.display(),
            match first {
                Some(n) => format!(", first difference at line {n} of the block"),
                None => String::new(),
            },
            path.display()
        ))
    }
}

pub fn run(args: &[String]) -> i32 {
    let mut path = None;
    let mut check_only = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--check" => check_only = true,
            "--file" => {
                i += 1;
                match args.get(i) {
                    Some(p) => path = Some(PathBuf::from(p)),
                    None => {
                        eprintln!("xtask memory-graph: --file needs a path");
                        return 2;
                    }
                }
            }
            other => {
                eprintln!("xtask memory-graph: unknown argument {other}");
                eprintln!("usage: cargo xtask memory-graph [--file PATH] [--check]");
                return 2;
            }
        }
        i += 1;
    }
    let path = path.unwrap_or_else(default_path);
    if check_only {
        return match check(&path) {
            Ok(Some(edges)) => {
                println!(
                    "memory-graph: {} matches the edge list ({edges} edges)",
                    path.display()
                );
                0
            }
            Ok(None) => {
                // A missing file is not a pass. It used to print this line and
                // return 0, so the step reported success on every run in a tree
                // that has never had a MEMORY.md, and a check with no subject
                // read as a check that passed.
                eprintln!(
                    "memory-graph: no {} in this tree; there is nothing to compare, so nothing was verified",
                    path.display()
                );
                1
            }
            Err(e) => {
                eprintln!("memory-graph: {e}");
                1
            }
        };
    }
    let graph = match graph() {
        Ok(graph) => graph,
        Err(e) => {
            eprintln!("memory-graph: {e}");
            return 1;
        }
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("memory-graph: could not read {}: {e}", path.display());
            return 1;
        }
    };
    let updated = match replace_block(&text, &graph.block()) {
        Ok(updated) => updated,
        Err(e) => {
            eprintln!("memory-graph: {}: {e}", path.display());
            return 1;
        }
    };
    if updated == text {
        println!(
            "memory-graph: {} already has the block for {} edges, unchanged",
            path.display(),
            graph.edge_count()
        );
        return 0;
    }
    if let Err(e) = std::fs::write(&path, &updated) {
        eprintln!("memory-graph: could not write {}: {e}", path.display());
        return 1;
    }
    println!(
        "memory-graph: wrote {} edges into {}",
        graph.edge_count(),
        path.display()
    );
    0
}
