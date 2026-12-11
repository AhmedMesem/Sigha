//! The JPEG XL container, written from ISO/IEC 18181-2.
//!
//! A JPEG XL file is either a naked codestream, which begins with the two bytes
//! `FF 0A`, or an ISO base media box structure that begins with a twelve-byte
//! signature box. The box walker is not here: `media::container::mp4` already
//! walks boxes with 32-bit sizes, 64-bit sizes and the size-zero form, and a
//! second walker would be a second answer to the same question.
//!
//! What this module adds is the part that is JPEG XL's own: which boxes the
//! format allows at the top level, how a codestream split across partial boxes
//! is put back together, and the checks the format asks for that a general box
//! walker deliberately does not impose on its callers.

use crate::media::container::mp4::{self, Bx};
use crate::media::util::{MediaError, Result};

/// The twelve bytes every container starts with: a box of size 12 whose type is
/// `JXL ` and whose body is the four-byte signature.
pub const SIGNATURE: [u8; 12] = [
    0x00, 0x00, 0x00, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
];

/// The two bytes a naked codestream starts with: SOI, then the JPEG XL marker.
pub const CODESTREAM_MAGIC: [u8; 2] = [0xFF, 0x0A];

/// Refusal names. A caller tells answers apart by these, never by matching the
/// English after them.
pub mod refusal {
    /// The twelve-byte signature box is missing or wrong.
    pub const SIGNATURE: &str = "jxl_container_signature";
    /// The second box is not `ftyp`, or is too short to hold its own header.
    pub const FTYP: &str = "jxl_container_ftyp";
    /// The `ftyp` box names neither the `jxl ` major brand nor a compatible one.
    pub const BRAND: &str = "jxl_container_brand";
    /// Bytes left over after the last whole box: a truncated file.
    pub const TAIL: &str = "jxl_container_tail";
    /// The codestream is carried both whole and in pieces.
    pub const BOTH: &str = "jxl_container_two_codestreams";
    /// A partial codestream box shorter than its four-byte piece index.
    pub const PIECE_SHORT: &str = "jxl_container_piece_short";
    /// A piece index is missing from the sequence.
    pub const PIECE_GAP: &str = "jxl_container_piece_gap";
    /// No piece carries the bit that marks the last one.
    pub const PIECE_LAST: &str = "jxl_container_piece_last";
    /// The file carries neither a whole codestream nor any piece of one.
    pub const NO_CODESTREAM: &str = "jxl_container_no_codestream";
}

/// A refusal with its name in front, so the name survives the string error type
/// this crate uses and a caller can match on it without reading prose. The JPEG
/// module keeps the same helper; when one of them moves next to `err` this one
/// goes.
fn refuse(name: &str, what: impl std::fmt::Display) -> MediaError {
    MediaError(format!("{name}: {what}"))
}

/// True when the bytes begin with the container signature.
pub fn is_container(d: &[u8]) -> bool {
    d.len() >= 12 && d[..12] == SIGNATURE
}

/// True when the bytes begin with a naked codestream.
pub fn is_codestream(d: &[u8]) -> bool {
    d.len() >= 2 && d[..2] == CODESTREAM_MAGIC
}

/// A JPEG XL container, read but not interpreted.
pub struct Container {
    /// Every top-level box, in file order.
    pub boxes: Vec<Bx>,
}

/// Read the top-level boxes of a container.
///
/// Refuses a wrong signature, a missing or wrong `ftyp`, a brand that is not
/// JPEG XL, bytes left over after the last box, and a codestream given both
/// ways. Those are refusals of this format, not of boxes in general, which is
/// why they are here and not in the shared walker.
pub fn read(d: &[u8]) -> Result<Container> {
    if !is_container(d) {
        return Err(refuse(refusal::SIGNATURE, "the signature box is missing or wrong"));
    }
    let boxes = mp4::boxes(d, 0, d.len())?;
    // The walker stops at the last whole box and says nothing about a partial
    // one behind it. In this format a partial box is a truncated file.
    let end = boxes.last().map(|b| b.end).unwrap_or(0);
    if end != d.len() {
        return Err(refuse(refusal::TAIL, format!("{} bytes after the last box", d.len() - end)));
    }
    if boxes.len() < 2 || &boxes[1].ty != b"ftyp" {
        return Err(refuse(refusal::FTYP, "the second box must be ftyp"));
    }
    let body = &d[boxes[1].body..boxes[1].end];
    if body.len() < 8 {
        return Err(refuse(refusal::FTYP, "the ftyp box is shorter than its header"));
    }
    let major = &body[0..4];
    let compatible = &body[8..];
    let names_jxl = major == b"jxl " || compatible.as_chunks::<4>().0.iter().any(|c| c == b"jxl ");
    if !names_jxl {
        return Err(refuse(refusal::BRAND, "the ftyp box does not name the jxl brand"));
    }
    let has_jxlc = boxes.iter().any(|b| &b.ty == b"jxlc");
    let has_jxlp = boxes.iter().any(|b| &b.ty == b"jxlp");
    if has_jxlc && has_jxlp {
        return Err(refuse(refusal::BOTH, "the codestream is carried both whole and in pieces"));
    }
    Ok(Container { boxes })
}

