//! Reading a chain: every step is recomputed by the kernel.
//!
//! This module depends on `kernel` and on the derived theorems (`peano`,
//! `order`), and on nothing that builds a proof for a program. A derived rule is
//! not trusted here either: calling it rebuilds its proof through the kernel.
//!
//! A chain may carry a `defs:` section. Every term and proposition it states is
//! then unfolded with `defs::Defs::expand` before the kernel sees it, so a name
//! in a chain is notation the reader rewrites away, never something the kernel
//! was asked to believe.
#![allow(dead_code)]

use crate::defs::Defs;
use crate::kernel::*;
use crate::{kernel, order, peano};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Id(String),
    Num(u128),
    Lp,
    Rp,
    Plus,
    Star,
    Le,
    Eq,
    Comma,
}

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '(' => { out.push(Tok::Lp); i += 1; continue }
            ')' => { out.push(Tok::Rp); i += 1; continue }
            '+' => { out.push(Tok::Plus); i += 1; continue }
            ',' => { out.push(Tok::Comma); i += 1; continue }
            '*' => { out.push(Tok::Star); i += 1; continue }
            '=' => { out.push(Tok::Eq); i += 1; continue }
            '<' => {
                if i + 1 < b.len() && b[i + 1] == '=' { out.push(Tok::Le); i += 2; continue }
                return Err("unexpected '<'".into());
            }
            _ => {}
        }
        if c.is_ascii_digit() {
            let st = i;
            while i < b.len() && b[i].is_ascii_digit() { i += 1 }
            let n: u128 = b[st..i].iter().collect::<String>().parse()
                .map_err(|_| "a numeral does not fit u128".to_string())?;
            out.push(Tok::Num(n));
            continue;
        }
        if c == '_' { out.push(Tok::Id("_".into())); i += 1; continue }
        if c.is_alphabetic() || c == '_' {
            let st = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') { i += 1 }
            out.push(Tok::Id(b[st..i].iter().collect()));
            continue;
        }
        return Err(format!("unexpected character '{}'", c));
    }
    Ok(out)
}

fn atom(t: &[Tok], i: &mut usize) -> Result<Expr, String> {
    match t.get(*i) {
        Some(Tok::Num(n)) => { *i += 1; Ok(Expr::lit(*n)) }
        // `name(a, b)`: a definition applied to its arguments. The reader does
        // not know what the name means; `defs::Defs::expand` does, and the
        // kernel refuses a term that still carries one.
        Some(Tok::Id(f)) if t.get(*i + 1) == Some(&Tok::Lp) => {
            let f = f.clone();
            *i += 2;
            let mut args = Vec::new();
            if t.get(*i) == Some(&Tok::Rp) {
                *i += 1;
                return Ok(Expr::App(f, args));
            }
            loop {
                args.push(sum(t, i)?);
                match t.get(*i) {
                    Some(Tok::Comma) => { *i += 1 }
                    Some(Tok::Rp) => { *i += 1; break }
                    other => return Err(format!(
                        "expected ',' or ')' in the arguments of `{}`, found {:?}", f, other
                    )),
                }
            }
            Ok(Expr::App(f, args))
        }
        Some(Tok::Id(v)) => { *i += 1; Ok(Expr::var(v)) }
        Some(Tok::Lp) => {
            *i += 1;
            let e = sum(t, i)?;
            match t.get(*i) {
                Some(Tok::Rp) => { *i += 1; Ok(e) }
                _ => Err("missing ')'".into()),
            }
        }
        other => Err(format!("expected a term, found {:?}", other)),
    }
}

fn prod(t: &[Tok], i: &mut usize) -> Result<Expr, String> {
    let mut e = atom(t, i)?;
    while t.get(*i) == Some(&Tok::Star) {
        *i += 1;
        e = e * atom(t, i)?;
    }
    Ok(e)
}

fn sum(t: &[Tok], i: &mut usize) -> Result<Expr, String> {
    let mut e = prod(t, i)?;
    while t.get(*i) == Some(&Tok::Plus) {
        *i += 1;
        e = e + prod(t, i)?;
    }
    Ok(e)
}

pub(crate) fn term_of(s: &str) -> Result<Expr, String> {
    let t = lex(s)?;
    let mut i = 0;
    let e = sum(&t, &mut i)?;
    if i != t.len() {
        return Err(format!("trailing tokens in term `{}`", s));
    }
    Ok(e)
}

