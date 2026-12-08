//! Dev harness: encode a raw yuv420p stream with the tree's own H.264 encoder.
//!
//! Not part of the app. It exists so an encode can be measured frame for frame
//! against another encoder on the same clip, without going through a decoder.
//!
//! usage: enc <in.yuv> <width> <height> <qp> <fps> <out.h264> [frames] [inter 0|1] [deblock 0|1] [last_recon.yuv]

use std::io::{Read, Write};
use std::time::Instant;

use sigha_codecs::enc::h264::{Config, Encoder};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 6 {
        eprintln!("usage: enc <in.yuv> <width> <height> <qp> <fps> <out.h264> [frames] [inter 0|1] [deblock 0|1] [last_recon.yuv]");
        std::process::exit(2);
    }
    let inp = &a[0];
    let w: usize = a[1].parse().expect("width");
    let h: usize = a[2].parse().expect("height");
    let qp: i32 = a[3].parse().expect("qp");
    let fps: u32 = a[4].parse().expect("fps");
    let out = &a[5];
    let frames: usize = a.get(6).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let inter = a.get(7).map(|s| s != "0").unwrap_or(true);
    let deblock = a.get(8).map(|s| s != "0").unwrap_or(true);

    let mut cfg = Config::new(w, h, qp);
    cfg.fps = fps;
    cfg.inter = inter;
    cfg.deblock = deblock;
    let mut enc = Encoder::new(cfg).expect("encoder");

    let mut data = Vec::new();
    std::fs::File::open(inp).expect("open input").read_to_end(&mut data).expect("read input");
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let ylen = w * h;
    let clen = cw * ch;
    let flen = ylen + 2 * clen;
    let have = data.len() / flen;
    let n = frames.min(have);
    if n == 0 {
        eprintln!("input holds no complete frame of {w}x{h}");
        std::process::exit(2);
    }

    let mut file = std::fs::File::create(out).expect("create output");
    let mut total = 0usize;
    let mut t_enc = std::time::Duration::ZERO;
    let t_all = Instant::now();
    for i in 0..n {
        let o = i * flen;
        let y = &data[o..o + ylen];
        let u = &data[o + ylen..o + ylen + clen];
        let v = &data[o + ylen + clen..o + flen];
        let t0 = Instant::now();
        let pic = enc.encode(y, u, v).expect("encode");
        t_enc += t0.elapsed();
        let bytes = pic.annex_b();
        total += bytes.len();
        file.write_all(&bytes).expect("write");
    }
    // Optional: the encoder's own reconstruction of the last frame, so it can be
    // compared byte for byte with a decoder's output. A difference there is drift.
    if let Some(path) = a.get(9) {
        let (y, u, v) = enc.reconstruction();
        let mut f = std::fs::File::create(path).expect("create recon output");
        f.write_all(&y).expect("recon y");
        f.write_all(&u).expect("recon u");
        f.write_all(&v).expect("recon v");
    }
    let wall = t_all.elapsed();
    eprintln!(
        "frames {n} bytes {total} bpp {:.4} enc {:.1} ms/frame wall {:.1} ms/frame fps {:.2}",
        total as f64 * 8.0 / (n as f64 * (w * h) as f64),
        t_enc.as_secs_f64() * 1000.0 / n as f64,
        wall.as_secs_f64() * 1000.0 / n as f64,
        n as f64 / wall.as_secs_f64()
    );
}
