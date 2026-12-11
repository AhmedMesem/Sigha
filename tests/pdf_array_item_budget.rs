//! An array's item ceiling is asked after the item is parsed and pushed, so the
//! array that is refused has already been built one item past its own number.
//!
//! `parse_object` (`crates/sigha-formats/src/pdf.rs:1334`) parses each element,
//! pushes it, and only then compares:
//!
//! ```text
//! items.push(self.parse_object(lx, depth + 1)?);
//! sigha_guardmax::note(sigha_guardmax::PDF_ARRAY_ITEMS, items.len() as u64);
//! if items.len() > 1_000_000 { return Err(Error::Limit { .. }); }
//! ```
//!
//! Nothing escapes the function - unlike the ASCII85 arm, which returned the
//! extra bytes - so this is not a leak. What it is: the ceiling is one item late
//! and the element that crosses it has already been parsed in full, which for a
//! nested element is a whole subtree parsed before its parent is refused. The
//! instrument that now reports the number, `sigha_guardmax::PDF_ARRAY_ITEMS`,
//! records the length after the push, so the reported maximum is the one past
//! the limit and never the limit itself.
//!
//! The witness pins what the ceiling permits: a two megabyte file whose array
//! holds one item past the limit, refused, with the largest single allocation
//! being the item vector at its capacity - so the number is `1_000_000` times
//! `size_of::<Obj>()`, and it is a decision that is now written down.
//!
//! Call path: `pdf_read::extract` (`src/pdf_read.rs`) -> `pdf_text::extract` ->
//! `Pdf::pages` -> `walk_pages` -> the page's `/Contents` -> `parse_object`.

#![cfg(target_os = "linux")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The limit, `crates/sigha-formats/src/pdf.rs:1335`.
const LIMIT: usize = 1_000_000;
const MIB: usize = 1 << 20;

static TOTAL: AtomicUsize = AtomicUsize::new(0);
static LARGEST: AtomicUsize = AtomicUsize::new(0);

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

/// One page whose `/Contents` is an array of `items` integers, so resolving the
/// page's contents parses the array.
fn page_with_array_of(items: usize) -> Vec<u8> {
    let mut objs: Vec<Vec<u8>> = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Contents 4 0 R>>".to_vec(),
        {
            let mut o = Vec::with_capacity(items * 2 + 2);
            o.push(b'[');
            for _ in 0..items {
                o.extend_from_slice(b"1 ");
            }
            o.push(b']');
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
fn an_array_past_the_item_limit_is_refused_and_the_vector_stops_at_the_limit() {
    // The twin first: an array of three items is read as three contents, so the
    // generator is proven on the reader that will read the big one.
    let twin = page_with_array_of(3);
    let pdf = sigha_formats::pdf::Pdf::open(&twin).expect("the twin opens");
    let pages = pdf.pages().expect("the twin's page tree is readable");
    assert_eq!(pages.len(), 1, "the twin lost its page");

    // The boundary is inclusive: an array of exactly the limit parses, so the
    // check moved in front of the parse did not also make the limit smaller.
    let at_the_limit = page_with_array_of(LIMIT);
    let pdf = sigha_formats::pdf::Pdf::open(&at_the_limit).expect("the document opens");
    let pages = pdf.pages().expect("an array of exactly the limit is still readable");
    assert_eq!(pages.len(), 1, "the array of exactly the limit lost the page");

    let items = LIMIT + 1;
    let doc = page_with_array_of(items);

    let allocated_before = TOTAL.load(Ordering::Relaxed);
    LARGEST.store(0, Ordering::Relaxed);
    let pdf = sigha_formats::pdf::Pdf::open(&doc).expect("the document opens");
    let r = pdf.pages();
    let allocated = TOTAL.load(Ordering::Relaxed).saturating_sub(allocated_before);
    let largest = LARGEST.load(Ordering::Relaxed);

    let why = match r {
        Ok(pages) => panic!("an array of {items} items was read as {} page(s)", pages.len()),
        Err(e) => format!("{e}"),
    };
    assert!(
        why.contains("items in one array"),
        "the refusal is not the item ceiling: {why}"
    );
    // One item past the limit is what the guard lets the vector hold, and the
    // vector's capacity is the next power of two above it, times the size of one
    // `Obj`. Nothing larger may be allocated: a ceiling that permits its own
    // array plus a copy of it is not a ceiling.
    assert!(
        largest <= 2 * LIMIT * std::mem::size_of::<sigha_formats::pdf::Obj>(),
        "one allocation of {largest} bytes for an array of {items} items"
    );
    assert!(
        allocated < 8 * LIMIT * std::mem::size_of::<sigha_formats::pdf::Obj>() + 16 * MIB,
        "the refusal allocated {allocated} bytes"
    );
}
