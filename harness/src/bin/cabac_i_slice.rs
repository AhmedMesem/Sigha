//! Compare one CABAC slice against a bin trace taken from another decoder.
//!
//! The trace is not our own output. It was produced by the reference decoder
//! with its tracing on: for every bin, the context state the bin was read
//! against, the value of MPS, and codIRange and codIOffset after
//! renormalisation. Two decoders that agree bin for bin on those four numbers
//! are reading the same contexts in the same order, which is the property the
//! rest of the decoder rests on and the one that is invisible from outside.
//!
//! The fixtures are pinned in `harness/fixtures/cabac`, and `make.sh` there
//! says how they were made. Two slices are checked:
//!
//! - slice 0 of the standard's own test sequence, for the first 18000 bins.
//!   That covers every divergence this decoder had while it was being fixed,
//!   the last of which was at bin 14946, so a regression anywhere in that work
//!   turns this red.
//! - slice 1 of the same picture, which begins in the middle of a row and so
//!   starts with a neighbour in the previous slice. Its first 18000 bins are
//!   compared, the same window as slice 0. The whole slice agrees with the
//!   reference trace today, all 137695 bins, so the window is a size choice and
//!   not the point where agreement stops.
//!
//! A bypass bin is compared by its place in the sequence only. The reference
//! prints its range and offset before reading the bin and this decoder records
//! them after, so the numbers are a bin apart and comparing them would be
//! comparing two different moments.

use std::path::{Path, PathBuf};

use sigha_codecs::media::video::h264::{cabac_i, cabac_res::Bin, nal, pps, slice, sps};

/// One fixture pair: an Annex B stream and the trace of the slice it holds.
struct Fixture {
    label: &'static str,
    stream: &'static str,
    trace: &'static str,
}

const FIXTURES: [Fixture; 2] = [
    Fixture { label: "slice 0", stream: "vss-slice0.264", trace: "vss-slice0.bins" },
    Fixture { label: "slice 1", stream: "vss-slice1.264", trace: "vss-slice1.bins" },
];

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/cabac")
}

/// The trace file: the eight byte magic, a count, then one little endian u32
/// per bin holding state in bits 0..6, MPS in bit 6, codIRange in bits 7..16,
/// codIOffset in bits 16..25, and the bypass flag in bit 25.
fn read_trace(path: &Path) -> Vec<Bin> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(bytes.len() >= 12, "{}: shorter than a header", path.display());
    assert_eq!(&bytes[0..8], b"SIGHABIN", "{}: not a bin trace", path.display());
    let count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    assert_eq!(
        bytes.len(),
        12 + 4 * count,
        "{}: header says {count} bins and the file holds another length",
        path.display()
    );
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let b = 12 + 4 * i;
        let v = u32::from_le_bytes([bytes[b], bytes[b + 1], bytes[b + 2], bytes[b + 3]]);
        out.push(Bin {
            state: (v & 0x3f) as u8,
            mps: ((v >> 6) & 1) as u8,
            range: ((v >> 7) & 0x1ff) as u16,
            offset: ((v >> 16) & 0x1ff) as u16,
            bypass: ((v >> 25) & 1) != 0,
        });
    }
    out
}

/// Decode the first slice of the stream with bin recording on.
fn decode(path: &Path) -> Vec<Bin> {
    let data = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let units = nal::split_annex_b(&data);
    let sps_unit = units.iter().find(|n| n.kind == 7).expect("a sequence parameter set");
    let pps_unit = units.iter().find(|n| n.kind == 8).expect("a picture parameter set");
    let s = sps::parse(&sps_unit.rbsp()).expect("parse the sequence parameter set");
    let p = pps::parse(&pps_unit.rbsp()).expect("parse the picture parameter set");
    assert!(p.cabac, "this check is about a CABAC stream, and this one is not");
    let unit = units
        .iter()
        .find(|n| n.kind == 1 || n.kind == 5)
        .expect("a coded slice");
    let bytes = unit.rbsp();
    let h = slice::parse(&bytes, &s, &p, unit.kind, 1).expect("parse the slice header");
    // The engine starts after the slice header, and the header length is what
    // the parser reports rather than something this check counts itself.
    let mut data = nal::Rbsp::new(&bytes);
    for _ in 0..h.header_bits {
        let _ = data.u(1).expect("skip the slice header");
    }
    let mut reader = cabac_i::CabacI::new(data, &s, &p, &h).expect("open the reader");
    let mut t = sigha_codecs::media::video::h264::cabac_res::Tuning::default();
    t.record = true;
    reader.set_tuning(t);
    reader.decode_slice(h.first_mb_in_slice as usize).expect("read the slice");
    reader.bins().to_vec()
}

fn compare(label: &str, ours: &[Bin], want: &[Bin]) -> usize {
    if ours.len() < want.len() {
        println!(
            "{label}: the trace describes {} bins and the decode produced {}, so the slice ended early",
            want.len(),
            ours.len()
        );
        return want.len();
    }
    let mut bad = 0usize;
    for i in 0..want.len() {
        let (a, b) = (ours[i], want[i]);
        let ok = if a.bypass || b.bypass {
            a.bypass == b.bypass
        } else {
            a.bypass == b.bypass && a.state == b.state && a.mps == b.mps && a.range == b.range && a.offset == b.offset
        };
        if !ok {
            bad += 1;
            if bad <= 5 {
                println!(
                    "{label}: bin {i}: expected bypass {} state {} mps {} range {} offset {}, got bypass {} state {} mps {} range {} offset {}",
                    b.bypass, b.state, b.mps, b.range, b.offset, a.bypass, a.state, a.mps, a.range, a.offset
                );
            }
        }
    }
    if bad == 0 {
        println!("{label}: {} bins compared, none differ", want.len());
    } else {
        println!("{label}: {bad} of {} bins differ", want.len());
    }
    bad
}

fn main() {
    let dir = fixture_dir();
    let mut bad = 0usize;
    for f in FIXTURES {
        let want = read_trace(&dir.join(f.trace));
        let ours = decode(&dir.join(f.stream));
        bad += compare(f.label, &ours, &want);
    }
    if bad > 0 {
        println!("cabac_i_slice: {bad} bins differ from the reference trace");
        std::process::exit(1);
    }
}
