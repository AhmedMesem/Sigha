// Print what the container readers see: streams, packet counts, first packet bytes.
use sigha_codecs::media::container::{avi, mkv, mp4, mpegts};

fn hex(d: &[u8], n: usize) -> String {
    d.iter().take(n).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

fn main() {
    let path = std::env::args().nth(1).expect("usage: probe <file>");
    let data = std::fs::read(&path).expect("read");
    println!("{path}: {} bytes", data.len());
    if mp4::is_mp4(&data) {
        println!("container: mp4");
        match mp4::tracks(&data) {
            Ok(ts) => {
                for t in &ts {
                    println!("  track handler={} codec={} samples={} asc={}",
                        String::from_utf8_lossy(&t.handler),
                        t.codec_name(), t.samples().len(), t.asc.len());
                }
            }
            Err(e) => println!("  mp4 read failed: {e}"),
        }
        return;
    }
    if mkv::is_mkv(&data) {
        println!("container: mkv");
        match mkv::tracks(&data) {
            Ok((ts, secs)) => {
                for t in &ts {
                    println!("  track type={} codec={} packets={} private={} seconds={secs}",
                        t.track_type, t.codec_id, t.packets.len(), t.codec_private.len());
                }
            }
            Err(e) => println!("  mkv read failed: {e}"),
        }
        return;
    }
    if let Some(layout) = mpegts::detect(&data) {
        println!("container: mpegts, packet bytes {}", layout.bytes());
        match mpegts::read(&data) {
            Ok(d) => {
                for (i, s) in d.streams.iter().enumerate() {
                    let n = d.packets.iter().filter(|p| p.stream == i).count();
                    println!("  stream {i} pid={} type=0x{:02x} kind={:?} packets={n}",
                        s.pid, s.stream_type, s.kind);
                }
                if let Some(p) = d.packets.first() {
                    println!("  first packet stream={} pts={:?} dts={:?} len={} head={}",
                        p.stream, p.pts, p.dts, p.data.len(), hex(&p.data, 24));
                }
            }
            Err(e) => println!("  ts read failed: {e}"),
        }
        return;
    }
    if data.len() > 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"AVI " {
        println!("container: avi");
        match avi::read(&data) {
            Ok(d) => {
                println!("  {}x{} frame_micros={} indexed={} chunks={}", d.width, d.height, d.frame_micros, d.indexed, d.chunks);
                for s in &d.streams {
                    let n = d.packets.iter().filter(|p| p.stream == s.number).count();
                    println!("  stream {} kind={:?} label={} handler={} {}x{} packets={n}",
                        s.number, s.kind, s.label, String::from_utf8_lossy(&s.handler), s.width, s.height);
                }
                if let Some(p) = d.packets.first() {
                    println!("  first packet stream={} pts={} key={} len={} head={}",
                        p.stream, p.pts, p.key, p.data.len(), hex(&p.data, 32));
                }
            }
            Err(e) => println!("  avi read failed: {e}"),
        }
        return;
    }
    println!("container: none of mp4/mkv/mpegts/avi");
}
