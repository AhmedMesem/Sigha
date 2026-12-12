//! The numbers written in the comments are the numbers in the tree.
//!
//! A count written by hand drifts, and a comment that says 30 while the list
//! says 35 is worse than no comment: it is a claim with nothing holding it, and
//! it reads exactly like a measured fact. It happened here - the module comment
//! on `peano.rs` said "names 30 of the 40" for a day of work after the power lane
//! had made it 35 of 45, and the tests were green the whole time because the pin
//! held the right number and the comment was never read by anything.
//!
//! So the numbers in these comments are read back here and compared with what
//! the tree measures. Only the ones that state a count are read: the point is
//! that a number in prose has to be produced or checked, not that every sentence
//! is parsed.

use std::fs;

fn source(path: &str) -> String {
    fs::read_to_string(path).expect("a source file")
}

/// The kernel's rules, counted the way the kernel writes them: a `pub fn` that
/// returns a theorem. One of them has a signature over several lines, so the
/// scan looks for the return type after the name rather than for one line.
fn kernel_rules() -> usize {
    let text = source("src/kernel.rs");
    let mut rest = text.as_str();
    let mut count = 0;
    while let Some(at) = rest.find("pub fn ") {
        rest = &rest[at + "pub fn ".len()..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        rest = &rest[name.len()..];
        // the signature runs to the opening brace of the body
        if let Some(end) = rest.find('{') {
            let signature = &rest[..end];
            if signature.contains("-> Result<Thm, Error>") {
                count += 1;
            }
            rest = &rest[end..];
        }
    }
    count
}

/// The first number after `marker` in `text`, as a number.
fn number_after(text: &str, marker: &str) -> usize {
    let at = text
        .find(marker)
        .unwrap_or_else(|| panic!("the comment no longer says {marker:?}"));
    let rest = &text[at + marker.len()..];
    let digits: String = rest
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("no number after {marker:?}"))
}

/// The module comment on `peano.rs` counts the trusted list against the kernel.
#[test]
fn the_trusted_comment_counts_the_list() {
    let peano = source("src/peano.rs");
    let named = number_after(&peano, "`TRUSTED` below names ");
    let of = number_after(&peano, "of the ");
    assert_eq!(
        named,
        burhan::peano::TRUSTED.len(),
        "the comment says TRUSTED names {named}, the list has {}",
        burhan::peano::TRUSTED.len()
    );
    assert_eq!(
        of,
        kernel_rules(),
        "the comment says the kernel has {of} rules, the source has {}",
        kernel_rules()
    );
}

/// The kernel's own comment counts its three lists.
#[test]
fn the_kernel_comment_counts_the_rules() {
    let kernel = source("src/kernel.rs");
    let total = number_after(&kernel, "The kernel: ");
    assert_eq!(
        total,
        kernel_rules(),
        "the kernel comment says {total} rules, the source has {}",
        kernel_rules()
    );
    let trusted = number_after(&kernel, "it names ");
    assert_eq!(
        trusted,
        burhan::peano::TRUSTED.len(),
        "the kernel comment says TRUSTED names {trusted}, the list has {}",
        burhan::peano::TRUSTED.len()
    );
}

/// The test that pins the trusted base also states the kernel's total in prose.
#[test]
fn the_pin_comment_counts_the_kernel() {
    let pin = source("tests/trusted_lists.rs");
    let held = number_after(&pin, "the source holds ");
    assert_eq!(
        held,
        kernel_rules(),
        "the pin's comment says the source holds {held}, it holds {}",
        kernel_rules()
    );
}
