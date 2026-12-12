//! The mask the PDF reader builds, checked against the claim about masks.
//!
//! `src/pdf_read.rs:683` builds `max` as `(1u32 << bpc.min(8)) - 1` and uses it
//! twice: as the mask on a packed sample, and as the divisor that scales a
//! sample to a byte. `bits::mask_is_the_fields_top` says a mask of width `w` is
//! the top of a `w`-bit field, so this ties the two together and states what the
//! site gets from it: the divisor is never zero, because the reader refuses
//! every `bpc` that would make the width zero.
//!
//! The reader's source is read as text, the way the mp4 and mpegts tests read
//! theirs: the claim is tied to the lines that do the arithmetic, so a change
//! there fails here instead of passing quietly.

use burhan::bits;
use burhan::bounds;
use std::path::Path;

fn reader_source() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/pdf_read.rs");
    std::fs::read_to_string(&path).expect("the pdf reader's source")
}

/// The mask the reader builds is the top of the field it masks, at every width
/// the packed-sample arm can see.
#[test]
fn the_readers_mask_is_the_top_of_the_field_it_masks() {
    let src = reader_source();
    assert!(
        src.contains("let max = (1u32 << bpc.min(8)) - 1;"),
        "the mask is no longer `(1 << bpc.min(8)) - 1`"
    );
    assert!(
        src.contains("if !matches!(bpc, 1 | 2 | 4 | 8 | 16)"),
        "the reader no longer refuses a bits-per-component it cannot read"
    );
    assert!(src.contains("& max"), "the mask is no longer applied to a packed sample");
    assert!(
        src.contains("v * 255 / max"),
        "the mask is no longer the divisor that scales a sample"
    );

    // The arm that applies the mask is the `_` arm of a match on `bpc`, and the
    // reader refuses every `bpc` outside 1, 2, 4, 8 and 16, so the widths it can
    // see are 1, 2 and 4. At 8 and 16 the mask is built and not applied.
    for w in [1u32, 2, 4] {
        let claim = bits::mask_is_the_fields_top(w).expect("the mask claim");
        assert_eq!(claim.hyps().len(), 0, "the claim is closed");
        let top = bounds::top(w).expect("a field with a top");
        assert_eq!(top, (1u128 << w) - 1, "the top of {w} bits");
        assert!(top > 0, "the divisor the reader divides by is not zero at {w}");
    }
}

/// Every width the reader can hand the mask is one the claim covers, and the
/// width the claim refuses is one the reader never produces.
#[test]
fn every_width_the_reader_accepts_is_a_field_the_claim_covers() {
    for bpc in [1u32, 2, 4, 8, 16] {
        let w = bpc.min(8);
        assert_eq!(w, bpc.min(8));
        assert!(
            bits::mask_is_the_fields_top(w).is_ok(),
            "the claim covers the width {w} that bpc {bpc} produces"
        );
    }
    // A field of no bits has no top, and the reader refuses the only bpc that
    // would build one: it is not in the set above, so `max` is never zero.
    assert!(bounds::top(0).is_err(), "a field of no bits has no top");
    assert!(
        bits::mask_is_the_fields_top(0).is_err(),
        "the claim refuses the width the reader refuses"
    );
}
