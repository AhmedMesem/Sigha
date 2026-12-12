//! Development harness: what a decoded picture costs, measured rather than
//! computed. The decoded ceiling counts whole macroblocks, and the number it
//! counts is checked here against a real allocation and a real decode.
//!
//! Each run is one process and prints its own VmPeak before and after. VmRSS is
//! not the number: the planes are zero-filled pages and a reservation that is
//! never touched does not move it.
//!
//!   cargo run -p harness --features checks --bin decoded_size_alloc -- alloc <pictures> <width> <height>
//!   cargo run -p harness --features checks --bin decoded_size_alloc -- decode <file>
//!
//! `alloc` builds the pictures through `Frame::new`, which is what the decoder
//! allocates, and prints the plane bytes beside the formula. `decode` opens a
//! real file through `Source::open`, the path that runs the ceiling and keeps
//! every picture of an H.264 stream.
use sigha_codecs::media::video::h264::frame::{allocation_bytes, Frame};
use sigha_codecs::media::video::source::Source;

fn vmpeak_kb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmPeak:") {
            return rest.trim().trim_end_matches("kB").trim().parse().unwrap_or(0);
        }
    }
    0
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let before = vmpeak_kb();
    match a.first().map(String::as_str) {
        Some("alloc") if a.len() == 4 => {
            let pictures: usize = a[1].parse().expect("pictures");
            let width: usize = a[2].parse().expect("width");
            let height: usize = a[3].parse().expect("height");
            let mut held = Vec::new();
            for _ in 0..pictures {
                held.push(Frame::new(width, height));
            }
            let planes: usize = held.iter().map(|f| f.y.len() + f.u.len() + f.v.len()).sum();
            let after = vmpeak_kb();
            println!(
                "alloc {pictures} {width}x{height}: allocation_bytes={} planes={planes} \
                 VmPeak {before} -> {after} kB, delta {} kB",
                allocation_bytes(width, height),
                after.saturating_sub(before)
            );
        }
        Some("decode") if a.len() == 2 => {
            let path = &a[1];
            let mut src = match Source::open(path) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("open failed: {e}");
                    std::process::exit(2);
                }
            };
            let (width, height) = (src.width(), src.height());
            let mut pictures = 0usize;
            loop {
                match src.next_frame() {
                    Ok(Some(_)) => pictures += 1,
                    Ok(None) => break,
                    Err(e) => {
                        eprintln!("decode failed after {pictures} pictures: {e}");
                        std::process::exit(3);
                    }
                }
            }
            let after = vmpeak_kb();
            let each = allocation_bytes(width, height);
            println!(
                "decode {path}: {pictures} pictures {width}x{height}, allocation_bytes={each} \
                 each, {} total; VmPeak {before} -> {after} kB, delta {} kB",
                pictures.saturating_mul(each),
                after.saturating_sub(before)
            );
        }
        _ => {
            eprintln!("usage: decoded_size_alloc alloc <pictures> <width> <height>");
            eprintln!("       decoded_size_alloc decode <file>");
            std::process::exit(64);
        }
    }
}
