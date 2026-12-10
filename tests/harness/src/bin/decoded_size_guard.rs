use sigha_codecs::media::video::source::{decoded_size_guard, MAX_DECODED_BYTES};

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
                m.contains(&format!("{MAX_DECODED_BYTES} bytes")),
                "the refusal must quote the ceiling in bytes, and it said: {m}"
            );
            // The two numbers must not read the same. At 641x481 the rounded
            // figures were identical on both sides of the refusal, so the
            // message said "need 512 MiB; the limit is 512 MiB" and told the
            // reader nothing. The bytes are the pair that always differ, so the
            // refusal states them and this checks that the one it states for the
            // need is over the ceiling.
            let need = m
                .split(" need ")
                .nth(1)
                .and_then(|rest| rest.split(" bytes").next())
                .and_then(|n| n.parse::<usize>().ok());
            assert!(
                need.is_some_and(|n| n > MAX_DECODED_BYTES),
                "the refusal must state the bytes needed, over the ceiling, and it said: {m}"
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

    // The odd dimensions. A yuv420p picture is w*h luma plus
    // 2*ceil(w/2)*ceil(h/2) chroma, and the guard computed (3*w*h)/2, which is
    // that size only when both sides are even. Each witness below is a stream the
    // old accounting admitted and the picture does not fit, so the guard has to
    // refuse it: on the unpatched tree these are accepted and this test fails
    // here, which is the red witness for the fix.
    fn old_formula(pictures: usize, width: usize, height: usize) -> usize {
        pictures * width * height * 3 / 2
    }
    fn exact(pictures: usize, width: usize, height: usize) -> usize {
        pictures * (width * height + 2 * width.div_ceil(2) * height.div_ceil(2))
    }
    fn witness(pictures: usize, width: usize, height: usize, what: &str) {
        assert!(
            old_formula(pictures, width, height) <= MAX_DECODED_BYTES,
            "{what}: the old formula has to fit under the ceiling for this to be a witness"
        );
        assert!(
            exact(pictures, width, height) > MAX_DECODED_BYTES,
            "{what}: the exact size has to be over the ceiling"
        );
        refuse(pictures, width, height, what);
    }
    // 1x1: one byte a picture by the old count, three by the picture.
    witness(178_956_971, 1, 1, "1x1, one picture past the exact ceiling");
    // 3x3: 13 bytes against 17.
    witness(31_580_642, 3, 3, "3x3, one picture past the exact ceiling");
    // 641x481: 462,481 bytes a picture against 463,043, a difference of 562 that
    // is enough to admit a stream that is over the ceiling. This is the size that
    // makes the defect a file rather than a curiosity.
    witness(1_160, 641, 481, "641x481, where the two counts disagree");
    // The boundaries at odd sizes, where the exact count is what decides.
    accept(1_159, 641, 481, "641x481");
    accept(172, 1_919, 1_080, "1080p with an odd width");
    refuse(173, 1_919, 1_080, "1080p with an odd width");
    println!(
        "decoded_size_guard: 4K 43/44, 1080p 172/173, 704x288 1765/1766, 1x1, 3x3 and 641x481 refused at the exact size, no decoder involved"
    );
}
