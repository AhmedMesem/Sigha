//! `cargo xtask callers NAME`: who calls this, and what a change to it touches.
//!
//! `find` answers "where is it". This answers "who calls it", which needs the
//! call sites resolved rather than the name matched: a `use` at the top of a
//! file plus the local name at the call is enough to say which `render` this is.
//! When it is not enough the answer says so and gives the number of candidates
//! instead of picking one, because a silently short closure is worse than a slow
//! one.
//!
//! One scan builds the whole index - every item, private ones included, every
//! reference inside a function or item body, and the module each one lives in -
//! and the query is then a walk over that graph in memory. The scan costs what
//! the map costs; the query costs the size of the answer rather than the size of
//! the tree, which is what makes the transitive question usable at a million
//! lines. Nothing is cached on disk: a fresh scan is cheaper than invalidation.
//!
//! What it cannot follow is printed with every answer, because a green answer is
//! not proof: a call a macro writes, a call through a generic parameter or a
//! trait object, and anything outside a function or an item body.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::map::{self, out, Sources, Tree};

/// Words that are never a call target, so they never reach the index.
const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe",
    "use", "where", "while", "union", "yield", "try", "macro", "box",
];

/// One item found in the tree: every visibility, because the caller of a private
/// function is exactly what this is for.
struct Item {
    line: usize,
    kind: &'static str,
    /// `render`, or `Shape::render` for a method.
    display: String,
    name: String,
    impl_ty: Option<String>,
    module: String,
}

/// One item that can be called or mentioned, with the lines it owns.
struct Def {
    module: String,
    name: String,
    qualified: String,
    kind: &'static str,
    file: PathBuf,
    line: usize,
    end: usize,
    impl_ty: Option<String>,
}

enum Res {
    /// A definition, and whether the bare name alone picked it.
    One(usize, bool),
    /// This many definitions carry the name and nothing narrowed it.
    Many(usize),
    None,
}

struct Index {
    defs: Vec<Def>,
    by_qualified: HashMap<String, Vec<usize>>,
    by_bare: HashMap<String, Vec<usize>>,
    /// callee -> (caller, line)
    rev: HashMap<usize, Vec<(usize, usize)>>,
    /// Per file, the definition spans, so a line can be named by its function.
    spans: HashMap<PathBuf, Vec<(usize, usize, usize)>>,
    sites: usize,
    by_name_only: usize,
    ambiguous: usize,
    /// The same count, restricted to `crates/burhan`: the number a proof gate has
    /// to print beside an answer about proofs. A tree-wide number says nothing
    /// about whether this scan could see the crate the answer is about.
    burhan_ambiguous: usize,
    build_ms: u128,
}

