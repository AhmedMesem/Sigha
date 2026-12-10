//! What the colour assumption costs.
//!
//! `color::choose` guesses a matrix and a range when a stream does not declare
//! them: BT.709 above 720 lines, BT.601 below, and limited range when nothing is
//! said. Each guess is printed to the person as a note, and nothing had ever
//! priced it.
//!
//! The forward direction, RGB to YUV, is published arithmetic and is written here
//! rather than called from the crate, so the round trip is a comparison and not a
//! restatement. Each test colour is a flat frame, which makes 4:2:0 subsampling
//! lossless and leaves the matrix and the range as the only things that can move a
//! value.
//!
//! The last case is a real file decoded through the whole path and compared
//! against ffmpeg's RGB of the same file. ffmpeg is not a colour reference; it is
//! where everyone else's picture of that file comes from, and on an untagged file
//! it guesses the same way this tree does. Left to its own guess, a comparison
//! against it prices the disagreement between two guesses as if it were a defect
//! in the conversion: on the pinned 720-line fixture that is 43 code values, where
//! the same comparison with both sides told the same matrix and range is 3. So the
//! oracle is made with the assumption forced, the command for it is printed, and
//! what is left to differ is the arithmetic.

use std::fmt::Write as _;
use std::process::ExitCode;

use sigha_codecs::media::video::source::Source;
use sigha_codecs::media::video::color;

const W: usize = 16;
const H: usize = 16;

/// Kr and Kb as the standards publish them.
fn published(m: color::Matrix) -> (f64, f64) {
    match m {
        color::Matrix::Bt601 => (0.299, 0.114),
        color::Matrix::Bt709 => (0.2126, 0.0722),
        color::Matrix::Bt2020 => (0.2627, 0.0593),
    }
}

/// One flat frame of `rgb`, converted to YUV 4:2:0 by the published definition.
fn to_yuv(rgb: [u8; 3], m: color::Matrix, r: color::Range) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let (kr, kb) = published(m);
    let kg = 1.0 - kr - kb;
    let (rf, gf, bf) = (rgb[0] as f64 / 255.0, rgb[1] as f64 / 255.0, rgb[2] as f64 / 255.0);
    let y = kr * rf + kg * gf + kb * bf;
    let cb = (bf - y) / (2.0 * (1.0 - kb));
    let cr = (rf - y) / (2.0 * (1.0 - kr));
    let (y8, cb8, cr8) = match r {
        color::Range::Limited => (16.0 + 219.0 * y, 128.0 + 224.0 * cb, 128.0 + 224.0 * cr),
        color::Range::Full => (255.0 * y, 128.0 + 255.0 * cb, 128.0 + 255.0 * cr),
    };
    let q = |v: f64| -> u8 { v.round().clamp(0.0, 255.0) as u8 };
    (vec![q(y8); W * H], vec![q(cb8); (W / 2) * (H / 2)], vec![q(cr8); (W / 2) * (H / 2)])
}

/// What the tree makes of a flat frame of one colour, given the matrix and range
/// it decided to believe.
fn through_the_tree(rgb: [u8; 3], made: (color::Matrix, color::Range), believed: &color::Choice) -> [u8; 3] {
    let (y, u, v) = to_yuv(rgb, made.0, made.1);
    let mut out = vec![0u8; W * H * 3];
    color::yuv420p_to_rgb24(&y, &u, &v, W, H, W, W / 2, believed.matrix, believed.range, &mut out);
    // The frame is flat, so every pixel carries the same answer; if it did not,
    // the subsampling would be doing something and this case would be measuring
    // the wrong thing.
    [out[0], out[1], out[2]]
}

