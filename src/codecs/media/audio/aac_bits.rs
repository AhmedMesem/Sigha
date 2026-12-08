

















#[derive(Default)]
pub struct BitWriter {
    buf: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    pub fn new() -> BitWriter {
        BitWriter { buf: Vec::new(), bits: 0 }
    }

    
    
    pub fn put(&mut self, value: u32, n: u32) {
        assert!(n <= 32, "a field of {n} bits does not fit a u32");
        for i in (0..n).rev() {
            let bit = (value >> i) & 1;
            let byte = self.bits / 8;
            if byte == self.buf.len() {
                self.buf.push(0);
            }
            if bit != 0 {
                self.buf[byte] |= 1 << (7 - (self.bits % 8));
            }
            self.bits += 1;
        }
    }

    
    pub fn put_bit(&mut self, bit: bool) {
        self.put(bit as u32, 1);
    }

    
    
    pub fn bit_len(&self) -> usize {
        self.bits
    }

    
    
    
    pub fn align(&mut self) -> usize {
        let pad = (8 - self.bits % 8) % 8;
        self.put(0, pad as u32);
        pad
    }

    
    
    pub fn bytes(&self) -> &[u8] {
        &self.buf
    }

    
    pub fn finish(mut self) -> Vec<u8> {
        self.align();
        self.buf
    }
}