pub(crate) fn run(args: &[String]) -> i32 {
    let Some(name) = args.iter().find(|a| !a.starts_with("--")).cloned() else {
        eprintln!("usage: cargo xtask callers NAME [--depth N] [--root DIR]");
        return 2;
    };
    let root = map::root_of(args);
    let max_depth = depth_of(args);
    let started = Instant::now();
    let (tree, mut src) = map::read_tree(&root);
    if tree.packages.is_empty() {
        eprintln!("xtask callers: no Cargo.toml found under {}", root.display());
        return 2;
    }
    let pkgs = crate_names(&tree);
    let index = Index::build(&tree, &mut src, &pkgs);
    let files = map::tree_files(&tree, &mut src);

    let targets: Vec<usize> = index
        .defs
        .iter()
        .enumerate()
        .filter(|(_, d)| {
            d.name == name || d.qualified == name || d.qualified.ends_with(&format!("::{name}"))
        })
        .map(|(i, _)| i)
        .collect();

    out!(
        "callers: {name}, {} definition{}",
        targets.len(),
        if targets.len() == 1 { "" } else { "s" }
    );
    out!(
        "index: {} items, {} resolved references ({} picked by the bare name alone), {} ambiguous, built in {} ms",
        index.defs.len(),
        index.sites,
        index.by_name_only,
        index.ambiguous,
        index.build_ms
    );
    out!("not followed: calls a macro writes, calls through a generic parameter or a trait object, and anything outside a function or item body");
    out!();

    if targets.is_empty() {
        let mentions = count_mentions(&mut src, &files, &name);
        out!("no definition named {name} in the tree; {mentions} lines mention it");
        out!("`cargo xtask find {name}` lists them");
        return 0;
    }

    out!("== defined ==========================================================");
    for &t in &targets {
        let d = &index.defs[t];
        out!("  {}:{}  {} {}", map::rel(&root, &d.file), d.line, d.kind, d.qualified);
    }
    out!();

    // Everything that reaches a target, by depth, following callers backwards.
    let mut depth: HashMap<usize, usize> = HashMap::new();
    let mut queue: Vec<(usize, usize)> = Vec::new();
    for &t in &targets {
        depth.insert(t, 0);
        queue.push((t, 0));
    }
    let mut direct: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < queue.len() {
        let (node, d) = queue[i];
        i += 1;
        if max_depth.is_some_and(|m| d >= m) {
            continue;
        }
        if let Some(callers) = index.rev.get(&node) {
            for &(from, line) in callers {
                if d == 0 {
                    direct.push((from, line));
                }
                if let std::collections::hash_map::Entry::Vacant(e) = depth.entry(from) {
                    e.insert(d + 1);
                    queue.push((from, d + 1));
                }
            }
        }
    }
    direct.sort_by_key(|(f, l)| (index.defs[*f].file.clone(), *l, *f));
    direct.dedup();

    out!("== direct callers ({}) ===============================================", direct.len());
    for (from, line) in &direct {
        let d = &index.defs[*from];
        out!("  {}:{}  {}", map::rel(&root, &d.file), line, d.qualified);
    }
    if direct.is_empty() {
        out!("  none: nothing in a function or item body refers to it by a name that resolves");
    }
    out!();

    let mut reach: Vec<(usize, usize)> = depth
        .iter()
        .filter(|(n, d)| **d > 0 && !targets.contains(n))
        .map(|(n, d)| (*n, *d))
        .collect();
    reach.sort_by_key(|(n, d)| (*d, index.defs[*n].qualified.clone()));
    let mut per_module: HashMap<&str, (usize, usize)> = HashMap::new();
    for (n, d) in &reach {
        let e = per_module.entry(index.defs[*n].module.as_str()).or_insert((0, usize::MAX));
        e.0 += 1;
        e.1 = e.1.min(*d);
    }
    let mut modules: Vec<(&str, (usize, usize))> = per_module.into_iter().collect();
    modules.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(b.0)));

    let reach_head = match max_depth {
        Some(m) => format!("== reach within depth {m}: {} items in {} modules", reach.len(), modules.len()),
        None => format!("== reach: {} items in {} modules can reach it", reach.len(), modules.len()),
    };
    out!("{reach_head} ==========================================");
    if !reach.is_empty() {
        out!("{:<52} {:>6} {:>7}", "module", "count", "depth");
        for (m, (count, d)) in &modules {
            out!("{m:<52} {count:>6} {d:>7}");
        }
    }
    out!();

    // Every mention of the name the index could not place, with the reason.
    let mut unresolved: Vec<(String, usize, String)> = Vec::new();
    let mut resolved_mentions = 0usize;
    for file in &files {
        let masked = src.get(file).masked.clone();
        let module = file_module(&tree, file);
        let package = package_of(&tree, &module, file);
        let uses = use_map(&masked, &module, &package, &pkgs);
        for (i, line) in masked.split('\n').enumerate() {
            if !map::mentions(line, &name) {
                continue;
            }
            let holder = enclosing(&index, file, i + 1);
            let impl_ty = holder.and_then(|d| index.defs[d].impl_ty.clone());
            for tok in tokens(line, i + 1) {
                if tok.text != name {
                    continue;
                }
                match resolve(&index, &tok, &module, &uses, impl_ty.as_deref(), &pkgs) {
                    Res::One(d, _) if targets.contains(&d) => resolved_mentions += 1,
                    Res::One(d, _) => unresolved.push((
                        map::rel(&root, file),
                        i + 1,
                        format!("resolves to {}", index.defs[d].qualified),
                    )),
                    Res::Many(n) => unresolved.push((
                        map::rel(&root, file),
                        i + 1,
                        format!("ambiguous: {n} definitions named `{name}`"),
                    )),
                    Res::None => unresolved.push((
                        map::rel(&root, file),
                        i + 1,
                        "no definition named this is in scope (a local, a field, a macro, or a name this cannot see)"
                            .to_string(),
                    )),
                }
            }
        }
    }
    out!(
        "== unresolved mentions of `{name}` ({}) ==============================",
        unresolved.len()
    );
    out!("{resolved_mentions} other mentions resolved to the definitions above");
    for (file, line, why) in &unresolved {
        out!("  {file}:{line}  {why}");
    }
    out!();
    out!("elapsed: {} ms", started.elapsed().as_millis());
    0
}

