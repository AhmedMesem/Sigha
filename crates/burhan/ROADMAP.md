# Burhan: an independent alternative to Lean

Burhan is not Lean and does not aim to execute Lean source or share Lean's
trusted kernel. It aims to provide the useful parts of a modern proof assistant:
a small trusted kernel, a readable surface language, a tactic environment,
independently checked proof artifacts, and a local offline toolchain.

The implementation is Rust and Burhan's trusted base is deliberately printed and
test-pinned. Lean compatibility may inform syntax and usability, but it is not
equivalent to compatibility with Lean.

## Current baseline

Burhan already has:

- a private-constructor theorem value (`Thm`) that only kernel rules can create;
- natural-number terms and propositions;
- equality, successor, addition, multiplication, powers, inequalities,
  division/remainder, ceiling, integer pairs, and existential witnesses;
- intuitionistic implication, disjunction, conjunction, falsehood, and
  universal/existential quantifiers;
- theorem-by-theorem induction and capture-avoiding substitution;
- checked, non-recursive definitions that are unfolded before kernel use;
- fixed tactics over kernel operations;
- text-chain proof files checked by recomputing every step;
- certificates that can be checked independently by the same kernel.

A prover now closes goals written in source (`src/prove.rs`): the goal is lowered
to the kernel's `Prop` and closed by a reducing pass plus a bounded rewrite search
over fourteen arithmetic laws, and the answer is a `Thm` the kernel built. Forty-one
goals are closed unaided (the corpus includes ground arithmetic, polynomial
identities, permutations of up to ten summands, products of sums up to sixteen
monomials, five power goals and two conditional ones), the goal's statement elaborates to a type of
the Pi layer (`prove::pi_statement`), and every proof it returns is also a term of the Pi layer
(`pi::Term::all`), so the two layers meet at the same theorem and not at two
spellings of one.

The current limits are explicit:

- the prover rewrites and computes powers; its induction path is wired (base, step
  with the hypothesis as a rewrite rule, `kernel::induction`) but no goal in the
  arithmetic fragment needs it, because every law it would induct over is already a
  theorem in `peano`. The first goals that need it are about a variable exponent or
  a recursive definition, and the language has neither yet;
- a Pi layer above the kernel (`src/pi.rs`): sorts with levels, dependent function types,
  a bidirectional checker and definitional equality. It is not in the kernel, it adds no rule,
  and it has no inductive types, no recursors, no termination or positivity check, and no
  global environment yet;
- no elaboration from source onto the Pi layer, so a source file still produces no
  Pi-typed theorem;
- no truncated subtraction (`a - b`) and no `min`, so a compound bound cannot be
  stated as one term: it has to be split into pieces, and the proof is then about
  the pieces and not about the expression. Measured against the H.264 code in this
  tree, that is the shape most of its bounds take, and it is why this is a core
  item and not a convenience: subtraction, `min`, `Nat` and inductive types belong
  together, because each of them is what makes the next one statable;
- no user-authored top-level theorem or term grammar;
- no modules or imports;
- no proof search;
- no recursive or terminating definitions;
- no elaboration of omitted terms;
- no tactic parser;
- no stable versioned proof artifact format;
- no proof certificate export/import beyond the current chain format;
- no independent kernel implementation or differential trust check;
- no formal verification of the kernel itself.

## Product definition

### 1. A modern proof language

Burhan should accept source files containing declarations, definitions, theorems,
proof terms, and tactics. The source syntax may resemble familiar proof
assistants while remaining independently specified.

The first concrete grammar should support:

```text
theorem add_comm (a b : Nat) : a + b = b + a := by
  exact peano.add_comm a b

def double (n : Nat) : Nat :=
  n + n

example (p q : Prop) : p /\ q -> q /\ p := by
  intro h
  exact And.intro h.right h.left
```

This grammar is a goal, not an assertion of Lean source compatibility.

### 2. A typed dependently structured core

The elaborated core must cover:

- `Nat`, `Prop`, equality, arrows, universals, and existentials;
- Pi types for general propositions and function types;
- inductive types with constructor arity and eliminators;
- local hypotheses and a persistent theorem environment;
- implicit arguments only through a reviewed, deterministic elaborator;
- explicit kernel terms for every expression that reaches `Thm`;
- universe or sort rules, if the implementation later grows beyond `Prop`.

