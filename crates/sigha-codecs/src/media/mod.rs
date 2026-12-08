pub mod audio;
pub mod container;
pub mod image;
pub mod util;
pub mod video;

/// The decoders that exist in this program, by the names a manifest uses.
///
/// Read at run time by the fetch layer's selection rule, so that the day a
/// decoder lands the selection widens and the sentence it prints stays true.
/// A name appears here only when a decoder for it is in this module: a codec
/// listed optimistically would be chosen and then fail to open.
pub struct Decoders {
    pub video: &'static [&'static str],
    pub audio: &'static [&'static str],
}

pub fn decoders() -> Decoders {
    Decoders {
        video: &["h264", "mpeg4"],
        audio: &["aac", "mp3", "opus", "vorbis", "flac", "pcm"],
    }
}
