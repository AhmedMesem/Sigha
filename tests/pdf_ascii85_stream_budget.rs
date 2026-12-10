//! The ASCII85 arm's ceiling is asked before it writes, and the buffer it fills
//! stops at the ceiling instead of four bytes past it.
//!
//! `ascii_85` (`crates/sigha-formats/src/pdf.rs:1489`) used to test the ceiling
//! at the top of its loop and append after it, so a `z` arriving while the
//! buffer stood exactly at `MAX_STREAM` left the function with `MAX_STREAM + 4`
//! bytes and no error. What refused that stream was `decode_stream`'s own check
//! at `:1274` - the same sixty four megabytes written a second time, after every
//! filter. A limit that is written and does not limit is the defect; the four
//! bytes were never a bomb, because `z` is a four to one expansion and the file
//! that reaches the far side of the loop is a truncated one, with no `~>` and
//! nothing after the boundary.
//!
//! The fix moved the comparison in front of the write, which is where the rest
//! of the block asks: `run_length` at `:1437`, the flate arm at `:1236` and LZW
//! at `:1253` all compare before they append. `:1274` is untouched and is now
//! the second net rather than the one that catches this.
//!
//! The observable is the largest single allocation during the call, not
//! `VmPeak`: the claim is about where the buffer stops, and a buffer that stops
//! at the ceiling and one that doubles past it differ by a factor of two in one
//! allocation, which a counting allocator reads exactly. `VmPeak` is read too,
//! and it needs its own process - per process, never comes back down. This file
//! holds one test.
//!
//! Call path: `pdf_read::extract` (`src/pdf_read.rs:18`) -> `pdf_text::extract`
//! -> `Pdf::pages` -> `decode_stream` -> the ASCII85 arm.

#![cfg(target_os = "linux")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

const MIB: usize = 1 << 20;
/// `MAX_STREAM`, `crates/sigha-formats/src/pdf.rs:8`.
const CEILING: usize = 64 * MIB;
/// `VmPeak` bound, twice the ceiling: the refusal may have grown the buffer to
/// the ceiling, and the fixture is sixteen megabytes of its own.
const BOUND: u64 = 400 * MIB as u64;

static TOTAL: AtomicUsize = AtomicUsize::new(0);
static LARGEST: AtomicUsize = AtomicUsize::new(0);

/// Counts what is allocated, so the buffer the ceiling stops can be read
/// instead of inferred from a peak.
struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            TOTAL.fetch_add(l.size(), Ordering::Relaxed);
            LARGEST.fetch_max(l.size(), Ordering::Relaxed);
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            TOTAL.fetch_add(l.size(), Ordering::Relaxed);
            LARGEST.fetch_max(l.size(), Ordering::Relaxed);
        }
        p
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            TOTAL.fetch_add(new, Ordering::Relaxed);
            LARGEST.fetch_max(new, Ordering::Relaxed);
        }
        q
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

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
fn an_ascii85_stream_that_reaches_the_ceiling_is_refused_and_its_buffer_stops_there() {
    // The twin first, through the reader that will read the big one: three `z`
    // groups are twelve zero bytes, and the page's contents are those bytes.
    let twin = page_with(b"zzz~>", "ASCII85Decode");
    let pdf = sigha_formats::pdf::Pdf::open(&twin).expect("the twin opens");
    let pages = pdf.pages().expect("the twin's page tree is readable");
    assert_eq!(pages.len(), 1, "the twin lost its page");
    assert_eq!(pages[0].contents, vec![0u8; 12], "the twin did not decode to twelve zero bytes");

    // One `z` per four bytes, so the buffer stands exactly at the ceiling after
    // 16,777,216 of them and the next one is the group that used to get by. No
    // `~>` terminator: this is the truncated stream that reaches the boundary.
    let groups = CEILING / 4 + 1;
    let body = vec![b'z'; groups];
    let declares = groups * 4;
    assert_eq!(declares, CEILING + 4, "the fixture has to reach past the ceiling");
    let doc = page_with(&body, "ASCII85Decode");
    drop(body);

    let before = peak_vm_bytes();
    let allocated_before = TOTAL.load(Ordering::Relaxed);
    LARGEST.store(0, Ordering::Relaxed);
    let pdf = sigha_formats::pdf::Pdf::open(&doc).expect("the document opens");
    let pages = pdf.pages().expect("the page tree is readable");
    let grew = peak_vm_bytes().saturating_sub(before);
    let allocated = TOTAL.load(Ordering::Relaxed).saturating_sub(allocated_before);
    let largest = LARGEST.load(Ordering::Relaxed);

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
    // The buffer the arm fills stops at the ceiling. A guard asked after the
    // write lets it take four more bytes, and the vector doubles to 128 MiB to
    // hold them - so this number, not the outcome, is what tells the two
    // shapes apart.
    assert!(
        largest <= CEILING,
        "one allocation of {largest} bytes, past the {CEILING} byte ceiling the buffer should stop at"
    );
    // The total is the buffer's growth history - a vector doubling from nothing
    // to the ceiling allocates its capacities in turn, about twice the ceiling
    // in all - plus the stream's own copy and the fixture's parse.
    assert!(
        allocated < 2 * CEILING + 64 * MIB,
        "the refusal allocated {allocated} bytes, past the growth history of one ceiling sized buffer"
    );
    assert!(grew < BOUND, "the refusal reserved {grew} bytes for a {declares} byte stream");
}
