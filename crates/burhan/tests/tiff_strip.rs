//! The arithmetic the TIFF reader sizes a strip by, checked against the code
//! that does it.
//!
//! A row's byte count is `ceil(width * samples * bits / 8)`, and the reader
//! refuses a file that cannot supply one whole row of its own bytes. The bound
//! is the file's own size, not a number chosen here: it is the only number a
//! corrupt header cannot inflate, and it is the one the reader already uses.
//!
//! The claim needs the count it multiplies by to be bounded, and the reader
//! bounds it in two places: `SamplesPerPixel` past the number of bit widths the
//! file lists is refused where both fields are read, and the picture buffer is
//! refused against `MAX_RENDER_BYTES` before it is allocated. Both are pinned
//! here, because a claim that rests on a bound is only as good as the bound.

use burhan::bounds;
use burhan::machine;
use std::path::Path;

/// The reader's source, read as text the way the mp4 and mpegts tests read
/// theirs: the claim is tied to the line that does the arithmetic, so a change
/// there fails here instead of passing quietly.
fn reader_source() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/tiff_read.rs");
    std::fs::read_to_string(&path).expect("the tiff reader's source")
}

/// The row the reader measures is a ceiling by eight of the samples it needs.
#[test]
fn the_row_the_reader_measures_is_a_ceiling_by_eight() {
    let src = reader_source();
    assert!(
        src.contains("(l.width as u64 * l.samples as u64 * l.bits as u64).div_ceil(8)"),
        "the row is no longer a ceiling by eight of width*samples*bits"
    );
    assert!(
        src.contains("if reachable < row {"),
        "the reader no longer refuses a file that cannot supply a whole row"
    );
    let claim = burhan::tiff::ceil_by_eight_exists().expect("the ceiling claim the row rests on");
    assert_eq!(claim.hyps().len(), 0, "the claim is closed");
}

/// A count bounded by the bytes the file carries is carried by the 32-bit field
/// whole, and two of them added stay in the field.
///
/// The witness is the 355-byte file `tests/tiff_declared_size_budget.rs` pins:
/// its own size is the stated bound, so a reader that took the count from a
/// header would be outside the claim.
#[test]
fn a_row_bounded_by_the_files_own_bytes_fits_its_field() {
    let supplied: u128 = 355;
    let (_pre, fits) = machine::prove_len_is_exact(32, supplied).expect("a count under the file's bytes");
    assert!(
        matches!(fits.concl(), burhan::kernel::Prop::DivMod(_, _, _, _, _)),
        "the field carries the count whole: {:?}",
        fits.concl()
    );

    let (pre2, sum) = bounds::sum_fits(32, supplied, supplied).expect("two rows stay in the field");
    assert_eq!(pre2.len(), 2, "the sum claim is conditional on its two bounds");
    assert!(
        matches!(sum.concl(), burhan::kernel::Prop::Le(_, _, _)),
        "the sum stays under the field's top: {:?}",
        sum.concl()
    );
}

/// The count the row is multiplied by is bounded where it is read, and the
/// picture buffer is refused before it is allocated: the two premises the
/// ceiling claim rests on.
#[test]
fn the_sample_count_is_bounded_where_it_is_read() {
    let src = reader_source();
    assert!(
        src.contains("samples as usize > list.len().max(4)"),
        "SamplesPerPixel is no longer refused past the bit widths the file lists"
    );
    assert!(
        src.contains("a file states one bit width for each of its samples"),
        "the refusal no longer says why the count cannot be larger"
    );
    assert!(
        src.contains("if picture_bytes > sigha_limits::MAX_RENDER_BYTES {"),
        "the picture buffer is no longer refused against the render ceiling before it is allocated"
    );
}
