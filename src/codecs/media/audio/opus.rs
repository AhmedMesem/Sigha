






use super::AudioBuffer;
use crate::codecs::media::util::{err, Result};

pub fn decode(_d: &[u8]) -> Result<AudioBuffer> {
    err("opus: this build reads the packet framing and has no CELT, SILK or hybrid layer, so it decodes no Opus stream")
}
