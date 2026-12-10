//! MPEG-1 Audio Layer II ("mp2").
//!
//! Layer II shares the polyphase synthesis filterbank with Layer III and
//! almost nothing else. Its subband samples are not Huffman coded: each one is
//! a fixed-width code whose width the bit allocation table names, scaled by a
//! scalefactor that is also in the bitstream, and three consecutive samples
//! share a single code whenever the step is coarse. There is no window
//! switching, no bit reservoir and no side information, so a frame decodes on
//! its own.
//!
//! The bitstream order is not the order the samples are played in: a frame
//! carries three parts of twelve samples per subband, and each part is written
//! as four groups of three, so the decoder reads a group of three samples for
//! every subband before it can run the filterbank for those three slots.
//!
//! What this build does not decode: MPEG-2 and MPEG-2.5 Layer II (the low
//! sample rate tables of ISO 13818-3). Such a file is refused by its version
//! rather than decoded against MPEG-1 tables that do not apply to it.

use super::mp3::Br;
use super::synth::Synth;
use super::AudioBuffer;
use crate::media::util::{err, Result};

/// The bitrates of MPEG-1 Layer II, in kbit/s, indexed by the header field.
const BITRATES: [u32; 15] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384];
const SAMPLE_RATES: [u32; 3] = [44100, 48000, 32000];

/// A quantizer as Table B.4 of ISO 11172-3 names it: the number of levels, the
/// width of a codeword, and whether three samples share one codeword.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Quant {
    levels: u32,
    bits: u32,
    grouped: bool,
}

const NONE: Quant = Quant { levels: 0, bits: 0, grouped: false };
const fn q(levels: u32, bits: u32, grouped: bool) -> Quant {
    Quant { levels, bits, grouped }
}

// The quantizers of Table B.4, named by the number of levels they offer. The
// three grouped ones put three samples in a single codeword.
const Q3: Quant = q(3, 5, true);
const Q5: Quant = q(5, 7, true);
const Q7: Quant = q(7, 3, false);
const Q9: Quant = q(9, 10, true);
const Q15: Quant = q(15, 4, false);
const Q31: Quant = q(31, 5, false);
const Q63: Quant = q(63, 6, false);
const Q127: Quant = q(127, 7, false);
const Q255: Quant = q(255, 8, false);
const Q511: Quant = q(511, 9, false);
const Q1023: Quant = q(1023, 10, false);
const Q2047: Quant = q(2047, 11, false);
const Q4095: Quant = q(4095, 12, false);
const Q8191: Quant = q(8191, 13, false);
const Q16383: Quant = q(16383, 14, false);
const Q32767: Quant = q(32767, 15, false);
const Q65535: Quant = q(65535, 16, false);

// The allocation tables, indexed by the value read from the bitstream. Each
// entry names the quantizer that value means in that subband: the same four
// bits name a different quantizer from one subband to the next, because the low
// subbands carry the energy and are given the finer steps while the high ones
// are offered only the coarse ones. Zero means the subband carries nothing.
//
// The tables differ at the top of the range too: in B.2c and B.2d the widest
// step offered in the two lowest subbands is 32767 levels, where B.2a and B.2b
// reach 65535.
//
// B.2a and B.2b subbands 0..2.
const ALLOC_A: [Quant; 16] = [
    NONE, Q3, Q7, Q15, Q31, Q63, Q127, Q255, Q511, Q1023, Q2047, Q4095, Q8191, Q16383, Q32767,
    Q65535,
];
// B.2a and B.2b subbands 3..10.
const ALLOC_B: [Quant; 16] = [
    NONE, Q3, Q5, Q7, Q9, Q15, Q31, Q63, Q127, Q255, Q511, Q1023, Q2047, Q4095, Q8191, Q65535,
];
// B.2a and B.2b subbands 11..22.
const ALLOC_C: [Quant; 8] = [NONE, Q3, Q5, Q7, Q9, Q15, Q31, Q65535];
// B.2a and B.2b subbands 23 and up.
const ALLOC_D: [Quant; 4] = [NONE, Q3, Q5, Q65535];
// B.2c and B.2d subbands 0..1.
const ALLOC_E: [Quant; 16] = [
    NONE, Q3, Q5, Q9, Q15, Q31, Q63, Q127, Q255, Q511, Q1023, Q2047, Q4095, Q8191, Q16383, Q32767,
];
// B.2c and B.2d subbands 2 and up.
const ALLOC_F: [Quant; 8] = [NONE, Q3, Q5, Q9, Q15, Q31, Q63, Q127];

