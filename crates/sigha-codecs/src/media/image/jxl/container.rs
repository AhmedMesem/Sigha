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
