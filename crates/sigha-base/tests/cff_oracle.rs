//! The CFF charstring interpreter, checked against outlines it did not produce.
//!
//! `fixtures/font/LinLibertine_R.oracle.txt` holds the outlines of eight glyphs, and for every
//! glyph in the font the count of each drawing command and the sum of the absolute
//! coordinates, all taken from an independent decoder run over the same file. A dropped
//! curve, a hint operator that eats the stack, or a wrong subroutine bias moves a count or a
//! coordinate and fails here. The coordinates are compared to 0.01, because the charstring
//! numbers include 16.16 fractions.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use sigha_base::font::{Font, OutlineSink};

type Ops = Vec<(char, Vec<f32>)>;
type Group = (u32, u16, Ops);

#[derive(Default)]
struct Rec {
    ops: Ops,
}

impl OutlineSink for Rec {
    fn move_to(&mut self, x: f32, y: f32) {
        self.ops.push(('M', vec![x, y]));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.ops.push(('L', vec![x, y]));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.ops.push(('Q', vec![x1, y1, x, y]));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.ops.push(('C', vec![x1, y1, x2, y2, x, y]));
    }
    fn close(&mut self) {
        self.ops.push(('Z', vec![]));
    }
}

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/font")
}

fn font() -> Font {
    let bytes = std::fs::read(root().join("LinLibertine_R.otf")).expect("fixture font is missing");
    Font::parse(&bytes).expect("the font parses")
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.01
}

#[test]
fn the_face_is_cff_and_has_no_glyf_outlines() {
    let f = font();
    assert!(f.is_cff());
    assert!(!f.has_table(b"glyf"));
    assert_eq!(f.num_glyphs(), 2674);
}

#[test]
fn eight_glyphs_draw_the_outline_the_independent_decoder_drew() {
    let f = font();
    let text = std::fs::read_to_string(root().join("LinLibertine_R.oracle.txt")).expect("oracle");
    let mut seen = 0;
    let mut cur: Option<Group> = None;
    let mut groups: Vec<Group> = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.starts_with("sweep")) {
        let mut it = line.split_whitespace();
        let head = it.next().unwrap_or("");
        if head == "glyph" {
            if let Some(g) = cur.take() {
                groups.push(g);
            }
            let cp: u32 = it.next().and_then(|v| v.parse().ok()).expect("code point");
            let gid: u16 = it.next().and_then(|v| v.parse().ok()).expect("gid");
            cur = Some((cp, gid, Vec::new()));
        } else if let Some((_, _, ops)) = cur.as_mut() {
            let nums: Vec<f32> = it.filter_map(|v| v.parse().ok()).collect();
            ops.push((head.chars().next().unwrap_or('?'), nums));
        }
    }
    groups.extend(cur.take());
    assert_eq!(groups.len(), 8);
    for (cp, gid, want) in groups {
        assert_eq!(f.glyph_index(cp), Some(gid), "cmap for U+{cp:04X}");
        let mut rec = Rec::default();
        assert!(f.outline(gid, &mut rec).is_some(), "U+{cp:04X} has an outline");
        assert_eq!(rec.ops.len(), want.len(), "U+{cp:04X}: number of drawing commands");
        for (i, ((gc, gv), (wc, wv))) in rec.ops.iter().zip(&want).enumerate() {
            assert_eq!(gc, wc, "U+{cp:04X} command {i}");
            assert_eq!(gv.len(), wv.len(), "U+{cp:04X} command {i}");
            for (a, b) in gv.iter().zip(wv) {
                assert!(near(*a, *b), "U+{cp:04X} command {i}: {a} vs {b}");
            }
        }
        seen += 1;
    }
    assert_eq!(seen, 8);
}

#[test]
fn every_glyph_has_the_command_counts_and_coordinate_sum_the_decoder_found() {
    let f = font();
    let text = std::fs::read_to_string(root().join("LinLibertine_R.oracle.txt")).expect("oracle");
    let mut checked = 0usize;
    let mut bad: Vec<String> = Vec::new();
    for line in text.lines().filter(|l| l.starts_with("sweep")) {
        let v: Vec<f64> = line.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
        let (gid, m, l, c, z, sum) = (v[0] as u16, v[1] as usize, v[2] as usize, v[3] as usize, v[4] as usize, v[5]);
        let mut rec = Rec::default();
        let _ = f.outline(gid, &mut rec);
        let n = |k: char| rec.ops.iter().filter(|(o, _)| *o == k).count();
        let got_sum: f64 = rec.ops.iter().flat_map(|(_, a)| a.iter()).map(|x| f64::from(x.abs())).sum();
        let ok = (n('M'), n('L'), n('C'), n('Z')) == (m, l, c, z) && n('Q') == 0 && (got_sum - sum).abs() <= 0.01 * (1.0 + (rec.ops.len() as f64));
        if !ok && bad.len() < 10 {
            bad.push(format!("gid {gid}: got M{} L{} C{} Z{} sum {got_sum:.2}, want M{m} L{l} C{c} Z{z} sum {sum}", n('M'), n('L'), n('C'), n('Z')));
        }
        checked += 1;
    }
    assert_eq!(checked, 2674);
    assert!(bad.is_empty(), "{} shown: {bad:#?}", bad.len());
}

#[test]
fn cut_and_changed_copies_of_the_cff_font_never_panic() {
    let bytes = std::fs::read(root().join("LinLibertine_R.otf")).expect("fixture font");
    let ask = |d: &[u8]| {
        if let Ok(f) = Font::parse(d) {
            for gid in [0u16, 1, 41, 70, 500, 2000, 2673, 9999] {
                let _ = f.outline(gid, &mut Rec::default());
            }
        }
    };
    let mut panics = 0;
    for len in (0..bytes.len()).step_by((bytes.len() / 300).max(1)).chain(0..400) {
        if std::panic::catch_unwind(|| ask(bytes.get(..len).unwrap_or(&[]))).is_err() {
            panics += 1;
        }
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    for i in 0..300u64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        // half inside the sfnt header and table directory, half anywhere
        let span = if i % 2 == 0 { 400u64 } else { bytes.len() as u64 };
        let mut bad = bytes.clone();
        if let Some(b) = bad.get_mut((seed % span) as usize) {
            *b = [0u8, 0xff, 0x7f][(seed >> 20) as usize % 3];
        }
        if std::panic::catch_unwind(|| ask(&bad)).is_err() {
            panics += 1;
        }
    }
    assert_eq!(panics, 0);
}
