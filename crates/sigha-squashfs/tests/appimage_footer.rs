//! The AppImage footer: the twelve bytes at the end of the file that say where
//! the squashfs payload starts.
//!
//! An AppImage is a runtime, a payload and a footer, and the footer is the only
//! part a reader has to trust before it can read anything else: the payload's
//! offset comes from the last twelve bytes of a file that arrived from outside.
//! So a download cut short, a byte flipped in the payload and a footer whose
//! offset does not land on the payload all have to end in a message, not in a
//! panic and not in a slice past the end of the file.
//!
//! The layout is the one `appimagetool` writes, which is what
//! `.github/workflows/landing.yml` builds the release AppImage with: the last
//! twelve bytes are the four bytes `AI\x02` followed by the payload's offset as a
//! little endian u64. That footer has no length field, so the payload's length is
//! the file's length less the offset and the footer, and a footer whose offset
//! leaves a length that does not fit the file is the wrong-length case.
//!
//! These are red until the reader lands: `sigha_squashfs::appimage` is not in the
//! tree yet, so this file does not compile. That is the red the lane that builds
//! the launcher builds against.
//!
//! Disabled until that reader exists, and disabled by `cfg`, not by `#[ignore]`: an
//! ignored test still has to compile, and this file names
//! `sigha_squashfs::appimage`, which is not in the tree yet. Remove this line in the
//! commit that lands `sigha_squashfs::appimage` (`lane/appimage-launcher`); the four
//! witnesses below are unchanged and start running the moment it goes.
#![cfg(any())]

/// An image `mksquashfs` wrote, the same bytes the reader's own tests read: gzip
/// blocks of 128 KiB, one fragment, no xattrs. `fixtures/squashfs/make.sh` is the
/// command that made it.
const PAYLOAD: &[u8] = include_bytes!("../../../fixtures/squashfs/v4-gzip-128k.sqfs");

/// The footer: four bytes of signature and eight of offset.
const FOOTER: usize = 12;

/// How many bytes the runtime takes in these tests. It is not an ELF: the reader
/// reads the footer and not the runtime, and a fixed length means an offset in a
/// test is the same number every run.
const RUNTIME: usize = 64;

/// An AppImage laid out the way `appimagetool` lays one out: the runtime, the
/// payload, then the footer naming where the payload starts.
fn appimage(payload: &[u8], offset: u64) -> Vec<u8> {
    let mut out = vec![0x7f; RUNTIME];
    out.extend_from_slice(payload);
    out.extend_from_slice(b"AI\x02");
    out.extend_from_slice(&offset.to_le_bytes());
    out
}

/// The whole file, which is what a download that finished looks like.
fn whole() -> Vec<u8> {
    appimage(PAYLOAD, RUNTIME as u64)
}

#[test]
fn a_whole_appimage_opens_its_payload() {
    let file = whole();
    let image = sigha_squashfs::appimage::open(&file).expect("a whole AppImage opens");
    assert_eq!(image.superblock.block_size, 131_072);
    assert_eq!(image.superblock.fragment_count, 1);
    let entries = image.entries().expect("the tree is listed");
    assert!(entries.iter().any(|e| e.path == "NOTICE"));
    assert!(entries.iter().any(|e| e.path == "assets/fonts/عربي.txt"));
    assert_eq!(image.read("NOTICE").expect("NOTICE reads"), b"hello\n");
}

#[test]
fn a_file_cut_inside_the_footer_is_refused() {
    let file = whole();
    // The signature is no longer the last twelve bytes, so there is no footer to
    // read the offset out of.
    let cut = &file[..file.len() - 5];
    let err = sigha_squashfs::appimage::open(cut).expect_err("a cut footer is not a footer");
    assert!(err.contains("footer"), "{err}");

    // And a file too short to hold a footer at all.
    let err = sigha_squashfs::appimage::open(&file[..8]).expect_err("eight bytes hold no footer");
    assert!(err.contains("footer"), "{err}");
}

#[test]
fn a_file_cut_inside_the_payload_is_refused() {
    let mut file = whole();
    // Two thousand bytes out of the middle of the payload, the footer left where
    // it is: the offset still lands on the payload, and the payload is no longer
    // the length the superblock says it is.
    file.drain(RUNTIME + 1000..RUNTIME + 3000);
    let err = sigha_squashfs::appimage::open(&file).expect_err("a cut payload is not an image");
    assert!(err.contains("cut short"), "{err}");
}

#[test]
fn a_payload_with_a_changed_byte_is_refused() {
    let mut payload = PAYLOAD.to_vec();
    // The first byte of the payload is the first byte of the image's magic.
    payload[0] = b'x';
    let file = appimage(&payload, RUNTIME as u64);
    let err = sigha_squashfs::appimage::open(&file).expect_err("a changed magic is not an image");
    assert!(err.contains("hsqs"), "{err}");
}

#[test]
fn a_footer_whose_offset_does_not_fit_the_file_is_refused() {
    // An offset past the end of the file: the payload it names has a negative
    // length.
    let past = (RUNTIME + PAYLOAD.len() + FOOTER + 1) as u64;
    let file = appimage(PAYLOAD, past);
    let err = sigha_squashfs::appimage::open(&file).expect_err("an offset past the end is refused");
    assert!(err.contains("footer"), "{err}");

    // An offset that leaves the payload overlapping the footer: six bytes of
    // payload, so the length the footer implies does not fit either.
    let overlap = (RUNTIME + PAYLOAD.len() - 6) as u64;
    let file = appimage(PAYLOAD, overlap);
    let err = sigha_squashfs::appimage::open(&file).expect_err("a payload inside the footer is refused");
    assert!(err.contains("footer"), "{err}");
}
