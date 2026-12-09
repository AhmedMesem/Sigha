//! The colour conversion, proved without the external tool.
//!
//! `harness/src/bin/color_probe.rs` compares this tree's picture against the
//! external tool's on the pinned full-page fixtures, and that comparison needs
//! the tool on the machine. The tool is on its way out of the tree, so the part
//! a build without it can still prove lives here: a small corpus, generated once
//! by the tool with the matrix and range forced, with the tool's RGB of the same
//! frame committed beside it. Forcing the belief is the whole point, because the
//! tool guesses on an untagged file too and an oracle left to its own guess
//! prices the guess instead of the arithmetic.
//!
//! The cases are the paths `color::choose` can take and the paths a file can
//! declare: a frame with no colour metadata at SD size (guessed BT.601), the
//! same at HD size (guessed BT.709), a file that declares BT.709, one that
//! declares BT.601 where the height rule would have said 709, and one that
//! declares full range. Each one also says whether the person is told anything:
//! a file that declared its colour must be told nothing.
//!
//! The corpus is in `harness/fixtures/colour/small/` and its README carries the
//! commands that made it. Nothing here runs the external tool.

use sigha_base::hash::sha2::sha256;
use sigha_codecs::media::video::{color, source::Source};

/// How far two conversions of the same bytes land apart when both are told the
/// same matrix and range. Not zero: this tree carries Kr and Kb at three
/// decimals and the other side carries them exactly, so what is left is
/// rounding. `ROUNDING_CEILING` in the probe is the same number, and the point
/// of it is that it does not grow.
const ROUNDING_CEILING: i32 = 3;

struct Case {
    file: &'static str,
    width: usize,
    height: usize,
    matrix: color::Matrix,
    range: color::Range,
    /// What the person is told, or `None` when the file declared both.
    note: Option<&'static str>,
    mp4_sha256: &'static str,
    rgb_sha256: &'static str,
}

const CASES: &[Case] = &[
    Case {
        file: "a-untagged-64x48.mp4",
        width: 64,
        height: 48,
        matrix: color::Matrix::Bt601,
        range: color::Range::Limited,
        note: Some("assumed BT.601 and limited range for an SD frame with no colour metadata"),
        mp4_sha256: "cd61a95978b2c2f12d973cff122b227202e0017478de9ba2ee75744d9795ec81",
        rgb_sha256: "1e67b36e2117bb16e0aaae24e028944dc9ca2cf5d1daa2c3dc2a726097c62011",
    },
    Case {
        file: "b-tagged-709-64x48.mp4",
        width: 64,
        height: 48,
        matrix: color::Matrix::Bt709,
        range: color::Range::Limited,
        note: None,
        mp4_sha256: "2ebd8aac3b513dd57a465c836cbfa79f01dbd613633adbcd9a3a345d6ee3c86e",
        rgb_sha256: "23eac90fdeb4d4c7e02ddc74ee2d46d7d4fc49e66da43d1f499eca7b95deec40",
    },
    Case {
        file: "c-tagged-601-64x48.mp4",
        width: 64,
        height: 48,
        matrix: color::Matrix::Bt601,
        range: color::Range::Limited,
        note: None,
        mp4_sha256: "0f40f724a99534ffaab85a70c04410a2e5d65952369df07ab16aef3bcb954a58",
        rgb_sha256: "1e67b36e2117bb16e0aaae24e028944dc9ca2cf5d1daa2c3dc2a726097c62011",
    },
    Case {
        file: "d-tagged-709-pc-64x48.mp4",
        width: 64,
        height: 48,
        matrix: color::Matrix::Bt709,
        range: color::Range::Full,
        note: None,
        mp4_sha256: "b3fcbc58a4d9c6acefb6e964825c845ac291e3e9f3fcb5a08b8c053f371f4aea",
        rgb_sha256: "088c549dc41acb52240ff73ba40331b94df03356ca94b70bab16bfd6db1a9622",
    },
    Case {
        file: "e-untagged-64x720.mp4",
        width: 64,
        height: 720,
        matrix: color::Matrix::Bt709,
        range: color::Range::Limited,
        note: Some("assumed BT.709 and limited range for an HD frame with no colour metadata"),
        mp4_sha256: "687c2617278e3378a53809b9dec90279a7d9865ab6cd7f235a14ea67aeba5133",
        rgb_sha256: "3962307e338b65b69508a90a98474e64a375ad5931e9410fecb1812aadff4224",
    },
];