/// Which of the four MPEG-1 allocation tables a frame uses.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Table {
    /// B.2a, 27 subbands.
    A,
    /// B.2b, 30 subbands.
    B,
    /// B.2c, 8 subbands.
    C,
    /// B.2d, 12 subbands.
    D,
}

impl Table {
    fn sblimit(self) -> usize {
        match self {
            Table::A => 27,
            Table::B => 30,
            Table::C => 8,
            Table::D => 12,
        }
    }

    /// The width of a subband's allocation field and the table it indexes.
    fn field(self, sb: usize) -> (u32, &'static [Quant]) {
        match self {
            Table::A | Table::B => {
                if sb < 3 {
                    (4, &ALLOC_A)
                } else if sb < 11 {
                    (4, &ALLOC_B)
                } else if sb < 23 {
                    (3, &ALLOC_C)
                } else {
                    (2, &ALLOC_D)
                }
            }
            Table::C | Table::D => {
                if sb < 2 {
                    (4, &ALLOC_E)
                } else {
                    (3, &ALLOC_F)
                }
            }
        }
    }
}

/// The table a frame uses, chosen from its bitrate per channel and its sample
/// rate. A low bitrate leaves fewer subbands coded at all, and at 48 kHz the
/// top subbands are dropped at every bitrate above that.
fn select_table(bitrate_kbps: u32, nch: usize, sr_idx: usize) -> Table {
    let per_channel = bitrate_kbps / nch as u32;
    if per_channel < 56 {
        if sr_idx == 2 { Table::D } else { Table::C }
    } else if per_channel >= 96 && sr_idx != 1 {
        Table::B
    } else {
        Table::A
    }
}

struct Hdr {
    sample_rate: u32,
    nch: usize,
    bound: usize,
    frame_len: usize,
    crc: bool,
    table: Table,
}

fn parse_hdr(d: &[u8]) -> Option<Hdr> {
    if d.len() < 4 || d[0] != 0xFF || d[1] & 0xE0 != 0xE0 {
        return None;
    }
    // Only the MPEG-1 tables are here: MPEG-2 and MPEG-2.5 Layer II state a
    // different bitrate table and different allocation tables.
    if (d[1] >> 3) & 3 != 3 || (d[1] >> 1) & 3 != 2 {
        return None;
    }
    let crc = d[1] & 1 == 0;
    let br_idx = (d[2] >> 4) as usize;
    let sr_idx = ((d[2] >> 2) & 3) as usize;
    let pad = ((d[2] >> 1) & 1) as usize;
    if br_idx == 0 || br_idx == 15 || sr_idx == 3 {
        return None;
    }
    let mode = d[3] >> 6;
    let mode_ext = (d[3] >> 4) & 3;
    let nch = if mode == 3 { 1 } else { 2 };
    let sample_rate = SAMPLE_RATES[sr_idx];
    let bitrate = BITRATES[br_idx] * 1000;
    let frame_len = 144 * bitrate as usize / sample_rate as usize + pad;
    let table = select_table(BITRATES[br_idx], nch, sr_idx);
    let sblimit = table.sblimit();
    // In joint stereo the two channels are coded separately only below a bound
    // the header states; above it one coded sample serves both channels, each
    // with its own scalefactor.
    let bound = if mode == 1 { ((mode_ext as usize + 1) * 4).min(sblimit) } else { sblimit };
    Some(Hdr { sample_rate, nch, bound, frame_len, crc, table })
}

/// The scalefactor multiplier of an index: 2^((3 - index) / 3), so index 3 is
/// 1.0 and each step is 2 dB.
fn scale_table() -> Vec<f32> {
    (0..64).map(|i| (2f64).powf((3.0 - i as f64) / 3.0) as f32).collect()
}

struct Dec {
    syn: Synth,
    sf_mult: Vec<f32>,
}

impl Dec {
    fn new() -> Dec {
        Dec { syn: Synth::new(), sf_mult: scale_table() }
    }

