//! A pin on what the zip reader says about a set of archives and their damaged copies.
//! One hash per archive over: the whole file, every cut, and seeded byte changes. The
//! reading is hashed as its Debug text, errors included, so a change in what is refused
//! moves a hash. Hashes are taken in the debug test profile.

use sigha_formats::zip::{Archive, Limits};

fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x100_0000_01b3);
    }
}

fn say(bytes: &[u8]) -> String {
    let limits = Limits { max_entries: 1000, max_entry_bytes: 1 << 20, max_total_bytes: 1 << 22 };
    let mut out = String::new();
    match Archive::open(bytes, limits) {
        Err(e) => out.push_str(&format!("open: {e:?}")),
        Ok(mut a) => {
            out.push_str(&format!("dup={} warn={:?}\n", a.has_duplicate_names(), a.warnings()));
            let n = a.entries().len();
            for i in 0..n {
                let e = a.entries().get(i).cloned();
                out.push_str(&format!("{e:?}\n"));
                match a.read(i) {
                    Ok(v) => {
                        let mut h = 0xcbf2_9ce4_8422_2325u64;
                        fnv(&mut h, &v);
                        out.push_str(&format!("read {} {h:016x}\n", v.len()));
                    }
                    Err(e) => out.push_str(&format!("read err {e:?}\n")),
                }
            }
            // The warnings a read raises, not just the ones open raised. Until this
            // line the hash carried `warnings()` as it stood before any entry was
            // read, so a ChecksumMismatch or a SizeMismatch pushed during a read
            // never reached it.
            out.push_str(&format!("warn after reads: {:?}\n", a.warnings()));
        }
    }
    out
}

fn pin(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    fnv(&mut h, say(bytes).as_bytes());
    // every cut near either end (where the directory lives), a stride through the middle
    let stride = (bytes.len() / 1200).max(1);
    for cut in (0..bytes.len()).filter(|c| c % stride == 0 || *c < 300 || *c + 300 >= bytes.len()) {
        fnv(&mut h, say(bytes.get(..cut).unwrap_or(&[])).as_bytes());
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut copy = bytes.to_vec();
    for k in 0..600 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        // half the changes land in the last 300 bytes, where the directory is
        let span = if k % 2 == 0 { copy.len() } else { copy.len().min(300) };
        let at = copy.len() - 1 - (seed >> 33) as usize % span.max(1);
        let val = (seed >> 13) as u8;
        let old = copy.get(at).copied().unwrap_or(0);
        if let Some(b) = copy.get_mut(at) {
            *b = val;
        }
        fnv(&mut h, say(&copy).as_bytes());
        if let Some(b) = copy.get_mut(at) {
            *b = old;
        }
    }
    h
}

const FILES: &[&str] = &[
    "docx/header-and-footer.docx",
    "docx/with-comment.docx",
    "docx/no-header-footer.docx",
    "xlsx/hidden-sheet.xlsx",
    "xlsx/merged-a1c1.xlsx",
    "odt/header-and-footer.odt",
    "odt/no-header-footer.odt",
];

fn all() -> Vec<(String, u64)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let mut v = Vec::new();
    for f in FILES {
        let bytes = std::fs::read(root.join(f)).unwrap_or_default();
        assert!(bytes.len() > 100, "{f} did not read");
        v.push(((*f).to_string(), pin(&bytes)));
    }
    let stored = sigha_formats::zip_write::zip(&[("a.txt", b"hello hello hello".as_slice()), ("dir/b.bin", &[0u8; 300][..])]).unwrap_or_default();
    v.push(("built".into(), pin(&stored)));
    v
}

#[test]
fn zip_pins() {
    let got = all();
    for (n, h) in &got {
        eprintln!("PIN {n} {h:016x}");
    }
    assert_eq!(got.len(), EXPECTED.len());
    for ((n, h), (en, eh)) in got.iter().zip(EXPECTED) {
        assert_eq!(n, en);
        assert_eq!(h, eh, "{n}");
    }
}

const EXPECTED: &[(&str, u64)] = &[
    ("docx/header-and-footer.docx", 0xb5fde8e9e8cb9214),
    ("docx/with-comment.docx", 0xf7d8b0be59eb5c03),
    ("docx/no-header-footer.docx", 0xb575f61fc3188faf),
    ("xlsx/hidden-sheet.xlsx", 0x3f3dc9dfc3e730b4),
    ("xlsx/merged-a1c1.xlsx", 0x71151f74bdb9726b),
    ("odt/header-and-footer.odt", 0x5432d23247557776),
    ("odt/no-header-footer.odt", 0x379de34bc3375677),
    ("built", 0xbb11e10ab497ca9d),
];