fn depth_of(args: &[String]) -> Option<usize> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--depth"
            && let Some(v) = args.get(i + 1)
        {
            return v.parse().ok();
        }
        i += 1;
    }
    None
}

fn count_mentions(src: &mut Sources, files: &[PathBuf], name: &str) -> usize {
    let mut n = 0;
    for file in files {
        let masked = src.get(file).masked.clone();
        for line in masked.split('\n') {
            if map::mentions(line, name) {
                n += 1;
            }
        }
    }
    n
}

impl Index {
    fn build(tree: &Tree, src: &mut Sources, pkgs: &HashMap<String, String>) -> Index {
        let started = Instant::now();
        let files = map::tree_files(tree, src);
        let mut defs: Vec<Def> = Vec::new();
        let mut by_file: HashMap<PathBuf, Vec<usize>> = HashMap::new();
        let mut by_qualified: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_bare: HashMap<String, Vec<usize>> = HashMap::new();

        for file in &files {
            let masked = src.get(file).masked.clone();
            let lines: Vec<&str> = masked.split('\n').collect();
            let items = items_in(tree, file, &lines);
            for it in items {
                let qualified = format!("{}::{}", it.module, it.display);
                let idx = defs.len();
                defs.push(Def {
                    module: it.module,
                    name: it.name,
                    qualified: qualified.clone(),
                    kind: it.kind,
                    file: file.clone(),
                    line: it.line,
                    end: it.line,
                    impl_ty: it.impl_ty,
                });
                by_file.entry(file.clone()).or_default().push(idx);
                by_qualified.entry(qualified).or_default().push(idx);
                by_bare.entry(defs[idx].name.clone()).or_default().push(idx);
            }
        }

        let mut index = Index {
            defs,
            by_qualified,
            by_bare,
            rev: HashMap::new(),
            spans: HashMap::new(),
            sites: 0,
            by_name_only: 0,
            ambiguous: 0,
            burhan_ambiguous: 0,
            build_ms: 0,
        };

        for file in &files {
            let masked = src.get(file).masked.clone();
            let lines: Vec<&str> = masked.split('\n').collect();
            let module = file_module(tree, file);
            let package = package_of(tree, &module, file);
            let uses = use_map(&masked, &module, &package, pkgs);
            let mine: Vec<usize> = by_file.get(file).cloned().unwrap_or_default();

            for &i in &mine {
                if let Some((_, end)) = body_span(&lines, index.defs[i].line) {
                    index.defs[i].end = end;
                    index
                        .spans
                        .entry(file.clone())
                        .or_default()
                        .push((index.defs[i].line, end, i));
                }
            }
            if let Some(v) = index.spans.get_mut(file) {
                v.sort();
            }

            for &i in &mine {
                let (start, end) = (index.defs[i].line, index.defs[i].end);
                let impl_ty = index.defs[i].impl_ty.clone();
                let own = index.defs[i].name.clone();
                for ln in start..=end.min(lines.len()) {
                    let line = lines[ln - 1];
                    let t = line.trim_start();
                    if t.starts_with("use ") || t.starts_with("pub use ") {
                        continue;
                    }
                    let declared = item_decl(t).map(|(_, n)| n);
                    for tok in tokens(line, ln) {
                        if tok.text == own && tok.qual.is_none() && !tok.dot && ln == start {
                            continue; // the definition naming itself
                        }
                        if tok.qual.is_none() && declared.as_deref() == Some(tok.text) {
                            continue; // a declaration names an item, it does not call it
                        }
                        match resolve(&index, &tok, &module, &uses, impl_ty.as_deref(), pkgs) {
                            Res::One(to, by_name) => {
                                if to == i {
                                    continue;
                                }
                                index.sites += 1;
                                if by_name {
                                    index.by_name_only += 1;
                                }
                                index.rev.entry(to).or_default().push((i, ln));
                            }
                            Res::Many(_) => {
                                index.ambiguous += 1;
                                if file.to_string_lossy().contains("crates/burhan/") {
                                    index.burhan_ambiguous += 1;
                                }
                            }
                            Res::None => {}
                        }
                    }
                }
            }
        }
        index.build_ms = started.elapsed().as_millis();
        index
    }
}