impl Container {
    /// The first box of a given type, if the file has one.
    pub fn find(&self, ty: &[u8; 4]) -> Option<&Bx> {
        self.boxes.iter().find(|b| &b.ty == ty)
    }

    /// True when the file carries JPEG reconstruction data, which is what makes
    /// a byte-identical rebuild of the original JPEG possible at all. A file
    /// without it is not a recompression file and must never be described as
    /// one.
    pub fn has_reconstruction(&self) -> bool {
        self.find(b"jbrd").is_some()
    }
}

/// Put the codestream back together from the boxes that carry it.
///
/// A codestream is either one `jxlc` box, or a series of `jxlp` boxes whose
/// first four bytes are a piece index whose high bit marks the last piece. The
/// pieces must be consecutive from zero: a gap means a piece is missing, and a
/// rebuild from a stream with a hole in it would produce a file that decodes to
/// something the original never contained.
pub fn codestream(d: &[u8], c: &Container) -> Result<Vec<u8>> {
    if let Some(b) = c.find(b"jxlc") {
        return Ok(d[b.body..b.end].to_vec());
    }
    let mut pieces: Vec<(u32, bool, &[u8])> = Vec::new();
    for b in c.boxes.iter().filter(|b| &b.ty == b"jxlp") {
        let body = &d[b.body..b.end];
        if body.len() < 4 {
            return Err(refuse(refusal::PIECE_SHORT, "a partial codestream box is shorter than its index"));
        }
        let raw = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
        let last = raw & 0x8000_0000 != 0;
        pieces.push((raw & 0x7FFF_FFFF, last, &body[4..]));
    }
    if pieces.is_empty() {
        return Err(refuse(refusal::NO_CODESTREAM, "no codestream box"));
    }
    pieces.sort_by_key(|p| p.0);
    let mut out = Vec::new();
    for (i, (index, _, bytes)) in pieces.iter().enumerate() {
        if *index as usize != i {
            return Err(refuse(refusal::PIECE_GAP, format!("codestream piece {i} is missing")));
        }
        out.extend_from_slice(bytes);
    }
    if !pieces.last().map(|p| p.1).unwrap_or(false) {
        return Err(refuse(refusal::PIECE_LAST, "no piece is marked as the last one"));
    }
    Ok(out)
}

