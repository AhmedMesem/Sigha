use super::aac_bits::BitWriter;
use super::aac_cpe::{max_sfb_of, write_cpe, write_sce, Menus};
use super::aac_enc::adts_frame;
use super::aac_frame::SPECTRAL_FULL_SCALE;
use super::aac_search::{relative_error, Bands, FramePlan, CATASTROPHIC_ERROR, MAX_RELATIVE_ERROR};
use super::aac::SAMPLE_RATES;
use super::mdct;
use super::{AudioBuffer, BlockSamples, Source};
use crate::media::util::{err, Result};
use std::io::Write;

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub sample_rate: u32,
    
    pub channels: usize,
    
    pub bitrate: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub frames: usize,
    
    pub overruns: usize,
    
    pub refusals: usize,
    pub spectral_bits: u64,
    pub total_bits: u64,
    pub ms_bands: u64,
    pub band_slots: u64,
    
    pub over_guard: usize,
    
    pub worst_rel_err: f64,
}

impl Stats {
    
    pub fn overhead_bits(&self) -> u64 {
        self.total_bits.saturating_sub(self.spectral_bits)
    }

    pub fn overhead_per_frame(&self) -> f64 {
        if self.frames == 0 {
            return 0.0;
        }
        self.overhead_bits() as f64 / self.frames as f64
    }

    pub fn report(&self) -> String {
        format!(
            "{} frames, {:.0} bits each: {:.0} spectral, {:.0} overhead ({:.1}%); \
             distortion worst {:.2}%, {}/{} frames over the {:.0}% search guard (a guard, \
             not a quality claim); overruns {}, refusals {}",
            self.frames,
            self.total_per_frame(),
            self.spectral_bits as f64 / self.frames.max(1) as f64,
            self.overhead_per_frame(),
            100.0 * self.overhead_bits() as f64 / self.total_bits.max(1) as f64,
            100.0 * self.worst_rel_err,
            self.over_guard,
            self.frames,
            100.0 * MAX_RELATIVE_ERROR,
            self.overruns,
            self.refusals
        )
    }

    pub fn total_per_frame(&self) -> f64 {
        if self.frames == 0 {
            return 0.0;
        }
        self.total_bits as f64 / self.frames as f64
    }
}

pub struct Encoder {
    cfg: Config,
    bands: Bands,
    window: Vec<f32>,
    
    prev: Vec<f32>,
    cur: Vec<f32>,
    fill: usize,
    pub stats: Stats,
}

impl Encoder {
    pub fn new(cfg: Config) -> Result<Encoder> {
        let fs_index = SAMPLE_RATES
            .iter()
            .position(|&r| r == cfg.sample_rate)
            .ok_or_else(|| crate::media::util::MediaError(format!("aac: {} Hz is not an ADTS rate", cfg.sample_rate)))?;
        if cfg.channels != 1 && cfg.channels != 2 {
            return err(format!("aac: {} channels is not a configuration this encoder writes", cfg.channels));
        }
        if cfg.bitrate < 8000 {
            return err(format!("aac: {} bit/s is below anything a person would listen to", cfg.bitrate));
        }
        Ok(Encoder {
            cfg,

            bands: Bands::long(fs_index),
            window: mdct::sine_window(mdct::LONG_BLOCK),
            prev: vec![0.0; cfg.channels * 1024],
            cur: vec![0.0; cfg.channels * 1024],
            fill: 0,
            stats: Stats::default(),
        })
    }

    pub fn config(&self) -> Config {
        self.cfg
    }

    fn frame_budget(&self) -> usize {
        let frames_per_sec = self.cfg.sample_rate as f64 / 1024.0;
        (self.cfg.bitrate as f64 / frames_per_sec).round() as usize
    }

    pub fn push(&mut self, pcm: &[f32], out: &mut Vec<u8>) -> Result<()> {
        let ch = self.cfg.channels;
        for s in pcm.chunks_exact(ch) {
            for c in 0..ch {
                self.cur[c * 1024 + self.fill] = s[c];
            }
            self.fill += 1;
            if self.fill == 1024 {
                self.encode_block(out)?;
                self.prev.copy_from_slice(&self.cur);
                self.fill = 0;
            }
        }
        Ok(())
    }