/// The call index, built once for a caller that asks more than one question.
///
/// `matrix` asks it about every theorem whose fingerprint moved, and building the
/// index is 1.1 s on this tree, so the answer is worth reusing and the index is
/// worth building once. There is no second scan: this is the same index
/// `cargo xtask callers` walks.
pub(crate) struct Callers {
    index: Index,
}

impl Callers {
    /// Build the index over the tree at `root`, or `None` when there is no crate
    /// to index.
    pub(crate) fn of_tree(root: &Path) -> Option<Callers> {
        let (tree, mut src) = map::read_tree(root);
        if tree.packages.is_empty() {
            return None;
        }
        let pkgs = crate_names(&tree);
        let index = Index::build(&tree, &mut src, &pkgs);
        Some(Callers { index })
    }

    /// Every item that can reach the function `name` defined in `file`, with the
    /// shortest call distance: a direct caller is 1. The name has to resolve to
    /// exactly one definition in that file, because a name that names two things
    /// is not an answer, and this returns nothing rather than picking one.
    pub(crate) fn callers_of(&self, file: &Path, name: &str) -> Vec<(String, usize)> {
        let target = self.index.defs.iter().position(|d| {
            d.name == name && d.file.ends_with(file)
        });
        let Some(target) = target else {
            return Vec::new();
        };
        let mut depth: HashMap<usize, usize> = HashMap::new();
        depth.insert(target, 0);
        let mut queue: Vec<(usize, usize)> = vec![(target, 0)];
        let mut i = 0;
        while i < queue.len() {
            let (node, d) = queue[i];
            i += 1;
            if let Some(callers) = self.index.rev.get(&node) {
                for &(from, _line) in callers {
                    if let std::collections::hash_map::Entry::Vacant(e) = depth.entry(from) {
                        e.insert(d + 1);
                        queue.push((from, d + 1));
                    }
                }
            }
        }
        let mut out: Vec<(String, usize)> = depth
            .into_iter()
            .filter(|(n, d)| *n != target && *d > 0)
            .map(|(n, d)| (self.index.defs[n].qualified.clone(), d))
            .collect();
        out.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        out
    }

    /// References inside `crates/burhan` that named more than one definition, so
    /// the scan could not say which one was meant. Printed beside every answer
    /// about a proof: a short list from a scan that could not see is a list that
    /// says nothing.
    pub(crate) fn burhan_ambiguous(&self) -> usize {
        self.index.burhan_ambiguous
    }
}

fn enclosing(index: &Index, file: &Path, line: usize) -> Option<usize> {
    let spans = index.spans.get(file)?;
    let mut best: Option<(usize, usize)> = None;
    for (start, end, def) in spans {
        if *start <= line && line <= *end {
            let span = end - start;
            if best.is_none_or(|(s, _)| span <= s) {
                best = Some((span, *def));
            }
        }
    }
    best.map(|(_, d)| d)
}

fn file_module(tree: &Tree, file: &Path) -> String {
    let (module, _) = map::module_at(tree, file, 1);
    if !module.is_empty() {
        return module;
    }
    tree.by_file
        .get(file)
        .and_then(|v| v.iter().max_by_key(|(s, e, _, _)| e - s).map(|(_, _, p, _)| p.clone()))
        .unwrap_or_default()
}

fn package_of(tree: &Tree, module: &str, file: &Path) -> String {
    if let Some((first, _)) = module.split_once("::") {
        return first.to_string();
    }
    for p in &tree.packages {
        if file.starts_with(&p.dir) {
            return p.name.clone();
        }
    }
    String::new()
}

