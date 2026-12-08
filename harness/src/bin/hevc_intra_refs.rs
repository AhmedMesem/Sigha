// Walk every angular intra mode at every transform size and check the reference
// array indexing in the HEVC intra path: how many reads land outside the array and
// how many land inside it on a cell the fill never wrote. The second number is the
// one that matters, because the array starts zeroed, so a read the fill missed
// would show up as an edge artefact rather than a failure.
//
// The index arithmetic mirrors angular() in media/video/hevc/intra.rs, and the angle
// table is imported from there, so an edit to the table is covered without anyone
// copying it here. A change to the shape of the fill itself has to be mirrored by
// hand, which is the one thing this check cannot catch on its own.
//
// Exits non-zero if any case has an out-of-bounds read or a read the fill missed.

use sigha_codecs::media::video::hevc::intra::{
    INTRA_ANGULAR_MAX, INTRA_ANGULAR_MIN, INTRA_PRED_ANGLE,
};

fn main() {
    let sizes = [4usize, 8, 16, 32];
    let mut cases = 0usize;
    let mut failures = 0usize;
    let mut widest = (0i32, 0usize, 0u32);
    let mut at_boundary = 0usize;
    let mut tightest_n = usize::MAX;
    for &n_tbs in &sizes {
        let n = n_tbs as i32;
        let len = 3 * n_tbs + 1;
        for mode in INTRA_ANGULAR_MIN..=INTRA_ANGULAR_MAX {
            let angle = INTRA_PRED_ANGLE[(mode - INTRA_ANGULAR_MIN) as usize];
            cases += 1;
            let mut written = vec![false; len];
            for x in 0..=n {
                written[(x + n) as usize] = true;
            }
            if angle < 0 {
                let low = (n * angle) >> 5;
                if low < -1 {
                    let mut x = -1;
                    while x >= low {
                        written[(x + n) as usize] = true;
                        x -= 1;
                    }
                }
            } else {
                for x in (n + 1)..=(2 * n) {
                    written[(x + n) as usize] = true;
                }
            }
            let mut oob = 0usize;
            let mut unwritten = 0usize;
            let mut top = 0i32;
            for k in 1..=n {
                let i_idx = (k * angle) >> 5;
                let i_fact = (k * angle) & 31;
                let extra_max = if i_fact != 0 { 1 } else { 0 };
                for c in 0..n {
                    for extra in 0..=extra_max {
                        let idx = c + i_idx + 1 + extra + n;
                        if idx > top {
                            top = idx;
                        }
                        if idx < 0 || idx as usize >= len {
                            oob += 1;
                        } else if !written[idx as usize] {
                            unwritten += 1;
                        }
                    }
                }
            }
            if top >= widest.0 {
                widest = (top, n_tbs, mode);
            }
            if top == 3 * n {
                at_boundary += 1;
                tightest_n = tightest_n.min(n_tbs);
            }
            if oob != 0 || unwritten != 0 {
                failures += 1;
            }
            println!(
                "n {n_tbs:>2}  mode {mode:>2}  angle {angle:>3}  out of bounds {oob}  never written {unwritten}"
            );
        }
    }
    println!();
    println!("cases {cases}, failures {failures}");
    println!(
        "widest read: index {} at n {} mode {}, last index of a 3n+1 array at that size is {}",
        widest.0,
        widest.1,
        widest.2,
        3 * widest.1
    );
    println!(
        "cases whose widest read sits exactly on the last index: {at_boundary}, smallest such n: {tightest_n}"
    );
    if failures != 0 {
        std::process::exit(1);
    }
}
