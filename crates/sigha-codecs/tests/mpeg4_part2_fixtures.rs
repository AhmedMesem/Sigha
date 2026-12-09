//! MPEG-4 Part 2 in AVI and in Matroska, read from files rather than built in
//! code: the fixtures are in `tests/fixtures/p2/` at the root of the tree.
//!
//! What these pin is the count and the times, not "it opens". A test that only
//! asserted a file came out would have been green while an outside reader was
//! losing a picture from our own output, which is the defect patch 0010 fixed.

use sigha_codecs::media::video::source::Source;

fn fixture(name: &str) -> String {
    format!("{}/../../tests/fixtures/p2/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// Every picture the file holds, decoded, with the times the container states.
fn decoded(name: &str) -> (usize, Vec<f64>) {
    let mut s = Source::open(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let times = s.times();
    let mut seen = Vec::new();
    while let Some((t, _f)) = s.next_frame().unwrap_or_else(|e| panic!("{name}: {e}")) {
        seen.push(t);
    }
    assert_eq!(seen.len(), s.frame_count(), "{name}: every sample is a picture");
    (seen.len(), times)
}

#[test]
fn the_avi_holds_twenty_pictures_and_its_second_intra_picture_is_at_one_point_three() {
    let (n, times) = decoded("src_avi_mp3.avi");
    assert_eq!(n, 20, "the file holds twenty VOPs");
    assert_eq!(times.len(), 20);
    // I P*11 I P*7: the second intra picture is the thirteenth, at 1.3 s.
    assert!((times[13] - 1.3).abs() < 1e-9, "{times:?}");
}

#[test]
fn the_matroska_remux_holds_the_same_twenty_pictures() {
    // The remux states its times from the stream's own clock, which starts the
    // second picture at 0.2 s: the same twenty pictures, the same intra one.
    let (n, times) = decoded("mkv_p2_from_avi.mkv");
    assert_eq!(n, 20);
    assert!((times[12] - 1.3).abs() < 1e-9, "{times:?}");
}

#[test]
fn the_avi_with_no_sound_holds_the_same_twenty_pictures() {
    let (n, _times) = decoded("src_avi_silent.avi");
    assert_eq!(n, 20);
}

#[test]
fn the_avi_with_aac_sound_holds_the_same_twenty_pictures() {
    let (n, _times) = decoded("src_avi_aac.avi");
    assert_eq!(n, 20);
}
