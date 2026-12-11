//! Development harness: what a limit costs, in bytes, measured.
//!
//! A limit is a number of something a file chooses, and the reason it has a
//! number is the memory that something costs us. That cost is not the size of
//! the value on its own: an object map is a hash map, so it is the key, the
//! value, the padding between them and the empty slots a map keeps. This
//! program builds a PDF with N objects, opens it, and reads the resident set
//! before and after, so the bytes per object come from the reader and not from
//! arithmetic on a struct.
//!
//!   guardmem            the map cost per object at two sizes, and the sizes of
//!                       the values the other limits count

use std::fmt::Write as _;

fn rss_kb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages: u64 = s.split_whitespace().nth(1).and_then(|p| p.parse().ok()).unwrap_or(0);
    pages * 4
}

/// A PDF with `n` indirect objects and a classic xref table over them.
fn synthetic_pdf(n: usize) -> Vec<u8> {
    let mut out = String::from("%PDF-1.7\n");
    let mut offsets = Vec::with_capacity(n);
    for i in 1..=n {
        offsets.push(out.len());
        let body = match i {
            1 => "<< /Type /Catalog /Pages 2 0 R >>",
            2 => "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            3 => "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
            _ => "null",
        };
        let _ = write!(out, "{i} 0 obj\n{body}\nendobj\n");
    }
    let xref_at = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", n + 1);
    for off in &offsets {
        let _ = write!(out, "{off:010} 00000 n \n");
    }
    let _ = write!(out, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n", n + 1);
    out.into_bytes()
}

fn main() {
    println!("size_of::<Obj>() = {}", std::mem::size_of::<sigha_formats::pdf::Obj>());
    let args: Vec<String> = std::env::args().collect();
    let sizes: Vec<usize> = match args.get(1).and_then(|a| a.parse().ok()) {
        Some(n) => vec![n],
        None => vec![100_000, 1_000_000],
    };
    for n in sizes {
        let bytes = synthetic_pdf(n);
        let before = rss_kb();
        let opened = sigha_formats::pdf::Pdf::open(&bytes);
        let after = rss_kb();
        match opened {
            Ok(_pdf) => {
                let grew = after.saturating_sub(before);
                println!(
                    "{n} objects: file {} bytes, map grew {grew} KiB, {:.1} bytes per object",
                    bytes.len(),
                    (grew as f64 * 1024.0) / n as f64
                );
            }
            Err(e) => println!("{n} objects: open refused: {e}"),
        }
    }
}