Dependent types should be added before tactics because tactics are unsafe if
their result type is not independently checked by a kernel rule.

### 3. A strict elaborator

The parser must not call kernel rules or build a theorem.

The elaborator must:

1. resolve names and scopes;
2. infer types;
3. reject implicit captures and ambiguous binders;
4. reject recursive definitions without a proven termination measure;
5. expand non-recursive definitions only as notation;
6. lower the elaborated expression to Burhan kernel terms;
7. verify the complete proof before reporting success.

Elaboration errors must distinguish syntax, name resolution, type mismatch,
termination, binder capture, and kernel rejection.

### 4. Tactics

Tactics are fixed transformations of goals and hypotheses. They must never
construct `Thm` values directly; they can only invoke kernel rules or call
other trusted tactic operations.

Required first-tier tactics:

- `intro`, `intros`, and `revert`;
- `apply` and `exact`;
- `assumption`;
- `constructor`;
- `left` and `right`;
- `cases` and `case`;
- `induction`;
- `rw` and `simp` only after rewrite rules are trusted and test-pinned;
- `have` and `suffices`;
- `calc`;
- `rfl`;
- `omega`-style arithmetic closure only with a kernel-checkable lowering;
- `sorry`-equivalent placeholders must be disabled for final artifacts.

Automation may suggest or search for proof steps, but the final result must be
rechecked by the kernel. Search must never weaken the trust boundary.

## Development phases

### Phase A: Proof format and source model

Deliverables:

- versioned `.burhan` source grammar;
- a public abstract syntax tree;
- parser diagnostics with source spans;
- a theorem/environment data model;
- stable JSON or binary proof export;
- an import/export checker for proof chains.

Acceptance:

- every accepted source file has one canonical elaborated representation;
- malformed input is rejected without creating a theorem;
- source locations survive to diagnostics;
- a proof checked in Rust can be serialized and checked after deserialization.

### Phase B: Kernel hardening

Deliverables:

- a written rule index with old and new rule IDs;
- generation tests for all quantified schemes;
- malformed-premise and forged-theorem tests;
- checked numeral operations across the full accepted bound;
- an independent reference checker for a reduced proof format.

Acceptance:

- `Thm` remains impossible to construct outside the kernel;
- every rule rejects wrong shapes and mismatched premises;
- trusted-rule counts are pinned and include the rule index;
- release and debug builds agree on all checked arithmetic;
- certificates fail closed on unknown, reordered, or extra steps.

### Phase C: Type-directed core language (the Pi layer, `src/pi.rs`)

Deliverables:

- `Nat`, `Prop`, Pi types, local binders, and equality;
- basic inductive types;
- constructor and eliminator checking;
- top-level theorem and definition declarations;
- name resolution and module scope;
- a small standard library in Burhan source.

Acceptance:

- closed proof terms have normalized kernel representations;
- no declaration can bypass a kernel theorem constructor;
- each inductive eliminator is checked by a rule or defined by a pinned scheme;
- recursive definitions require an explicitly checked termination witness.

### Phase D: Tactic language

Deliverables:

- tactic parser and evaluator;
- first-tier tactic set;
- interactive goal rendering;
- tactic state that is separate from kernel state;
- proof-term fallback for tactic-free proofs.

Acceptance:

- every tactic result is reconstructed as kernel rule applications;
- failing tactics leave no theorem in the environment;
- proof scripts are stable when tactic implementations are changed;
- no tactic can mark an incomplete goal as completed.

### Phase E: Lean-inspired developer experience

Deliverables:

- `burhan check`, `burhan prove`, and `burhan repl`;
- syntax highlighting metadata or an editor protocol;
- line/column diagnostics and goal-at-position reports;
- package/module discovery;
- offline package lock format;
- language-server capabilities for hover, completion, and symbol search;
- a web or terminal interactive proof view.

Acceptance:

- no command requires network access;
- all diagnostics are deterministic offline;
- a failed proof produces a kernel-meaningful goal and no partial certificate;
- source can be checked by a clean repeated build.

