use sigha_codecs::media::video::source::decoded_size_guard;

// No decoder takes part in this check. The ceiling is arithmetic on a picture
// count and two dimensions, and both are known before a picture is decoded, so
// reaching the refusal must not need one. If this ever has to open a file to
// prove the guard works, the guard has moved back behind the decode.
fn refuse(pictures: usize, width: usize, height: usize, what: &str) {
    match decoded_size_guard(pictures, width, height) {
        Ok(()) => panic!("{pictures} pictures of {width}x{height} ({what}) must be refused and were not"),
        Err(m) => {
            assert!(
                m.contains(&pictures.to_string()),
                "the refusal must quote the declared picture count, and it said: {m}"
            );
            assert!(
                m.contains(&format!("{width}x{height}")),
                "the refusal must quote the dimensions, and it said: {m}"
            );
            assert!(
                m.contains("512 MiB"),
                "the refusal must quote the ceiling, and it said: {m}"
            );
        }
    }
}

fn accept(pictures: usize, width: usize, height: usize, what: &str) {
    if let Err(m) = decoded_size_guard(pictures, width, height) {
        panic!("{pictures} pictures of {width}x{height} ({what}) fit under the ceiling and were refused: {m}");
    }
}

fn main() {
    // A 4K yuv420p picture is 3840x2160x3/2 = 12,441,600 bytes, so 43 fit in
    // 512 MiB and 44 do not: at 30 fps that is one and a half seconds of video.
    accept(43, 3840, 2160, "4K");
    refuse(44, 3840, 2160, "4K");
    // 1080p: 3,110,400 bytes a picture, 172 fit, 173 do not, under six seconds.
    accept(172, 1920, 1080, "1080p");
    refuse(173, 1920, 1080, "1080p");
    // The clip the lane measures on: 704x288, 1,765 pictures, about a minute.
    accept(1765, 704, 288, "704x288");
    refuse(1766, 704, 288, "704x288");
    // A stream with no pictures cannot exceed a ceiling, and must not be refused
    // for a size it does not have.
    accept(0, 3840, 2160, "an empty track");
    println!("decoded_size_guard: 4K 43/44, 1080p 172/173, 704x288 1765/1766, no decoder involved");
}