    pub fn flush(&mut self, out: &mut Vec<u8>) -> Result<()> {
        if self.fill == 0 && self.stats.frames == 0 {
            return Ok(());
        }
        let ch = self.cfg.channels;
        
        if self.fill > 0 {
            for c in 0..ch {
                for i in self.fill..1024 {
                    self.cur[c * 1024 + i] = 0.0;
                }
            }
            self.fill = 1024;
            self.encode_block(out)?;
            self.prev.copy_from_slice(&self.cur);
        }
        
        for v in self.cur.iter_mut() {
            *v = 0.0;
        }
        self.fill = 1024;
        self.encode_block(out)?;
        self.prev.copy_from_slice(&self.cur);
        self.fill = 0;
        Ok(())
    }

    fn spectra(&self) -> [f32; 1024] {
        let mut block = vec![0f32; mdct::LONG_BLOCK];
        block[..1024].copy_from_slice(&self.prev[..1024]);
        block[1024..].copy_from_slice(&self.cur[..1024]);
        for i in 0..mdct::LONG_BLOCK {
            block[i] = block[i] * self.window[i] * SPECTRAL_FULL_SCALE;
        }
        let coef = mdct::mdct(&block);
        let mut spec = [0f32; 1024];
        spec.copy_from_slice(&coef);
        spec
    }

