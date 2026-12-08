//! Dev harness: one video conversion through the library's own path, so a cut
//! or a plain conversion can be driven from a shell with the external tool
//! absent.
//!
//! usage: cut <input> <output> [start seconds [duration seconds]]
//!
//! With no start, the whole file is converted, which is the path that carries
//! an existing audio track rather than re-encoding a window of it.

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        eprintln!("usage: cut <input> <output> [start seconds [duration seconds]]");
        std::process::exit(2);
    }
    let start: Option<f64> = a.get(2).and_then(|s| s.parse().ok());
    let dur: Option<f64> = a.get(3).and_then(|s| s.parse().ok());
    match fileconv::video::transcode(&a[0], &a[1], start, dur, None, None) {
        Ok(()) => println!("wrote {}", a[1]),
        Err(e) => {
            eprintln!("failed: {e}");
            std::process::exit(1);
        }
    }
}
