//! A page's content stream is inflated under a ceiling, and the ceiling is
//! asked before the bytes exist.
//!
//! `decode_stream` at `crates/sigha-formats/src/pdf.rs` inflates a
//! `FlateDecode` stream with `inflate::inflate(body, MAX_STREAM)` (`:1437`),
//! where `MAX_STREAM` is sixty four megabytes (`:8`). The stream is the one
//! place in a pdf where the document chooses how many bytes the reader holds:
//! a deflate stream of six megabytes expands to a gigabyte of one repeated
//! byte, and nothing in the file says how big it will be.
//!
//! The refusal is not silent: the page-content path counts it in
//! `streams_too_large`, which `pdf_text::Stats` reports as
//! `streams_over_limit`, so the page is drawn and the report says the stream
//! was not read.
//!
//! Call path: `pdf_read::extract` (`src/pdf_read.rs:18`) and
//! `pdf_read::extract_pages` (`:850`) -> `sigha_formats::pdf_text::extract` ->
//! `Pdf::pages` -> `decode_stream` -> the Flate arm.
//!
//! The fixture is built by the test, not committed: `bomb` writes raw deflate
//! by hand, fixed Huffman, one literal and then as many 258-byte copies of it
//! as asked. It is verified before it is used the only way that counts - the
//! same inflate the reader calls decodes a three-copy twin into 775 zero bytes,
//! so a bit written in the wrong order shows up as a wrong length here and not
//! as a refusal that looks like the ceiling working.
//!
//! `VmPeak` is the observable and it needs its own process: per process, never
//! comes back down, so two measurements in one binary are one observation. This
//! file holds one test.

#![cfg(target_os = "linux")]

const MIB: usize = 1 << 20;
/// What the bomb expands to: a gigabyte, sixteen times the ceiling.
const TARGET: usize = 1024 * MIB;
/// The ceiling itself, `MAX_STREAM` at `crates/sigha-formats/src/pdf.rs:15`.
const CEILING: usize = 64 * MIB;
/// A refusal that holds the output at the ceiling still grows the buffer it
/// grew, so the bound is the ceiling and its doubling, not zero.
const BOUND: u64 = 400 * MIB as u64;

fn peak_vm_bytes() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmPeak:") {
            let kb: u64 = rest.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
            return kb * 1024;
        }
    }
    0
}

/// Deflate packs the bit stream into bytes low bit first, Huffman codes most
/// significant bit first, and the two header fields least significant bit first.
/// Getting that backwards produces a stream that is refused for the wrong
/// reason, which is why the twin below exists.
struct Bits {
    out: Vec<u8>,
    cur: u32,
    n: u32,
}

impl Bits {
    fn new() -> Self {
        Self { out: Vec::new(), cur: 0, n: 0 }
    }

    fn bit(&mut self, b: u32) {
        if b != 0 {
            self.cur |= 1 << self.n;
        }
        self.n += 1;
        if self.n == 8 {
            self.out.push(self.cur as u8);
            self.cur = 0;
            self.n = 0;
        }
    }

    /// A Huffman code: most significant bit first.
    fn code(&mut self, code: u32, len: u32) {
        for i in (0..len).rev() {
            self.bit((code >> i) & 1);
        }
    }

    /// A plain number field: least significant bit first.
    fn number(&mut self, v: u32, len: u32) {
        for i in 0..len {
            self.bit((v >> i) & 1);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push(self.cur as u8);
        }
        self.out
    }
}

/// Raw deflate, fixed Huffman: one zero byte, then `matches` copies of the
/// previous byte, 258 at a time. Fixed codes are literals 0..143 at eight bits
/// from `0x30`, length 258 at eight bits `0xC5` (code 285, no extra bits), and
/// distance 1 at five bits zero (code 0, no extra bits).
fn bomb(matches: usize) -> Vec<u8> {
    let mut b = Bits::new();
    b.number(1, 1); // BFINAL
    b.number(1, 2); // BTYPE 01, fixed Huffman
    b.code(0x30, 8); // the literal 0x00
    for _ in 0..matches {
        b.code(0xC5, 8); // length 258
        b.code(0, 5); // distance 1
    }
    b.code(0, 7); // end of block, 256
    b.finish()
}

/// One page whose only content stream is `body` under `filter`.
fn page_with(body: &[u8], filter: &str) -> Vec<u8> {
    let mut objs: Vec<Vec<u8>> = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Contents 4 0 R>>".to_vec(),
        {
            let mut o = format!(
                "<</Length {}/Filter/{}>>\nstream\n",
                body.len(),
                filter
            )
            .into_bytes();
            o.extend_from_slice(body);
            o.extend_from_slice(b"\nendstream");
            o
        },
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (n, body) in objs.iter_mut().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", n + 1).as_bytes());
        out.append(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[test]
fn a_flate_stream_that_expands_past_the_ceiling_is_refused_before_it_is_held() {
    // The twin first: three copies, so 1 + 3 * 258 bytes, decoded by the same
    // inflate the pdf reader calls. A bit in the wrong order fails here.
    let twin = bomb(3);
    let small = fileconv::base::deflate::inflate::inflate(&twin, MIB)
        .expect("the twin is a deflate stream this tree can read");
    assert_eq!(small.len(), 1 + 3 * 258, "the twin decodes to the wrong length");
    assert!(small.iter().all(|b| *b == 0), "the twin decodes to the wrong bytes");

    let matches = TARGET.div_ceil(258);
    let body = bomb(matches);
    let declares = 1 + matches * 258;
    assert!(declares > CEILING, "the bomb has to pass the ceiling to be about it");
    let doc = page_with(&body, "FlateDecode");
    drop(body);

    let before = peak_vm_bytes();
    let pdf = sigha_formats::pdf::Pdf::open(&doc).expect("the document opens");
    let pages = pdf.pages().expect("the page tree is readable");
    let grew = peak_vm_bytes().saturating_sub(before);

    assert!(
        grew < BOUND,
        "the refusal reserved {grew} bytes of a {declares} byte stream before refusing"
    );

    // Which check answered, not just that one did: the ceiling counts itself in
    // `streams_too_large` and a damaged stream counts in `streams_lost`. The
    // extraction below turns both into the same sentence, so the counters are
    // the only place the difference survives.
    assert_eq!(
        pdf.streams_too_large.get(),
        1,
        "the stream was not counted as over the limit, so something else refused it"
    );
    assert_eq!(pdf.streams_lost.get(), 0, "the stream was refused as damaged, not as too large");
    assert_eq!(pages.len(), 1, "the page tree lost the page");
    assert!(pages[0].contents.is_empty(), "a stream that was refused left contents behind");
}
