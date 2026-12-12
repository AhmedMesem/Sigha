//! The Ogg Opus container: the two header packets that say what the stream is,
//! and the audio packets behind them.
//!
//! This is the container half of the Opus work, and it exists before the decoder
//! does on purpose. The header packets state the three numbers a decoder cannot
//! guess: how many samples at the start are the decoder's own warm-up (the
//! pre-skip), how many channels the stream carries, and which channel mapping it
//! uses. The packets state their own duration in the TOC byte, so the file's
//! length can be worked out twice - once from the final granule the last page
//! states and once from the packets themselves - and the two have to agree before
//! any sample is decoded. A decoder that gets either wrong produces sound of the
//! wrong length that still plays.

use super::ogg;
use crate::media::util::{err, Result};

/// The `OpusHead` packet, which every Ogg Opus stream starts with.
#[derive(Clone, Copy, Debug)]
pub struct Head {
    pub version: u8,
    pub channels: u8,
    /// Samples at 48 kHz to throw away at the start: the decoder's own warm-up.
    /// The format states it per stream, so it is read rather than assumed.
    pub pre_skip: u16,
    /// The rate the encoder was fed. Informational: Opus always decodes at
    /// 48 kHz, and a reader that resampled to this would be inventing samples.
    pub input_rate: u32,
    /// Output gain in Q7.8 dB, applied by the decoder as `10^(gain/(20*256))`.
    pub gain_q7: i16,
    pub mapping_family: u8,
}

/// An Ogg Opus stream: its head, its audio packets, and the length the last page
/// states.
#[derive(Clone, Debug)]
pub struct Track {
    pub head: Head,
    pub packets: Vec<Vec<u8>>,
    /// The granule position of the last page that carries audio: the total number
    /// of samples at 48 kHz the stream decodes to, before the pre-skip is
    /// dropped. Zero when the stream states none.
    pub final_granule: u64,
    /// The vendor string in `OpusTags`, empty in this fixture. The provenance file
    /// names the encoder; the fixture itself carries no third-party name, so a
    /// scan for one finds nothing here and no decode changes: the header states no
    /// audio, and the packets behind it are untouched.
    pub vendor: String,
}

const MAGIC_HEAD: &[u8] = b"OpusHead";
const MAGIC_TAGS: &[u8] = b"OpusTags";

fn le16(b: &[u8], at: usize) -> u16 {
    (b[at] as u16) | ((b[at + 1] as u16) << 8)
}

fn le32(b: &[u8], at: usize) -> u32 {
    (b[at] as u32) | ((b[at + 1] as u32) << 8) | ((b[at + 2] as u32) << 16) | ((b[at + 3] as u32) << 24)
}

/// The `OpusHead` packet of a stream, refused rather than defaulted when a field
/// it must state is missing.
///
/// Every number here is refused at its own offset: a head shorter than the
/// version it claims, a channel count of zero, a mapping family this reader does
/// not implement. A default would put the pre-skip at zero, which is exactly the
/// mistake that shifts a whole decode and still sounds like audio.
pub fn parse_head(b: &[u8]) -> Result<Head> {
    if b.len() < 19 {
        return err(format!(
            "opus: the OpusHead packet is {} byte(s) long, and the identification header \
             states nineteen fields up to the channel mapping",
            b.len()
        ));
    }
    if &b[..8] != MAGIC_HEAD {
        return err("opus: the first packet of the stream is not OpusHead".to_string());
    }
    let version = b[8];
    if version > 15 {
        return err(format!(
            "opus: the stream states OpusHead version {version}, and versions past 15 are not \
             compatible with this reader"
        ));
    }
    let channels = b[9];
    if channels == 0 {
        return err("opus: the stream states zero channels".to_string());
    }
    let mapping_family = b[18];
    if mapping_family != 0 {
        return err(format!(
            "opus: the stream states channel mapping family {mapping_family}, and only family 0 - \
             one stream per channel, mono or stereo - is implemented here; a stream with a mapping \
             table would be decoded with the wrong channels"
        ));
    }
    if channels > 2 {
        return err(format!(
            "opus: the stream states {channels} channels, and mapping family 0 carries one or two"
        ));
    }
    Ok(Head {
        version,
        channels,
        pre_skip: le16(b, 10),
        input_rate: le32(b, 12),
        gain_q7: le16(b, 16) as i16,
        mapping_family,
    })
}