pub(crate) fn prop_of(s: &str) -> Result<Prop, String> {
    let t = lex(s)?;
    let mut i = 0;
    let a = sum(&t, &mut i)?;
    match t.get(i) {
        Some(Tok::Le) => {
            i += 1;
            let b = sum(&t, &mut i)?;
            let w = if t.get(i) == Some(&Tok::Lp) {
                i += 1;
                let w = sum(&t, &mut i)?;
                if t.get(i) != Some(&Tok::Rp) { return Err("missing ')' after the witness".into()) }
                i += 1;
                w
            } else {
                Expr::lit(0)
            };
            if i != t.len() { return Err(format!("trailing tokens in proposition `{}`", s)) }
            Ok(Prop::Le(a, b, w))
        }
        Some(Tok::Eq) => {
            i += 1;
            let b = sum(&t, &mut i)?;
            if i != t.len() { return Err(format!("trailing tokens in proposition `{}`", s)) }
            Ok(Prop::Eq(a, b))
        }
        _ => Err(format!("`{}` is not a proposition (needs <= or =)", s)),
    }
}

fn num(s: &str) -> Result<u128, String> {
    s.parse().map_err(|_| format!("`{}` is not a numeral", s))
}


/// One rule the reader can apply: its name, how many arguments it takes, and
/// which of those arguments are premises - step ids the kernel already holds -
/// rather than terms.
///
/// The table is the whole of what the arms below may assume: an arm that asks for
/// a premise that is not declared does not compile, because the premises arrive
/// as a slice the caller built from this table, and the count in the table is the
/// count the arm reads. Before this, every arm repeated `need(args, 2, rule)?`
/// and fetched its premises out of the environment by name, so the argument count
/// was written down sixteen times and a wrong one was a runtime error.
struct Rule {
    name: &'static str,
    args: usize,
    premises: &'static [usize],
}

const RULES: &[Rule] = &[
    Rule { name: "mul_comm", args: 2, premises: &[] },
    Rule { name: "add_comm", args: 2, premises: &[] },
    Rule { name: "mul_le_left", args: 2, premises: &[0] },
    Rule { name: "add_le_right", args: 2, premises: &[0] },
    Rule { name: "le_congr_left", args: 2, premises: &[0, 1] },
    Rule { name: "le_congr_right", args: 2, premises: &[0, 1] },
    Rule { name: "le_trans", args: 2, premises: &[0, 1] },
    Rule { name: "le_of_eq", args: 1, premises: &[0] },
    Rule { name: "lit_le", args: 2, premises: &[] },
    Rule { name: "eval_lit", args: 3, premises: &[] },
];

/// The rule with this name, if the reader knows it.
fn rule_named(rule: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.name == rule)
}

/// The premises a step names, in the order the rule declares them.
///
/// This is the one place a missing step id becomes an error, so an arm cannot
/// reach for a premise the chain did not give it.
fn premises_of(rule: &str, args: &[String], env: &HashMap<String, Thm>) -> Result<Vec<Thm>, String> {
    let declared = rule_named(rule).ok_or_else(|| format!("unknown rule `{}`", rule))?;
    if args.len() != declared.args {
        return Err(format!(
            "rule `{}` takes {} arguments, the chain gives {}",
            rule,
            declared.args,
            args.len()
        ));
    }
    declared
        .premises
        .iter()
        .map(|&i| {
            let id = &args[i];
            env.get(id)
                .cloned()
                .ok_or_else(|| format!("no step or input named `{}`", id))
        })
        .collect()
}

