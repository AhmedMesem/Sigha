//! The shift table the shaper's flags are built from, checked against the claim
//! about shift positions.
//!
//! `src/shaper.rs` puts every shaping action on its own bit: `action_mask(a)` is
//! `1 << (1 + a)` for `a < action::NONE`, and the two named flags are
//! `MASK_GLOBAL = 1` and `MASK_RTLM = 1 << 9`. The claim is that a table entry
//! at position `k` is the single bit `2^k`, and that two positions are two
//! different bits. What the site gets from it: no two actions share a bit, and
//! no action's bit is the bit a named flag already holds.

use burhan::bits;
use burhan::kernel::{Expr, Prop, Thm};
use std::path::Path;

fn shaper_source() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/shaper.rs");
    std::fs::read_to_string(&path).expect("the shaper's source")
}

/// The value a shift entry was proved to be.
fn proved_bit(t: &Thm) -> u128 {
    match t.concl() {
        Prop::Pow(Expr::Lit(2), _, Expr::Lit(value)) => *value,
        other => panic!("the entry is not 2^k: {other:?}"),
    }
}

/// Every action sits on its own bit, and none of those bits is a named flag's.
#[test]
fn every_action_flag_is_one_bit_and_no_two_actions_share_one() {
    let src = shaper_source();
    assert!(
        src.contains("pub const fn action_mask(a: u8) -> u32 {"),
        "the action mask is no longer a function of the action"
    );
    assert!(
        src.contains("if a < action::NONE {"),
        "the table no longer stops at the last action"
    );
    assert!(
        src.contains("1 << (1 + a)"),
        "the entry is no longer the bit at 1 + a"
    );
    assert!(
        src.contains("pub const MASK_GLOBAL: u32 = 1;"),
        "the global mask is no longer bit zero"
    );
    assert!(
        src.contains("pub const MASK_RTLM: u32 = 1 << 9;"),
        "the RTLM mask is no longer bit nine"
    );

    // `action::NONE` is the count of actions: ISOL..INIT are 0..=6.
    let actions = 7u32;
    let mut bits_seen: Vec<u128> = Vec::new();
    for a in 0..actions {
        let position = 1 + a;
        let proved = proved_bit(&bits::shift_entry_is_a_bit(position).expect("a bit at that position"));
        // The code's own rule, written here as the expression it is.
        let written = 1u128 << position;
        assert_eq!(proved, written, "the bit at position {position} is the shift's value");
        assert!(
            !bits_seen.contains(&proved),
            "action {a} shares the bit at {position} with an earlier action"
        );
        bits_seen.push(proved);
    }
    assert_eq!(bits_seen.len(), actions as usize, "one bit per action");
    assert!(!bits_seen.contains(&1), "no action holds the global bit");
    assert!(!bits_seen.contains(&(1u128 << 9)), "no action holds the RTLM bit");
}

/// Two positions in the table are two different bits, and one position is not
/// two.
#[test]
fn two_positions_are_two_bits_and_the_table_has_no_repeat() {
    // Every pair the table can produce, plus the two named flags beside them.
    let positions: [u32; 9] = [0, 1, 2, 3, 4, 5, 6, 7, 9];
    for (i, k) in positions.iter().enumerate() {
        for j in &positions[i + 1..] {
            let t = bits::two_positions_are_two_bits(*k, *j).expect("two positions, two bits");
            assert_eq!(t.hyps().len(), 0, "the claim is closed");
        }
    }
    assert!(
        bits::two_positions_are_two_bits(4, 4).is_err(),
        "one position is not two positions"
    );
}