/// Colours worth pricing: the grey ramp, the primaries and secondaries at full
/// and half, and two ordinary surface colours.
fn colours() -> Vec<(&'static str, [u8; 3])> {
    let mut v: Vec<(&'static str, [u8; 3])> = Vec::new();
    for step in 0..=16 {
        let g = (step * 255 / 16) as u8;
        v.push(("grey", [g, g, g]));
    }
    for (name, c) in [
        ("red", [255, 0, 0]),
        ("green", [0, 255, 0]),
        ("blue", [0, 0, 255]),
        ("yellow", [255, 255, 0]),
        ("cyan", [0, 255, 255]),
        ("magenta", [255, 0, 255]),
        ("dark red", [128, 0, 0]),
        ("dark green", [0, 128, 0]),
        ("dark blue", [0, 0, 128]),
        ("olive", [128, 128, 0]),
        ("teal", [0, 128, 128]),
        ("purple", [128, 0, 128]),
        ("skin", [200, 150, 120]),
        ("sky", [60, 90, 140]),
    ] {
        v.push((name, c));
    }
    v
}

struct Price {
    over_one: usize,
    worst: i32,
    worst_at: String,
    colours_wrong: usize,
}

fn price(case_made: (color::Matrix, color::Range), believed: &color::Choice) -> Price {
    let mut p = Price { over_one: 0, worst: 0, worst_at: String::new(), colours_wrong: 0 };
    for (name, rgb) in colours() {
        let got = through_the_tree(rgb, case_made, believed);
        let mut this = 0;
        for k in 0..3 {
            let e = (got[k] as i32 - rgb[k] as i32).abs();
            if e > 1 {
                p.over_one += 1;
                this += 1;
            }
            if e > p.worst {
                p.worst = e;
                p.worst_at = format!("{name} {rgb:?} came back {got:?}");
            }
        }
        if this > 0 {
            p.colours_wrong += 1;
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The assumption matches how the data was made, so the round trip has to be
    /// exact to rounding. This is the test that can only come out one way.
    #[test]
    fn a_matched_assumption_round_trips_to_rounding() {
        let believed = color::choose(None, None, 480);
        let p = price((color::Matrix::Bt601, color::Range::Limited), &believed);
        assert!(p.worst <= 1, "the matched round trip is off by {} code values at {}", p.worst, p.worst_at);
        assert_eq!(p.over_one, 0, "{} channels are off by more than one", p.over_one);
    }

    /// A declared matrix is not a guess, and the picture has to be as good as the
    /// matched case at any height.
    #[test]
    fn a_declared_matrix_is_not_a_guess() {
        let believed = color::choose(Some(color::Matrix::Bt601), Some(color::Range::Limited), 720);
        assert_eq!(believed.matrix, color::Matrix::Bt601);
        let p = price((color::Matrix::Bt601, color::Range::Limited), &believed);
        assert!(p.worst <= 1, "with the matrix declared the round trip is off by {}", p.worst);
    }

    /// The height rule, priced. If this ever drops to a handful of code values the
    /// two matrices have been made interchangeable, and this test should be the
    /// thing that says so rather than a person noticing a picture looks flat.
    #[test]
    fn assuming_709_for_601_data_costs_dozens_of_code_values() {
        let believed = color::choose(None, None, 720);
        assert_eq!(believed.matrix, color::Matrix::Bt709, "the height rule no longer assumes 709 for 720 lines");
        let p = price((color::Matrix::Bt601, color::Range::Limited), &believed);
        assert!(p.worst >= 30, "601 data read as 709 costs only {} code values", p.worst);
        assert!(p.colours_wrong >= 10, "only {} of {} colours come back wrong", p.colours_wrong, colours().len());
    }

    /// The wording defect, end to end: the pinned fixture declares BT.709 and
    /// limited range in its VUI, so nothing about it was assumed and the person
    /// must not be told anything was.
    #[test]
    fn a_file_that_declares_its_colour_is_told_nothing() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/colour/tagged-720p-bt709.mp4");
        let src = Source::open(&path.to_string_lossy()).expect("the pinned fixture opens");
        let c = src.color_choice();
        assert_eq!(c.matrix, color::Matrix::Bt709);
        assert_eq!(c.range, color::Range::Limited);
        assert!(c.note.is_none(), "a file that declared its matrix and its range was told {:?}", c.note);
    }

    /// Opening a file answers what opening is asked - how big it is, what colour
    /// it declares, how many pictures there are - and does not decode the
    /// pictures to answer. The fixture is 41,565 bytes; opening it used to decode
    /// the whole 720p clip, which cost 5.2 s on the box this was found on, and a
    /// person opening a file should not wait for its pictures.
    ///
    /// The bound is 500 ms. After this change the open is a few milliseconds, so
    /// the bound is about a hundred times the measured cost: it leaves room for a
    /// box far slower than this one and still fails on anything that decodes the
    /// clip. A bound equal to the measured number would be a test of the machine
    /// rather than of the code.
    #[test]
    fn opening_a_file_does_not_decode_its_pictures() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/colour");
        let t0 = std::time::Instant::now();
        let src = Source::open(&dir.join("tagged-720p-bt709.mp4").to_string_lossy())
            .expect("the pinned fixture opens");
        let open = t0.elapsed();
        assert!(
            open < std::time::Duration::from_millis(500),
            "opening a 41,565-byte file took {open:?}: opening decodes the pictures it was not asked for"
        );

        // The questions opening is asked still get their answers, on the same file.
        assert_eq!(src.height(), 720, "the height comes from the sequence parameter set");
        assert!(src.frame_count() > 0, "the sample table says how many pictures there are");
        let c = src.color_choice();
        assert_eq!(c.matrix, color::Matrix::Bt709);
        assert_eq!(c.range, color::Range::Limited);
        assert!(c.note.is_none(), "a file that declared its matrix and its range was told {:?}", c.note);

        // And the pictures are still there. This half is on the 64 by 48 file, so
        // the test pays for one small picture rather than for the 720p clip it
        // just proved opening does not decode.
        let mut small = Source::open(&dir.join("small/b-tagged-709-64x48.mp4").to_string_lossy())
            .expect("the small fixture opens");
        let first = small.next_frame().expect("the first picture decodes");
        assert!(first.is_some(), "the file has a picture and one was asked for");
        assert!(small.next_frame().expect("the end of the file reads").is_none(), "the file has one picture");
    }

    /// The fixtures are the evidence for every number this program prints. If
    /// their bytes move, the numbers were measured on something else.
    #[test]
    fn the_pinned_fixtures_are_the_bytes_the_numbers_came_from() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/colour");
        let pinned = [
            ("untagged-720p.mp4", "7bd7206dba550dc0d8ddc87544a825a830f74e20d67d260439e74db7b1b8cdaf"),
            ("untagged-480p.mp4", "dff42be1a802f055e0a21cb14a709fb22d3e849cdc2546cdec79d008ca72bd20"),
            ("tagged-720p-bt709.mp4", "978c51d9fdd673503643dbdc99c9cc4bec2c6da0e28c77f915f2dd690b19afdc"),
        ];
        for (name, want) in pinned {
            let data = std::fs::read(dir.join(name)).unwrap_or_else(|e| panic!("reading {name}: {e}"));
            let got: String = sigha_base::hash::sha2::sha256(&data).iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(got, want, "{name} is not the file the numbers were measured on; rerun fixtures/colour/make.sh");
        }
    }

    /// The range rule, priced. Full range read as limited squeezes every value
    /// toward the middle, so the error grows with brightness.
    #[test]
    fn assuming_limited_for_full_range_data_costs_more_than_ten() {
        let believed = color::choose(None, None, 480);
        assert_eq!(believed.range, color::Range::Limited);
        let p = price((color::Matrix::Bt601, color::Range::Full), &believed);
        assert!(p.worst >= 10, "full-range data read as limited costs only {} code values", p.worst);
        assert!(p.over_one > 30, "only {} channels are off by more than one", p.over_one);
    }
}