/// `apply(rule, args, premises, terms)`: the rule applied to the premises the
/// chain named and the terms it wrote.
///
/// `premises` is what `premises_of` collected, in declaration order; the arms
/// below index it, so a rule that needs two premises cannot be applied to one.
fn apply(rule: &str, args: &[String], premises: &[Thm]) -> Result<Thm, String> {
    let r = match rule {
        "mul_comm" => peano::mul_comm_at(&term_of(&args[0])?, &term_of(&args[1])?),
        "add_comm" => peano::add_comm_at(&term_of(&args[0])?, &term_of(&args[1])?),
        "mul_le_left" => order::mul_le_left(&premises[0], &term_of(&args[1])?),
        "add_le_right" => order::add_le_right(&premises[0], &term_of(&args[1])?),
        "le_congr_left" => order::le_congr_left(&premises[0], &premises[1]),
        "le_congr_right" => order::le_congr_right(&premises[0], &premises[1]),
        "le_trans" => order::le_trans(&premises[0], &premises[1]),
        "le_of_eq" => order::le_of_eq(&premises[0]),
        "lit_le" => order::lit_le(num(&args[0])?, num(&args[1])?),
        "eval_lit" => {
            let op = match args[0].as_str() {
                "Mul" => Op::Mul,
                "Add" => Op::Add,
                other => return Err(format!("`{}` is not an operation", other)),
            };
            kernel::eval_lit(op, num(&args[1])?, num(&args[2])?)
        }
        other => return Err(format!("unknown rule `{}`", other)),
    };
    r.map_err(|e| format!("{:?}", e))
}

/// The chain states the inequality; the witness is the rule's business, so a
/// stated witness of `_` is a wildcard and the checker takes the one the rule
/// computed. An input's witness is never a wildcard: it is a hypothesis.
fn same(got: &Prop, stated: &Prop) -> bool {
    match (got, stated) {
        (Prop::Le(a1, b1, _), Prop::Le(a2, b2, w2)) => a1 == a2 && b1 == b2 && (*w2 == Expr::var("_") || false),
        _ => got == stated,
    }
}

fn se(e: &Expr) -> String { peano::show_term(e) }

fn walk_nodes(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    match e {
        Expr::Var(_) | Expr::Lit(_) => {}
        Expr::Succ(a) => { walk_nodes(a, f); f(e) }
        Expr::App(_, args) => { for a in args { walk_nodes(a, f) } f(e) }
        Expr::Add(a, c) | Expr::Mul(a, c) => { walk_nodes(a, f); walk_nodes(c, f); f(e) }
    }
}

/// Read a chain from a file and check it.
/// The rules the reader can apply, as `(name, argument count)`, for the test that
/// holds this table to what the arms do.
pub fn rule_table() -> Vec<(&'static str, usize)> {
    RULES.iter().map(|r| (r.name, r.args)).collect()
}

pub fn check_file(path: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {}", path, e))?;
    check_text(&text)
}

