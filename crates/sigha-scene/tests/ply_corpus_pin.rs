//! Pins what the ply reader returns, so moving its byte reads onto the shared
//! reader cannot change an answer without this test saying so.
//!
//! Four files: ascii, binary little endian, binary big endian, and a binary
//! one with a list-typed count of each width. Every property type is used.
//! Each is read whole, cut at every length, and changed at seeded bytes; every
//! outcome (the mesh and report as text, or the refusal) goes into one hash per
//! file. A panic is counted, never hidden.

use sigha_scene::mesh::ply;

const PROPS: [(&str, &str); 10] = [
    ("x", "float"),
    ("y", "float"),
    ("z", "float"),
    ("a", "char"),
    ("b", "uchar"),
    ("c", "short"),
    ("d", "ushort"),
    ("e", "int"),
    ("f", "uint"),
    ("g", "double"),
];

fn put(out: &mut Vec<u8>, ty: &str, v: f64, be: bool) {
    macro_rules! w {
        ($t:ty) => {{
            let x = v as $t;
            out.extend_from_slice(&if be { x.to_be_bytes() } else { x.to_le_bytes() });
        }};
    }
    match ty {
        "char" => w!(i8),
        "uchar" => w!(u8),
        "short" => w!(i16),
        "ushort" => w!(u16),
        "int" => w!(i32),
        "uint" => w!(u32),
        "float" => w!(f32),
        _ => w!(f64),
    }
}

fn file(enc: &str, count_ty: &str, idx_ty: &str) -> Vec<u8> {
    let be = enc == "binary_big_endian";
    let ascii = enc == "ascii";
    let verts = 5usize;
    let mut out = format!("ply\nformat {enc} 1.0\ncomment pinned\nelement vertex {verts}\n").into_bytes();
    for (n, t) in PROPS {
        out.extend_from_slice(format!("property {t} {n}\n").as_bytes());
    }
    out.extend_from_slice(format!("element face 3\nproperty list {count_ty} {idx_ty} vertex_indices\nend_header\n").as_bytes());
    for i in 0..verts {
        for (k, (_, t)) in PROPS.iter().enumerate() {
            let v = (i as f64 + 1.0) * (k as f64 + 0.5) - 3.0;
            let v = if matches!(*t, "uchar" | "ushort" | "uint") { v.abs() } else { v };
            if ascii {
                out.extend_from_slice(format!("{} ", v.trunc() + if t.starts_with('f') || *t == "double" { 0.25 } else { 0.0 }).as_bytes());
            } else {
                put(&mut out, t, v, be);
            }
        }
        if ascii {
            out.push(b'\n');
        }
    }
    for f in [[0usize, 1, 2], [1, 2, 3], [2, 3, 4]] {
        if ascii {
            out.extend_from_slice(format!("3 {} {} {}\n", f[0], f[1], f[2]).as_bytes());
        } else {
            put(&mut out, count_ty, 3.0, be);
            for v in f {
                put(&mut out, idx_ty, v as f64, be);
            }
        }
    }
    out
}

fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
}

fn outcome(h: &mut u64, data: &[u8]) {
    match ply::read(data) {
        Ok((mesh, report)) => {
            fnv(h, b"ok");
            fnv(h, format!("{mesh:?}").as_bytes());
            fnv(h, format!("{report:?}").as_bytes());
        }
        Err(e) => {
            fnv(h, b"err");
            fnv(h, format!("{e:?}").as_bytes());
        }
    }
}

#[test]
fn the_ply_reader_returns_what_it_returned_before_its_reads_moved() {
    let corpus = [
        file("ascii", "uchar", "int"),
        file("binary_little_endian", "uchar", "int"),
        file("binary_big_endian", "ushort", "uint"),
        file("binary_little_endian", "int", "short"),
    ];
    for (n, f) in corpus.iter().enumerate() {
        assert!(ply::read(f).is_ok(), "fixture {n} must read, or the pin measures only refusals");
    }
    let mut got: Vec<u64> = Vec::new();
    let mut reads = 0usize;
    let mut panics = Vec::new();
    for (n, good) in corpus.iter().enumerate() {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        outcome(&mut h, good);
        reads += 1;
        for len in 0..good.len() {
            outcome(&mut h, good.get(..len).unwrap_or(&[]));
            reads += 1;
        }
        let mut seed = 0x9e37_79b9_7f4a_7c15u64 ^ (n as u64);
        for _ in 0..150 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let at = (seed % good.len() as u64) as usize;
            for v in [0x00u8, 0xff, 0x7f] {
                let mut bad = good.clone();
                if let Some(b) = bad.get_mut(at) {
                    *b = v;
                }
                match std::panic::catch_unwind(|| {
                    let mut hh = 0u64;
                    outcome(&mut hh, &bad);
                    hh
                }) {
                    Ok(x) => fnv(&mut h, &x.to_le_bytes()),
                    Err(_) => {
                        panics.push(format!("file {n} byte {at} = {v:02x}"));
                        fnv(&mut h, b"panic")
                    }
                }
                reads += 1;
            }
        }
        got.push(h);
    }
    eprintln!("ply corpus: {reads} reads, {} panics, hashes {got:016x?}", panics.len());
    for p in panics.iter().take(5) {
        eprintln!("  PANIC {p}");
    }
    assert!(panics.is_empty(), "{} panics", panics.len());
    assert_eq!(got, PINNED, "{reads} reads");
}

// Taken from the reader before Ty::value moved to the shared reader.
const PINNED: [u64; 4] = [
    0x3211_4f8e_f01a_aaaf,
    0x8f8d_1638_174a_7d2d,
    0xbc6c_d546_2835_bdc8,
    0x89e1_b7f5_168d_a753,
];
