// Dump a decoded video as raw yuv420p, for frame-by-frame comparison against an
// external reference decoder. Usage: dec_dump <input> <out.yuv>
use std::io::Write;

use sigha_codecs::media::video::source::Source;

fn main() {
    let mut args = std::env::args().skip(1);
    let (input, out) = match (args.next(), args.next()) {
        (Some(i), Some(o)) => (i, o),
        _ => {
            eprintln!("usage: dec_dump <input> <out.yuv>");
            std::process::exit(64);
        }
    };
    let mut src = match Source::open(&input) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("open failed: {e}");
            std::process::exit(2);
        }
    };
    let (w, h) = (src.width(), src.height());
    let mut file = std::io::BufWriter::new(std::fs::File::create(&out).expect("create out"));
    let mut n = 0usize;
    loop {
        match src.next_frame() {
            Ok(Some((_t, f))) => {
                if f.width != w || f.height != h {
                    eprintln!("frame {n}: size changed to {}x{}", f.width, f.height);
                    std::process::exit(4);
                }
                file.write_all(&f.y).expect("write y");
                file.write_all(&f.u).expect("write u");
                file.write_all(&f.v).expect("write v");
                n += 1;
            }
            Ok(None) => break,
            Err(e) => {
                eprintln!("frame {n} failed: {e}");
                std::process::exit(3);
            }
        }
    }
    eprintln!("ok {w}x{h} frames={n} codec={}", src.codec());
}