fn main() -> ExitCode {
    let mut report = String::new();
    let mut failures: Vec<String> = Vec::new();

    let cases: [(&str, Option<color::Matrix>, Option<color::Range>, usize, (color::Matrix, color::Range), bool); 5] = [
        (
            "matched: BT.601 data, 480 lines, no metadata",
            None,
            None,
            480,
            (color::Matrix::Bt601, color::Range::Limited),
            true,
        ),
        (
            "601 data in a 720-line file, no metadata",
            None,
            None,
            720,
            (color::Matrix::Bt601, color::Range::Limited),
            false,
        ),
        (
            "709 data in a 480-line file, no metadata",
            None,
            None,
            480,
            (color::Matrix::Bt709, color::Range::Limited),
            false,
        ),
        (
            "full-range data, 480 lines, no full-range flag",
            None,
            None,
            480,
            (color::Matrix::Bt601, color::Range::Full),
            false,
        ),
        (
            "601 data in a 720-line file with the matrix declared",
            Some(color::Matrix::Bt601),
            None,
            720,
            (color::Matrix::Bt601, color::Range::Limited),
            true,
        ),
    ];

    let _ = writeln!(report, "colours priced: {} (a grey ramp, the primaries and secondaries at full and half, two surfaces)", colours().len());

    for (label, declared, declared_range, height, made, must_be_exact) in cases {
        let believed = color::choose(declared, declared_range, height);
        let p = price(made, &believed);
        let _ = writeln!(report, "\n== {label} ==============================================");
        let _ = writeln!(
            report,
            "  the tree believes {:?} and {:?} for a {height}-line frame",
            believed.matrix, believed.range
        );
        match &believed.note {
            Some(n) => {
                let _ = writeln!(report, "  it says so, in the words the person sees: \"{n}\"");
            }
            None => {
                let _ = writeln!(report, "  it says nothing, which is right when the metadata was there");
            }
        }
        let _ = writeln!(
            report,
            "  {} channels of {} are off by more than one code value; {} of {} colours come back wrong; worst {} code values: {}{}",
            p.over_one,
            colours().len() * 3,
            p.colours_wrong,
            colours().len(),
            p.worst,
            p.worst_at,
            if p.worst_at.is_empty() { "" } else { "" }
        );
        if must_be_exact {
            if p.worst > 1 {
                failures.push(format!("{label}: the assumption matches how the data was made, and the round trip is off by {} code values", p.worst));
            }
        } else if p.over_one == 0 {
            failures.push(format!("{label}: the assumption does not match the data and nothing came back wrong, so this case is not looking"));
        }
    }

    // The whole path, on a real file, against an oracle made under the same
    // assumption, so that what is left to differ is the arithmetic.
    let mut assume: Option<color::Matrix> = None;
    let mut range: Option<color::Range> = None;
    let mut out: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--assume" => match it.next().as_deref() {
                Some("601") => assume = Some(color::Matrix::Bt601),
                Some("709") => assume = Some(color::Matrix::Bt709),
                Some("2020") => assume = Some(color::Matrix::Bt2020),
                other => failures.push(format!("--assume takes 601, 709 or 2020, and got {other:?}")),
            },
            "--range" => match it.next().as_deref() {
                Some("limited") => range = Some(color::Range::Limited),
                Some("full") => range = Some(color::Range::Full),
                other => failures.push(format!("--range takes limited or full, and got {other:?}")),
            },
            "--rgb-out" => out = it.next(),
            _ => positional.push(a),
        }
    }
    if positional.len() >= 2 {
        let (file, oracle) = (&positional[0], &positional[1]);
        match real_file(file, oracle, assume, range, out.as_deref(), &mut report) {
            Ok(()) => {}
            Err(e) => failures.push(format!("real file {file}: {e}")),
        }
    } else {
        let _ = writeln!(
            report,
            "\nno file given, so the real-file case did not run: pass [--assume 601|709|2020] [--range limited|full] [--rgb-out PATH] <file> <ffmpeg-rgb24.raw>"
        );
    }

    print!("{report}");
    if failures.is_empty() {
        println!("\nPASS: the colour guess is priced in code values");
        ExitCode::SUCCESS
    } else {
        println!("\nFAIL:");
        for f in &failures {
            println!("  - {f}");
        }
        ExitCode::FAILURE
    }
}

