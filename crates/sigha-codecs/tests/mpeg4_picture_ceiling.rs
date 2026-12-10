// What a layer header's two 13-bit dimensions are allowed to cost.
//
// The header is parsed before anything is decoded, so the picture's size is
// known before the picture is allocated, and that is the whole reason a ceiling
// can sit here: a file of 94 bytes that declares 8191x8191 asks for 100 MiB of
// luma and 100 MiB more of chroma, and the refusal that came back for it was
// the entropy decoder failing on the first macroblock - "MCBPC did not match" -
// which is a message about the body, written after the allocation the body was
// supposed to be protected from. On a machine that cannot hold the allocation
// the process dies before it can print that line.
//
// So this asks two things of the same entry point. The picture that does not
// fit must be refused for its size, before the body is read. The picture that
// does fit must reach the body, because a ceiling that refuses a 4K picture is
// not a ceiling on absurd sizes, it is a video-length limit wearing one.

use sigha_codecs::media::video::{mpeg4, mpeg4_decode};

struct Bits {
    out: Vec<u8>,
    bit: usize,
}

impl Bits {
    fn new() -> Bits {
        Bits { out: Vec::new(), bit: 0 }
    }
    fn u(&mut self, n: u32, v: u32) {
        for i in (0..n).rev() {
            let b = ((v >> i) & 1) as u8;
            if self.bit.is_multiple_of(8) {
                self.out.push(0);
            }
            let last = self.out.len() - 1;
            self.out[last] |= b << (7 - (self.bit % 8));
            self.bit += 1;
        }
    }
    fn marker(&mut self) {
        self.u(1, 1);
    }
}

// An MPEG-4 Part 2 visual object sequence, a visual object, and a video object
// layer that declares the two sizes this test is about. Everything else is the
// smallest value the parser accepts, so the dimensions are the only thing that
// differs between the two calls below.
fn layer_header(width: u32, height: u32) -> Vec<u8> {
    let mut v = vec![0x00, 0x00, 0x01, 0xB0, 0x01];
    v.extend_from_slice(&[0x00, 0x00, 0x01, 0x00]);
    let mut b = Bits::new();
    b.u(32, 0x120);
    b.u(1, 0);
    b.u(8, 1);
    b.u(1, 0);
    b.u(4, 1);
    b.u(1, 0);
    b.u(2, 0);
    b.marker();
    b.u(16, 30);
    b.marker();
    b.u(1, 0);
    b.marker();
    b.u(13, width);
    b.marker();
    b.u(13, height);
    b.marker();
    b.u(1, 0);
    b.u(1, 1);
    b.u(1, 0);
    b.u(1, 0);
    b.u(1, 0);
    b.u(1, 1);
    b.u(1, 1);
    b.u(1, 0);
    b.u(1, 0);
    v.extend_from_slice(&b.out);
    v
}

// An intra VOP whose header parses and whose first macroblock does not: the
// body is 64 zero bytes, which is not a macroblock. Whatever this returns is
// therefore about the body, and reaching it means the picture was allocated.
fn intra_vop_with_no_macroblock() -> Vec<u8> {
    let mut v = vec![0x00, 0x00, 0x01, 0xB6];
    let mut b = Bits::new();
    b.u(2, 0);
    b.u(1, 0);
    b.marker();
    b.u(5, 0);
    b.marker();
    b.u(1, 1);
    b.u(3, 0);
    b.u(5, 2);
    v.extend_from_slice(&b.out);
    v.extend_from_slice(&[0u8; 64]);
    v
}

#[test]
fn a_picture_that_does_not_fit_is_refused_before_the_body_is_read() {
    let vop = intra_vop_with_no_macroblock();

    // 8191 is the largest value 13 bits can carry, so this is the largest
    // picture a header can ask for: 8191*8191*3/2 bytes, 96 MiB.
    let huge = mpeg4::parse_vol(&layer_header(8191, 8191)).expect("the layer header parses");
    let refusal = match mpeg4_decode::decode_intra(&vop, &huge) {
        Ok(_) => panic!("a 8191x8191 picture was decoded from a 94-byte header"),
        Err(e) => e.to_string(),
    };
    assert!(
        refusal.contains("bytes") && refusal.contains("8191x8191"),
        "the refusal for a 8191x8191 picture must be about its size and the size it needs, \
         and this one is about the body: {refusal}"
    );

    // The same body at a size that fits must still reach the body. If this line
    // ever starts failing with a size refusal, the ceiling has become a limit on
    // how long a video may be rather than on how large one picture may be.
    let uhd = mpeg4::parse_vol(&layer_header(3840, 2160)).expect("the layer header parses");
    let reached = match mpeg4_decode::decode_intra(&vop, &uhd) {
        Ok(_) => panic!("a 3840x2160 picture was decoded from a body with no macroblock"),
        Err(e) => e.to_string(),
    };
    assert!(
        reached.contains("MCBPC"),
        "a 3840x2160 picture must be allocated and its body decoded, so the refusal must come \
         from the body; this one came from {reached}"
    );
}