    fn frame(&mut self, h: &Hdr, fd: &[u8], out: &mut Vec<f32>) -> Result<()> {
        let hdr_len = 4 + if h.crc { 2 } else { 0 };
        if fd.len() < hdr_len {
            return err("mp2: short frame");
        }
        let sblimit = h.table.sblimit();
        let nch = h.nch;
        let mut r = Br::new(&fd[hdr_len..]);

        // The allocation is per channel below the joint stereo bound and one
        // field for both channels above it.
        let mut alloc = [[NONE; 32]; 2];
        for sb in 0..h.bound {
            let (bits, row) = h.table.field(sb);
            for slot in alloc[..nch].iter_mut() {
                slot[sb] = row[r.read(bits) as usize];
            }
        }
        for sb in h.bound..sblimit {
            let (bits, row) = h.table.field(sb);
            let a = row[r.read(bits) as usize];
            alloc[0][sb] = a;
            alloc[1][sb] = a;
        }

        // How many scalefactors each subband sends, and for which parts.
        let mut scfsi = [[0u8; 32]; 2];
        for sb in 0..sblimit {
            for ch in 0..nch {
                if alloc[ch][sb].levels != 0 {
                    scfsi[ch][sb] = r.read(2) as u8;
                }
            }
        }

        let mut sf = [[[0f32; 3]; 32]; 2];
        for sb in 0..sblimit {
            for ch in 0..nch {
                if alloc[ch][sb].levels == 0 {
                    continue;
                }
                let idx = |v: u32| -> f32 { self.sf_mult[(v & 63) as usize] };
                let (a, b, c) = match scfsi[ch][sb] {
                    1 => {
                        let a = idx(r.read(6));
                        let b = idx(r.read(6));
                        (a, a, b)
                    }
                    2 => {
                        let a = idx(r.read(6));
                        (a, a, a)
                    }
                    3 => {
                        let a = idx(r.read(6));
                        let b = idx(r.read(6));
                        (a, b, b)
                    }
                    _ => (idx(r.read(6)), idx(r.read(6)), idx(r.read(6))),
                };
                sf[ch][sb] = [a, b, c];
            }
        }

        let mut pcm = [[0f32; 1152]; 2];
        for part in 0..3 {
            for gr in 0..4 {
                let mut sbs = [[0f32; 32 * 3]; 2];
                for sb in 0..sblimit {
                    let mut code = [[0i32; 3]; 2];
                    if sb >= h.bound {
                        // Above the bound one code serves both channels, each
                        // scaled by its own scalefactor.
                        let q = alloc[0][sb];
                        if q.levels == 0 {
                            continue;
                        }
                        read_codes(&mut r, q, &mut code[0]);
                        for ch in 0..nch {
                            for m in 0..3 {
                                sbs[ch][sb * 3 + m] = dequant(q, code[0][m], sf[ch][sb][part]);
                            }
                        }
                    } else {
                        // Below it each channel has its own allocation, and a
                        // subband one channel leaves empty is simply silent
                        // there: it is not a code, and it is not read.
                        for ch in 0..nch {
                            let q = alloc[ch][sb];
                            if q.levels == 0 {
                                continue;
                            }
                            read_codes(&mut r, q, &mut code[ch]);
                            for m in 0..3 {
                                sbs[ch][sb * 3 + m] = dequant(q, code[ch][m], sf[ch][sb][part]);
                            }
                        }
                    }
                }
                // Three slots of the filterbank, one per sample of the group.
                let base = (part * 12 + gr * 3) * 32;
                for ch in 0..nch {
                    self.syn.run(ch, &sbs[ch], 3, &mut pcm[ch][base..base + 96]);
                }
            }
        }

        let base = out.len();
        out.resize(base + 1152 * nch, 0.0);
        let dst = &mut out[base..];
        if nch == 2 {
            for (i, (a, b)) in pcm[0].iter().zip(pcm[1].iter()).enumerate() {
                dst[i * 2] = *a;
                dst[i * 2 + 1] = *b;
            }
        } else {
            dst.copy_from_slice(&pcm[0]);
        }
        Ok(())
    }
}

/// Read the three codes of one group, which are packed into a single codeword
/// when the quantizer groups them.
fn read_codes(r: &mut Br, q: Quant, code: &mut [i32; 3]) {
    if q.grouped {
        let mut v = r.read(q.bits);
        for slot in code.iter_mut() {
            *slot = (v % q.levels) as i32;
            v /= q.levels;
        }
    } else {
        for slot in code.iter_mut() {
            *slot = r.read(q.bits) as i32;
        }
    }
}

/// One code turned into a subband sample: the code is centred, spread over the
/// quantizer's range and scaled. `levels` is the number of steps the code can
/// name, so a direct code spans `levels` steps of `2 / levels` and a grouped
/// code spans the same range with three codes in one codeword.
fn dequant(q: Quant, code: i32, scale: f32) -> f32 {
    let half = (q.levels as i32 - 1) / 2;
    let span = q.levels as f32;
    (code - half) as f32 * (2.0 / span) * scale
}

pub struct Mp2Decoded {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
    pub frames: usize,
}