    fn encode_block(&mut self, out: &mut Vec<u8>) -> Result<()> {
        let ch = self.cfg.channels;
        let mut specs = [[0f32; 1024]; 2];
        if ch == 2 {
            
            let mut block = vec![0f32; mdct::LONG_BLOCK];
            for c in 0..2 {
                for i in 0..1024 {
                    block[i] = self.prev[c * 1024 + i];
                    block[1024 + i] = self.cur[c * 1024 + i];
                }
                for i in 0..mdct::LONG_BLOCK {
                    block[i] = block[i] * self.window[i] * SPECTRAL_FULL_SCALE;
                }
                let coef = mdct::mdct(&block);
                specs[c].copy_from_slice(&coef);
            }
        } else {
            specs[0] = self.spectra();
        }

        let mut ms = vec![false; self.bands.len()];
        if ch == 2 {
            let (l, r) = (specs[0], specs[1]);
            for b in 0..self.bands.len() {
                let (a, z) = (self.bands.edges[b] as usize, self.bands.edges[b + 1] as usize);
                let (mut el, mut er, mut em, mut es) = (0f64, 0f64, 0f64, 0f64);
                for i in a..z {
                    let (x, y) = (l[i] as f64, r[i] as f64);
                    el += x * x;
                    er += y * y;
                    em += 0.25 * (x + y) * (x + y);
                    es += 0.25 * (x - y) * (x - y);
                }
                if em + es < el + er {
                    ms[b] = true;
                    for i in a..z {
                        let (x, y) = (l[i], r[i]);
                        specs[0][i] = 0.5 * (x + y);
                        specs[1][i] = 0.5 * (x - y);
                    }
                    self.stats.ms_bands += 1;
                }
            }
            self.stats.band_slots += self.bands.len() as u64;
        }

        let target = self.frame_budget();
        let menus = match if ch == 2 {
            Menus::new(&specs[0], Some(&specs[1]), &self.bands)
        } else {
            Menus::new(&specs[0], None, &self.bands)
        } {
            Some(m) => m,
            None => {
                self.stats.refusals += 1;
                let frame = self.silent_frame()?;
                self.stats.total_bits += (frame.len() * 8) as u64;
                self.stats.frames += 1;
                out.extend_from_slice(&frame);
                return Ok(());
            }
        };

        let specs_ref: Vec<&[f32; 1024]> = if ch == 2 { vec![&specs[0], &specs[1]] } else { vec![&specs[0]] };
        
        let (mut lo, mut hi) = (0usize, target * 2);
        let mut best: Option<(Vec<u8>, usize, Vec<FramePlan>)> = None;
        for _ in 0..14 {
            if hi <= lo + 4 {
                break;
            }
            let mid = (lo + hi) / 2;
            let Some(plans) = menus.pick_any(&specs_ref, mid) else {
                hi = mid;
                continue;
            };
            let frame = self.build_frame(&plans, &ms, ch)?;
            let total = frame.len() * 8;
            if total <= target {
                let spectral: usize = plans.iter().map(|p| p.bits).sum();
                if best.as_ref().is_none_or(|(f, _, _)| f.len() < frame.len()) {
                    best = Some((frame, spectral, plans));
                }
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let (frame, spectral, plans) = match best {
            Some(v) => v,
            None => {
                
                self.stats.overruns += 1;
                let plans = menus.pick_any(&specs_ref, 64).ok_or_else(|| {
                    crate::media::util::MediaError("aac: no plan fits this frame at any budget".into())
                })?;
                let spectral: usize = plans.iter().map(|p| p.bits).sum();
                (self.build_frame(&plans, &ms, ch)?, spectral, plans)
            }
        };
        
        let mut rel = 0.0f64;
        for (c, plan) in plans.iter().enumerate() {
            rel = rel.max(relative_error(specs_ref[c], plan));
        }
        
        if !rel.is_finite() || rel > CATASTROPHIC_ERROR {
            return err(format!(
                "aac: frame {} leaves {:.1}% of the signal's energy as error, which cannot be a                  real frame at any bitrate (the search's guard is {:.0}%, the broken-frame bound is {:.0}%)",
                self.stats.frames,
                100.0 * rel,
                100.0 * MAX_RELATIVE_ERROR,
                100.0 * CATASTROPHIC_ERROR
            ));
        }
        if rel > MAX_RELATIVE_ERROR {
            self.stats.over_guard += 1;
        }
        self.stats.worst_rel_err = self.stats.worst_rel_err.max(rel);
        self.stats.frames += 1;
        self.stats.spectral_bits += spectral as u64;
        self.stats.total_bits += (frame.len() * 8) as u64;
        out.extend_from_slice(&frame);
        Ok(())
    }

    fn build_frame(&self, plans: &[FramePlan], ms: &[bool], ch: usize) -> Result<Vec<u8>> {
        let mut w = BitWriter::new();
        if ch == 2 {
            let max_sfb = max_sfb_of(&plans[0], &plans[1]);
            write_cpe(&mut w, &plans[0], &plans[1], ms, max_sfb)?;
        } else {
            write_sce(&mut w, &plans[0])?;
        }
        let payload = w.finish();
        adts_frame(&payload, 2, self.cfg.sample_rate, ch as u8)
    }

    fn silent_frame(&self) -> Result<Vec<u8>> {
        let zero = [0f32; 1024];
        let menus = Menus::new(&zero, None, &self.bands)
            .ok_or_else(|| crate::media::util::MediaError("aac: a silent frame has no plan".into()))?;
        let specs: Vec<&[f32; 1024]> = vec![&zero];
        let plans = menus
            .pick(&specs, 0)
            .ok_or_else(|| crate::media::util::MediaError("aac: a silent frame has no plan".into()))?;
        let mut w = BitWriter::new();
        write_sce(&mut w, &plans[0])?;
        let payload = w.finish();
        adts_frame(&payload, 2, self.cfg.sample_rate, self.cfg.channels as u8)
    }
}

#[derive(Clone, Debug)]
pub struct Encoded {
    pub adts: Vec<u8>,
    pub stats: Stats,
    pub sample_rate: u32,
    pub channels: usize,
    
    pub pcm_frames: usize,
}

impl Encoded {
    
    pub fn seconds(&self) -> f64 {
        self.pcm_frames as f64 / self.sample_rate.max(1) as f64
    }

    pub fn kbps(&self) -> f64 {
        self.adts.len() as f64 * 8.0 / self.seconds().max(1e-9) / 1000.0
    }
}

pub fn encode_buffer(a: &AudioBuffer, bitrate: u32) -> Result<Encoded> {
    let sample_rate = a.stream.sample_rate;
    let channels = a.stream.channels().max(1) as usize;
    let pcm = block_pcm(a)?;
    let mut enc = Encoder::new(Config { sample_rate, channels, bitrate })?;
    let mut adts = Vec::new();
    enc.push(&pcm, &mut adts)?;
    enc.flush(&mut adts)?;
    Ok(Encoded { adts, stats: enc.stats.clone(), sample_rate, channels, pcm_frames: pcm.len() / channels })
}

pub fn encode_source(src: &mut dyn Source, bitrate: u32, w: &mut dyn Write) -> Result<Stats> {
    let f = src.format();
    let sample_rate = f.sample_rate;
    let channels = f.channels().max(1) as usize;
    let mut enc = Encoder::new(Config { sample_rate, channels, bitrate })?;
    let mut ints: Vec<i32> = Vec::new();
    let mut pcm: Vec<f32> = Vec::new();
    let mut out: Vec<u8> = Vec::new();
    loop {
        let n = src.read_block(&mut ints, 8192)?;
        if n == 0 {
            break;
        }
        scale_into(&ints, f.source_bits, &mut pcm);
        out.clear();
        enc.push(&pcm, &mut out)?;
        w.write_all(&out).map_err(|e| crate::media::util::MediaError(format!("aac: {e}")))?;
    }
    out.clear();
    enc.flush(&mut out)?;
    w.write_all(&out).map_err(|e| crate::media::util::MediaError(format!("aac: {e}")))?;
    Ok(enc.stats.clone())
}

fn block_pcm(a: &AudioBuffer) -> Result<Vec<f32>> {
    match &a.samples {
        BlockSamples::Float(v) => Ok(v.clone()),
        BlockSamples::Int(v) => {
            let mut out = Vec::new();
            scale_into(v, a.stream.source_bits, &mut out);
            Ok(out)
        }
    }
}

fn scale_into(ints: &[i32], bits: u8, out: &mut Vec<f32>) {
    let shift = bits.saturating_sub(1).min(31) as u32;
    let scale = 1.0f32 / (1u32 << shift) as f32;
    out.clear();
    out.extend(ints.iter().map(|&v| v as f32 * scale));
}

#[cfg(test)]
mod flush_tests {
    use super::*;

    /// The stream carries one block of encoder delay, so the encoder has to
    /// write one block past the end of the input for the last input samples to
    /// be readable. Without that block the tail is silently dropped: the file
    /// plays, ends early, and nothing reports it.
    #[test]
    fn the_last_input_samples_survive_the_flush() {
        let n = 2_500usize;
        let mut pcm: Vec<f32> = (0..n).map(|i| ((i as f32) * 0.001).sin() * 0.3).collect();
        for s in pcm[n - 100..].iter_mut() {
            *s = 0.9;
        }
        let cfg = Config { sample_rate: 44100, channels: 1, bitrate: 128_000 };
        let mut enc = Encoder::new(cfg).expect("encoder");
        let mut out = Vec::new();
        enc.push(&pcm, &mut out).expect("push");
        enc.flush(&mut out).expect("flush");
        let decoded = crate::media::audio::aac_dec::decode_to_pcm16(&out).expect("decode our own stream");
        let got: Vec<f32> = decoded.samples.iter().map(|&s| s as f32 / 32768.0).collect();
        let delay = crate::media::audio::ENCODER_PRIMING as usize;
        assert!(got.len() >= delay + n, "decoded {} samples, need at least {}", got.len(), delay + n);
        let tail = &got[delay + n - 100..delay + n];
        let quietest = tail.iter().cloned().fold(f32::INFINITY, f32::min);
        assert!(quietest > 0.5, "the last 100 input samples did not come back: quietest {quietest}");
    }
}
