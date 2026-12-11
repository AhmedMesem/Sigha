//! A pin on what the zip reader says about a set of archives and their damaged copies.
//! One hash per archive over: the whole file, every cut, and seeded byte changes. The
//! reading is hashed as its Debug text, errors included, so a change in what is refused
//! moves a hash. Hashes are taken in the debug test profile.
//!
//! One test per archive, not one test over the list. As a list this was a single 24.8 s
//! test, and a single test is a floor no runner can go under: on a four-core runner the
//! other three cores sit idle for its whole duration, and every parallel scheduler is
//! bounded below by it. Split, the same work is eight tests a runner can start at once,
//! and the floor is the largest archive instead of the sum of all of them.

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

/// The pin over one fixture archive. The read is asserted here rather than in each test
/// so a missing fixture names itself once, with the file that was not there.
fn pin_of(file: &str) -> u64 {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures");
    let bytes = std::fs::read(root.join(file)).unwrap_or_default();
    assert!(bytes.len() > 100, "{file} did not read");
    pin(&bytes)
}

/// The pin over an archive this test writes, so the writer is covered by the same
/// reading the reader is pinned to.
fn pin_built() -> u64 {
    let stored = sigha_formats::zip_write::zip(&[
        ("a.txt", b"hello hello hello".as_slice()),
        ("dir/b.bin", &[0u8; 300][..]),
    ])
    .unwrap_or_default();
    pin(&stored)
}

/// The hash is printed before it is compared: the printed line is how the number in this
/// file is re-recorded when a change to the reader is meant to move it.
fn assert_pin(name: &str, got: u64, want: u64) {
    eprintln!("PIN {name} {got:016x}");
    assert_eq!(got, want, "{name}");
}

#[test]
fn docx_header_and_footer() {
    assert_pin("docx/header-and-footer.docx", pin_of("docx/header-and-footer.docx"), 0x090c_5469_50b1_b8f5);
}

#[test]
fn docx_with_comment() {
    assert_pin("docx/with-comment.docx", pin_of("docx/with-comment.docx"), 0x301f_1fff_bf5b_2142);
}

#[test]
fn docx_no_header_footer() {
    assert_pin("docx/no-header-footer.docx", pin_of("docx/no-header-footer.docx"), 0x0f9e_0158_2d93_85f9);
}

#[test]
fn xlsx_hidden_sheet() {
    assert_pin("xlsx/hidden-sheet.xlsx", pin_of("xlsx/hidden-sheet.xlsx"), 0xd0d1_f692_0d2f_3a08);
}

#[test]
fn xlsx_merged_a1c1() {
    assert_pin("xlsx/merged-a1c1.xlsx", pin_of("xlsx/merged-a1c1.xlsx"), 0x8949_7819_cc49_9191);
}

#[test]
fn odt_header_and_footer() {
    assert_pin("odt/header-and-footer.odt", pin_of("odt/header-and-footer.odt"), 0x981f_cd81_5f5a_10c5);
}

#[test]
fn odt_no_header_footer() {
    assert_pin("odt/no-header-footer.odt", pin_of("odt/no-header-footer.odt"), 0xca5a_43e6_1c63_608c);
}

#[test]
fn built() {
    assert_pin("built", pin_built(), 0x567a_56ad_925d_3511);
}
