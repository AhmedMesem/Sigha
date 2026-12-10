//! The ASCII85 arm's own ceiling is four bytes late, and the check that stops
//! it is a second copy of the same number further down the same function.
//!
//! `ascii_85` (`crates/sigha-formats/src/pdf.rs:1489`) tests the ceiling at the
//! top of its loop:
//!
//! ```text
//! for &c in data {
//!     if out.len() > MAX_STREAM { return Err(..); }
//!     match c { b'z' => out.extend_from_slice(&[0, 0, 0, 0]), .. }
//! ```
//!
//! so when the buffer stands exactly at the ceiling and the next byte is `z`,
//! four more bytes are appended before anything looks again. A stream that ends
//! there - or ends in a partial group - leaves the function with
//! `MAX_STREAM + 4` bytes and no error. That is the defect: the guard permits
//! four bytes past the number it is named after.
//!
//! What stops it is `decode_stream`'s own check at `:1274`, after every filter,
//! which is the same `MAX_STREAM` written a second time. So the sentence the
//! user sees for an over-large ASCII85 stream comes from `:1274`, not from the
//! ASCII85 arm - two sites, one number, one message.
//!
//! The four bytes are also the whole of it: `z` expands one byte into four, so
//! the buffer cannot run away, and a payload that continues past the boundary
//! trips the in-loop check on the next byte. What this witness pins down is the
//! case where the stream ends exactly at the boundary and the four bytes would
//! otherwise be returned as decoded data.
//!
//! Call path: `pdf_read::extract` (`src/pdf_read.rs:18`) -> `pdf_text::extract`
//! -> `Pdf::pages` -> `decode_stream` -> the ASCII85 arm -> `:1274`.
//!
//! `VmPeak` is the observable and it needs its own process: per process, never
//! comes back down. This file holds one test.

#![cfg(target_os = "linux")]

const MIB: usize = 1 << 20;
/// `MAX_STREAM`, `crates/sigha-formats/src/pdf.rs:8`.
const CEILING: usize = 64 * MIB;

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

/// One page whose only content stream is `body` under `filter`.
fn page_with(body: &[u8], filter: &str) -> Vec<u8> {
    let mut objs: Vec<Vec<u8>> = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Contents 4 0 R>>".to_vec(),
        {
            let mut o = format!("<</Length {}/Filter/{}>>\nstream\n", body.len(), filter).into_bytes();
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
fn an_ascii85_stream_that_ends_at_the_ceiling_is_refused_and_not_returned() {
    // The twin first, through the reader that will read the big one: three `z`
    // groups are twelve zero bytes, and the page's contents are those bytes.
    let twin = page_with(b"zzz~>", "ASCII85Decode");
    let pdf = sigha_formats::pdf::Pdf::open(&twin).expect("the twin opens");
    let pages = pdf.pages().expect("the twin's page tree is readable");
    assert_eq!(pages.len(), 1, "the twin lost its page");
    assert_eq!(pages[0].contents, vec![0u8; 12], "the twin did not decode to twelve zero bytes");

    // One `z` per four bytes, so the buffer stands exactly at the ceiling after
    // 16,777,216 of them, and the next one is the four bytes the guard lets by.
    // No `~>` terminator, and that is the point: the in-loop check runs at the
    // top of the next byte, so a terminator would trip it. Only a stream that
    // stops dead on the boundary reaches the far side of the loop.
    let groups = CEILING / 4 + 1;
    let body = vec![b'z'; groups];
    let declares = groups * 4;
    assert_eq!(declares, CEILING + 4, "the fixture has to end four bytes past the ceiling");

    let floor = peak_vm_bytes();
    let doc = page_with(&body, "ASCII85Decode");
    let after_fixture = peak_vm_bytes();
    drop(body);

    let pdf = sigha_formats::pdf::Pdf::open(&doc).expect("the document opens");
    let pages = pdf.pages().expect("the page tree is readable");
    let grew = peak_vm_bytes().saturating_sub(after_fixture);
    let _ = floor;

    // The ceiling is asked after the buffer exists here, so growth is expected;
    // what the bound rules out is the buffer outrunning the ceiling.
    assert!(
        grew < 400 * MIB as u64,
        "the refusal reserved {grew} bytes for a {declares} byte stream"
    );
    assert_eq!(pages.len(), 1, "the page tree lost the page");
    assert!(
        pages[0].contents.is_empty(),
        "a stream of {} bytes came back decoded past the {} byte ceiling",
        pages[0].contents.len(),
        CEILING
    );
    assert_eq!(
        pdf.streams_too_large.get(),
        1,
        "the stream was not counted as over the limit, so something else refused it"
    );
    assert_eq!(pdf.streams_lost.get(), 0, "the stream was refused as damaged, not as too large");
}
