//! The AppImage footer: the twelve bytes at the end of the file that say where
//! the squashfs payload starts.
//!
//! The layout is the one `appimagetool` writes, which is what the release
//! AppImage is built with today: four bytes `AI\x02`, then the payload's offset
//! as a little endian u64. There is no length and no checksum in it, so the
//! payload's length is what the file leaves between the offset and the footer,
//! and nothing here can tell a payload whose bytes were changed from one that
//! was not. That is why the integrity check is the manifest inside the payload,
//! over the files once they are extracted: this reads the footer, hands the
//! payload to the image reader, and checks that the payload is the length the
//! image says it is.
//!
//! Every case here ends in a sentence rather than a panic: the offset comes from
//! the last twelve bytes of a file that arrived from outside, so it can name a
//! place past the end of the file, inside the footer, or nowhere.

use crate::{Image, SUPERBLOCK_BYTES};

/// The bytes an AppImage ends with before the offset: `AI\x02`. Three bytes, not
/// four: the `\x02` is the format version and it is the last byte of the magic.
pub const SIGNATURE: [u8; 3] = *b"AI\x02";

/// The footer: three bytes of signature and eight of offset. Eleven, which is
/// what `appimagetool` writes at the end of the file, and the reason the offset
/// is read from the last eight bytes rather than from a fixed position: a
/// writer that also put a fourth magic byte in front of these three still ends
/// its file with the same eleven bytes, and this reads both.
pub const FOOTER_BYTES: usize = 11;

// The footer is the signature and the eight byte offset, and that is what
// ends a file: pinned at compile time, so a change to either number fails
// `cargo check -p sigha-squashfs` instead of a test run. Outside a test module
// for the same reason.
const _: () = assert!(SIGNATURE.len() + 8 == FOOTER_BYTES);

/// What an image is padded to. `mksquashfs` pads its output to this, and so does
/// the writer in `write.rs`, which is what makes a payload's length checkable
/// against the size the superblock reports.
const PADDING: u64 = 4096;

/// Open the payload of an AppImage.
pub fn open(file: &[u8]) -> Result<Image<'_>, String> {
    if file.len() < FOOTER_BYTES {
        return Err(format!(
            "{} bytes cannot hold the {FOOTER_BYTES} byte AppImage footer, so there is no footer to read",
            file.len()
        ));
    }
    let footer_at = file.len() - FOOTER_BYTES;
    let tail = &file[footer_at..];
    if tail.get(0..3) != Some(SIGNATURE.as_slice()) {
        // Two different files land here: one that was never an AppImage, and one
        // that is an AppImage with its tail cut off. The numbers tell them apart,
        // and a payload signature in the file says which of the two it is.
        let shortest = SUPERBLOCK_BYTES + FOOTER_BYTES;
        let mut hint = String::new();
        if let Some(at) = find(file, b"hsqs") {
            let missing = at + shortest;
            hint = format!(
                "; there is a squashfs superblock at byte {at}, so this looks like an AppImage whose last {FOOTER_BYTES} bytes are gone: {missing} bytes is the shortest file that could be one and this is {}",
                file.len()
            );
        }
        return Err(format!(
            "the last {FOOTER_BYTES} bytes are not an AppImage footer: the three bytes before the offset are not AI\\x02, so this file was cut short or is not an AppImage (it is {} bytes, and the shortest AppImage is {shortest}: a {SUPERBLOCK_BYTES} byte superblock and the {FOOTER_BYTES} byte footer){hint}",
            file.len()
        ));
    }
    let mut eight = [0u8; 8];
    eight.copy_from_slice(&tail[3..11]);
    let offset = u64::from_le_bytes(eight);
    let offset = usize::try_from(offset)
        .map_err(|_| format!("the footer's offset {offset} does not fit this machine"))?;
    if offset > footer_at {
        return Err(format!(
            "the footer's offset {offset} is past the {footer_at} bytes before it, so it names no payload"
        ));
    }
    let payload = &file[offset..footer_at];
    if payload.len() < SUPERBLOCK_BYTES {
        return Err(format!(
            "the footer's offset {offset} leaves {} bytes of payload, which cannot hold the {SUPERBLOCK_BYTES} byte superblock, so the footer is not this file's",
            payload.len()
        ));
    }
    let image = Image::open(payload)?;

    // The footer has no length field, so the payload's length is the file's own
    // evidence about itself. A padded image is the size the superblock reports,
    // rounded up to the padding, and anything else is a file that lost bytes or
    // gained them after it was built.
    let used = image.superblock.bytes_used;
    let padded = used.div_ceil(PADDING) * PADDING;
    let length = payload.len() as u64;
    if length < padded {
        return Err(format!(
            "the payload is {length} bytes and the image in it uses {used} bytes, which is {padded} padded to {PADDING}, so the file is cut short"
        ));
    }
    if length > padded {
        return Err(format!(
            "the payload is {length} bytes and the image in it uses {used} bytes, which is {padded} padded to {PADDING}, so there are {} bytes after the image that no footer accounts for",
            length - padded
        ));
    }
    Ok(image)
}