fn matrix_name(m: color::Matrix) -> &'static str {
    match m {
        color::Matrix::Bt601 => "bt601",
        color::Matrix::Bt709 => "bt709",
        color::Matrix::Bt2020 => "bt2020",
    }
}

fn range_name(r: color::Range) -> &'static str {
    match r {
        color::Range::Limited => "tv",
        color::Range::Full => "pc",
    }
}

/// How far two conversions of the same bytes land apart when both are told the
/// same matrix and range. It is not zero: this tree carries Kr and Kb at three
/// decimals and ffmpeg carries them exactly, so what is left is rounding, and it
/// has a ceiling. Three code values is where the pinned fixtures sit today; the
/// point of the number is that it does not grow.
const ROUNDING_CEILING: i32 = 3;

fn real_file(
    file: &str,
    oracle: &str,
    assume: Option<color::Matrix>,
    range: Option<color::Range>,
    out: Option<&str>,
    report: &mut String,
) -> Result<(), String> {
    let mut src = Source::open(file).map_err(|e| e.to_string())?;
    let (w, h) = (src.width(), src.height());
    let tree = src.color_choice();
    // What this comparison is told to believe. Forcing it is the point: the oracle
    // is ffmpeg, and ffmpeg guesses on an untagged file too, so an oracle left to
    // its own guess prices the guess instead of the arithmetic.
    let (bm, br) = (assume.unwrap_or(tree.matrix), range.unwrap_or(tree.range));
    let belief = color::choose(Some(bm), Some(br), h);
    let _ = writeln!(report, "\n== {file} ==============");
    let _ = writeln!(report, "  {w}x{h}; the tree believes {:?} with {:?}", tree.matrix, tree.range);
    match &tree.note {
        Some(n) => {
            let _ = writeln!(report, "  it says so, in the words the person sees: \"{n}\"");
        }
        None => {
            let _ = writeln!(report, "  it says nothing, which is right when the file declared both");
        }
    }
    if (bm, br) != (tree.matrix, tree.range) {
        let _ = writeln!(
            report,
            "  note: this is a what-if. The tree believes {:?} with {:?} and this run converts as if {:?} with {:?}",
            tree.matrix, tree.range, bm, br
        );
    }
    let _ = writeln!(
        report,
        "  this comparison believes {:?} with {:?}, so the oracle has to be made that way:",
        belief.matrix, belief.range
    );
    let _ = writeln!(
        report,
        "    ffmpeg -i {file} -vf \"scale=in_color_matrix={}:in_range={},format=rgb24\" -f rawvideo -pix_fmt rgb24 {oracle}",
        matrix_name(belief.matrix),
        range_name(belief.range)
    );
    let (_, frame) = src
        .next_frame()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "the file has no frames".to_string())?;
    let (stride_y, stride_c) = frame.strides();
    let mut ours = vec![0u8; w * h * 3];
    color::yuv420p_to_rgb24(&frame.y, &frame.u, &frame.v, w, h, stride_y, stride_c, belief.matrix, belief.range, &mut ours);
    // Our own picture, written out, so the same bytes can be converted by another
    // tool under a named matrix and the two compared.
    if let Some(path) = out {
        std::fs::write(path, &ours).map_err(|e| format!("writing {path}: {e}"))?;
        let _ = writeln!(report, "  our rgb24 written to {path}");
    }
    let theirs = std::fs::read(oracle).map_err(|e| format!("reading {oracle}: {e}"))?;
    if theirs.len() < ours.len() {
        return Err(format!(
            "the oracle holds {} bytes and the frame needs {}; the oracle is not this frame at this size",
            theirs.len(),
            ours.len()
        ));
    }
    let mut differ = 0usize;
    let mut worst = 0i32;
    let mut worst_at = (0usize, 0usize);
    let mut total: i64 = 0;
    for i in 0..w * h {
        let mut this = 0;
        for k in 0..3 {
            let a = ours[i * 3 + k] as i32;
            let b = theirs[i * 3 + k] as i32;
            let e = (a - b).abs();
            total += e as i64;
            this = this.max(e);
            if e > worst {
                worst = e;
                worst_at = (i % w, i / w);
            }
        }
        if this > 0 {
            differ += 1;
        }
    }
    let _ = writeln!(
        report,
        "  against that oracle: {differ} of {} pixels differ at all, mean error {:.3} code values, worst {worst} at ({}, {})",
        w * h,
        total as f64 / (w * h * 3) as f64,
        worst_at.0,
        worst_at.1
    );
    if differ == 0 {
        let _ = writeln!(report, "  the two pictures are the same picture");
    }
    if worst > ROUNDING_CEILING {
        return Err(format!(
            "off by {worst} code values at ({}, {}), past the {ROUNDING_CEILING} that two conversions of the same bytes land within. If the oracle was made without the matrix and range above forced, this is the guess being priced and not the arithmetic",
            worst_at.0, worst_at.1
        ));
    }
    Ok(())
}