/// Refuse a file whose frames are not MPEG-1 before any of it is decoded: the
/// bitrate and allocation tables of MPEG-2 and MPEG-2.5 are not the ones here,
/// and a frame read against the wrong table is a plausible looking file made of
/// the wrong numbers.
fn refuse_other_versions(d: &[u8]) -> Result<()> {
    for i in 0..d.len().saturating_sub(1) {
        if d[i] != 0xFF || d[i + 1] & 0xE0 != 0xE0 {
            continue;
        }
        let name = match (d[i + 1] >> 3) & 3 {
            2 => "MPEG-2",
            0 => "MPEG-2.5",
            _ => return Ok(()),
        };
        return err(format!(
            "mp2: this file's frames are {name} audio Layer II, and this build decodes MPEG-1 \
             Layer II; nothing was written"
        ));
    }
    Ok(())
}

pub fn decode_f32(d: &[u8]) -> Result<Mp2Decoded> {
    refuse_other_versions(d)?;
    let mut dec = Dec::new();
    let mut out: Vec<f32> = Vec::new();
    let (mut sr, mut nch) = (0u32, 0usize);
    let mut frames = 0usize;
    let mut format_changes = 0usize;
    let mut pos = 0usize;
    while pos + 4 <= d.len() {
        let h = match parse_hdr(&d[pos..]) {
            Some(h) => h,
            None => {
                pos += 1;
                continue;
            }
        };
        if pos + h.frame_len > d.len() {
            break;
        }
        if sr == 0 {
            sr = h.sample_rate;
            nch = h.nch;
        }
        if h.sample_rate != sr || h.nch != nch {
            format_changes += 1;
            pos += h.frame_len;
            continue;
        }
        dec.frame(&h, &d[pos..pos + h.frame_len], &mut out)?;
        frames += 1;
        pos += h.frame_len;
    }
    if nch == 0 {
        return err("mp2: no frames found");
    }
    if format_changes > 0 {
        return err(format!(
            "mp2: {format_changes} frame(s) in this file state a different sample rate or channel count from the {sr} Hz and {nch} channel(s) the file starts with; this build decodes one format per file, so the audio from that point would be missing and nothing is written"
        ));
    }
    Ok(Mp2Decoded { sample_rate: sr, channels: nch as u16, samples: out, frames })
}

