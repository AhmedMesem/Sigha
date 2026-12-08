




















use crate::codecs::media::util::{err, Result};

const SYM_BITS: u32 = 8;
const SYM_MAX: u32 = (1 << SYM_BITS) - 1;
const CODE_TOP: u32 = 1 << 31;
const CODE_BOT: u32 = CODE_TOP >> SYM_BITS;



pub fn ilog(x: u32) -> u32 {
    32 - x.leading_zeros()
}

pub struct RangeDecoder<'a> {
    buf: &'a [u8],
    
    off: usize,
    
    end_off: usize,
    end_window: u32,
    nend_bits: u32,
    val: u32,
    rng: u32,
    
    
    rem: u32,
    nbits_total: u32,
}

impl<'a> RangeDecoder<'a> {
    
    
    pub fn new(buf: &'a [u8]) -> RangeDecoder<'a> {
        let b0 = buf.first().copied().unwrap_or(0) as u32;
        let mut d = RangeDecoder {
            buf,
            off: 1,
            end_off: 0,
            end_window: 0,
            nend_bits: 0,
            val: 127 - (b0 >> 1),
            rng: 128,
            rem: b0 & 1,
            nbits_total: 9,
        };
        d.normalize();
        d
    }

    
    
    pub fn range(&self) -> u32 {
        self.rng
    }

    
    
    
    fn next_byte(&mut self) -> u32 {
        let b = if self.off < self.buf.len() {
            self.buf[self.off] as u32
        } else {
            0
        };
        self.off += 1;
        let sym = (self.rem << 7) + (b >> 1);
        self.rem = b & 1;
        sym
    }

    fn normalize(&mut self) {
        while self.rng <= CODE_BOT {
            self.rng <<= SYM_BITS;
            let sym = self.next_byte();
            self.val = ((self.val << SYM_BITS) + (SYM_MAX - sym)) & (CODE_TOP - 1);
            self.nbits_total += SYM_BITS;
        }
    }

    
    
    
    pub fn decode(&self, ft: u32) -> u32 {
        assert!(ft > 0 && ft <= 65535, "a total frequency is 1..65535, not {ft}");
        let ext = self.rng / ft;
        let s = self.val / ext + 1;
        ft - s.min(ft)
    }

    
    
    pub fn update(&mut self, fl: u32, fh: u32, ft: u32) {
        assert!(fl < fh && fh <= ft, "an interval is fl < fh <= ft, not {fl}..{fh} of {ft}");
        let s = self.rng / ft;
        self.val -= s * (ft - fh);
        self.rng = if fl > 0 {
            s * (fh - fl)
        } else {
            self.rng - s * (ft - fh)
        };
        self.normalize();
    }

    
    pub fn decode_bin(&self, ftb: u32) -> u32 {
        self.decode(1 << ftb)
    }

    
    
    
    
    pub fn bit_logp(&mut self, logp: u32) -> bool {
        let ft = 1u32 << logp;
        let fs = self.decode(ft);
        if fs < ft - 1 {
            self.update(0, ft - 1, ft);
            false
        } else {
            self.update(ft - 1, ft, ft);
            true
        }
    }

    
    
    
    
    
    
    pub fn icdf(&mut self, table: &[u8], ftb: u32) -> usize {
        let ft = 1u32 << ftb;
        let fs = self.decode(ft);
        let mut k = 0usize;
        while k < table.len() && fs >= ft - table[k] as u32 {
            k += 1;
        }
        assert!(k < table.len(), "an icdf table ends with a 0 entry");
        let fl = if k == 0 { 0 } else { ft - table[k - 1] as u32 };
        let fh = ft - table[k] as u32;
        self.update(fl, fh, ft);
        k
    }

    
    pub fn bits(&mut self, bits: u32) -> u32 {
        assert!(bits <= 25, "a raw read of {bits} bits does not fit one window");
        if bits == 0 {
            return 0;
        }
        while self.nend_bits < bits {
            let b = if self.end_off < self.buf.len() {
                self.buf[self.buf.len() - 1 - self.end_off] as u32
            } else {
                0
            };
            self.end_off += 1;
            self.end_window |= b << self.nend_bits;
            self.nend_bits += 8;
        }
        let ret = self.end_window & ((1u32 << bits) - 1);
        self.end_window >>= bits;
        self.nend_bits -= bits;
        self.nbits_total += bits;
        ret
    }

    
    
    
    
    
    pub fn uint(&mut self, ft: u32) -> Result<u32> {
        assert!(ft > 0);
        let ftb = ilog(ft - 1);
        if ftb <= 8 {
            let t = self.decode(ft);
            self.update(t, t + 1, ft);
            return Ok(t);
        }
        let ft1 = ((ft - 1) >> (ftb - 8)) + 1;
        let t = self.decode(ft1);
        self.update(t, t + 1, ft1);
        let t = (t << (ftb - 8)) | self.bits(ftb - 8);
        if t >= ft {
            return err(format!(
                "opus: a uniformly coded value came out {t} in a range of {ft}, so the frame is corrupt"
            ));
        }
        Ok(t)
    }

    
    
    
    pub fn tell(&self) -> u32 {
        self.nbits_total - ilog(self.rng)
    }

    
    pub fn tell_frac(&self) -> u32 {
        let mut lg = ilog(self.rng);
        let mut r = self.rng >> (lg - 16);
        for _ in 0..3 {
            r = ((r as u64 * r as u64) >> 15) as u32;
            let bit = r >> 16;
            lg = 2 * lg + bit;
            if bit != 0 {
                r >>= 1;
            }
        }
        self.nbits_total * 8 - lg
    }
}