/// Where `needle` first appears in `hay`.
fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAYLOAD: &[u8] = include_bytes!("../../../fixtures/squashfs/v4-gzip-128k.sqfs");
    const RUNTIME: usize = 64;

    fn appimage(payload: &[u8], offset: u64) -> Vec<u8> {
        let mut out = vec![0x7f; RUNTIME];
        out.extend_from_slice(payload);
        out.extend_from_slice(&SIGNATURE);
        out.extend_from_slice(&offset.to_le_bytes());
        out
    }

    #[test]
    fn a_payload_that_is_a_whole_number_of_blocks_is_an_image() {
        let file = appimage(PAYLOAD, RUNTIME as u64);
        let image = open(&file).unwrap();
        assert_eq!(image.superblock.block_size, 131_072);
    }

    #[test]
    fn a_footer_that_does_not_say_ai_02_is_refused() {
        let mut file = appimage(PAYLOAD, RUNTIME as u64);
        let at = file.len() - FOOTER_BYTES;
        file[at] = b'X';
        assert!(open(&file).unwrap_err().contains("footer"));
        assert!(open(&file[..8]).unwrap_err().contains("footer"));
    }

    #[test]
    fn an_offset_that_names_no_payload_is_refused() {
        let past = (RUNTIME + PAYLOAD.len() + FOOTER_BYTES + 1) as u64;
        assert!(open(&appimage(PAYLOAD, past)).unwrap_err().contains("footer"));
        let inside = (RUNTIME + PAYLOAD.len() - 6) as u64;
        assert!(open(&appimage(PAYLOAD, inside)).unwrap_err().contains("footer"));
    }

    #[test]
    fn a_payload_shorter_than_the_image_uses_is_cut_short() {
        // The padding is the part mksquashfs adds to reach a block boundary, so a
        // file with the padding taken off is shorter than the image says it is
        // even though every byte the image uses is still there.
        let mut file = appimage(PAYLOAD, RUNTIME as u64);
        file.drain(RUNTIME + 1000..RUNTIME + 3000);
        let why = open(&file).unwrap_err();
        assert!(why.contains("cut short"), "{why}");
    }

    #[test]
    fn bytes_after_the_image_are_named() {
        let mut payload = PAYLOAD.to_vec();
        payload.extend_from_slice(b"and then some");
        let file = appimage(&payload, RUNTIME as u64);
        let why = open(&file).unwrap_err();
        assert!(why.contains("after the image"), "{why}");
    }

    /// A cut image and a file that was never one are told apart by numbers, not
    /// by the same sentence: the length, the shortest an image can be, and where
    /// a payload signature sits when there is one.
    #[test]
    fn a_cut_image_says_how_long_it_is_and_where_its_payload_starts() {
        let whole = appimage(PAYLOAD, RUNTIME as u64);
        let cut = &whole[..whole.len() - FOOTER_BYTES];
        let why = open(cut).unwrap_err();
        assert!(why.contains("is not an AppImage"), "{why}");
        assert!(why.contains(&format!("it is {} bytes", cut.len())), "{why}");
        assert!(why.contains(&format!("the shortest AppImage is {}", SUPERBLOCK_BYTES + FOOTER_BYTES)), "{why}");
        assert!(why.contains(&format!("superblock at byte {RUNTIME}")), "{why}");

        // A file that is not an AppImage at all has no signature to point at.
        let nothing = vec![0u8; 4096];
        let why = open(&nothing).unwrap_err();
        assert!(why.contains(&format!("it is {} bytes", nothing.len())), "{why}");
        assert!(!why.contains("squashfs superblock"), "{why}");
    }
}