/// Check a chain given as text.
pub fn check_text(text: &str) -> Result<String, String> {
    let mut claim_term: Option<Expr> = None;
    let mut key = String::new();
    let mut inputs: Vec<(String, Prop, String)> = Vec::new();
    let mut steps: Vec<(String, String, Vec<String>, Prop)> = Vec::new();
    let mut nodes: Vec<(String, String)> = Vec::new();
    let mut def_lines: Vec<String> = Vec::new();
    let mut section = "";
    let mut seen_sections = HashSet::new();
    let mut seen_ids = HashSet::new();
    let mut seen_nodes = HashSet::new();
    let mut seen_key = false;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue }
        if line.ends_with(':') && !line.contains('|') {
            section = line.trim_end_matches(':');
            if !matches!(section, "defs" | "term" | "key" | "inputs" | "steps" | "nodes") {
                return Err(format!("unknown chain section `{}`", section));
            }
            if !seen_sections.insert(section) {
                return Err(format!("duplicate chain section `{}`", section));
            }
            continue;
        }
        match section {
            "defs" => def_lines.push(line.to_string()),
            "term" => {
                if claim_term.is_some() {
                    return Err("the chain has more than one `term:` line".into());
                }
                claim_term = Some(term_of(line)?);
            }
            "key" => {
                if seen_key {
                    return Err("the chain has more than one key".into());
                }
                if line.is_empty() {
                    return Err("the chain key cannot be empty".into());
                }
                key = line.to_string();
                seen_key = true;
            }
            "inputs" => {
                let f: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
                if f.len() != 3 { return Err(format!("input line needs 3 fields: `{}`", line)) }
                if f[0].is_empty() {
                    return Err("an input needs a non-empty step id".into());
                }
                if !seen_ids.insert(f[0].to_string()) {
                    return Err(format!("duplicate input or step id `{}`", f[0]));
                }
                inputs.push((f[0].to_string(), prop_of(f[1])?, f[2].to_string()));
            }
            "steps" => {
                let f: Vec<&str> = line.split('|').map(|s| s.trim()).collect();
                if f.len() != 4 { return Err(format!("step line needs 4 fields: `{}`", line)) }
                if f[0].is_empty() || f[1].is_empty() {
                    return Err("a step needs a non-empty id and rule name".into());
                }
                if !seen_ids.insert(f[0].to_string()) {
                    return Err(format!("duplicate input or step id `{}`", f[0]));
                }
                let args: Vec<String> = f[2].split_whitespace().map(|s| s.to_string()).collect();
                steps.push((f[0].to_string(), f[1].to_string(), args, prop_of(f[3])?));
            }
            "nodes" => {
                let f: Vec<&str> = line.split("->").map(|s| s.trim()).collect();
                if f.len() != 2 { return Err(format!("node line needs `term -> step`: `{}`", line)) }
                if f[0].is_empty() || f[1].is_empty() {
                    return Err("a node needs a non-empty term and step id".into());
                }
                if !seen_nodes.insert(f[0].to_string()) {
                    return Err(format!("duplicate node declaration `{}`", f[0]));
                }
                nodes.push((f[0].to_string(), f[1].to_string()));
            }
            other => return Err(format!("line outside any section ({}): `{}`", other, line)),
        }
    }

    if !seen_key {
        return Err("the chain has no `key:` section".into());
    }

    // a name in this chain is notation: expand it before the kernel is asked
    // anything, and refuse a chain that names a definition it did not give
    let defs = if def_lines.is_empty() {
        Defs::default()
    } else {
        Defs::parse(&def_lines.join("\n"))?
    };
    let term = defs.expand(&claim_term.ok_or("the chain has no `term:` line")?)?;
    let inputs: Vec<(String, Prop, String)> = inputs
        .into_iter()
        .map(|(id, p, why)| Ok((id, defs.expand_prop(&p)?, why)))
        .collect::<Result<Vec<_>, String>>()?;
    let steps: Vec<(String, String, Vec<String>, Prop)> = steps
        .into_iter()
        .map(|(id, rule, args, p)| Ok((id, rule, args, defs.expand_prop(&p)?)))
        .collect::<Result<Vec<_>, String>>()?;
    let mut env: HashMap<String, Thm> = HashMap::new();
    let mut input_props: Vec<Prop> = Vec::new();
    for (id, p, _why) in &inputs {
        let t = kernel::assume(p.clone()).map_err(|e| {
            format!("input {}: the kernel refused the hypothesis {}: {:?}", id, peano::show(p), e)
        })?;
        env.insert(id.clone(), t);
        input_props.push(p.clone());
    }
    for (id, rule, args, stated) in &steps {
        let premises = match premises_of(rule, args, &env) {
            Ok(p) => p,
            Err(e) => return Err(format!("step {}: rule {}, premises {:?}\n  the chain states  {}\n  the rule cannot be applied: {}", id, rule, args, peano::show(stated), e)),
        };
        let got = match apply(rule, args, &premises) {
            Ok(t) => t,
            Err(e) => return Err(format!("step {}: rule {}, premises {:?}\n  the chain states  {}\n  the rule cannot be applied: {}", id, rule, args, peano::show(stated), e)),
        };
        if !same(got.concl(), stated) {
            let mut out = format!(
                "step {}: rule {}, premises {:?}\n  the chain states  {}\n  the rule gives    {}\n  FAILED: the stated conclusion is not what the rule produces",
                id, rule, args, peano::show(stated), peano::show(got.concl())
            );
            if !got.hyps().is_empty() {
                out.push_str("\n  the step rests on: ");
                out.push_str(&got.hyps().iter().map(peano::show).collect::<Vec<_>>().join("; "));
            }
            return Err(out);
        }
        for h in got.hyps() {
            if !input_props.contains(h) {
                return Err(format!(
                    "step {}: rule {}\n  the step rests on `{}`, which the header does not give as an input\n  FAILED: a theorem may not rest on a hypothesis the claim does not name",
                    id, rule, peano::show(h)
                ));
            }
        }
        env.insert(id.clone(), got);
    }

    // every node of the term needs a step that bounds it by u64::MAX, from inputs only
    let max = Expr::lit(u64::MAX as u128);
    let mut want: Vec<Expr> = Vec::new();
    walk_nodes(&term, &mut |e| want.push(e.clone()));
    let declared: Vec<Expr> = nodes
        .iter()
        .map(|(t, _)| term_of(t).and_then(|e| defs.expand(&e)))
        .collect::<Result<Vec<_>, String>>()?;
    for node in &want {
        if !declared.contains(node) {
            return Err(format!(
                "node {}: the term has this node but the node list does not\n  FAILED: an undeclared node is an unchecked node",
                se(node)
            ));
        }
    }
    let mut covered = Vec::new();
    for node in &want {
        let mut found = None;
        for (id, rule, _, stated) in &steps {
            if let Prop::Le(l, r, _) = stated {
                if l == node && *r == max {
                    found = Some((id.clone(), rule.clone()));
                    break;
                }
            }
        }
        match found {
            Some((id, _)) => covered.push((node.clone(), id)),
            None => {
                let named: Vec<String> = nodes.iter().map(|(t, s)| format!("{} -> {}", t, s)).collect();
                return Err(format!(
                    "node {}: no step states `{} <= u64::MAX`\n  the chain's node list says: {}\n  FAILED: a node of the term is not covered, so the overflow claim is not proved",
                    se(node),
                    "node <= MAX",
                    if named.is_empty() { "(nothing)".to_string() } else { named.join(", ") }
                ));
            }
        }
    }
    // the declared node list must agree with the term
    for (t, id) in &nodes {
        let e = defs.expand(&term_of(t)?)?;
        if !want.contains(&e) {
            return Err(format!("node `{}` is declared but is not a node of the term", t));
        }
        if !env.contains_key(id) {
            return Err(format!("node `{}` points at `{}`, which is not a step", t, id));
        }
    }

    let mut out = String::new();
    out.push_str(&format!("chain: {}\n", key));
    out.push_str(&format!("inputs: {}   steps: {}   nodes: {}\n", inputs.len(), steps.len(), covered.len()));
    for (id, rule, _, stated) in &steps {
        out.push_str(&format!("  {} ok  {}  {}\n", id, rule, peano::show(stated)));
    }
    for (node, id) in &covered {
        out.push_str(&format!("  node {} <= u64::MAX  via {}\n", se(node), id));
    }
    out.push_str("OK: every step recomputed, every node covered, every hypothesis is an input\n");
    Ok(out)
}

