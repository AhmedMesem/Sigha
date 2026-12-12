use sigha_base::refusal::{Refusal, RefusalKind, Res};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleFormat {
    U8,
    I16,
    I24,
    I32,
    F32,
}

impl SampleFormat {
    
    pub fn bits(self) -> u16 {
        match self {
            SampleFormat::U8 => 8,
            SampleFormat::I16 => 16,
            SampleFormat::I24 => 24,
            SampleFormat::I32 => 32,
            SampleFormat::F32 => 32,
        }
    }

    pub fn is_float(self) -> bool {
        matches!(self, SampleFormat::F32)
    }

    pub fn int_max(self) -> Option<i32> {
        match self {
            SampleFormat::U8 => Some(0x7F),
            SampleFormat::I16 => Some(0x7FFF),
            SampleFormat::I24 => Some(0x7F_FFFF),
            SampleFormat::I32 => Some(i32::MAX),
            SampleFormat::F32 => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelLayout {
    channels: u16,
    mask: Option<u64>,
}

impl ChannelLayout {
    pub fn mono() -> Self {
        ChannelLayout { channels: 1, mask: Some(0x4) } 
    }

    pub fn stereo() -> Self {
        ChannelLayout { channels: 2, mask: Some(0x3) } 
    }

    pub fn discrete(channels: u16) -> Res<Self> {
        if channels == 0 {
            return Err(Refusal::new(RefusalKind::Failed, "audio: a layout with no channels is not a layout"));
        }
        Ok(ChannelLayout { channels, mask: None })
    }

    pub fn with_mask(channels: u16, mask: u64) -> Res<Self> {
        if channels == 0 {
            return Err(Refusal::new(RefusalKind::Failed, "audio: a layout with no channels is not a layout"));
        }
        if mask.count_ones() as u16 != channels {
            return Err(Refusal::new(RefusalKind::Failed, format!(
                "audio: a layout of {channels} channels cannot carry mask {mask:#x}, which names {} speakers",
                mask.count_ones()
            )));
        }
        Ok(ChannelLayout { channels, mask: Some(mask) })
    }

    pub fn channels(self) -> u16 {
        self.channels
    }

    pub fn mask(self) -> Option<u64> {
        self.mask
    }

    pub fn is_mono(self) -> bool {
        self.channels == 1
    }

    pub fn is_stereo(self) -> bool {
        self.channels == 2
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamAudio {
    pub format: SampleFormat,
    pub layout: ChannelLayout,
    pub sample_rate: u32,
    
    pub source_bits: u8,
    pub total_frames: Option<u64>,
}

impl StreamAudio {
    pub fn new(format: SampleFormat, layout: ChannelLayout, sample_rate: u32) -> Res<Self> {
        if sample_rate == 0 {
            return Err(Refusal::new(RefusalKind::Failed, "audio: a sample rate of 0 is not a stream"));
        }
        Ok(StreamAudio { format, layout, sample_rate, source_bits: format.bits() as u8, total_frames: None })
    }

    pub fn with_source_bits(mut self, bits: u8) -> Self {
        self.source_bits = bits;
        self
    }

    pub fn with_total_frames(mut self, frames: u64) -> Self {
        self.total_frames = Some(frames);
        self
    }

    pub fn channels(&self) -> u16 {
        self.layout.channels()
    }

    pub fn frame_bytes(&self) -> usize {
        self.layout.channels() as usize * (self.format.bits() as usize / 8).max(1)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum BlockSamples {
    
    Int(Vec<i32>),
    
    Float(Vec<f32>),
}

impl BlockSamples {
    pub fn len(&self) -> usize {
        match self {
            BlockSamples::Int(v) => v.len(),
            BlockSamples::Float(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear(&mut self) {
        match self {
            BlockSamples::Int(v) => v.clear(),
            BlockSamples::Float(v) => v.clear(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioBlock {
    pub stream: StreamAudio,
    pub samples: BlockSamples,
}

impl AudioBlock {
    
    pub fn empty(stream: StreamAudio) -> Self {
        let samples = if stream.format.is_float() {
            BlockSamples::Float(Vec::new())
        } else {
            BlockSamples::Int(Vec::new())
        };
        AudioBlock { stream, samples }
    }

    pub fn from_int(stream: StreamAudio, samples: Vec<i32>) -> Res<Self> {
        if stream.format.is_float() {
            return Err(Refusal::new(RefusalKind::Failed, "audio: an integer block cannot carry an F32 stream"));
        }
        Ok(AudioBlock { stream, samples: BlockSamples::Int(samples) })
    }

    pub fn from_float(stream: StreamAudio, samples: Vec<f32>) -> Res<Self> {
        if !stream.format.is_float() {
            return Err(Refusal::new(RefusalKind::Failed, "audio: a float block cannot carry an integer stream"));
        }
        Ok(AudioBlock { stream, samples: BlockSamples::Float(samples) })
    }

    pub fn frames(&self) -> usize {
        let ch = self.stream.channels().max(1) as usize;
        self.samples.len() / ch
    }

    pub fn check(&self) -> Res<()> {
        let ch = self.stream.channels() as usize;
        if ch == 0 {
            return Err(Refusal::new(RefusalKind::Failed, "audio: a block with no channels is not a block"));
        }
        if !self.samples.len().is_multiple_of(ch) {
            return Err(Refusal::new(RefusalKind::Failed, format!(
                "audio: {} samples is not a whole number of {ch}-channel frames",
                self.samples.len()
            )));
        }
        if self.stream.format.is_float() != matches!(self.samples, BlockSamples::Float(_)) {
            return Err(Refusal::new(RefusalKind::Failed, "audio: the block's samples do not match its sample format"));
        }
        Ok(())
    }

    /// No caller in the tree: measured 2026-12-11, no mention outside this
    /// file. Its `limits.txt` row already says `untestable`; this says it is
    /// also unused, so the clamp it guards is not a guard anyone relies on.
    pub fn samples_left_i32(&self) -> Vec<i32> {
        let bits = self.stream.source_bits as u32;
        match &self.samples {
            BlockSamples::Int(v) if bits >= 32 => v.clone(),
            BlockSamples::Int(v) => {
                let sh = 32 - bits;
                v.iter().map(|&s| ((s as i64) << sh) as i32).collect()
            }
            BlockSamples::Float(v) => {
                let max = (1i64 << 31) as f32;
                v.iter()
                    .map(|&s| {
                        let scaled = s * max;
                        if scaled >= max { i32::MAX } else if scaled <= -max { i32::MIN } else { scaled as i32 }
                    })
                    .collect()
            }
        }
    }
}