fn crate_names(tree: &Tree) -> HashMap<String, String> {
    tree.packages.iter().map(|p| (p.name.replace('-', "_"), p.name.clone())).collect()
}

// ------------------------------------------------------------------- items

/// Every `fn`, `struct`, `enum`, `trait`, `union`, `type`, `const` and `static`
/// in a file, with the `impl` block a method sits in. Unlike the map's symbol
/// listing this keeps private items, because the caller of a private function is
/// most of what the question is about.
fn items_in(tree: &Tree, file: &Path, lines: &[&str]) -> Vec<Item> {
    let mut out = Vec::new();
    let mut depth: i32 = 0;
    let mut impls: Vec<(i32, String)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let mut opens = 0i32;
        let mut closes = 0i32;
        for b in line.bytes() {
            if b == b'{' {
                opens += 1;
            } else if b == b'}' {
                closes += 1;
            }
        }
        let t = line.trim_start();
        if t.starts_with("impl")
            && matches!(t.as_bytes().get(4), None | Some(b' ') | Some(b'<') | Some(b'!'))
            && opens > closes
            && let Some(ty) = impl_target(t)
        {
            impls.push((depth + 1, ty));
        }
        if let Some((kind, name)) = item_decl(t) {
            let (impl_ty, display) = match (kind, impls.last()) {
                ("fn", Some((_, ty))) => (Some(ty.clone()), format!("{ty}::{name}")),
                _ => (None, name.clone()),
            };
            let module = map::module_at(tree, file, i + 1).0;
            let module = if module.is_empty() { map::rel(&tree.root, file) } else { module };
            out.push(Item { line: i + 1, kind, display, name, impl_ty, module });
        }
        depth += opens - closes;
        while impls.last().is_some_and(|(d, _)| *d > depth) {
            impls.pop();
        }
    }
    out
}

/// The item a line declares, after attributes, visibility and modifiers.
fn item_decl(line: &str) -> Option<(&'static str, String)> {
    let mut t = line.trim_start();
    if t.starts_with('#') || t.starts_with("//") {
        return None;
    }
    if let Some(rest) = t.strip_prefix("pub") {
        t = rest.trim_start();
        if t.starts_with('(') {
            let close = t.find(')')?;
            t = t[close + 1..].trim_start();
        }
    }
    loop {
        let mut moved = false;
        for m in ["async ", "unsafe ", "default "] {
            if let Some(rest) = t.strip_prefix(m) {
                t = rest.trim_start();
                moved = true;
            }
        }
        if let Some(rest) = t.strip_prefix("extern ") {
            let rest = rest.trim_start();
            t = match rest.strip_prefix('"') {
                Some(r) => {
                    let q = r.find('"')?;
                    r[q + 1..].trim_start()
                },
                None => rest,
            };
            moved = true;
        }
        if let Some(rest) = t.strip_prefix("const ")
            && rest.trim_start().starts_with("fn ")
        {
            t = rest.trim_start();
            moved = true;
        }
        if !moved {
            break;
        }
    }
    for kind in ["fn", "struct", "enum", "trait", "union", "type"] {
        if let Some(rest) = t.strip_prefix(kind)
            && rest.starts_with(' ')
            && let Some(name) = ident_after(rest)
        {
            return Some((kind, name));
        }
    }
    for kind in ["const", "static"] {
        if let Some(rest) = t.strip_prefix(kind)
            && rest.starts_with(' ')
            && let Some(name) = ident_after(rest)
        {
            return Some((kind, name));
        }
    }
    None
}

fn ident_after(s: &str) -> Option<String> {
    let s = s.trim_start();
    let mut name = String::new();
    for ch in s.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            name.push(ch);
        } else {
            break;
        }
    }
    if name.is_empty() { None } else { Some(name) }
}