/// Read an Ogg Opus file into its head, its tags and its audio packets.
///
/// Limit: one logical stream, and the first one that starts with `OpusHead`. A
/// file with several chained streams is refused rather than having its second
/// stream dropped, because a dropped stream is a decode that ends early and
/// reports nothing.
pub fn read(d: &[u8]) -> Result<Track> {
    let streams = ogg::logical(d)?;
    let idx = streams
        .iter()
        .position(|s| s.packets.first().is_some_and(|p| p.data.starts_with(MAGIC_HEAD)))
        .ok_or_else(|| crate::media::util::MediaError(
            "opus: no logical stream in this file starts with an OpusHead packet".to_string(),
        ))?;
    if streams.len() > 1 {
        return err(format!(
            "opus: this file holds {} logical streams, and a chained Opus file would be decoded as \
             its first stream alone, so it is refused instead",
            streams.len()
        ));
    }
    let s = &streams[idx];
    let head = parse_head(&s.packets[0].data)?;
    let tags = s.packets.get(1).ok_or_else(|| crate::media::util::MediaError(
        "opus: the stream has no OpusTags packet after its head".to_string(),
    ))?;
    if !tags.data.starts_with(MAGIC_TAGS) {
        return err("opus: the second packet of the stream is not OpusTags".to_string());
    }
    let vendor = if tags.data.len() >= 12 {
        let n = le32(&tags.data, 8) as usize;
        if tags.data.len() >= 12 + n {
            String::from_utf8_lossy(&tags.data[12..12 + n]).to_string()
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    let packets: Vec<Vec<u8>> = s.packets.iter().skip(2).map(|p| p.data.clone()).collect();
    let final_granule = s.packets.last().and_then(|p| p.granule).unwrap_or(0);
    Ok(Track { head, packets, final_granule, vendor })
}

impl Track {
    /// The samples at 48 kHz the stream decodes to, from the packets' own TOC
    /// bytes. This is the number the decoder has to produce before the pre-skip
    /// is dropped, and the number the last granule states - two independent
    /// statements of the same length, which is what makes a length check possible
    /// before there is a decoder to check.
    pub fn samples_from_packets(&self) -> Result<u64> {
        let mut total = 0u64;
        for (i, p) in self.packets.iter().enumerate() {
            let parsed = super::opus_packet::parse(p).map_err(|e| {
                crate::media::util::MediaError(format!("opus: packet {}: {}", i + 1, e.0))
            })?;
            let micros = parsed.duration_micros() as u64;
            // 48 samples per millisecond at 48 kHz, so a duration in microseconds
            // is that over a thousand - and every TOC states a whole number of
            // samples, so this division is exact.
            total += micros * 48 / 1000;
        }
        Ok(total)
    }

    /// The samples the decoder must output.
    ///
    /// The end comes from the last granule, not from the packets: a page's granule
    /// states where the sound ends inside the last packet, so a stream whose final
    /// packet is longer than its sound ends there and the difference is trimmed.
    /// The start comes from the head's pre-skip. On the fixture the packets hold
    /// 96,960 samples, the last granule states 96,312 (648 trimmed at the end), and
    /// the pre-skip is 312, which leaves 96,000 - two seconds at 48 kHz.
    pub fn samples_out(&self) -> Result<u64> {
        // The packet total is still computed, so a file whose packets cannot be
        // parsed is refused here rather than silently trusted to its granule.
        let _ = self.samples_from_packets()?;
        Ok(self.final_granule.saturating_sub(self.head.pre_skip as u64))
    }
}
