//! Dev harness: Y-PSNR between two raw yuv420p streams, frame by frame.
//!
//! The encode table's quality column comes from this program, so a row can be
//! re-checked by anyone holding the tree. The external tool's own psnr filter is
//! not used for it: given two raw inputs whose frame rates are not forced it
//! pairs the wrong frames and the answer depends on how it was invoked.
//!
//!
//! The encode table's quality column, with the recipe it belongs to:
//!
//!   clip:    https://media.xiph.org/video/derf/y4m/foreman_cif.y4m, 352x288
//!            yuv420p 29.97 fps, 300 frames (720p rows: 720p50_parkrun_ter.y4m,
//!            1280x720 50 fps, 30 frames)
//!   usage:   psnr source.yuv decoded.yuv 352 288 300
//!   decoded: ffmpeg -i out.h264 -f rawvideo -pix_fmt yuv420p decoded.yuv
//!
//! It prints one line per frame and a final line with the aggregate.
//!
//! usage: psnr <a.yuv> <b.yuv> <width> <height> [frames]

use std::io::Read;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 4 {
        eprintln!("usage: psnr <a.yuv> <b.yuv> <width> <height> [frames]");
        std::process::exit(2);
    }
    let w: usize = a[2].parse().expect("width");
    let h: usize = a[3].parse().expect("height");
    let limit: usize = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let ylen = w * h;
    let flen = ylen + 2 * (w.div_ceil(2) * h.div_ceil(2));

    let read = |p: &str| -> Vec<u8> {
        let mut d = Vec::new();
        std::fs::File::open(p).expect("open").read_to_end(&mut d).expect("read");
        d
    };
    let (da, db) = (read(&a[0]), read(&a[1]));
    let n = (da.len() / flen).min(db.len() / flen).min(limit);
    if n == 0 {
        eprintln!("no complete {w}x{h} frame in one of the inputs");
        std::process::exit(2);
    }
    let mut total = 0u64;
    for i in 0..n {
        let (oa, ob) = (i * flen, i * flen);
        let mut sse = 0u64;
        for k in 0..ylen {
            let d = da[oa + k] as i64 - db[ob + k] as i64;
            sse += (d * d) as u64;
        }
        total += sse;
        let per = if sse == 0 {
            f64::INFINITY
        } else {
            10.0 * (255.0f64 * 255.0 / (sse as f64 / ylen as f64)).log10()
        };
        println!("frame {} y_psnr {:.3}", i + 1, per);
    }
    let mse = total as f64 / (n * ylen) as f64;
    let agg = if mse == 0.0 { f64::INFINITY } else { 10.0 * (255.0f64 * 255.0 / mse).log10() };
    println!("frames {n} y_psnr {:.3}", agg);
}
