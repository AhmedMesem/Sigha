//! This crate's integration tests as one binary.
//!
//! Each file under `tests/` used to be its own test binary, and every binary
//! linked the whole crate: 114 of them across the workspace, and on 11 December
//! that linking was 35-47 s of every suite shard's step. The files that can share
//! a process are modules of this binary now.
//!
//! Nothing moved and nothing was deleted: `#[path]` points at the same file, and
//! every test still runs exactly once. What changes is the id: `suite::<file>::<test>`
//! instead of `<file>::<test>`. A file that says its observable needs its own
//! process is not here - it keeps its own binary and its own process.
//!
//! `autotests = false` in `Cargo.toml` is what stops cargo building each file as
//! its own binary; the `[[test]]` entries there declare this one and the few that
//! have to stay apart.

#[path = "ceil.rs"]
mod ceil;

#[path = "chains.rs"]
mod chains;

#[path = "defs.rs"]
mod defs;

#[path = "hypotheses.rs"]
mod hypotheses;

#[path = "implication.rs"]
mod implication;

#[path = "integers.rs"]
mod integers;

#[path = "proofs.rs"]
mod proofs;

#[path = "and.rs"]
mod and;

#[path = "exists.rs"]
mod exists;

#[path = "lit_ne.rs"]
mod lit_ne;

#[path = "mul_assoc.rs"]
mod mul_assoc;

#[path = "neg.rs"]
mod neg;

#[path = "or.rs"]
mod or;

#[path = "pow.rs"]
mod pow;

#[path = "pow_congr.rs"]
mod pow_congr;

#[path = "total.rs"]
mod total;

#[path = "trusted_lists.rs"]
mod trusted_lists;


/// Every `.rs` file in `tests/` runs in some binary.
///
/// `autotests = false` means a file that is neither a module of this binary nor
/// declared in `Cargo.toml` compiles to nothing and its tests never run - and a
/// suite that silently skips a file is green about tests that do not exist. This
/// is the check that a new file cannot land in that hole: add it to this file or
/// give it its own `[[test]]`, and the reason it is apart has to be written down
/// beside it.
#[test]
fn every_test_file_in_this_crate_runs_in_a_binary() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let me = include_str!("suite.rs");
    let manifest = include_str!("../Cargo.toml");
    let mut saw_a_module = false;
    for entry in std::fs::read_dir(dir).expect("the tests directory is beside this file") {
        let name = entry.expect("a readable entry").file_name().into_string().expect("utf-8");
        if !name.ends_with(".rs") || name == "suite.rs" {
            continue;
        }
        if name == "proofs.rs" {
            saw_a_module = true;
        }
        let stem = name.trim_end_matches(".rs");
        let as_module = me.contains(&format!("mod {};", stem)) && me.contains(&format!("path = \"{}\"", name));
        let as_own_binary = manifest.contains(&format!("path = \"tests/{}\"", name));
        assert!(
            as_module || as_own_binary,
            "tests/{} runs in no binary: `autotests = false` makes a file that is not a module \
             of tests/suite.rs and has no `[[test]]` entry compile to nothing, so its tests never \
             run and nothing says so",
            name
        );
    }
    assert!(
        saw_a_module,
        "the directory walk did not see tests/proofs.rs: it is not reading this crate's tests/"
    );
}
