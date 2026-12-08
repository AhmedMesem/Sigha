









use crate::codecs::media::util::BitWriter;



pub struct Rbsp {
    w: BitWriter,
}

impl Rbsp {
    pub fn new() -> Rbsp {
        Rbsp { w: BitWriter::new() }
    }

    pub fn put(&mut self, value: u64, bits: u32) {
        self.w.put(value, bits);
    }

    pub fn flag(&mut self, value: bool) {
        self.w.put(value as u64, 1);
    }

    
    pub fn ue(&mut self, value: u32) {
        let v = value as u64 + 1;
        let bits = 64 - v.leading_zeros();
        
        self.w.put(0, bits - 1);
        self.w.put(v, bits);
    }

    
    pub fn se(&mut self, value: i32) {
        let v = if value <= 0 { (-value as u64) * 2 } else { (value as u64) * 2 - 1 };
        self.ue(v as u32);
    }

    pub fn bit_len(&self) -> usize {
        self.w.bit_len()
    }

    
    pub fn finish(mut self) -> Vec<u8> {
        self.w.put(1, 1); 
        self.w.align();
        std::mem::take(&mut self.w.out)
    }
}

impl Default for Rbsp {
    fn default() -> Rbsp {
        Rbsp::new()
    }
}






pub fn nal(nal_ref_idc: u8, nal_unit_type: u8, rbsp: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rbsp.len() + 8);
    out.push((nal_ref_idc << 5) | (nal_unit_type & 0x1f));
    out.extend_from_slice(&escape(rbsp));
    out
}







pub fn escape(rbsp: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rbsp.len() + rbsp.len() / 64 + 4);
    let mut zeros = 0usize;
    for &b in rbsp {
        if zeros >= 2 && b <= 3 {
            out.push(3);
            zeros = 0;
        }
        out.push(b);
        if b == 0 {
            zeros += 1;
        } else {
            zeros = 0;
        }
    }
    out
}



pub fn annex_b(nals: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for n in nals {
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(n);
    }
    out
}



pub fn avcc(nals: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for n in nals {
        out.extend_from_slice(&(n.len() as u32).to_be_bytes());
        out.extend_from_slice(n);
    }
    out
}

