//! The polyphase synthesis filterbank.
//!
//! Both MPEG audio layers end in the same filterbank: 32 subband samples, one
//! per subband, become 32 output samples per slot, and 36 slots make a frame.
//! What differs between the layers is only what produces the subband samples -
//! Layer III runs an IMDCT and a window over them, Layer II reads them off the
//! bitstream directly - so the filterbank lives here and both layers call it.

use super::mp3_tables::SYNTH_DTBL;

pub(super) struct Synth {
    v: Vec<f32>,
    vrot: [usize; 2],
    nmat: Vec<f32>,
    pmap: [(u8, f32); 64],
}

impl Synth {
    pub(super) fn new() -> Synth {
        let pi = std::f64::consts::PI;
        let mut nmat = vec![0f32; 32 * 32];
        for m in 0..32 {
            for k in 0..32 {
                nmat[m * 32 + k] = ((m * (2 * k + 1)) as f64 * pi / 64.0).cos() as f32;
            }
        }
        Synth { v: vec![0.0; 2 * 1024], vrot: [0, 0], nmat, pmap: build_pmap() }
    }

    /// Run `slots` slots of the filterbank for channel `c`.
    ///
    /// `sbs` holds the subband samples as `sbs[subband * slots + slot]`, and
    /// `pcm[t * 32 + j]` receives output sample `j` of slot `t`. The filterbank
    /// carries state between slots and between calls, per channel, so the same
    /// `Synth` must see every slot of a stream in order.
    pub(super) fn run(&mut self, c: usize, sbs: &[f32], slots: usize, pcm: &mut [f32]) {
        let mut rot = self.vrot[c];
        let vb = &mut self.v[c * 1024..c * 1024 + 1024];
        let mut xt = [0f32; 32];
        for t in 0..slots {
            // The 32 subband samples of this slot are rotated into the history
            // buffer, one 64-sample window at a time.
            rot = (rot + 15) & 15;
            let wbase = rot * 64;
            for k in 0..32 {
                xt[k] = sbs[k * slots + t];
            }
            let mut cm = [0f32; 32];
            for m in 0..32 {
                let row = &self.nmat[m * 32..m * 32 + 32];
                // Eight partial sums, then a fixed tree of adds: the same order
                // the reference decoder uses, and this decoder's measured
                // output depends on it.
                let mut s = [0f32; 8];
                for k in (0..32).step_by(8) {
                    for u in 0..8 {
                        s[u] += row[k + u] * xt[k + u];
                    }
                }
                cm[m] = ((s[0] + s[1]) + (s[2] + s[3])) + ((s[4] + s[5]) + (s[6] + s[7]));
            }
            for i in 0..64 {
                let (m, sg) = self.pmap[i];
                vb[wbase + i] = if m == 32 { 0.0 } else { cm[m as usize] * sg };
            }
            for j in 0..32 {
                let mut s = 0f32;
                for i in 0..8 {
                    let b0 = (((rot + 2 * i) & 15) * 64) + j;
                    let b1 = (((rot + 2 * i + 1) & 15) * 64) + j + 32;
                    s += SYNTH_DTBL[j + 64 * i] * vb[b0] + SYNTH_DTBL[j + 32 * (2 * i + 1)] * vb[b1];
                }
                pcm[t * 32 + j] = s;
            }
        }
        self.vrot[c] = rot;
    }
}

fn build_pmap() -> [(u8, f32); 64] {
    let mut p = [(0u8, 1.0f32); 64];
    for (i, slot) in p.iter_mut().enumerate() {
        let mut m = 16 + i;
        let mut sg = 1.0f32;
        if m >= 64 {
            m -= 64;
            sg = -sg;
        }
        if m > 32 {
            m = 64 - m;
            sg = -sg;
        }
        *slot = (m as u8, sg);
    }
    p
}
