// What the HEVC intra prediction does with a constant reference field.
//
// A constant field is the one input where the right answer is known without
// repeating any of the code's arithmetic: every weighted average of one value is
// that value, so every sample of every prediction at every transform size must
// come back as that value. The reference array starts zeroed and the fill writes
// it, so a read that lands on a cell the fill never wrote returns zero and the
// block stops being constant. That is the hole this checks: not by copying the
// fill, but by making the fill's own output impossible to hide.
//
// The walk covers what the predictor branches on: planar, DC and all 33 angular
// modes, both component indices (the fill is shared, the read path is not), both
// states of the boundary filter (the disabled state returns the unfiltered block
// from the same code), and all four transform sizes. DC and the mode-26 boundary
// filter both keep a constant field constant, so no mode needs a special case.
//
// The angle table checks are kept beside it because they catch a different thing:
// a table whose length disagrees with the mode range, or an angle the arithmetic
// shift cannot hold. Both pass in this tree; they are guards on a later change.
//
// Exits non-zero if any case comes back non-constant or outside the field value.

use sigha_codecs::media::video::hevc::intra::{
    Flags, INTRA_ANGULAR_MAX, INTRA_ANGULAR_MIN, INTRA_PRED_ANGLE, Neighbours,
};

fn main() {
    let mut failures = 0usize;

    // The table the fill reads from.
    let expected = (INTRA_ANGULAR_MAX - INTRA_ANGULAR_MIN + 1) as usize;
    if INTRA_PRED_ANGLE.len() != expected {
        println!(
            "the angle table holds {} entries and the mode range {}..={} needs {expected}",
            INTRA_PRED_ANGLE.len(),
            INTRA_ANGULAR_MIN,
            INTRA_ANGULAR_MAX
        );
        failures += 1;
    }
    let mut steepest = 0i32;
    for (i, &angle) in INTRA_PRED_ANGLE.iter().enumerate() {
        if angle.abs() > steepest {
            steepest = angle.abs();
        }
        // The index arithmetic shifts the angle by five, so an angle past 32 would
        // step more than one reference cell per output sample and the 3n+1 array
        // the fill builds could not hold the read.
        if angle.abs() > 32 {
            println!(
                "mode {} carries angle {angle}, past the 32 the index arithmetic holds",
                INTRA_ANGULAR_MIN + i as u32
            );
            failures += 1;
        }
    }

    // The property: a constant field predicts a constant block.
    let bit_depth = 10u32;
    let field = 1i32 << (bit_depth - 1);
    let mut cases = 0usize;
    let mut samples = 0usize;
    for &n_tbs in &[4usize, 8, 16, 32] {
        for mode in 0..=INTRA_ANGULAR_MAX {
            for c_idx in 0..=1usize {
                for &filtering_disabled in &[false, true] {
                    let flags = Flags {
                        intra_boundary_filtering_disabled: filtering_disabled,
                        strong_intra_smoothing_enabled: false,
                        intra_smoothing_disabled: false,
                    };
                    cases += 1;
                    let mut nb = Neighbours::new(n_tbs);
                    for slot in nb.left.iter_mut() {
                        *slot = field;
                    }
                    for slot in nb.top.iter_mut() {
                        *slot = field;
                    }
                    for slot in nb.left_available.iter_mut() {
                        *slot = true;
                    }
                    for slot in nb.top_available.iter_mut() {
                        *slot = true;
                    }
                    let out = match nb.predict(n_tbs, mode, c_idx, bit_depth, flags) {
                        Ok(v) => v,
                        Err(e) => {
                            println!("n {n_tbs} mode {mode} c_idx {c_idx} filter_disabled {filtering_disabled}: refused: {e}");
                            failures += 1;
                            continue;
                        }
                    };
                    if out.len() != n_tbs * n_tbs {
                        println!(
                            "n {n_tbs} mode {mode} c_idx {c_idx} filter_disabled {filtering_disabled}: {} samples for a {} block",
                            out.len(),
                            n_tbs * n_tbs
                        );
                        failures += 1;
                        continue;
                    }
                    samples += out.len();
                    let mut off = 0usize;
                    let mut first_off = None;
                    for (i, &sample) in out.iter().enumerate() {
                        if sample != field {
                            off += 1;
                            if first_off.is_none() {
                                first_off = Some((i, sample));
                            }
                        }
                    }
                    if off != 0 {
                        failures += 1;
                        println!(
                            "n {n_tbs} mode {mode} c_idx {c_idx} filter_disabled {filtering_disabled}: {off} of {} samples are not the field value {field}, first at {} = {:?}",
                            out.len(),
                            first_off.map_or(0, |(i, _)| i),
                            first_off.map(|(_, s)| s)
                        );
                    }
                }
            }
        }
    }

    println!();
    println!("cases {cases}, samples {samples}, failures {failures}");
    println!("steepest angle in the table: {steepest}");
    if failures != 0 {
        std::process::exit(1);
    }
}