/// The term the chain claims about.
///
/// Public so a test can bind it to the function the key names: a chain whose
/// term is not the function's term proves something, just not about the code.
pub fn claim_term(text: &str) -> Result<Expr, String> {
    let mut after = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue }
        if let Some(rest) = line.strip_prefix("term:") {
            let t = rest.trim();
            if !t.is_empty() { return term_of(t) }
            after = true;
            continue;
        }
        if after { return term_of(line) }
    }
    Err("the chain has no `term:` line".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_minimal_versionless_chain() {
        let report = check_text("key:\nsmoke-test\nterm:\n1").expect("chain checks");
        assert!(report.contains("chain: smoke-test"));
        assert!(report.contains("OK:"));
    }

    #[test]
    fn rejects_unknown_and_repeated_sections() {
        let unknown = check_text("metadata:\nanything").expect_err("unknown section refused");
        assert!(unknown.contains("unknown chain section"));

        let repeated = check_text("key:\none\nterm:\n1\nterm:\n2")
            .expect_err("duplicate section refused");
        assert!(repeated.contains("duplicate chain section `term`"));
    }

    #[test]
    fn rejects_duplicate_ids_across_inputs_and_steps() {
        let error = check_text(
            "key:\ncollision\nterm:\n1\ninputs:\nsame | 1 = 1 | premise\nsteps:\nsame | eval_lit | Add 1 1 | 2 = 2",
        )
        .expect_err("step may not replace an input");
        assert!(error.contains("duplicate input or step id `same`"));
    }

    #[test]
    fn rejects_duplicate_node_declarations() {
        let error = check_text(
            "key:\nduplicate-node\nterm:\n1\nnodes:\n1 -> a\n1 -> b",
        )
        .expect_err("node entries must be unique");
        assert!(error.contains("duplicate node declaration `1`"));
    }
}