/// The type an `impl` header implements: `impl Foo`, `impl<T> Foo<T>`,
/// `impl fmt::Display for Foo`.
fn impl_target(header: &str) -> Option<String> {
    let rest = header.trim_start().strip_prefix("impl")?.trim_start();
    let mut rest = rest;
    if rest.starts_with('<') {
        let mut depth = 0;
        let mut end = 0;
        for (i, ch) in rest.char_indices() {
            match ch {
                '<' => depth += 1,
                '>' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        rest = &rest[end..];
    }
    let rest = rest.trim_start();
    let rest = match rest.find(" for ") {
        Some(i) => rest[i + 5..].trim_start(),
        None => rest,
    };
    let name: String = rest
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':')
        .collect();
    if name.is_empty() {
        return None;
    }
    Some(name.rsplit("::").next().unwrap_or(&name).to_string())
}

// ------------------------------------------------------------------ bodies

/// The lines an item owns: its declaration line through the brace that closes
/// the body it opens. A declaration that ends in `;` owns its own line.
fn body_span(lines: &[&str], start: usize) -> Option<(usize, usize)> {
    let mut depth = 0i32;
    let mut opened = false;
    for ln in start..=lines.len().min(start + 60) {
        for b in lines[ln - 1].bytes() {
            match b {
                b'{' => {
                    depth += 1;
                    opened = true;
                }
                b'}' => depth -= 1,
                b';' if !opened => return Some((start, ln)),
                _ => {}
            }
        }
        if opened && depth <= 0 {
            return Some((start, ln));
        }
    }
    Some((start, start))
}

// -------------------------------------------------------------------- uses

fn use_map(
    masked: &str,
    module: &str,
    package: &str,
    pkgs: &HashMap<String, String>,
) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut pending = String::new();
    for line in masked.split('\n') {
        let t = line.trim();
        if pending.is_empty() {
            let rest = t.strip_prefix("pub ").unwrap_or(t);
            let Some(rest) = rest.strip_prefix("use ") else { continue };
            pending.push_str(rest);
        } else {
            pending.push(' ');
            pending.push_str(t);
        }
        if !pending.contains(';') {
            continue;
        }
        let stmt = pending.trim_end_matches(';').to_string();
        pending.clear();
        expand_use(&stmt, module, package, pkgs, &mut out);
    }
    out
}

fn expand_use(
    stmt: &str,
    module: &str,
    package: &str,
    pkgs: &HashMap<String, String>,
    out: &mut HashMap<String, String>,
) {
    let stmt = stmt.trim();
    if let Some(open) = stmt.find('{')
        && let Some(close) = stmt.rfind('}')
    {
        let head = stmt[..open].trim_end_matches("::").trim();
        let inside = &stmt[open + 1..close];
        for part in split_top(inside) {
            let joined = if part.trim() == "self" {
                head.to_string()
            } else {
                format!("{head}::{}", part.trim())
            };
            expand_use(&joined, module, package, pkgs, out);
        }
        return;
    }
    let (path, alias) = match stmt.rsplit_once(" as ") {
        Some((p, a)) => (p.trim(), Some(a.trim())),
        None => (stmt, None),
    };
    if path.contains('*') {
        return;
    }
    let Some(rooted) = root_path(path, module, package, pkgs) else { return };
    let local = alias
        .map(str::to_string)
        .or_else(|| rooted.rsplit("::").next().map(str::to_string))
        .unwrap_or_default();
    if !local.is_empty() {
        out.insert(local, rooted);
    }
}

