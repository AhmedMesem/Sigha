//! Pins what the font reader returns, so moving its byte reads onto the shared
//! reader cannot change an answer without this test saying so.
//!
//! Each shipped font is parsed whole, cut at spread-out lengths, and changed at
//! seeded bytes (half of them inside the table directory, where a wrong byte
//! matters most). For every parse that succeeds, a fixed set of questions is
//! asked (names, metrics, cmap lookups, bounding boxes, advances, outlines for
//! the first glyphs) and the answers go into one hash per font. A refusal goes
//! in as its text. A panic is counted, never hidden.

use sigha_base::font::{Font, OutlineSink};

const FILES: [&str; 6] = [
    "LiberationSans-Regular.ttf",
    "LiberationSans-Bold.ttf",
    "DejaVuSansMono-Regular.ttf",
    "DejaVuSansMono-Bold.ttf",
    "NotoNaskhArabic-Regular.ttf",
    "NotoNaskhArabic-Bold.ttf",
];

fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

struct Rec<'a>(&'a mut u64);

impl OutlineSink for Rec<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        fnv(self.0, b"M");
        fnv(self.0, &x.to_bits().to_le_bytes());
        fnv(self.0, &y.to_bits().to_le_bytes());
    }
    fn line_to(&mut self, x: f32, y: f32) {
        fnv(self.0, b"L");
        fnv(self.0, &x.to_bits().to_le_bytes());
        fnv(self.0, &y.to_bits().to_le_bytes());
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        fnv(self.0, b"Q");
        for v in [x1, y1, x, y] {
            fnv(self.0, &v.to_bits().to_le_bytes());
        }
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        fnv(self.0, b"C");
        for v in [x1, y1, x2, y2, x, y] {
            fnv(self.0, &v.to_bits().to_le_bytes());
        }
    }
    fn close(&mut self) {
        fnv(self.0, b"Z");
    }
}

fn ask(h: &mut u64, data: &[u8]) {
    let font = match Font::parse(data) {
        Ok(f) => f,
        Err(e) => {
            fnv(h, b"err");
            fnv(h, e.as_bytes());
            return;
        }
    };
    fnv(h, b"ok");
    fnv(h, format!("{:?}", (font.units_per_em(), font.ascender(), font.descender(), font.line_gap(), font.num_glyphs())).as_bytes());
    fnv(h, format!("{:?}", (font.global_bbox(), font.capital_height(), font.postscript_name(), font.is_cff(), font.cmap_is_byte_indexed())).as_bytes());
    for cp in [0x20u32, 0x41, 0x7a, 0xe9, 0x627, 0x644, 0x20ac, 0x1f600] {
        fnv(h, format!("{:?}", font.glyph_index(cp)).as_bytes());
    }
    let n = u32::from(font.num_glyphs()).min(60) as u16;
    for gid in (0..n).chain([n.saturating_add(100), u16::MAX]) {
        fnv(h, format!("{:?}", (font.glyph_hor_advance(gid), font.glyph_lsb_bbox(gid), font.glyph_bbox(gid), font.glyph_data(gid).len())).as_bytes());
        let bb = font.outline(gid, &mut Rec(h));
        fnv(h, format!("{bb:?}").as_bytes());
    }
}

#[test]
fn the_font_reader_returns_what_it_returned_before_its_reads_moved() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut got: Vec<u64> = Vec::new();
    let mut reads = 0usize;
    let mut panics = Vec::new();
    for (n, name) in FILES.iter().enumerate() {
        let good = std::fs::read(dir.join(name)).unwrap_or_default();
        assert!(good.len() > 1000, "{name} is missing");
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        ask(&mut h, &good);
        reads += 1;
        let step = good.len() / 120;
        for len in (0..good.len()).step_by(step.max(1)).chain(0..300) {
            ask(&mut h, good.get(..len).unwrap_or(&[]));
            reads += 1;
        }
        let mut seed = 0x9e37_79b9_7f4a_7c15u64 ^ (n as u64);
        for i in 0..90u64 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let span = if i % 2 == 0 { 400u64 } else { good.len() as u64 };
            let at = (seed % span) as usize;
            for v in [0x00u8, 0xff, 0x7f] {
                let mut bad = good.clone();
                if let Some(b) = bad.get_mut(at) {
                    *b = v;
                }
                match std::panic::catch_unwind(|| {
                    let mut hh = 0u64;
                    ask(&mut hh, &bad);
                    hh
                }) {
                    Ok(x) => fnv(&mut h, &x.to_le_bytes()),
                    Err(_) => {
                        panics.push(format!("{name} byte {at} = {v:02x}"));
                        fnv(&mut h, b"panic")
                    }
                }
                reads += 1;
            }
        }
        got.push(h);
    }
    eprintln!("font corpus: {reads} reads, {} panics, hashes {got:016x?}", panics.len());
    for p in panics.iter().take(5) {
        eprintln!("  PANIC {p}");
    }
    assert!(panics.is_empty(), "{} panics", panics.len());
    assert_eq!(got, PINNED, "{reads} reads");
}

// Taken from the reader before its be16/be32 moved to the shared reader.
const PINNED: [u64; 6] = [
    0x90f0_375c_e588_dafc,
    0x1a7c_ce1a_763b_6424,
    0x6728_6f51_a7bc_f269,
    0x017e_e29f_5ba1_a870,
    0xa292_25cf_c5be_8cff,
    0x2f84_3b6f_a749_44b9,
];
