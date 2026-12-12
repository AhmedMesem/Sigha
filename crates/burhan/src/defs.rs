//! Definitions: notation, not truth.
//!
//! A definition names a term. `double | x | x + x` says that wherever
//! `double(a)` is written, the term meant is `a + a`. It adds no axiom: the
//! kernel has no rule for `Expr::App`, and `mk` refuses a theorem that still
//! mentions one, so a name cannot reach a proof. `expand` rewrites every
//! application to the body it names, and what the kernel then checks is the
//! expansion. `peano::TRUSTED` does not grow.
//!
//! Nothing in this module is trusted. The table is data, `expand` is total
//! because `parse` refuses everything that could make it partial (a duplicate
//! name, an arity it cannot match, a free variable that is not a parameter, a
//! name that mentions itself, a cycle between two names), and the one check
//! that a name never reaches a theorem is the kernel's own, in `mk`.
//!
//! What is deliberately missing: recursion. A recursive body would make
//! `f(a) = body[x := a]` an equation mentioning `f` on the right, which is not
//! something the kernel can unfold and re-check, so `parse` refuses a body that
//! mentions its own name instead of accepting a definition it cannot unfold.

use crate::chain;
use crate::kernel::{self, Expr, Prop};

/// One definition: a name, its parameters, and the term it stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Def {
    pub name: String,
    pub params: Vec<String>,
    pub body: Expr,
}

/// A checked table of definitions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Defs {
    defs: Vec<Def>,
}

impl Defs {
    /// Read a definition file. One definition per line,
    /// `name | parameters | body`, with `#` comments and blank lines ignored.
    /// An optional `defs:` header line is accepted so the format can also sit
    /// in a chain.
    pub fn parse(text: &str) -> Result<Defs, String> {
        let mut defs: Vec<Def> = Vec::new();
        for (i, raw) in text.lines().enumerate() {
            let at = i + 1;
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') || line == "defs:" {
                continue;
            }
            let f: Vec<&str> = line.split('|').map(str::trim).collect();
            if f.len() != 3 {
                return Err(format!(
                    "line {}: a definition is `name | parameters | body`, found `{}`",
                    at, line
                ));
            }
            let name = f[0];
            if !is_name(name) {
                return Err(format!("line {}: `{}` is not a definition name", at, name));
            }
            if defs.iter().any(|d| d.name == name) {
                return Err(format!("line {}: `{}` is defined twice", at, name));
            }
            let params: Vec<String> = f[1].split_whitespace().map(str::to_string).collect();
            if params.is_empty() {
                return Err(format!("line {}: `{}` has no parameters", at, name));
            }
            for (k, p) in params.iter().enumerate() {
                if !is_name(p) {
                    return Err(format!(
                        "line {}: `{}` has `{}` as a parameter, which is not a name",
                        at, name, p
                    ));
                }
                if params[..k].contains(p) {
                    return Err(format!("line {}: `{}` lists `{}` twice", at, name, p));
                }
            }
            let body = chain::term_of(f[2]).map_err(|e| format!("line {}: {}", at, e))?;
            if let Some(v) = free_outside(&body, &params) {
                return Err(format!(
                    "line {}: the body of `{}` mentions `{}`, which is not one of its parameters",
                    at, name, v
                ));
            }
            if let Some(v) = called(&body).into_iter().find(|c| c == name) {
                return Err(format!(
                    "line {}: `{}` mentions itself: `{}` is recursion, which this reader does not unfold",
                    at, name, v
                ));
            }
            defs.push(Def { name: name.to_string(), params, body });
        }
        if defs.is_empty() {
            return Err("no definitions".into());
        }
        let table = Defs { defs };
        table.check_acyclic()?;
        Ok(table)
    }

    /// Read a definition file from disk.
    pub fn read(path: &str) -> Result<Defs, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))?;
        Defs::parse(&text)
    }

    pub fn get(&self, name: &str) -> Option<&Def> {
        self.defs.iter().find(|d| d.name == name)
    }

    pub fn names(&self) -> Vec<&str> {
        self.defs.iter().map(|d| d.name.as_str()).collect()
    }

    /// Every name must expand to a body without names, so the call graph has to
    /// be acyclic. `f | x | g(x)` and `g | x | f(x)` is refused here, not at
    /// expansion time where it would only show up as a stack overflow.
    fn check_acyclic(&self) -> Result<(), String> {
        // 0 = unvisited, 1 = on the path, 2 = done
        let mut mark: Vec<u8> = vec![0; self.defs.len()];
        fn visit(t: &Defs, i: usize, mark: &mut Vec<u8>, path: &mut Vec<String>) -> Result<(), String> {
            match mark[i] {
                2 => return Ok(()),
                1 => {
                    path.push(t.defs[i].name.clone());
                    return Err(format!(
                        "these definitions call each other in a circle: {}",
                        path.join(" -> ")
                    ));
                }
                _ => {}
            }
            mark[i] = 1;
            path.push(t.defs[i].name.clone());
            for c in called(&t.defs[i].body) {
                if let Some(j) = t.defs.iter().position(|d| d.name == c) {
                    visit(t, j, mark, path)?;
                }
            }
            path.pop();
            mark[i] = 2;
            Ok(())
        }
        for i in 0..self.defs.len() {
            let mut path = Vec::new();
            visit(self, i, &mut mark, &mut path)?;
        }
        Ok(())
    }

    /// Rewrite every application to the body it names.
    ///
    /// Total for a table `parse` accepted: a name is defined, the arity matches,
    /// and the call graph is acyclic. The kernel is what checks the result, so a
    /// wrong body cannot make anything provable, it only makes the expansion say
    /// something else.
    pub fn expand(&self, e: &Expr) -> Result<Expr, String> {
        match e {
            Expr::Var(_) | Expr::Lit(_) => { sigha_base::law!(catchall); Ok(e.clone()) },
            Expr::Succ(a) => Ok(Expr::Succ(Box::new(self.expand(a)?))),
            Expr::Add(a, c) => Ok(Expr::Add(Box::new(self.expand(a)?), Box::new(self.expand(c)?))),
            Expr::Mul(a, c) => Ok(Expr::Mul(Box::new(self.expand(a)?), Box::new(self.expand(c)?))),
            Expr::App(f, args) => {
                let def = self
                    .get(f)
                    .ok_or_else(|| format!("`{}` is not a definition", f))?;
                if def.params.len() != args.len() {
                    return Err(format!(
                        "`{}` takes {} parameter(s), given {}",
                        f,
                        def.params.len(),
                        args.len()
                    ));
                }
                let args: Vec<Expr> = args
                    .iter()
                    .map(|a| self.expand(a))
                    .collect::<Result<_, _>>()?;
                let mut body = self.expand(&def.body)?;
                for (p, a) in def.params.iter().zip(args.iter()) {
                    // `Expr` has no binders, so this substitution cannot capture
                    // anything: the body's free variables are the parameters, and
                    // every argument is a closed term of the same language.
                    body = kernel::subst_expr(&body, p, a);
                }
                Ok(body)
            }
        }
    }

    /// `expand` on a proposition, including under a binder.
    pub fn expand_prop(&self, p: &Prop) -> Result<Prop, String> {
        Ok(match p {
            Prop::Eq(a, c) => Prop::Eq(self.expand(a)?, self.expand(c)?),
            Prop::Le(a, c, k) => Prop::Le(self.expand(a)?, self.expand(c)?, self.expand(k)?),
            Prop::DivMod(a, k, q, r, w) => Prop::DivMod(
                self.expand(a)?,
                self.expand(k)?,
                self.expand(q)?,
                self.expand(r)?,
                self.expand(w)?,
            ),
            Prop::Ceil(a, k, c, e, u, d) => Prop::Ceil(
                self.expand(a)?,
                self.expand(k)?,
                self.expand(c)?,
                self.expand(e)?,
                self.expand(u)?,
                self.expand(d)?,
            ),
            Prop::ZEq(a, b, c, d) => Prop::ZEq(
                self.expand(a)?,
                self.expand(b)?,
                self.expand(c)?,
                self.expand(d)?,
            ),
            Prop::Or(p, q) => Prop::Or(
                Box::new(self.expand_prop(p)?),
                Box::new(self.expand_prop(q)?),
            ),
            Prop::And(p, q) => Prop::And(
                Box::new(self.expand_prop(p)?),
                Box::new(self.expand_prop(q)?),
            ),
            Prop::False => Prop::False,
            Prop::Imp(p, q) => Prop::Imp(
                Box::new(self.expand_prop(p)?),
                Box::new(self.expand_prop(q)?),
            ),
            Prop::All(x, body) => Prop::All(x.clone(), Box::new(self.expand_prop(body)?)),
            Prop::Exists(x, body) => Prop::Exists(x.clone(), Box::new(self.expand_prop(body)?)),
            Prop::Pow(a, b, c) => Prop::Pow(self.expand(a)?, self.expand(b)?, self.expand(c)?),
        })
    }

    /// Parse a term written with names and return what it means.
    pub fn term(&self, s: &str) -> Result<Expr, String> {
        let e = chain::term_of(s)?;
        self.expand(&e)
    }

    /// Parse a proposition written with names and return what it means.
    pub fn equation(&self, s: &str) -> Result<Prop, String> {
        let p = chain::prop_of(s)?;
        self.expand_prop(&p)
    }
}

