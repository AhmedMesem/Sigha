//! Read a transport stream and write it back, so the writer can be compared
//! with the reader that made it and with a program that is not ours.
//!
//! usage: ts_remux <in.ts> <out.ts>

use sigha_codecs::media::container::mpegts;
use sigha_codecs::media::container::mpegts_mux;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: ts_remux <in.ts> <out.ts>");
        std::process::exit(2);
    }
    let data = std::fs::read(&args[1]).expect("read the input");
    let demux = mpegts::read(&data).expect("parse the transport stream");
    println!(
        "in: {} bytes, {} stream(s), {} packet(s), {} pcr, {} skipped, {} gap(s), {} trailing",
        data.len(),
        demux.streams.len(),
        demux.packets.len(),
        demux.pcr.len(),
        demux.skipped.len(),
        demux.continuity_gaps,
        demux.trailing_bytes
    );
    for s in &demux.streams {
        println!("  stream pid 0x{:x} type 0x{:02x} {:?}", s.pid, s.stream_type, s.kind);
    }
    for (i, s) in demux.streams.iter().enumerate() {
        let n = demux.packets.iter().filter(|p| p.stream == i).count();
        println!("  index {i} pid 0x{:x}: {n} packet(s) by index", s.pid);
    }
    let written = mpegts_mux::write(&demux).expect("write the transport stream");
    std::fs::write(&args[2], &written.bytes).expect("write the output");
    println!(
        "out: {} bytes, {} packet(s), pids {:?}, pcr pid 0x{:x}",
        written.bytes.len(),
        written.packets(),
        written.pids.iter().map(|p| format!("0x{p:x}")).collect::<Vec<_>>(),
        written.pcr_pid
    );
}
