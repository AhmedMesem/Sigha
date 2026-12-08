// What the AVI reader takes out of each stream header: the stream's format tag and
// its channel count, next to the rest of what strh and strf carry.
use sigha_codecs::media::container::avi;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: avi_streams <file.avi>");
        std::process::exit(2);
    }
    let data = std::fs::read(&args[1]).expect("read the file");
    let file = avi::read(&data).expect("parse the AVI");
    println!("{} stream(s)", file.streams.len());
    for s in &file.streams {
        let packets = file.packets.iter().filter(|p| p.stream == s.number).count();
        println!(
            "stream {} kind {:?} handler {:?} compression {:?} format_tag {} channels {} rate {} bits {} block_align {} {}x{}",
            s.number,
            s.kind,
            String::from_utf8_lossy(&s.handler),
            String::from_utf8_lossy(&s.compression),
            s.format_tag,
            s.channels,
            s.sample_rate,
            s.bits,
            s.block_align,
            s.width,
            s.height
        );
        println!("  stream {} carries {packets} packet(s) in the index", s.number);
    }
    let tagged: Vec<u16> = file.streams.iter().map(|s| s.format_tag).collect();
    let chans: Vec<u16> = file.streams.iter().map(|s| s.channels).collect();
    println!("format_tag {tagged:?} channels {chans:?}");
    println!("{} packet(s) in the index", file.packets.len());
}
