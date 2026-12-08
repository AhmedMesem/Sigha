//! The typed outcome says what the sentence said.
//!
//! Each case here is the exact string the branch printed before it was
//! converted, so a conversion that quietly drops a fact fails instead of
//! looking tidier.

use crate::{done_image, imgconv};

#[test]
fn a_plain_image_conversion_says_what_it_said_before() {
    let written = imgconv::Written {
        w: 1920,
        h: 1080,
        out_ext: "png".into(),
        pages_dropped: None,
        dropped: Vec::new(),
    };
    assert_eq!(
        done_image("a.jpg", "a.png", &written).line(),
        "a.jpg -> a.png  [1920x1080]"
    );
}

#[test]
fn a_multi_page_file_says_which_pages_it_left() {
    let written = imgconv::Written {
        w: 600,
        h: 800,
        out_ext: "png".into(),
        pages_dropped: Some(3),
        dropped: Vec::new(),
    };
    assert_eq!(
        done_image("t.tiff", "t.png", &written).line(),
        "t.tiff -> t.png  [600x800; first page only, the other 3 not converted]"
    );
}

#[test]
fn dropped_metadata_is_still_named_with_the_target_it_had_no_room_in() {
    let written = imgconv::Written {
        w: 10,
        h: 20,
        out_ext: "bmp".into(),
        pages_dropped: None,
        dropped: vec![imgconv::Dropped::Icc, imgconv::Dropped::Exif],
    };
    assert_eq!(
        done_image("x.png", "x.bmp", &written).line(),
        "x.png -> x.bmp  [10x20; the ICC profile was dropped: .bmp has nowhere to put one; \
         the EXIF block was dropped: .bmp has nowhere to put one]"
    );
}

#[test]
fn the_two_renderings_of_one_conversion_agree() {
    // `Written::line` is what the command line prints; `done_image(..).line()`
    // is what the window draws. They are the same sentence today, and the
    // second is the one that survives patch six.
    let cases = [
        ("png", 1920, 1080, None, vec![]),
        ("png", 600, 800, Some(3), vec![]),
        ("bmp", 10, 20, None, vec![imgconv::Dropped::Icc, imgconv::Dropped::ExifTooLarge]),
    ];
    for (ext, w, h, pages_dropped, dropped) in cases {
        let written = imgconv::Written { w, h, out_ext: ext.into(), pages_dropped, dropped };
        let printed = format!("a.jpg -> a.{ext}  [{}]", written.line());
        let drawn = done_image("a.jpg", &format!("a.{ext}"), &written).line();
        assert_eq!(printed, drawn);
    }
}
