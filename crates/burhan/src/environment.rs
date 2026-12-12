//! A deterministic table of parsed, named declarations.
//!
//! This is name storage only: it does not resolve terms, check types, or prove
//! declarations. Those remain separate elaboration and kernel responsibilities.

use crate::source::{Declaration, DeclarationKind, Diagnostic, Module};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Environment {
    declarations: BTreeMap<String, Declaration>,
}

impl Environment {
    pub fn new() -> Environment {
        Environment::default()
    }

    /// Add a named theorem or definition. Anonymous examples are not bindings.
    pub fn insert(&mut self, declaration: Declaration) -> Result<(), Diagnostic> {
        match (&declaration.kind, declaration.name.as_deref()) {
            (DeclarationKind::Example, None) => return Ok(()),
            (DeclarationKind::Example, Some(_)) => {
                return Err(Diagnostic {
                    span: declaration.span,
                    message: "an example cannot introduce a declaration name".into(),
                });
            }
            (_, None) => {
                return Err(Diagnostic {
                    span: declaration.span,
                    message: "a theorem or definition needs a declaration name".into(),
                });
            }
            (_, Some(name)) => {
                if self.declarations.contains_key(name) {
                    return Err(Diagnostic {
                        span: declaration.span,
                        message: format!("duplicate declaration `{name}`"),
                    });
                }
                self.declarations.insert(name.to_string(), declaration);
            }
        }
        Ok(())
    }

    /// Build a name table from a parsed module. Examples are parsed but do not
    /// add names; their proofs are not checked by this operation.
    pub fn from_module(module: &Module) -> Result<Environment, Diagnostic> {
        let mut env = Environment::new();
        for declaration in &module.declarations {
            env.insert(declaration.clone())?;
        }
        Ok(env)
    }

    pub fn get(&self, name: &str) -> Option<&Declaration> {
        self.declarations.get(name)
    }

    pub fn len(&self) -> usize {
        self.declarations.len()
    }

    pub fn is_empty(&self) -> bool {
        self.declarations.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Declaration)> {
        self.declarations.iter().map(|(name, decl)| (name.as_str(), decl))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source;

    #[test]
    fn indexes_named_declarations_and_skips_examples() {
        let module = source::parse(
            "burhan 1\ntheorem refl (a : Nat) : a = a := by\n  rfl\n\
             example : 1 = 1 := by\n  rfl",
        )
        .expect("source parses");
        let env = Environment::from_module(&module).expect("names are unique");

        assert_eq!(env.len(), 1);
        assert!(env.get("refl").is_some());
        assert!(env.get("example").is_none());
    }

    #[test]
    fn rejects_duplicate_names_at_second_declaration() {
        let module = source::parse(
            "burhan 1\ntheorem same : 1 = 1 := by\n  rfl\n\
             theorem same : 2 = 2 := by\n  rfl",
        )
        .expect("source parses");
        let error = Environment::from_module(&module).expect_err("duplicate name rejected");

        assert_eq!(error.message, "duplicate declaration `same`");
        assert_eq!(error.span.line, 4);
    }

    #[test]
    fn iteration_is_stable_and_lexically_ordered() {
        let module = source::parse(
            "burhan 1\ntheorem zed : 1 = 1 := by\n  rfl\n\
             def alpha : Nat := 1",
        )
        .expect("source parses");
        let env = Environment::from_module(&module).expect("names are unique");
        let names = env.iter().map(|(name, _)| name).collect::<Vec<_>>();

        assert_eq!(names, vec!["alpha", "zed"]);
    }
}
