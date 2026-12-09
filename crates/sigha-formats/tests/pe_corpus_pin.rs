//! A pin on what the PE reader says about a built image and its damaged copies: the whole
//! file, every cut, and seeded byte changes, hashed as Debug text with errors included.
//! The image is built here, laid out like the one in the reader's own tests. Hashes are
//! taken in the debug test profile.

use sigha_formats::pe;

const DOS_MAGIC: u16 = 0x5a4d;
const PE_SIGNATURE: u32 = 0x0000_4550;
const PE32_PLUS: u16 = 0x20b;

fn put16(v: &mut Vec<u8>, at: usize, value: u16) {
    while v.len() < at + 2 {
        v.push(0);
    }
    if let Some(slot) = v.get_mut(at..at + 2) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn put32(v: &mut Vec<u8>, at: usize, value: u32) {
    while v.len() < at + 4 {
        v.push(0);
    }
    if let Some(slot) = v.get_mut(at..at + 4) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn put64(v: &mut Vec<u8>, at: usize, value: u64) {
    while v.len() < at + 8 {
        v.push(0);
    }
    if let Some(slot) = v.get_mut(at..at + 8) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn put_bytes(v: &mut Vec<u8>, at: usize, bytes: &[u8]) {
    while v.len() < at + bytes.len() {
        v.push(0);
    }
    if let Some(slot) = v.get_mut(at..at + bytes.len()) {
        slot.copy_from_slice(bytes);
    }
}

fn put_str(v: &mut Vec<u8>, at: usize, text: &str) {
    while v.len() < at + text.len() + 1 {
        v.push(0);
    }
    if let Some(slot) = v.get_mut(at..at + text.len()) {
        slot.copy_from_slice(text.as_bytes());
    }
}

/// A PE32+ image with two sections: code at 0x1000 and data at 0x2000, an
/// import of two functions from one library, one export and one relocation
/// block. Small enough to read in a test and shaped like the real thing.
fn sample() -> Vec<u8> {
    let mut v: Vec<u8> = vec![0; 0x400];
    put16(&mut v, 0, DOS_MAGIC);
    put32(&mut v, 0x3c, 0x80);
    put_str(&mut v, 0x40, "This program cannot be run in DOS mode.");
    put32(&mut v, 0x80, PE_SIGNATURE);
    let coff = 0x84;
    put16(&mut v, coff, 0x8664);
    put16(&mut v, coff + 2, 2);
    put32(&mut v, coff + 4, 0x6000_0000);
    put16(&mut v, coff + 16, 240);
    put16(&mut v, coff + 18, 0x0022);
    let opt = coff + 20;
    put16(&mut v, opt, PE32_PLUS);
    put32(&mut v, opt + 16, 0x1000);
    put64(&mut v, opt + 24, 0x1_4000_0000);
    put32(&mut v, opt + 32, 0x1000);
    put32(&mut v, opt + 36, 0x200);
    put32(&mut v, opt + 56, 0x3000);
    put32(&mut v, opt + 60, 0x400);
    put32(&mut v, opt + 64, 0x1234);
    put16(&mut v, opt + 68, 3);
    put16(&mut v, opt + 70, 0x8160);
    put32(&mut v, opt + 108, 16);
    // directory 0: exports at 0x2028, 40 bytes
    put32(&mut v, opt + 112, 0x2028);
    put32(&mut v, opt + 116, 40);
    // directory 1: imports at 0x2000, 40 bytes
    put32(&mut v, opt + 120, 0x2000);
    put32(&mut v, opt + 124, 40);
    // directory 5: base relocations at 0x2050, 12 bytes
    put32(&mut v, opt + 152, 0x2050);
    put32(&mut v, opt + 156, 12);
    let table = opt + 240;
    put_bytes(&mut v, table, b".text\0\0\0");
    put32(&mut v, table + 8, 0x100);
    put32(&mut v, table + 12, 0x1000);
    put32(&mut v, table + 16, 0x200);
    put32(&mut v, table + 20, 0x400);
    put32(&mut v, table + 36, 0x6000_0020);
    let second = table + 40;
    put_bytes(&mut v, second, b".data\0\0\0");
    put32(&mut v, second + 8, 0x80);
    put32(&mut v, second + 12, 0x2000);
    put32(&mut v, second + 16, 0x200);
    put32(&mut v, second + 20, 0x600);
    put32(&mut v, second + 36, 0xc000_0040);

    // the data section is at file 0x600, mapped at 0x2000
    let data = 0x600;
    // import descriptor at 0x2000, terminated by an empty one
    put32(&mut v, data, 0x20a0);
    put32(&mut v, data + 12, 0x2080);
    put32(&mut v, data + 16, 0x20a0);
    put32(&mut v, data + 20, 0);
    // export directory at 0x2028
    put32(&mut v, data + 0x28 + 12, 0x2070);
    put32(&mut v, data + 0x28 + 16, 1);
    put32(&mut v, data + 0x28 + 20, 1);
    put32(&mut v, data + 0x28 + 24, 1);
    put32(&mut v, data + 0x28 + 28, 0x20c0);
    put32(&mut v, data + 0x28 + 32, 0x20c8);
    put32(&mut v, data + 0x28 + 36, 0x20cc);
    // one relocation block at 0x2050: one dir64 and one absolute
    put32(&mut v, data + 0x50, 0x1000);
    put32(&mut v, data + 0x54, 12);
    put16(&mut v, data + 0x58, 0xa010);
    put16(&mut v, data + 0x5a, 0x0030);
    put_str(&mut v, data + 0x70, "sample.dll");
    put_str(&mut v, data + 0x80, "KERNEL32.dll");
    // the import name table at 0x20a0, three 64-bit entries
    put64(&mut v, data + 0xa0, 0x20e0);
    put64(&mut v, data + 0xa8, 0x20f0);
    put64(&mut v, data + 0xb0, 0);
    // export address table, name pointer table, ordinal table
    put32(&mut v, data + 0xc0, 0x1000);
    put32(&mut v, data + 0xc8, 0x2120);
    put16(&mut v, data + 0xcc, 0);
    // hint and name pairs for the two imported functions
    put16(&mut v, data + 0xe0, 0);
    put_str(&mut v, data + 0xe2, "GetStdHandle");
    put16(&mut v, data + 0xf0, 0);
    put_str(&mut v, data + 0xf2, "WriteFile");
    put_str(&mut v, data + 0x120, "Sample");
    v
}


fn fnv(h: &mut u64, bytes: &[u8]) {
    for b in bytes {
        *h ^= u64::from(*b);
        *h = h.wrapping_mul(0x100_0000_01b3);
    }
}

fn pin(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    fnv(&mut h, format!("{:?}", pe::read(bytes)).as_bytes());
    for cut in 0..bytes.len() {
        fnv(&mut h, format!("{:?}", pe::read(bytes.get(..cut).unwrap_or(&[]))).as_bytes());
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut copy = bytes.to_vec();
    for _ in 0..4000 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        // changes land in the header and table area, where the reader looks
        let at = (seed >> 33) as usize % 0x700usize.min(copy.len()).max(1);
        let old = copy.get(at).copied().unwrap_or(0);
        // a value from a small set, so counts and offsets stay near real ones
        let val = [0u8, 0xff, 0x7f, 0x80, 1, (seed >> 13) as u8][(seed >> 5) as usize % 6];
        if let Some(b) = copy.get_mut(at) {
            *b = val;
        }
        fnv(&mut h, format!("{:?}", pe::read(&copy)).as_bytes());
        if let Some(b) = copy.get_mut(at) {
            *b = old;
        }
    }
    h
}

fn pe32(v: &[u8]) -> Vec<u8> {
    // the same image with the optional header magic of a 32-bit one
    let mut c = v.to_vec();
    put16(&mut c, 0x84 + 20, 0x10b);
    c
}

#[test]
fn pe_pins() {
    let base = sample();
    let got = [("pe32+", pin(&base)), ("pe32", pin(&pe32(&base)))];
    for (n, h) in &got {
        eprintln!("PIN {n} {h:016x}");
    }
    assert_eq!(got.len(), EXPECTED.len());
    for ((n, h), (en, eh)) in got.iter().zip(EXPECTED) {
        assert_eq!(n, en);
        assert_eq!(h, eh, "{n}");
    }
    assert!(pe::read(&base).is_ok(), "the built image must read");
}

const EXPECTED: &[(&str, u64)] = &[("pe32+", 0x5d02ed6dc462044b), ("pe32", 0x6d2f3c76795e4987)];

/// Descriptors that all point at one thunk table of 16,384 named-by-ordinal entries.
fn shared_thunks(descriptors: usize) -> Vec<u8> {
    let mut v = sample();
    let second = 0x84 + 20 + 240 + 40;
    put32(&mut v, second + 8, 0x40000);
    put32(&mut v, second + 16, 0x40000);
    let data = 0x600usize;
    while v.len() < data + 0x40000 {
        v.push(0);
    }
    for b in v.get_mut(data..data + 0x40000).unwrap_or(&mut []) {
        *b = 0;
    }
    for d in 0..descriptors {
        put32(&mut v, data + d * 20, 0x22000);
        put32(&mut v, data + d * 20 + 12, 0x32000);
        put32(&mut v, data + d * 20 + 16, 0x22000);
    }
    put_str(&mut v, data + 0x30000, "A.dll");
    for n in 0..65535usize {
        put64(&mut v, data + 0x20000 + n * 8, 0x8000_0000_0000_0001);
    }
    v
}

#[test]
fn a_shared_thunk_table_stops_at_the_total_and_says_so() {
    // 4 descriptors x 16,384 = 65,536 exactly: allowed.
    let at_limit = pe::read(&shared_thunks(4)).expect("at the limit reads");
    assert_eq!(at_limit.imported_functions(), pe::MAX_IMPORTED_FUNCTIONS);
    // one more descriptor crosses it: refused, naming the limit and its value.
    let over = pe::read(&shared_thunks(5)).expect_err("over the limit is refused");
    let said = over.to_string();
    assert!(said.contains("65536") && said.contains("limit"), "{said}");
    // the old probe shape, 64 descriptors, no longer builds a million functions.
    assert!(pe::read(&shared_thunks(64)).is_err());
}

/// `sections` sections that map consecutive RVA pages onto the same 4096 raw bytes, which
/// hold repeated 8-byte block headers: each page backs 512 empty relocation blocks.
fn aliased(sections: usize) -> Vec<u8> {
    let mut v = sample();
    let opt = 0x84 + 20;
    put16(&mut v, 0x84 + 2, sections as u16);
    for at in [opt + 112, opt + 116, opt + 120, opt + 124] {
        put32(&mut v, at, 0);
    }
    put32(&mut v, opt + 152, 0x1000);
    put32(&mut v, opt + 156, (sections * 4096) as u32);
    let table = opt + 240;
    let raw = (table + sections * 40 + 0xfff) & !0xfff;
    for k in 0..sections {
        let at = table + k * 40;
        put_bytes(&mut v, at, b".r\0\0\0\0\0\0");
        put32(&mut v, at + 8, 0x1000);
        put32(&mut v, at + 12, 0x1000 + (k as u32) * 0x1000);
        put32(&mut v, at + 16, 0x1000);
        put32(&mut v, at + 20, raw as u32);
    }
    while v.len() < raw + 0x1000 {
        v.push(0);
    }
    for i in 0..(0x1000 / 8) {
        put32(&mut v, raw + i * 8, 0x1000);
        put32(&mut v, raw + i * 8 + 4, 8);
    }
    v
}

#[test]
fn aliased_sections_cannot_back_more_than_the_block_total() {
    // 128 pages x 512 blocks = 65,536 exactly: allowed.
    let at_limit = pe::read(&aliased(128)).expect("at the limit reads");
    assert_eq!(at_limit.relocations.len(), pe::MAX_RELOC_BLOCKS);
    // one more page crosses it: refused, naming the limit and its value.
    let said = pe::read(&aliased(129)).expect_err("over the limit is refused").to_string();
    assert!(said.contains("65536") && said.contains("limit"), "{said}");
}