/// The JPEG reconstruction data, if the file carries any.
pub fn reconstruction<'a>(d: &'a [u8], c: &Container) -> Option<&'a [u8]> {
    c.find(b"jbrd").map(|b| &d[b.body..b.end])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real container: an 8x8 grayscale JPEG transcoded by the reference
    /// encoder, 533 bytes, carrying its codestream in two `jxlp` pieces with the
    /// reconstruction data between them. It is embedded so the test carries its
    /// own evidence, and every refusal below is built by damaging this one file.
    const SAMPLE: [u8; 533] = [
    0x00, 0x00, 0x00, 0x0C, 0x4A, 0x58, 0x4C, 0x20, 0x0D, 0x0A, 0x87, 0x0A, 0x00, 0x00, 0x00, 0x14,
    0x66, 0x74, 0x79, 0x70, 0x6A, 0x78, 0x6C, 0x20, 0x00, 0x00, 0x00, 0x00, 0x6A, 0x78, 0x6C, 0x20,
    0x00, 0x00, 0x00, 0x13, 0x6A, 0x78, 0x6C, 0x70, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x0A, 0x41, 0x40,
    0x50, 0xDC, 0x08, 0x00, 0x00, 0x01, 0x04, 0x6A, 0x62, 0x72, 0x64, 0xC1, 0x0D, 0x20, 0x08, 0x2D,
    0x03, 0x02, 0x00, 0x84, 0x80, 0x90, 0xAB, 0x4A, 0x00, 0x00, 0x40, 0xC8, 0x51, 0xD9, 0x82, 0xA1,
    0x38, 0xFF, 0x27, 0x88, 0x8C, 0x11, 0xCA, 0x38, 0xA7, 0x14, 0xB4, 0x1F, 0x21, 0x43, 0x98, 0xA5,
    0x0E, 0x32, 0xCC, 0x40, 0xE9, 0x0E, 0x35, 0x58, 0x1F, 0x32, 0x9C, 0x7C, 0xCC, 0x80, 0x43, 0x0E,
    0x2A, 0x2C, 0x72, 0xD0, 0xB0, 0x03, 0xDB, 0x47, 0x0D, 0xFD, 0xFB, 0x23, 0xCB, 0x1C, 0x76, 0xDC,
    0x81, 0x86, 0xA2, 0xFB, 0x5F, 0x8C, 0x71, 0xC6, 0x24, 0x97, 0x6C, 0xF2, 0xC9, 0x28, 0xA7, 0x3C,
    0x33, 0xCD, 0x35, 0xDB, 0x7C, 0x33, 0xCE, 0x39, 0x0B, 0x3D, 0x34, 0xD1, 0x45, 0x1B, 0x7D, 0x34,
    0xD2, 0x49, 0x4B, 0x3D, 0x35, 0xD5, 0x55, 0x5B, 0x7D, 0x35, 0xD6, 0x59, 0x8B, 0x3D, 0x36, 0xD9,
    0x65, 0x9B, 0x7D, 0x36, 0xDA, 0x69, 0xCB, 0x3D, 0x37, 0xDD, 0x75, 0xDB, 0x7D, 0x37, 0xDE, 0x79,
    0x0B, 0x3E, 0x38, 0xE1, 0x85, 0x1B, 0x7E, 0x38, 0xE2, 0x89, 0x47, 0x2E, 0xF9, 0xE4, 0x94, 0x57,
    0x6E, 0xF9, 0xE5, 0x98, 0x67, 0x1E, 0xBA, 0xE8, 0xA3, 0x93, 0x5E, 0xBA, 0xE9, 0xA7, 0xA3, 0x9E,
    0x7A, 0xEC, 0xB2, 0xCF, 0x4E, 0x7B, 0xED, 0xB6, 0xDF, 0x8E, 0x7B, 0xEE, 0xC1, 0x0B, 0x3F, 0x3C,
    0xF1, 0xC5, 0x1B, 0x7F, 0x3C, 0xF2, 0xC9, 0x47, 0x2F, 0xFD, 0xF4, 0xD4, 0x57, 0x6F, 0xFD, 0xF5,
    0xD8, 0x67, 0x0F, 0x7E, 0xF8, 0xE2, 0x8F, 0x4F, 0x7E, 0xF9, 0xE6, 0x9F, 0x8F, 0x7E, 0xFA, 0xF0,
    0xC7, 0x2F, 0xFF, 0xFC, 0xF4, 0xD7, 0x6F, 0xFF, 0xFD, 0xF8, 0xE7, 0xFF, 0x0F, 0xF0, 0x03, 0x00,
    0x00, 0x00, 0x0B, 0x08, 0x80, 0xE0, 0x00, 0x10, 0x4A, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00,
    0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0xDE, 0x6A, 0x78, 0x6C, 0x70, 0x80,
    0x00, 0x00, 0x01, 0x40, 0x00, 0x10, 0x00, 0x30, 0x03, 0x0C, 0x64, 0x0C, 0x64, 0x0C, 0x64, 0xFE,
    0xFF, 0x0E, 0x80, 0xC8, 0x06, 0x00, 0x85, 0x86, 0x24, 0x05, 0x00, 0x00, 0xF0, 0x00, 0x00, 0x00,
    0x0F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0xC0, 0x92, 0x44, 0x91, 0x71, 0xEC, 0x84,
    0x34, 0x77, 0x18, 0x80, 0x90, 0x02, 0x69, 0x21, 0x02, 0x45, 0x84, 0x1C, 0x1B, 0x15, 0x83, 0xE5,
    0x31, 0x00, 0x33, 0x01, 0x00, 0x00, 0x00, 0x38, 0x00, 0x00, 0x00, 0x4C, 0x4E, 0x00, 0x31, 0x28,
    0x3D, 0x6A, 0x00, 0xF0, 0xD4, 0x26, 0x80, 0x5C, 0x1F, 0x42, 0xCF, 0xCF, 0xE7, 0x74, 0x72, 0x8B,
    0xE8, 0x96, 0xF1, 0xFA, 0xC0, 0x90, 0xA4, 0xB9, 0xAA, 0xC6, 0xE9, 0x2A, 0xAA, 0x47, 0x43, 0xDC,
    0xA2, 0xD6, 0x50, 0x5E, 0x3C, 0x93, 0xF0, 0x9C, 0x7D, 0xD7, 0xCF, 0xF7, 0x9A, 0x88, 0x54, 0x99,
    0xD5, 0xF8, 0xBC, 0x3F, 0x6F, 0x3A, 0xA0, 0xC8, 0xE1, 0x33, 0xE8, 0x5F, 0x67, 0xE0, 0xDD, 0x20,
    0x6F, 0x80, 0x66, 0x70, 0xB3, 0xEE, 0x38, 0x60, 0xE0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x4A,
    0x12, 0xE9, 0xD5, 0x8D, 0x6D, 0xF3, 0xF7, 0x37, 0x02, 0x4C, 0xAA, 0x0A, 0xA3, 0xCE, 0xFD, 0xFB,
    0x4D, 0x73, 0xBF, 0x7B, 0x07, 0xA6, 0x3D, 0x3A, 0xB4, 0x3D, 0xD7, 0x8E, 0xAB, 0xAF, 0xE1, 0x26,
    0x23, 0x57, 0xB4, 0xD2, 0x5D, 0x3C, 0x1C, 0x5E, 0x3C, 0xB2, 0x4A, 0x96, 0x06, 0x0A, 0x0C, 0x81,
    0x00, 0x20, 0x92, 0x14, 0x00,
    ];

    /// The codestream those two pieces carry, in order.
    const CODE: [u8; 217] = [
    0xFF, 0x0A, 0x41, 0x40, 0x50, 0xDC, 0x08, 0x40, 0x00, 0x10, 0x00, 0x30, 0x03, 0x0C, 0x64, 0x0C,
    0x64, 0x0C, 0x64, 0xFE, 0xFF, 0x0E, 0x80, 0xC8, 0x06, 0x00, 0x85, 0x86, 0x24, 0x05, 0x00, 0x00,
    0xF0, 0x00, 0x00, 0x00, 0x0F, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0xC0, 0x92, 0x44,
    0x91, 0x71, 0xEC, 0x84, 0x34, 0x77, 0x18, 0x80, 0x90, 0x02, 0x69, 0x21, 0x02, 0x45, 0x84, 0x1C,
    0x1B, 0x15, 0x83, 0xE5, 0x31, 0x00, 0x33, 0x01, 0x00, 0x00, 0x00, 0x38, 0x00, 0x00, 0x00, 0x4C,
    0x4E, 0x00, 0x31, 0x28, 0x3D, 0x6A, 0x00, 0xF0, 0xD4, 0x26, 0x80, 0x5C, 0x1F, 0x42, 0xCF, 0xCF,
    0xE7, 0x74, 0x72, 0x8B, 0xE8, 0x96, 0xF1, 0xFA, 0xC0, 0x90, 0xA4, 0xB9, 0xAA, 0xC6, 0xE9, 0x2A,
    0xAA, 0x47, 0x43, 0xDC, 0xA2, 0xD6, 0x50, 0x5E, 0x3C, 0x93, 0xF0, 0x9C, 0x7D, 0xD7, 0xCF, 0xF7,
    0x9A, 0x88, 0x54, 0x99, 0xD5, 0xF8, 0xBC, 0x3F, 0x6F, 0x3A, 0xA0, 0xC8, 0xE1, 0x33, 0xE8, 0x5F,
    0x67, 0xE0, 0xDD, 0x20, 0x6F, 0x80, 0x66, 0x70, 0xB3, 0xEE, 0x38, 0x60, 0xE0, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x4A, 0x12, 0xE9, 0xD5, 0x8D, 0x6D, 0xF3, 0xF7, 0x37, 0x02, 0x4C, 0xAA, 0x0A,
    0xA3, 0xCE, 0xFD, 0xFB, 0x4D, 0x73, 0xBF, 0x7B, 0x07, 0xA6, 0x3D, 0x3A, 0xB4, 0x3D, 0xD7, 0x8E,
    0xAB, 0xAF, 0xE1, 0x26, 0x23, 0x57, 0xB4, 0xD2, 0x5D, 0x3C, 0x1C, 0x5E, 0x3C, 0xB2, 0x4A, 0x96,
    0x06, 0x0A, 0x0C, 0x81, 0x00, 0x20, 0x92, 0x14, 0x00,
    ];

    /// The sample cut at its box boundaries: signature, ftyp, first piece,
    /// reconstruction data, last piece.
    fn parts() -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
        let d = SAMPLE.to_vec();
        (d[0..12].to_vec(), d[12..32].to_vec(), d[32..51].to_vec(), d[51..311].to_vec(), d[311..533].to_vec())
    }

    fn boxed(ty: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(ty);
        out.extend_from_slice(body);
        out
    }

    /// The refusal name a result carries, or a failure if it was not refused.
    fn name<T>(r: Result<T>) -> String {
        match r {
            Err(e) => e.to_string().split(':').next().unwrap_or("").to_string(),
            Ok(_) => panic!("expected a refusal"),
        }
    }

    #[test]
    fn reassembles_the_codestream_from_pieces() {
        let d = SAMPLE.to_vec();
        let c = read(&d).expect("the sample is a container");
        assert_eq!(c.boxes.len(), 5);
        assert!(c.has_reconstruction());
        assert_eq!(reconstruction(&d, &c).map(|b| b.len()), Some(252));
        assert_eq!(codestream(&d, &c).expect("two pieces"), CODE.to_vec());
        assert!(is_codestream(&CODE));
    }

    #[test]
    fn refuses_a_wrong_signature() {
        let mut d = SAMPLE.to_vec();
        d[9] = 0x00;
        assert_eq!(name(read(&d)), refusal::SIGNATURE);
    }

    #[test]
    fn refuses_a_missing_ftyp() {
        let (sig, _, p0, jbrd, p1) = parts();
        let d: Vec<u8> = [sig, p0, jbrd, p1].concat();
        assert_eq!(name(read(&d)), refusal::FTYP);
    }

    #[test]
    fn refuses_a_foreign_brand() {
        let (sig, ftyp, p0, jbrd, p1) = parts();
        let mut ftyp = ftyp;
        ftyp[8..12].copy_from_slice(b"jxx ");
        ftyp[16..20].copy_from_slice(b"jxx ");
        let d: Vec<u8> = [sig, ftyp, p0, jbrd, p1].concat();
        assert_eq!(name(read(&d)), refusal::BRAND);
    }

    #[test]
    fn refuses_bytes_after_the_last_box() {
        let mut d = SAMPLE.to_vec();
        d.extend_from_slice(&[0, 0, 0, 0]);
        assert_eq!(name(read(&d)), refusal::TAIL);
    }

    #[test]
    fn refuses_a_codestream_carried_both_ways() {
        let (sig, ftyp, p0, jbrd, p1) = parts();
        let jxlc = boxed(b"jxlc", &[0xFF, 0x0A]);
        let d: Vec<u8> = [sig, ftyp, jxlc, p0, jbrd, p1].concat();
        assert_eq!(name(read(&d)), refusal::BOTH);
    }

    #[test]
    fn refuses_a_piece_shorter_than_its_index() {
        let (sig, ftyp, p0, jbrd, p1) = parts();
        let short = boxed(b"jxlp", &p0[8..10]);
        let d: Vec<u8> = [sig, ftyp, short, jbrd, p1].concat();
        let c = read(&d).expect("the boxes themselves are well formed");
        assert_eq!(name(codestream(&d, &c)), refusal::PIECE_SHORT);
    }

    /// The test that fails if the gap check is removed: the file still reads as
    /// a container and the pieces that are left still decode, so nothing else
    /// would notice that the stream is missing its first piece.
    #[test]
    fn refuses_a_gap_in_the_pieces() {
        let (sig, ftyp, _, jbrd, p1) = parts();
        let d: Vec<u8> = [sig, ftyp, jbrd, p1].concat();
        let c = read(&d).expect("the boxes themselves are well formed");
        assert_eq!(name(codestream(&d, &c)), refusal::PIECE_GAP);
    }

    /// The other test that fails if a check is removed: without the last-piece
    /// bit the stream looks complete and is not.
    #[test]
    fn refuses_pieces_without_a_last_one() {
        let (sig, ftyp, p0, jbrd, p1) = parts();
        let mut p1 = p1;
        p1[8] &= 0x7F;
        let d: Vec<u8> = [sig, ftyp, p0, jbrd, p1].concat();
        let c = read(&d).expect("the boxes themselves are well formed");
        assert_eq!(name(codestream(&d, &c)), refusal::PIECE_LAST);
    }

    #[test]
    fn refuses_a_file_with_no_codestream() {
        let (sig, ftyp, _, jbrd, _) = parts();
        let d: Vec<u8> = [sig, ftyp, jbrd].concat();
        let c = read(&d).expect("the boxes themselves are well formed");
        assert_eq!(name(codestream(&d, &c)), refusal::NO_CODESTREAM);
    }
}
