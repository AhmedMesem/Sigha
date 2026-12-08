





use crate::codecs::enc::mkv_write::{AudioTrack, MkvWriter, VideoTrack};
use crate::codecs::enc::mp4_write::{AudioSample, Sample};
use crate::codecs::media::util::{err, Result};


const VIDEO_CODECS: [&str; 3] = ["V_VP8", "V_VP9", "V_AV1"];

const AUDIO_CODECS: [&str; 2] = ["A_OPUS", "A_VORBIS"];



pub struct WebmWriter {
    inner: MkvWriter,
}

impl Default for WebmWriter {
    fn default() -> Self {
        WebmWriter::new()
    }
}

impl WebmWriter {
    pub fn new() -> WebmWriter {
        WebmWriter { inner: MkvWriter::with_doctype("webm") }
    }

    pub fn set_video(&mut self, spec: VideoTrack) -> Result<()> {
        if !VIDEO_CODECS.contains(&spec.codec_id.as_str()) {
            return err(format!(
                "webm_write: the WebM subset carries {}, and this track is {}; \
                 write Matroska for anything else",
                VIDEO_CODECS.join(", "), spec.codec_id));
        }
        self.inner.set_video(spec)
    }

    pub fn set_audio(&mut self, spec: AudioTrack) -> Result<()> {
        if !AUDIO_CODECS.contains(&spec.codec_id.as_str()) {
            return err(format!(
                "webm_write: the WebM subset carries {}, and this track is {}; \
                 write Matroska for anything else",
                AUDIO_CODECS.join(", "), spec.codec_id));
        }
        self.inner.set_audio(spec)
    }

    pub fn push(&mut self, s: Sample) -> Result<()> {
        self.inner.push(s)
    }

    pub fn push_audio(&mut self, s: AudioSample) -> Result<()> {
        self.inner.push_audio(s)
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn finish(&self) -> Result<Vec<u8>> {
        self.inner.finish()
    }
}

