// Where the slice data of a CABAC slice begins. A CABAC slice ends its header with
// cabac_alignment_one_bit (7.3.2.11), so the arithmetic decoder starts on a byte
// boundary; the first thing it reads is the 9-bit codIOffset of 9.3.1.2, which has
// to be smaller than the initial codIRange of 510.
use sigha_codecs::media::video::h264::nal::{self, Rbsp};
use sigha_codecs::media::video::h264::{pps, slice, sps};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: slice_align <stream.264>");
        std::process::exit(2);
    }
    let data = std::fs::read(&args[1]).expect("read the stream");
    let nals = nal::split_annex_b(&data);
    let mut sps_opt = None;
    let mut pps_opt = None;
    for n in &nals {
        match n.kind {
            7 => sps_opt = Some(sps::parse(&n.rbsp()).expect("sequence parameter set")),
            8 => pps_opt = Some(pps::parse(&n.rbsp()).expect("picture parameter set")),
            _ => {}
        }
    }
    let sps = sps_opt.expect("no sequence parameter set");
    let pps = pps_opt.expect("no picture parameter set");
    let first = nals.iter().find(|n| n.kind == 5).expect("no IDR slice");
    let rbsp = first.rbsp();
    let header = slice::parse(&rbsp, &sps, &pps, first.kind, first.nal_ref_idc).expect("slice header");
    let bits = header.header_bits;
    let mut r = Rbsp::new(&rbsp);
    for _ in 0..bits {
        r.u(1).unwrap();
    }
    let mut offset = 0u32;
    for _ in 0..9 {
        offset = (offset << 1) | r.u(1).unwrap();
    }
    println!("slice header: {bits} bits, byte aligned: {}", bits % 8 == 0);
    println!("codIOffset {offset} of the initial codIRange 510, valid: {}", offset < 510);
    if bits % 8 != 0 || offset >= 510 {
        std::process::exit(1);
    }
}
