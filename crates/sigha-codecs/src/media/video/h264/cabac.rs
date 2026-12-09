// The H.264 CABAC range tables, Tables 9-44 and 9-45 of ITU-T Rec. H.264. The
// first three rows of RANGE_TAB_LPS were compared by value on 2026-12-10 and
// agree; the remaining rows are cited and not yet compared.

use super::nal::Rbsp;
use crate::media::util::{err, Result};

pub static RANGE_TAB_LPS: [[u8; 4]; 64] = [
    [128, 176, 208, 240],
    [128, 167, 197, 227],
    [128, 158, 187, 216],
    [123, 150, 178, 205],
    [116, 142, 169, 195],
    [111, 135, 160, 185],
    [105, 128, 152, 175],
    [100, 122, 144, 166],
    [95, 116, 137, 158],
    [90, 110, 130, 150],
    [85, 104, 123, 142],
    [81, 99, 117, 135],
    [77, 94, 111, 128],
    [73, 89, 105, 122],
    [69, 85, 100, 116],
    [66, 80, 95, 110],
    [62, 76, 90, 104],
    [59, 72, 86, 99],
    [56, 69, 81, 94],
    [53, 65, 77, 89],
    [51, 62, 73, 85],
    [48, 59, 69, 80],
    [46, 56, 66, 76],
    [43, 53, 63, 72],
    [41, 50, 59, 69],
    [39, 48, 56, 65],
    [37, 45, 54, 62],
    [35, 43, 51, 59],
    [33, 41, 48, 56],
    [32, 39, 46, 53],
    [30, 37, 43, 50],
    [29, 35, 41, 48],
    [27, 33, 39, 45],
    [26, 31, 37, 43],
    [24, 30, 35, 41],
    [23, 28, 33, 39],
    [22, 27, 32, 37],
    [21, 26, 30, 35],
    [20, 24, 29, 33],
    [19, 23, 27, 31],
    [18, 22, 26, 30],
    [17, 21, 25, 28],
    [16, 20, 23, 27],
    [15, 19, 22, 25],
    [14, 18, 21, 24],
    [14, 17, 20, 23],
    [13, 16, 19, 22],
    [12, 15, 18, 21],
    [12, 14, 17, 20],
    [11, 14, 16, 19],
    [11, 13, 15, 18],
    [10, 12, 15, 17],
    [10, 12, 14, 16],
    [9, 11, 13, 15],
    [9, 11, 12, 14],
    [8, 10, 12, 14],
    [8, 9, 11, 13],
    [7, 9, 11, 12],
    [7, 9, 10, 12],
    [7, 8, 10, 11],
    [6, 8, 9, 11],
    [6, 7, 9, 10],
    [6, 7, 8, 9],
    [2, 2, 2, 2],
];

pub static TRANS_IDX_LPS: [u8; 64] = [
    0, 0, 1, 2, 2, 4, 4, 5, 6, 7, 8, 9, 9, 11, 11, 12, 13, 13, 15, 15, 16, 16, 18, 18, 19, 19, 21,
    21, 22, 22, 23, 24, 24, 25, 26, 26, 27, 27, 28, 29, 29, 30, 30, 30, 31, 32, 32, 33, 33, 33, 34,
    34, 35, 35, 35, 36, 36, 36, 37, 37, 37, 38, 38, 63,
];

pub static TRANS_IDX_MPS: [u8; 64] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
    27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50,
    51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 62, 63,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ctx {
    
    pub state: u8,
    
    pub mps: u8,
}

impl Ctx {
    
    pub fn new(state: u8, mps: u8) -> Ctx {
        Ctx { state, mps }
    }
}

pub struct Cabac<'a> {
    pub log: Option<Vec<(usize, u8, u8, u32, u32)>>,
    rbsp: Rbsp<'a>,
    
    range: u32,
    
    offset: u32,
}

impl<'a> Cabac<'a> {
    
    pub fn new(mut rbsp: Rbsp<'a>) -> Result<Cabac<'a>> {
        let offset = rbsp.u(9)?;
        Ok(Cabac { rbsp, range: 510, offset, log: None })
    }

    pub fn tell(&self) -> usize {
        self.rbsp.tell()
    }

    pub fn range(&self) -> u32 {
        self.range
    }

    pub fn offset(&self) -> u32 {
        self.offset
    }

    pub fn state(&self) -> (u32, u32) {
        (self.offset, self.range)
    }

    pub fn log_ctx(&mut self, ctx: &mut Ctx, ctx_idx: usize) -> Result<u32> {
        let bin = self.decision(ctx)?;
        if let Some(ref mut log) = self.log {
            if log.len() < 4096 {
                log.push((ctx_idx, ctx.state, ctx.mps, bin, self.offset));
            }
        }
        Ok(bin)
    }

    pub fn decision(&mut self, ctx: &mut Ctx) -> Result<u32> {
        if ctx.state >= 64 || ctx.mps > 1 {
            return err("h264 cabac: context state out of range");
        }
        let q = ((self.range >> 6) & 3) as usize;
        let lps_range = RANGE_TAB_LPS[ctx.state as usize][q] as u32;
        self.range -= lps_range;
        let bin;
        if self.offset >= self.range {
            
            bin = 1 - ctx.mps as u32;
            self.offset -= self.range;
            if ctx.state == 0 {
                ctx.mps = 1 - ctx.mps;
            }
            ctx.state = TRANS_IDX_LPS[ctx.state as usize];
            self.range = lps_range;
        } else {
            bin = ctx.mps as u32;
            ctx.state = TRANS_IDX_MPS[ctx.state as usize];
        }
        self.renormalise()?;
        Ok(bin)
    }

    pub fn bypass(&mut self) -> Result<u32> {
        self.offset <<= 1;
        self.offset |= self.bit()?;
        let bin = if self.offset >= self.range {
            self.offset -= self.range;
            1
        } else {
            0
        };
        // 9.3.3.2.3: a bypass bin doubles the offset and subtracts the range.
        // It does not renormalise, and the range it leaves behind is the range
        // the next decision starts from.
        Ok(bin)
    }

    pub fn bypass_bits(&mut self, n: u32) -> Result<u32> {
        if n > 32 {
            return err("h264 cabac: bypass read longer than 32 bits");
        }
        let mut v = 0u32;
        for _ in 0..n {
            v = (v << 1) | self.bypass()?;
        }
        Ok(v)
    }

    pub fn terminate(&mut self) -> Result<bool> {
        self.range -= 2;
        if self.offset >= self.range {
            Ok(true)
        } else {
            self.renormalise()?;
            Ok(false)
        }
    }

    fn bit(&mut self) -> Result<u32> {
        Ok(self.rbsp.u(1)?)
    }

    fn renormalise(&mut self) -> Result<()> {
        while self.range < 256 {
            self.range <<= 1;
            self.offset = (self.offset << 1) | self.bit()?;
        }
        if self.offset >= self.range {
            
            return err("h264 cabac: offset ran past the range");
        }
        Ok(())
    }
}