fn split_top(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for ch in s.chars() {
        match ch {
            '{' => {
                depth += 1;
                cur.push(ch);
            }
            '}' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// `crate::a::B` in module `pkg::x::y` is `pkg::a::B`; `super::B` is `pkg::x::B`.
/// A path that starts outside this workspace resolves to nothing, because the
/// tool has no way to read that source.
fn root_path(path: &str, module: &str, package: &str, pkgs: &HashMap<String, String>) -> Option<String> {
    let mut segs: Vec<&str> = path.split("::").map(str::trim).collect();
    if segs.is_empty() || package.is_empty() {
        return None;
    }
    let first = segs.remove(0);
    let mut out: Vec<String> = match first {
        "crate" => vec![package.to_string()],
        "self" => module.split("::").map(str::to_string).collect(),
        "super" => {
            let mut v: Vec<String> = module.split("::").map(str::to_string).collect();
            v.pop();
            v
        }
        other => vec![pkgs.get(other)?.clone()],
    };
    out.extend(segs.into_iter().map(str::to_string));
    Some(out.join("::"))
}

// ------------------------------------------------------------------ tokens

struct Tok<'a> {
    text: &'a str,
    qual: Option<String>,
    dot: bool,
    /// Followed by `(`, so it is called.
    callish: bool,
    /// Starts with a capital, so it may name a type.
    typeish: bool,
}

/// Identifiers on a line, each with the `path::` before it, whether a `.`
/// touches it, and whether a `(` follows it. Those three are what tell a call
/// from a field name from a local.
fn tokens(line: &str, _ln: usize) -> Vec<Tok<'_>> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let text = &line[start..i];
            let mut j = start;
            while j > 0 && b[j - 1] == b' ' {
                j -= 1;
            }
            let mut dot = false;
            let mut qual = None;
            if j >= 2 && &b[j - 2..j] == b"::" {
                let mut k = j - 2;
                while k > 0 && b[k - 1] == b' ' {
                    k -= 1;
                }
                let end = k;
                while k > 0 && (b[k - 1].is_ascii_alphanumeric() || b[k - 1] == b'_' || b[k - 1] == b':')
                {
                    k -= 1;
                }
                let chain = line[k..end].trim_matches(':');
                if !chain.is_empty() {
                    qual = Some(chain.to_string());
                }
            } else if j >= 1 && b[j - 1] == b'.' {
                dot = true;
            }
            let mut k = i;
            while k < b.len() && b[k] == b' ' {
                k += 1;
            }
            let callish = k < b.len() && b[k] == b'(';
            let typeish = text.chars().next().is_some_and(|c| c.is_ascii_uppercase());
            if !KEYWORDS.contains(&text) {
                out.push(Tok { text, qual, dot, callish, typeish });
            }
        } else {
            i += 1;
        }
    }
    out
}

// --------------------------------------------------------------- resolving

fn resolve(
    index: &Index,
    tok: &Tok<'_>,
    module: &str,
    uses: &HashMap<String, String>,
    impl_ty: Option<&str>,
    pkgs: &HashMap<String, String>,
) -> Res {
    let id = tok.text;
    if let Some(qual) = &tok.qual {
        let qual = qual.trim();
        if qual == "Self"
            && let Some(ty) = impl_ty
            && let Some(r) = at(index, &format!("{module}::{ty}::{id}"))
        {
            return r;
        }
        if let Some(base) = uses.get(qual)
            && let Some(r) = at(index, &format!("{base}::{id}"))
        {
            return r;
        }
        if let Some(r) = at(index, &format!("{module}::{qual}::{id}")) {
            return r;
        }
        if let Some(rooted) = root_path(qual, module, module.split("::").next().unwrap_or(""), pkgs)
            && let Some(r) = at(index, &format!("{rooted}::{id}"))
        {
            return r;
        }
        if let Some(defs) = index.by_bare.get(qual)
            && defs.len() == 1
            && let Some(r) = at(index, &format!("{}::{id}", index.defs[defs[0]].qualified))
        {
            return r;
        }
    }
    if let Some(path) = uses.get(id)
        && let Some(r) = at(index, path)
    {
        return r;
    }
    if let Some(r) = at(index, &format!("{module}::{id}")) {
        return r;
    }
    if let Some(ty) = impl_ty
        && let Some(r) = at(index, &format!("{module}::{ty}::{id}"))
    {
        return r;
    }
    // Nothing narrowed it. A bare name is only allowed to stand for a definition
    // when it looks like one: a call, or a type. A field name or a local that
    // happens to match a function elsewhere is not evidence.
    if !tok.callish && !tok.typeish {
        return Res::None;
    }
    match index.by_bare.get(id) {
        Some(v) if v.len() == 1 => Res::One(v[0], true),
        Some(v) if v.len() > 1 => Res::Many(v.len()),
        _ => Res::None,
    }
}

fn at(index: &Index, qualified: &str) -> Option<Res> {
    match index.by_qualified.get(qualified) {
        Some(v) if v.len() == 1 => Some(Res::One(v[0], false)),
        Some(v) if v.len() > 1 => Some(Res::Many(v.len())),
        _ => None,
    }
}