/// A name the reader accepts: letters, digits and `_`, not starting with a
/// digit, and not the bare wildcard `_` the chain format uses for a witness.
fn is_name(s: &str) -> bool {
    let mut c = s.chars();
    match c.next() {
        Some(f) if f.is_alphabetic() || f == '_' => {}
        _ => return false,
    }
    if s == "_" {
        return false;
    }
    c.all(|x| x.is_alphanumeric() || x == '_')
}

/// The first free variable of the body that is not one of `params`.
fn free_outside(e: &Expr, params: &[String]) -> Option<String> {
    match e {
        Expr::Var(v) => {
            if params.iter().any(|p| p == v) {
                None
            } else {
                Some(v.clone())
            }
        }
        Expr::Lit(_) => { sigha_base::law!(catchall); None },
        Expr::Succ(a) => free_outside(a, params),
        Expr::Add(a, c) | Expr::Mul(a, c) => free_outside(a, params).or_else(|| free_outside(c, params)),
        Expr::App(_, args) => args.iter().find_map(|a| free_outside(a, params)),
    }
}

/// Every definition name the term calls, in the order they appear.
fn called(e: &Expr) -> Vec<String> {
    let mut out = Vec::new();
    fn go(e: &Expr, out: &mut Vec<String>) {
        match e {
            Expr::Var(_) | Expr::Lit(_) => {}
            Expr::Succ(a) => go(a, out),
            Expr::Add(a, c) | Expr::Mul(a, c) => {
                go(a, out);
                go(c, out);
            }
            Expr::App(f, args) => {
                out.push(f.clone());
                for a in args {
                    go(a, out);
                }
            }
        }
    }
    go(e, &mut out);
    out
}
