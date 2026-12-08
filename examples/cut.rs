//! Dev harness: one video conversion through the library's own path, so a cut
//! can be driven from a shell with the external tool absent from PATH.
//!
//! usage: cut <input> <output> <start seconds> [duration seconds]

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 3 {
        eprintln!("usage: cut <input> <output> <start seconds> [duration seconds]");
        std::process::exit(2);
    }
    let start: f64 = a[2].parse().expect("start seconds");
    let dur: Option<f64> = a.get(3).and_then(|s| s.parse().ok());
    match fileconv::video::transcode(&a[0], &a[1], Some(start), dur, None) {
        Ok(()) => println!("wrote {}", a[1]),
        Err(e) => {
            eprintln!("failed: {e}");
            std::process::exit(1);
        }
    }
}