pub fn decode(d: &[u8]) -> Result<AudioBuffer> {
    let m = decode_f32(d)?;
    let s: Vec<i32> = m
        .samples
        .iter()
        .map(|&x| {
            let v = (x * 32768.0).round_ties_even();
            v.clamp(-32768.0, 32767.0) as i32
        })
        .collect();
    super::int_block(m.sample_rate, m.channels, 16, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every frame header after the first `after` frames is rewritten to declare
    /// two channels instead of one. The frame length is set by the bitrate and
    /// the sample rate, not by the channel count, so the walk stays aligned and
    /// only the format the header states moves.
    fn with_a_channel_change(mut d: Vec<u8>, after: usize) -> Vec<u8> {
        let mut pos = 0usize;
        let mut n = 0usize;
        while pos + 4 <= d.len() {
            let h = match parse_hdr(&d[pos..]) {
                Some(h) => h,
                None => {
                    pos += 1;
                    continue;
                }
            };
            if pos + h.frame_len > d.len() {
                break;
            }
            n += 1;
            if n > after {
                d[pos + 3] &= 0x3F;
            }
            pos += h.frame_len;
        }
        d
    }

    /// The same rule as the mp3 decoder's: a file that changes format part-way
    /// is refused with a sentence, not decoded as the part before the change and
    /// presented as the whole file.
    #[test]
    fn a_file_that_changes_format_mid_way_is_refused_not_halved() {
        let frames = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/audio/reference.mp2"
        ))
        .expect("the fixture is in the tree");
        let whole = decode_f32(&frames).expect("the unpatched frames decode");
        assert!(whole.frames > 11, "the fixture is longer than the part this test leaves alone");
        let mixed = with_a_channel_change(frames, 10);
        let e = match decode_f32(&mixed) {
            Ok(m) => panic!(
                "a file that changes format mid-way decoded as if it did not: {} frames out of the {} the whole file has",
                m.frames, whole.frames
            ),
            Err(e) => e,
        };
        assert!(
            e.0.contains("state a different sample rate or channel count"),
            "the refusal says what it met, not just that something failed: {}",
            e.0
        );
    }

    #[test]
    fn a_frame_header_states_its_rate_length_and_table() {
        // 0xFF 0xFD is MPEG-1 Layer II without a CRC; 0x40 is 64 kbit/s at
        // 44.1 kHz with no padding; 0x04 is plain stereo.
        let h = parse_hdr(&[0xFF, 0xFD, 0x40, 0x04]).expect("a Layer II header");
        assert_eq!(h.sample_rate, 44100);
        assert_eq!(h.nch, 2);
        assert_eq!(h.frame_len, 208);
        assert!(!h.crc);
        // 32 kbit/s a channel is the low rate table, and plain stereo codes
        // every subband of it for both channels.
        assert_eq!(h.table, Table::C);
        assert_eq!(h.bound, 8);
    }

    #[test]
    fn a_header_of_another_layer_or_version_is_not_a_layer_two_frame() {
        // Layer III, Layer I, MPEG-2 and the reserved version.
        assert!(parse_hdr(&[0xFF, 0xFB, 0x40, 0x04]).is_none(), "Layer III");
        assert!(parse_hdr(&[0xFF, 0xFF, 0x40, 0x04]).is_none(), "Layer I");
        assert!(parse_hdr(&[0xFF, 0xF5, 0x40, 0x04]).is_none(), "MPEG-2");
        assert!(parse_hdr(&[0xFF, 0xED, 0x40, 0x04]).is_none(), "the reserved version");
    }

    #[test]
    fn the_table_follows_the_bitrate_per_channel_and_the_sample_rate() {
        // A low bitrate leaves only a few subbands coded, and at 48 kHz the top
        // subbands are dropped at every bitrate above that.
        assert_eq!(select_table(64, 2, 0), Table::C);
        assert_eq!(select_table(64, 2, 1), Table::C);
        assert_eq!(select_table(64, 2, 2), Table::D);
        assert_eq!(select_table(128, 2, 0), Table::A);
        assert_eq!(select_table(256, 2, 1), Table::A);
        assert_eq!(select_table(256, 2, 0), Table::B);
        assert_eq!(select_table(256, 2, 2), Table::B);
        assert_eq!(select_table(192, 1, 1), Table::A);
    }

    #[test]
    fn the_same_allocation_bits_name_a_different_quantizer_in_each_subband() {
        // Four bits, and what value 15 means in each band of table B.2b.
        let (bits, row) = Table::B.field(0);
        assert_eq!((bits, row[15].levels), (4, 65535));
        let (bits, row) = Table::B.field(3);
        assert_eq!((bits, row[15].levels), (4, 65535));
        let (bits, row) = Table::B.field(11);
        assert_eq!((bits, row[7].levels), (3, 65535));
        let (bits, row) = Table::B.field(23);
        assert_eq!((bits, row[3].levels), (2, 65535));
        // And that the coarsest steps are only offered in the low bands.
        let (_, row) = Table::B.field(0);
        assert!(row[1].grouped, "three levels are grouped in the first bands");
        assert_eq!(row[1].levels, 3);
    }

    #[test]
    fn three_samples_in_one_codeword_come_out_least_significant_first() {
        // 680 of 10 bits is 5 + 9 * 3 + 81 * 8, so the three nine level codes
        // it carries are 5, 3 and 8 in that order.
        let mut r = Br::new(&[0xAA, 0x00]);
        let mut code = [0i32; 3];
        read_codes(&mut r, Q9, &mut code);
        assert_eq!(code, [5, 3, 8]);
        // A direct quantizer spends one codeword per sample.
        let mut r = Br::new(&[0b0000_1010, 0b1000_0000]);
        let mut code = [0i32; 3];
        read_codes(&mut r, Q7, &mut code);
        assert_eq!(code, [0b000, 0b010, 0b101]);
    }

    #[test]
    fn a_code_is_centred_and_spans_the_scalefactor() {
        let scale = 0.5;
        // Three levels, so the codes are the three steps and the outermost
        // reach two thirds of the scalefactor.
        assert_eq!(dequant(Q3, 1, scale), 0.0);
        assert!((dequant(Q3, 0, scale) - -1.0 / 3.0).abs() < 1e-6);
        assert!((dequant(Q3, 2, scale) - 1.0 / 3.0).abs() < 1e-6);
        // A direct code is centred on zero too: the middle of 7 is 3.
        assert_eq!(dequant(Q7, 3, scale), 0.0);
        assert!(dequant(Q7, 0, scale) < 0.0 && dequant(Q7, 6, scale) > 0.0);
        // An empty subband has no quantizer, and nothing to scale.
        assert_eq!(NONE.levels, 0);
    }

    #[test]
    fn a_file_of_another_version_is_refused_by_what_it_states() {
        assert!(refuse_other_versions(&[0xFF, 0xFD, 0x40, 0x04]).is_ok(), "MPEG-1");
        let e = refuse_other_versions(&[0xFF, 0xF5, 0x40, 0x04]).expect_err("MPEG-2");
        let m = e.to_string();
        assert!(m.contains("MPEG-2"), "{m}");
        assert!(m.contains("nothing was written"), "{m}");
    }
}
