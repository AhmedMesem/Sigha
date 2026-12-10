//! Decode with the loop filter stopped after the vertical edges.
//!
//! The picture this writes is the state the horizontal pass would have read.
//! Decoded on our side and compared against another decoder's finished picture,
//! it says whether a difference is in the filter's input or in the filter
//! itself: if the two are equal, the other decoder did not filter what we did.

use std::io::Write;

use sigha_codecs::media::video::h264::p_slice::{decode_stream, LoopFilter};

fn main() {
    let mut args = std::env::args().skip(1);
    let (input, out) = match (args.next(), args.next()) {
        (Some(i), Some(o)) => (i, o),
        _ => {
            eprintln!("usage: dec_prefilter <input.264> <out.yuv>");
            std::process::exit(64);
        }
    };
    let bytes = std::fs::read(&input).expect("read input");
    let frames = match decode_stream(&bytes, LoopFilter::VerticalOnly) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("refused: {e}");
            std::process::exit(3);
        }
    };
    let mut file = std::io::BufWriter::new(std::fs::File::create(&out).expect("create out"));
    for f in &frames {
        file.write_all(&f.y).unwrap();
        file.write_all(&f.u).unwrap();
        file.write_all(&f.v).unwrap();
    }
    eprintln!("ok frames={} {}x{}", frames.len(), frames[0].width, frames[0].height);
}
