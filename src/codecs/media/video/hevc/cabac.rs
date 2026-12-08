

















use super::ctx_tables as t;
use crate::codecs::media::util::{err, Result};


#[derive(Clone, Copy, Default)]
pub struct Ctx {
    pub state: u8,
    pub mps: u8,
}

const fn max_len(table: &[&[u8]; 3]) -> usize {
    let mut m = table[0].len();
    if table[1].len() > m {
        m = table[1].len();
    }
    if table[2].len() > m {
        m = table[2].len();
    }
    m
}

const fn after(base: usize, table: &[&[u8]; 3]) -> usize {
    base + max_len(table)
}




pub const B_SAO_MERGE: usize = 0;
pub const B_SAO_TYPE_IDX: usize = after(B_SAO_MERGE, &t::SAO_MERGE);
pub const B_SPLIT_CU: usize = after(B_SAO_TYPE_IDX, &t::SAO_TYPE_IDX);
pub const B_CU_TRANSQUANT: usize = after(B_SPLIT_CU, &t::SPLIT_CU);
pub const B_CU_SKIP: usize = after(B_CU_TRANSQUANT, &t::CU_TRANSQUANT_BYPASS);
pub const B_PRED_MODE: usize = after(B_CU_SKIP, &t::CU_SKIP);
pub const B_PART_MODE: usize = after(B_PRED_MODE, &t::PRED_MODE);
pub const B_PREV_INTRA_LUMA_PRED: usize = after(B_PART_MODE, &t::PART_MODE);
pub const B_INTRA_CHROMA_PRED: usize = after(B_PREV_INTRA_LUMA_PRED, &t::PREV_INTRA_LUMA_PRED);
pub const B_RQT_ROOT_CBF: usize = after(B_INTRA_CHROMA_PRED, &t::INTRA_CHROMA_PRED);
pub const B_MERGE_FLAG: usize = after(B_RQT_ROOT_CBF, &t::RQT_ROOT_CBF);
pub const B_MERGE_IDX: usize = after(B_MERGE_FLAG, &t::MERGE_FLAG);
pub const B_INTER_PRED_IDC: usize = after(B_MERGE_IDX, &t::MERGE_IDX);
pub const B_REF_IDX: usize = after(B_INTER_PRED_IDC, &t::INTER_PRED_IDC);
pub const B_MVP_LX: usize = after(B_REF_IDX, &t::REF_IDX);
pub const B_SPLIT_TRANSFORM: usize = after(B_MVP_LX, &t::MVP_LX);
pub const B_CBF_LUMA: usize = after(B_SPLIT_TRANSFORM, &t::SPLIT_TRANSFORM);
pub const B_CBF_CB_CR: usize = after(B_CBF_LUMA, &t::CBF_LUMA);
pub const B_ABS_MVD: usize = after(B_CBF_CB_CR, &t::CBF_CB_CR);
pub const B_CU_QP_DELTA_ABS: usize = after(B_ABS_MVD, &t::ABS_MVD);
pub const B_TRANSFORM_SKIP: usize = after(B_CU_QP_DELTA_ABS, &t::CU_QP_DELTA_ABS);
pub const B_LAST_SIG_X: usize = after(B_TRANSFORM_SKIP, &t::TRANSFORM_SKIP);
pub const B_LAST_SIG_Y: usize = after(B_LAST_SIG_X, &t::LAST_SIG_X);
pub const B_CODED_SUB_BLOCK: usize = after(B_LAST_SIG_Y, &t::LAST_SIG_Y);
pub const B_SIG_COEFF: usize = after(B_CODED_SUB_BLOCK, &t::CODED_SUB_BLOCK);
pub const B_COEFF_ABS_GREATER1: usize = after(B_SIG_COEFF, &t::SIG_COEFF);
pub const B_COEFF_ABS_GREATER2: usize = after(B_COEFF_ABS_GREATER1, &t::COEFF_ABS_GREATER1);
pub const NUM_CTX: usize = after(B_COEFF_ABS_GREATER2, &t::COEFF_ABS_GREATER2);



const TABLES: [(&[&[u8]; 3], usize); 27] = [
    (&t::SAO_MERGE, B_SAO_MERGE),
    (&t::SAO_TYPE_IDX, B_SAO_TYPE_IDX),
    (&t::SPLIT_CU, B_SPLIT_CU),
    (&t::CU_TRANSQUANT_BYPASS, B_CU_TRANSQUANT),
    (&t::CU_SKIP, B_CU_SKIP),
    (&t::PRED_MODE, B_PRED_MODE),
    (&t::PART_MODE, B_PART_MODE),
    (&t::PREV_INTRA_LUMA_PRED, B_PREV_INTRA_LUMA_PRED),
    (&t::INTRA_CHROMA_PRED, B_INTRA_CHROMA_PRED),
    (&t::RQT_ROOT_CBF, B_RQT_ROOT_CBF),
    (&t::MERGE_FLAG, B_MERGE_FLAG),
    (&t::MERGE_IDX, B_MERGE_IDX),
    (&t::INTER_PRED_IDC, B_INTER_PRED_IDC),
    (&t::REF_IDX, B_REF_IDX),
    (&t::MVP_LX, B_MVP_LX),
    (&t::SPLIT_TRANSFORM, B_SPLIT_TRANSFORM),
    (&t::CBF_LUMA, B_CBF_LUMA),
    (&t::CBF_CB_CR, B_CBF_CB_CR),
    (&t::ABS_MVD, B_ABS_MVD),
    (&t::CU_QP_DELTA_ABS, B_CU_QP_DELTA_ABS),
    (&t::TRANSFORM_SKIP, B_TRANSFORM_SKIP),
    (&t::LAST_SIG_X, B_LAST_SIG_X),
    (&t::LAST_SIG_Y, B_LAST_SIG_Y),
    (&t::CODED_SUB_BLOCK, B_CODED_SUB_BLOCK),
    (&t::SIG_COEFF, B_SIG_COEFF),
    (&t::COEFF_ABS_GREATER1, B_COEFF_ABS_GREATER1),
    (&t::COEFF_ABS_GREATER2, B_COEFF_ABS_GREATER2),
];