### Phase F: Trust and ecosystem

Deliverables:

- a trust-base document generated from rule source;
- proof certificate format versioning;
- imported theorem metadata and provenance;
- reproducible package builds;
- a public conformance suite;
- independent checking client;
- migration guides rather than Lean syntax claims.

Acceptance:

- certificate format declares the Burhan core version;
- unknown or mismatched core versions fail closed;
- conformance tests run without third-party crates;
- trust count and trust list are mechanically compared with source.

## Lean-inspired compatibility policy

Burhan may support:

- conventional theorem/definition syntax;
- tactic names that have clear, independently documented semantics;
- familiar term forms for functions, binders, and propositions;
- a goal-oriented proof experience.

Burhan will not claim:

- Lean 3 or Lean 4 source compatibility;
- Lean kernel compatibility;
- Lean's tactic semantics;
- Lean theorem/library interchange;
- Lean package/import compatibility;
- `#check` or `lean` output compatibility as an implementation promise.

Any later compatibility mode must be documented as a translation target and
checked by round-trip conformance tests.

## Recommended implementation order

1. [x] Add an initial Burhan source AST and parser with source spans.
2. [x] Add a declaration/environment model with duplicate-name checks.
3. [x] Harden chain structure checks against unknown/repeated sections and
   reused input/step IDs.
4. [x] Version source syntax and add deterministic canonical source encoding.
5. [ ] Add stable, kernel-checkable proof-artifact encoding.
6. [x] Add the Pi layer above the kernel: `Prop` and `Type n`, dependent
   function types, `lam`/`app`, one `infer`, one `check`, and definitional
   equality as beta plus alpha (`src/pi.rs`; the kernel keeps its 45 rules).
7. [x] Add a prover: a goal in source, a kernel-checked proof out, with the
   fourteen arithmetic laws as rewrite rules and two search bounds
   (`src/prove.rs`, 41 goals closed unaided, `burhan-prove`).
8. [x] Elaborate a declaration's statement to a type of the Pi layer: one Pi per
   binder, the kernel's proposition at the end, typed by `pi::infer` as `Prop`
   (`prove::pi_statement`). A proof term is checked against the Pi type the layer
   states. What is not done: a source *term* (a lambda, a definition body) is not
   elaborated, only a statement.
9. Add `Nat`, `Prop`, arrows, binders, equality, and definitions to source.
10. Implement a tactic state and the core tactic set.
11. Add inductive types and eliminators, and with them the two operations a
   compound bound needs: truncated subtraction `a - b` and `min`. A bound that
   cannot be written as one term is proved piece by piece, which is a proof about
   the pieces and not about the expression - measured on the H.264 code in this
   tree, where most bounds have that shape.
12. Add modules, packages, and editor tooling.
13. Build an independent checker and conformance suite.
14. [x] Turn the polynomial normal form into a proof: assoc/comm merge lemmas for sums and
    products, so a normalised goal is closed by construction instead of by search.
    Done in `76aa782`: both sides are written as polynomials, and two equal normal
    forms close the goal with the two normalising proofs joined at the middle.
    Measured on that tree: `(a+b+c) * (a+b+c)` closes in 12 ms with 5,361 kernel steps,
    a permutation of ten summands in 11 ms, and `(a+b+c+d) * (a+b+c+d)` in 38 ms.

## Repository layout

The implementation should remain within the crate first:

- `src/ast.rs` — surface syntax data;
- `src/parser.rs` — source parser;
- `src/pi.rs` — the Pi layer and its checker (landed);
- `src/prove.rs` — the prover and the rewrite search (landed);
- `src/elaborate.rs` — type inference and kernel lowering;
- `src/environment.rs` — declarations and theorem lookup;
- `src/tactics.rs` — tactic engine and built-in tactics;
- `src/certificate.rs` — versioned proof artifact encoding;
- `src/source.rs` — spans, diagnostics, and source maps;
- `src/bin/burhan.rs` — check, prove, and REPL command;
- `tests/conformance/` — language and certificate conformance cases.

`kernel.rs` remains the only place permitted to construct `Thm`. Parser,
elaborator, tactics, automation, and CLI code must be unable to add a trusted
rule or directly construct a theorem.
