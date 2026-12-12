//! Phase A source syntax: public AST, parser, source spans, and diagnostics.
//!
//! This module deliberately does not elaborate terms or construct theorems.
//! It accepts the surface grammar and returns syntax only.

use std::fmt;

pub const FORMAT_VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}

impl Span {
    fn point(start: usize, line: usize, column: usize) -> Span {
        Span { start, end: start, line, column }
    }

    fn to(self, end: usize) -> Span {
        Span { start: self.start, end, line: self.line, column: self.column }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.span.line, self.span.column, self.message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Module {
    pub version: u16,
    pub declarations: Vec<Declaration>,
}

impl Module {
    /// Serialize the syntax tree to its canonical versioned source form.
    ///
    /// This preserves source syntax, not source locations or proof validity.
    pub fn encode(&self) -> Result<String, Diagnostic> {
        if self.version != FORMAT_VERSION {
            return Err(Diagnostic {
                span: Span::point(0, 1, 1),
                message: format!(
                    "cannot encode source version {}; this build writes version {}",
                    self.version, FORMAT_VERSION
                ),
            });
        }
        let mut out = format!("burhan {}\n", self.version);
        for (index, declaration) in self.declarations.iter().enumerate() {
            if index > 0 {
                out.push('\n');
            }
            out.push_str(&encode_declaration(declaration)?);
            out.push('\n');
        }
        Ok(out)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeclarationKind {
    Theorem,
    Example,
    Definition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binder {
    pub names: Vec<String>,
    pub type_name: Option<String>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub kind: DeclarationKind,
    pub name: Option<String>,
    pub binders: Vec<Binder>,
    pub type_expr: Option<Term>,
    pub proof: Proof,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Term {
    NatLit(u128),
    Ident(String),
    Add(Box<Term>, Box<Term>),
    Mul(Box<Term>, Box<Term>),
    /// `a ^ b`. A power is a relation in the kernel - `Pow(a, b, c)` is
    /// `a ^ b = c` - so a `Pow` is only meaningful on one side of an `=`, and the
    /// prover refuses it anywhere else.
    Pow(Box<Term>, Box<Term>),
    /// `S(a)`, the successor. The kernel has no function symbol for it, so this
    /// is the only way a source file writes one.
    Succ(Box<Term>),
    Eq(Box<Term>, Box<Term>),
    Arrow(Box<Term>, Box<Term>),
    And(Box<Term>, Box<Term>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Proof {
    Term(Term),
    Tactics(Vec<Tactic>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tactic {
    Intro(Option<String>),
    Intros,
    Exact(Term),
    Apply(Term),
    Rfl,
    Constructor,
    Left,
    Right,
    Assumption,
    /// `auto`: hand the goal to the prover. The tactic itself proves nothing -
    /// `prove::check_source` reads this marker and searches - so a proof script
    /// that names it is a request, not a step.
    Auto,
}

#[derive(Clone, Copy, Debug)]
struct Cursor<'a> {
    text: &'a str,
    pos: usize,
    line: usize,
    column: usize,
}

impl<'a> Cursor<'a> {
    fn new(text: &'a str) -> Cursor<'a> {
        Cursor { text, pos: 0, line: 1, column: 1 }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    fn start(&self) -> Span {
        Span::point(self.pos, self.line, self.column)
    }

    fn advance(&mut self) {
        if let Some(c) = self.peek() {
            self.pos += c.len_utf8();
            if c == '\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
        }
    }

    fn skip_space(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn ident(&mut self) -> Result<(String, Span), Diagnostic> {
        self.skip_space();
        let start = self.start();
        let first = match self.peek() {
            Some(c) if c.is_alphabetic() || c == '_' => c,
            Some(_) => return Err(self.error("expected an identifier")),
            None => return Err(self.error("expected an identifier, found end of input")),
        };
        self.advance();
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || c == '_' || c == '\'' {
                self.advance();
            } else {
                break;
            }
        }
        let value = &self.text[start.start..self.pos];
        let _ = first;
        Ok((value.to_string(), start.to(self.pos)))
    }

    fn keyword(&mut self, word: &str) -> bool {
        self.skip_space();
        if self.text[self.pos..].starts_with(word) {
            let after = self.pos + word.len();
            let next = self.text[after..].chars().next();
            if next.is_none_or(|c| !c.is_alphanumeric() && c != '_') {
                let mut copy = *self;
                for _ in 0..word.chars().count() {
                    copy.advance();
                }
                *self = copy;
                return true;
            }
        }
        false
    }

    fn error(&self, message: impl Into<String>) -> Diagnostic {
        let text = message.into();
        Diagnostic { span: self.start(), message: text }
    }
}

pub fn parse(text: &str) -> Result<Module, Diagnostic> {
    let mut c = Cursor::new(text);
    c.skip_space();
    let header_start = c.start();
    let header_end = text[c.pos..].find('\n').map_or(text.len(), |offset| c.pos + offset);
    let header = text[c.pos..header_end].trim();
    let mut fields = header.split_whitespace();
    if fields.next() != Some("burhan") {
        return Err(Diagnostic {
            span: header_start.to(header_end),
            message: "expected version header `burhan 1`".into(),
        });
    }
    let version = fields
        .next()
        .and_then(|value| value.parse::<u16>().ok())
        .ok_or_else(|| Diagnostic {
            span: header_start.to(header_end),
            message: "source header needs a numeric format version".into(),
        })?;
    if fields.next().is_some() {
        return Err(Diagnostic {
            span: header_start.to(header_end),
            message: "unexpected content after source format version".into(),
        });
    }
    if version != FORMAT_VERSION {
        return Err(Diagnostic {
            span: header_start.to(header_end),
            message: format!(
                "unsupported source format version {}; this build supports {}",
                version, FORMAT_VERSION
            ),
        });
    }
    while c.pos < header_end {
        c.advance();
    }
    if c.peek() == Some('\n') {
        c.advance();
    }
    let mut declarations = Vec::new();
    while c.peek().is_some() {
        c.skip_space();
        if c.peek().is_none() {
            break;
        }
        declarations.push(parse_declaration(&mut c)?);
        c.skip_space();
    }
    Ok(Module { version, declarations })
}

fn encode_declaration(declaration: &Declaration) -> Result<String, Diagnostic> {
    let mut out = match (&declaration.kind, declaration.name.as_deref()) {
        (DeclarationKind::Theorem, Some(name)) => format!("theorem {name}"),
        (DeclarationKind::Example, None) => "example".to_string(),
        (DeclarationKind::Definition, Some(name)) => format!("def {name}"),
        (DeclarationKind::Example, Some(_)) => {
            return Err(Diagnostic {
                span: declaration.span,
                message: "an example cannot introduce a declaration name".into(),
            })
        }
        (_, None) => {
            return Err(Diagnostic {
                span: declaration.span,
                message: "a theorem or definition needs a declaration name".into(),
            })
        }
    };
    for binder in &declaration.binders {
        if binder.names.is_empty() {
            return Err(Diagnostic {
                span: binder.span,
                message: "a binder needs at least one name".into(),
            });
        }
        out.push_str(" (");
        out.push_str(&binder.names.join(" "));
        if let Some(type_name) = &binder.type_name {
            out.push_str(" : ");
            out.push_str(type_name);
        }
        out.push(')');
    }
    if let Some(type_expr) = &declaration.type_expr {
        out.push_str(" : ");
        out.push_str(&encode_term(type_expr));
    } else if declaration.kind != DeclarationKind::Definition {
        return Err(Diagnostic {
            span: declaration.span,
            message: "theorem and example declarations need a result type".into(),
        });
    }
    out.push_str(" := ");
    match &declaration.proof {
        Proof::Term(term) => out.push_str(&encode_term(term)),
        Proof::Tactics(tactics) => {
            if tactics.is_empty() {
                return Err(Diagnostic {
                    span: declaration.span,
                    message: "a tactic proof cannot be empty".into(),
                });
            }
            out.push_str("by\n");
            for tactic in tactics {
                out.push_str("  ");
                out.push_str(&encode_tactic(tactic));
                out.push('\n');
            }
            out.pop();
        }
    }
    Ok(out)
}

fn encode_term(term: &Term) -> String {
    match term {
        Term::NatLit(value) => value.to_string(),
        Term::Ident(name) => name.clone(),
        Term::Add(left, right) => format!("({} + {})", encode_term(left), encode_term(right)),
        Term::Mul(left, right) => format!("({} * {})", encode_term(left), encode_term(right)),
        Term::Pow(left, right) => format!("({} ^ {})", encode_term(left), encode_term(right)),
        Term::Succ(inner) => format!("S({})", encode_term(inner)),
        Term::Eq(left, right) => format!("({} = {})", encode_term(left), encode_term(right)),
        Term::Arrow(left, right) => format!("({} -> {})", encode_term(left), encode_term(right)),
        Term::And(left, right) => format!("({} /\\ {})", encode_term(left), encode_term(right)),
    }
}

fn encode_tactic(tactic: &Tactic) -> String {
    match tactic {
        Tactic::Intro(Some(name)) => format!("intro {name}"),
        Tactic::Intro(None) => "intro".into(),
        Tactic::Intros => "intros".into(),
        Tactic::Exact(term) => format!("exact {}", encode_term(term)),
        Tactic::Apply(term) => format!("apply {}", encode_term(term)),
        Tactic::Rfl => "rfl".into(),
        Tactic::Constructor => "constructor".into(),
        Tactic::Left => "left".into(),
        Tactic::Right => "right".into(),
        Tactic::Assumption => "assumption".into(),
        Tactic::Auto => "auto".into(),
    }
}

fn parse_declaration(c: &mut Cursor<'_>) -> Result<Declaration, Diagnostic> {
    let start = c.start();
    c.skip_space();
    let kind = if c.keyword("theorem") {
        DeclarationKind::Theorem
    } else if c.keyword("example") {
        DeclarationKind::Example
    } else if c.keyword("def") {
        DeclarationKind::Definition
    } else {
        return Err(c.error("expected `theorem`, `example`, or `def`"));
    };

    let name = if kind == DeclarationKind::Example {
        None
    } else {
        Some(c.ident()?.0)
    };

    let mut binders = Vec::new();
    c.skip_space();
    while c.peek() == Some('(') {
        binders.push(parse_binder(c)?);
        c.skip_space();
    }

    c.skip_space();
    let type_expr = if c.keyword(":") {
        Some(parse_term(c)?)
    } else if kind == DeclarationKind::Definition {
        None
    } else {
        return Err(c.error("theorem declarations need a result type after `:`"));
    };

    c.skip_space();
    if kind == DeclarationKind::Definition {
        if !c.keyword(":=") {
            return Err(c.error("expected `:=` in definition"));
        }
    } else if !c.keyword(":=") {
        return Err(c.error("expected `:=` in declaration"));
    }

    c.skip_space();
    let proof = if c.keyword("by") {
        c.skip_space();
        let tactics = parse_tactics(c)?;
        if tactics.is_empty() {
            return Err(c.error("a tactic proof needs at least one tactic"));
        }
        Proof::Tactics(tactics)
    } else {
        Proof::Term(parse_term(c)?)
    };

    let end = c.pos;
    Ok(Declaration { kind, name, binders, type_expr, proof, span: start.to(end) })
}

fn parse_binder(c: &mut Cursor<'_>) -> Result<Binder, Diagnostic> {
    c.skip_space();
    let start = c.start();
    if c.peek() != Some('(') {
        return Err(c.error("expected binder"));
    }
    c.advance();
    c.skip_space();
    let mut names = Vec::new();
    while let Some(ch) = c.peek() {
        if ch == ':' || ch == ')' {
            break;
        }
        names.push(c.ident()?.0);
        c.skip_space();
    }
    let type_name = if c.peek() == Some(':') {
        c.advance();
        c.skip_space();
        let (name, _) = c.ident()?;
        Some(name)
    } else {
        None
    };
    c.skip_space();
    if c.peek() != Some(')') {
        return Err(c.error("missing `)` after binder"));
    }
    c.advance();
    Ok(Binder { names, type_name, span: start.to(c.pos) })
}

fn parse_term(c: &mut Cursor<'_>) -> Result<Term, Diagnostic> {
    c.skip_space();
    parse_arrow(c)
}

fn parse_arrow(c: &mut Cursor<'_>) -> Result<Term, Diagnostic> {
    let left = parse_and(c)?;
    c.skip_space();
    if c.peek() == Some('-') && c.text[c.pos..].starts_with("->") {
        c.advance();
        c.advance();
        let right = parse_arrow(c)?;
        return Ok(Term::Arrow(Box::new(left), Box::new(right)));
    }
    Ok(left)
}

fn parse_and(c: &mut Cursor<'_>) -> Result<Term, Diagnostic> {
    let left = parse_eq(c)?;
    c.skip_space();
    if c.text[c.pos..].starts_with("/\\") {
        c.advance();
        c.advance();
        let right = parse_and(c)?;
        return Ok(Term::And(Box::new(left), Box::new(right)));
    }
    Ok(left)
}

fn parse_eq(c: &mut Cursor<'_>) -> Result<Term, Diagnostic> {
    let left = parse_sum(c)?;
    c.skip_space();
    if c.peek() == Some('=') {
        c.advance();
        let right = parse_sum(c)?;
        return Ok(Term::Eq(Box::new(left), Box::new(right)));
    }
    Ok(left)
}

fn parse_sum(c: &mut Cursor<'_>) -> Result<Term, Diagnostic> {
    let mut left = parse_product(c)?;
    loop {
        c.skip_space();
        if c.peek() == Some('+') {
            c.advance();
            left = Term::Add(Box::new(left), Box::new(parse_product(c)?));
        } else {
            break;
        }
    }
    Ok(left)
}

fn parse_product(c: &mut Cursor<'_>) -> Result<Term, Diagnostic> {
    let mut left = parse_power(c)?;
    loop {
        c.skip_space();
        if c.peek() == Some('*') {
            c.advance();
            left = Term::Mul(Box::new(left), Box::new(parse_power(c)?));
        } else {
            break;
        }
    }
    Ok(left)
}

/// `a ^ b`, right associative, tighter than `*`.
fn parse_power(c: &mut Cursor<'_>) -> Result<Term, Diagnostic> {
    let base = parse_atom(c)?;
    c.skip_space();
    if c.peek() == Some('^') {
        c.advance();
        let exponent = parse_power(c)?;
        return Ok(Term::Pow(Box::new(base), Box::new(exponent)));
    }
    Ok(base)
}

fn parse_atom(c: &mut Cursor<'_>) -> Result<Term, Diagnostic> {
    c.skip_space();
    match c.peek() {
        Some('(') => {
            c.advance();
            let term = parse_term(c)?;
            c.skip_space();
            if c.peek() != Some(')') {
                return Err(c.error("missing `)`"));
            }
            c.advance();
            Ok(term)
        }
        Some(ch) if ch.is_ascii_digit() => {
            let start = c.pos;
            while let Some(ch) = c.peek() {
                if !ch.is_ascii_digit() { break }
                c.advance();
            }
            let text = &c.text[start..c.pos];
            let value = text.parse::<u128>()
                .map_err(|_| c.error("numeral is larger than u128"))?;
            Ok(Term::NatLit(value))
        }
        Some(_) => {
            let (name, _) = c.ident()?;
            // `S(...)` is the successor; any other name is a variable.
            if name == "S" && c.peek() == Some('(') {
                c.advance();
                let inner = parse_term(c)?;
                c.skip_space();
                if c.peek() != Some(')') {
                    return Err(c.error("missing `)` after `S(`"));
                }
                c.advance();
                return Ok(Term::Succ(Box::new(inner)));
            }
            Ok(Term::Ident(name))
        }
        None => Err(c.error("expected a term")),
    }
}

fn parse_tactics(c: &mut Cursor<'_>) -> Result<Vec<Tactic>, Diagnostic> {
    let mut tactics = Vec::new();
    c.skip_space();
    while c.peek().is_some() {
        if c.peek() == Some(')') {
            break;
        }
        if c.column == 1
            && (c.text[c.pos..].starts_with("theorem ")
                || c.text[c.pos..].starts_with("example ")
                || c.text[c.pos..].starts_with("def ")) {
            break;
        }
        let line_start = c.line;
        let (name, _) = c.ident()?;
        match name.as_str() {
            "intro" => {
                c.skip_space();
                let intro = if c.line == line_start && c.peek().is_some() && c.peek() != Some('\n') {
                    if let Some(ch) = c.peek() {
                        if ch != ')' { Some(c.ident()?.0) } else { None }
                    } else { None }
                } else { None };
                tactics.push(Tactic::Intro(intro));
            }
            "intros" => tactics.push(Tactic::Intros),
            "exact" => tactics.push(Tactic::Exact(parse_term(c)?)),
            "apply" => tactics.push(Tactic::Apply(parse_term(c)?)),
            "rfl" => tactics.push(Tactic::Rfl),
            "constructor" => tactics.push(Tactic::Constructor),
            "left" => tactics.push(Tactic::Left),
            "right" => tactics.push(Tactic::Right),
            "assumption" => tactics.push(Tactic::Assumption),
            "auto" => tactics.push(Tactic::Auto),
            other => return Err(c.error(format!("unknown tactic `{other}`"))),
        }
        c.skip_space();
        if c.peek() == Some('\n') {
            c.advance();
        }
    }
    Ok(tactics)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_theorem_ast() {
        let source = "burhan 1\ntheorem add_comm (a b : Nat) : a + b = b + a := by\n  intro h\n  exact h";
        let module = parse(source).expect("source parses");
        assert_eq!(module.version, FORMAT_VERSION);
        assert_eq!(module.declarations.len(), 1);
        let decl = &module.declarations[0];
        assert_eq!(decl.kind, DeclarationKind::Theorem);
        assert_eq!(decl.name.as_deref(), Some("add_comm"));
        assert_eq!(decl.binders.len(), 1);
        assert_eq!(decl.binders[0].names, vec!["a", "b"]);
        assert_eq!(decl.binders[0].type_name.as_deref(), Some("Nat"));
        match &decl.proof {
            Proof::Tactics(tactics) => {
                assert_eq!(tactics, &vec![Tactic::Intro(Some("h".into())), Tactic::Exact(Term::Ident("h".into()))]);
            }
            other => panic!("expected tactics, got {:?}", other),
        }
    }

    #[test]
    fn parses_definition_and_example() {
        let source = "burhan 1\ndef double (n : Nat) : Nat := n + n\n\
example (p q : Prop) : p /\\ q -> q /\\ p := by\n  intro h\n  exact h";
        let module = parse(source).expect("source parses");
        assert_eq!(module.declarations.len(), 2);
        assert_eq!(module.declarations[0].kind, DeclarationKind::Definition);
        assert_eq!(module.declarations[0].name.as_deref(), Some("double"));
        assert_eq!(module.declarations[1].kind, DeclarationKind::Example);
        assert!(module.declarations[1].name.is_none());
    }

    #[test]
    fn reports_missing_declaration_type() {
        let diagnostic = parse("burhan 1\ntheorem bad : Nat :=").expect_err("missing body is rejected");
        assert!(diagnostic.message.contains("result type") || diagnostic.message.contains("term"));
    }

    #[test]
    fn reports_unclosed_binder() {
        let diagnostic = parse("burhan 1\ntheorem bad (x : Nat : x = x := rfl")
            .expect_err("unclosed binder is rejected");
        assert!(diagnostic.message.contains(")"));
        assert_eq!(diagnostic.span.line, 2);
        assert!(diagnostic.span.column > 1);
    }

    #[test]
    fn canonical_source_encoding_is_versioned_and_stable() {
        let module = parse(
            "burhan 1\n\
             theorem identity (p : Prop) : p -> p := by\n\
               intro h\n\
               exact h\n\
             def double (n : Nat) : Nat := n + n",
        )
        .expect("source parses");

        let encoded = module.encode().expect("module encodes");
        assert!(encoded.starts_with("burhan 1\n"));
        let reparsed = parse(&encoded).expect("canonical source parses");
        assert_eq!(reparsed.encode().expect("re-encode"), encoded);
    }

    #[test]
    fn rejects_unsupported_source_versions() {
        let error = parse("burhan 2\n").expect_err("unknown source version refused");
        assert!(error.message.contains("unsupported source format version 2"));
    }

    #[test]
    fn rejects_empty_tactic_proof() {
        let error = parse("burhan 1\ntheorem unfinished : 1 = 1 := by\n")
            .expect_err("empty proof is not a source declaration");
        assert!(error.message.contains("needs at least one tactic"));
    }
}