fn dir() -> String {
    "harness/fixtures/colour/small".to_string()
}

fn sha_hex(data: &[u8]) -> String {
    sha256(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// The corpus is the evidence for every number this test prints. If a byte
/// moves, the number was measured on something else.
#[test]
fn the_corpus_is_the_bytes_the_numbers_came_from() {
    for case in CASES {
        let movie = format!("{}/{}", dir(), case.file);
        let rgb = format!("{}/{}.rgb", dir(), case.file.trim_end_matches(".mp4"));
        for (path, want) in [(movie, case.mp4_sha256), (rgb, case.rgb_sha256)] {
            let data = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {path}: {e}"));
            assert_eq!(sha_hex(&data), want, "{path} is not the file the numbers were measured on");
        }
    }
}

/// Every case converts within the rounding ceiling, and the frame it converts is
/// the frame the oracle holds.
#[test]
fn the_tree_reads_every_colour_path_the_same_way_the_oracle_was_made() {
    let mut told = 0;
    let mut silent = 0;
    for case in CASES {
        let file = format!("{}/{}", dir(), case.file);
        let mut src = Source::open(&file).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!((src.width(), src.height()), (case.width, case.height), "{file}: size");

        let choice = src.color_choice();
        assert_eq!(choice.matrix, case.matrix, "{file}: matrix");
        assert_eq!(choice.range, case.range, "{file}: range");
        assert_eq!(
            choice.note.as_deref(),
            case.note,
            "{file}: what the person is told. A file that declared both must be told nothing, \
             and a file that declared neither must be told what was assumed"
        );
        if case.note.is_some() {
            told += 1;
        } else {
            silent += 1;
        }

        let (_, frame) = src
            .next_frame()
            .unwrap_or_else(|e| panic!("{file}: {e}"))
            .unwrap_or_else(|| panic!("{file}: no frames"));
        let (stride_y, stride_c) = frame.strides();
        let mut ours = vec![0u8; case.width * case.height * 3];
        color::yuv420p_to_rgb24(
            &frame.y,
            &frame.u,
            &frame.v,
            case.width,
            case.height,
            stride_y,
            stride_c,
            choice.matrix,
            choice.range,
            &mut ours,
        );

        let oracle_path = format!("{}/{}.rgb", dir(), case.file.trim_end_matches(".mp4"));
        let theirs = std::fs::read(&oracle_path).unwrap_or_else(|e| panic!("reading {oracle_path}: {e}"));
        assert_eq!(
            theirs.len(),
            ours.len(),
            "{oracle_path} holds {} bytes and a {w}x{h} frame needs {}",
            theirs.len(),
            ours.len(),
            w = case.width,
            h = case.height
        );

        let mut worst = 0i32;
        let mut at = (0usize, 0usize);
        for i in 0..case.width * case.height {
            for k in 0..3 {
                let e = (ours[i * 3 + k] as i32 - theirs[i * 3 + k] as i32).abs();
                if e > worst {
                    worst = e;
                    at = (i % case.width, i / case.width);
                }
            }
        }
        assert!(
            worst <= ROUNDING_CEILING,
            "{file}: off by {worst} code values at ({}, {}), past the {ROUNDING_CEILING} that two \
             conversions of the same bytes land within. Either the conversion moved, or the oracle \
             was made without the matrix and range this case declares",
            at.0,
            at.1
        );
    }
    assert!(
        told > 0 && silent > 0,
        "the corpus has to hold both a file that declared its colour and one that did not: \
         {told} told, {silent} silent"
    );
}
