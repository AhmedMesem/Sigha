//! Read an AVI file and write it back, so the writer can be compared with the
//! reader that made it and with a program that is not ours.
//!
//! usage: avi_remux <in.avi> <out.avi>

use sigha_codecs::media::container::{avi, avi_mux};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: avi_remux <in.avi> <out.avi>");
        std::process::exit(2);
    }
    let data = std::fs::read(&args[1]).expect("read the input");
    let demux = avi::read(&data).expect("parse the AVI");
    println!(
        "in: {} bytes, {} stream(s), {} packet(s), {} chunk(s), {} skipped, indexed {}",
        data.len(),
        demux.streams.len(),
        demux.packets.len(),
        demux.chunks,
        demux.skipped.len(),
        demux.indexed
    );
    for s in &demux.streams {
        let n = demux.packets.iter().filter(|p| p.stream == s.number).count();
        println!(
            "  stream {} {:?} handler {:?} base {}/{} start {} length {} {}x{} {n} packet(s)",
            s.number,
            s.kind,
            String::from_utf8_lossy(&s.handler),
            s.time_base.0,
            s.time_base.1,
            s.start,
            s.length,
            s.width,
            s.height
        );
    }
    let written = avi_mux::write(&demux).expect("write the AVI");
    std::fs::write(&args[2], &written.bytes).expect("write the output");
    println!(
        "out: {} bytes, {} chunk(s), index at {}",
        written.bytes.len(),
        written.chunks,
        written.index_at
    );
    let back = avi::read(&written.bytes).expect("read back what we wrote");
    println!(
        "back: {} stream(s), {} packet(s), indexed {}",
        back.streams.len(),
        back.packets.len(),
        back.indexed
    );
}