pub fn init_type(slice_is_i: bool, slice_is_p: bool, cabac_init_flag: bool) -> usize {
    if slice_is_i {
        0
    } else if slice_is_p {
        if cabac_init_flag {
            2
        } else {
            1
        }
    } else if cabac_init_flag {
        1
    } else {
        2
    }
}





pub fn init_contexts(ctx: &mut [Ctx], init_type: usize, slice_qp: i32) {
    for slot in ctx.iter_mut() {
        slot.state = 0;
        slot.mps = 0;
    }
    for (table, base) in TABLES.iter() {
        let values = table[init_type];
        for (i, &init_value) in values.iter().enumerate() {
            let slope = (init_value >> 4) as i32;
            let offset = (init_value & 15) as i32;
            let m = slope * 5 - 45;
            let n = (offset << 3) - 16;
            let qp = slice_qp.clamp(0, 51);
            let pre = (((m * qp) >> 4) + n).clamp(1, 126);
            let mps = if pre <= 63 { 0 } else { 1 };
            let state = if mps == 1 { pre - 64 } else { 63 - pre };
            ctx[base + i] = Ctx { state: state as u8, mps: mps as u8 };
        }
    }
}







struct BitSource<'a> {
    data: &'a [u8],
    pos: usize,
    overrun: usize,
}

impl<'a> BitSource<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitSource { data, pos: 0, overrun: 0 }
    }

    fn bit(&mut self) -> u32 {
        let byte = self.pos / 8;
        if byte >= self.data.len() {
            self.overrun += 1;
            self.pos += 1;
            return 0;
        }
        let v = (self.data[byte] >> (7 - (self.pos % 8))) & 1;
        self.pos += 1;
        v as u32
    }

    fn bits(&mut self, n: u32) -> u32 {
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | self.bit();
        }
        v
    }
}


pub struct Cabac<'a> {
    src: BitSource<'a>,
    range: u32,
    offset: u32,
    pub ctx: [Ctx; NUM_CTX],
    
    
    pub bins: u64,
    
    
    pub bypass_bins: u64,
}

impl<'a> Cabac<'a> {
    
    
    pub fn new(data: &'a [u8]) -> Cabac<'a> {
        let mut src = BitSource::new(data);
        let offset = src.bits(9);
        Cabac {
            src,
            range: 510,
            offset,
            ctx: [Ctx::default(); NUM_CTX],
            bins: 0,
            bypass_bins: 0,
        }
    }

    pub fn overrun(&self) -> usize {
        self.src.overrun
    }

    pub fn bit_position(&self) -> usize {
        self.src.pos
    }

    
    pub fn decision(&mut self, ctx_idx: usize) -> u32 {
        let c = &mut self.ctx[ctx_idx];
        let q_range = ((self.range >> 6) & 3) as usize;
        let lps = t::RANGE_TAB_LPS[c.state as usize][q_range] as u32;
        self.range -= lps;
        let bin;
        if self.offset >= self.range {
            bin = 1 - c.mps as u32;
            self.offset -= self.range;
            self.range = lps;
            if c.state == 0 {
                c.mps ^= 1;
            }
            c.state = t::TRANS_IDX_LPS[c.state as usize];
        } else {
            bin = c.mps as u32;
            c.state = t::TRANS_IDX_MPS[c.state as usize];
        }
        self.renormalize();
        self.bins += 1;
        bin
    }

    
    fn renormalize(&mut self) {
        while self.range < 256 {
            self.range <<= 1;
            self.offset = (self.offset << 1) | self.src.bit();
        }
    }

    
    
    
    pub fn ctx_state(&self, idx: usize) -> (u8, u8) {
        (self.ctx[idx].state, self.ctx[idx].mps)
    }

    pub fn bypass(&mut self) -> u32 {
        self.bypass_bins += 1;
        self.offset = (self.offset << 1) | self.src.bit();
        let bin;
        if self.offset >= self.range {
            self.offset -= self.range;
            bin = 1;
        } else {
            bin = 0;
        }
        self.bins += 1;
        bin
    }

    
    pub fn bypass_bits(&mut self, n: u32) -> u32 {
        let mut v = 0;
        for _ in 0..n {
            v = (v << 1) | self.bypass();
        }
        v
    }

    
    pub fn terminate(&mut self) -> bool {
        self.range -= 2;
        if self.offset >= self.range {
            true
        } else {
            self.renormalize();
            false
        }
    }

    
    
    
    pub fn align_bypass(&mut self) {
        self.range = 256;
    }

    
    
    pub fn bypass_egk(&mut self, k: u32) -> Result<u32> {
        let mut value = 0u32;
        let mut k = k;
        while self.bypass() == 1 {
            value += 1 << k;
            k += 1;
            if k > 32 {
                return err("hevc: coeff_abs_level_remaining grew past 32 bits");
            }
        }
        if k > 0 {
            value += self.bypass_bits(k);
        }
        Ok(value)
    }
}

