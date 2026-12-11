use crate::media::util::{err, Result};

#[derive(Clone, Copy, Debug)]
pub struct Nal<'a> {
    
    pub nal_ref_idc: u8,
    
    pub kind: u8,
    pub payload: &'a [u8],
}

impl<'a> Nal<'a> {
    fn from_bytes(b: &'a [u8]) -> Result<Nal<'a>> {
        if b.is_empty() { return err("h264: empty NAL unit"); }
        if b[0] & 0x80 != 0 { return err("h264: NAL header has the forbidden_zero_bit set, so the framing is wrong"); }
        Ok(Nal { nal_ref_idc: (b[0] >> 5) & 3, kind: b[0] & 0x1f, payload: &b[1..] })
    }

    pub fn rbsp(&self) -> Vec<u8> { unescape(self.payload) }
}

pub fn split_annex_b(data: &[u8]) -> Vec<Nal<'_>> {
    let mut starts = Vec::new();
    let mut i = 0usize;
    while i + 2 < data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            
            let begin = if i > 0 && data[i - 1] == 0 { i - 1 } else { i };
            starts.push((begin, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = Vec::new();
    for (n, &(_, body)) in starts.iter().enumerate() {
        let end = starts.get(n + 1).map(|&(begin, _)| begin).unwrap_or(data.len());
        let mut stop = end;
        while stop > body && data[stop - 1] == 0 { stop -= 1; }
        if stop > body
            && let Ok(nal) = Nal::from_bytes(&data[body..stop]) { out.push(nal); }
    }
    out
}

pub fn split_avcc(data: &[u8], length_size: usize) -> Result<Vec<Nal<'_>>> {
    if !(1..=4).contains(&length_size) {
        return err(format!("h264: avcC length size {length_size} is not 1, 2 or 4"));
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < data.len() {
        if i + length_size > data.len() {
            return err("h264: an AVCC sample ended inside a length field");
        }
        let mut len = 0usize;
        for k in 0..length_size { len = (len << 8) | data[i + k] as usize; }
        i += length_size;
        if len == 0 { continue; }
        if i + len > data.len() {
            return err(format!("h264: an AVCC sample says a NAL is {len} bytes but only {} are left", data.len() - i));
        }
        out.push(Nal::from_bytes(&data[i..i + len])?);
        i += len;
    }
    Ok(out)
}

pub fn unescape(ebsp: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(ebsp.len());
    let mut zeros = 0usize;
    for &b in ebsp {
        if zeros >= 2 && b == 3 {
            zeros = 0;
            continue;
        }
        out.push(b);
        if b == 0 { zeros += 1; } else { zeros = 0; }
    }
    out
}

pub struct Rbsp<'a> {
    d: &'a [u8],
    bit: usize,
    /// Where the last 1 bit of the whole buffer is, worked out once when the
    /// reader is made. `more_rbsp_data` used to find it by walking every bit
    /// from the read position to the end, and the macroblock loop asks that
    /// question once per macroblock: 3600 macroblocks over a 40 KB picture is a
    /// billion bit tests for an answer that never changes.
    last_one: usize,
}

impl<'a> Rbsp<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        let mut last_one = 0usize;
        for (i, &b) in d.iter().enumerate().rev() {
            if b != 0 {
                // Bit 0 of an index is the high bit of the byte, so the last
                // set bit of this byte is its lowest set bit.
                last_one = i * 8 + (7 - b.trailing_zeros() as usize);
                break;
            }
        }
        Rbsp { d, bit: 0, last_one }
    }
    pub fn tell(&self) -> usize { self.bit }
    
    pub fn len_bits(&self) -> usize { self.d.len() * 8 }
    pub fn is_empty(&self) -> bool { self.bit >= self.d.len() * 8 }

    pub fn u(&mut self, n: u32) -> Result<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = self.bit / 8;
            if byte >= self.d.len() { return err("h264: RBSP ended mid-field"); }
            let b = (self.d[byte] >> (7 - (self.bit % 8))) & 1;
            v = (v << 1) | b as u32;
            self.bit += 1;
        }
        Ok(v)
    }

    pub fn flag(&mut self) -> Result<bool> { Ok(self.u(1)? == 1) }

    pub fn ue(&mut self) -> Result<u32> {
        let mut zeros = 0u32;
        while self.u(1)? == 0 {
            zeros += 1;
            if zeros > 31 { return err("h264: EXP-Golomb run of 32 zeros, so the stream is misaligned"); }
        }
        let rest = if zeros == 0 { 0 } else { self.u(zeros)? };
        // `zeros` is at most 31 and `rest` is at most `2^zeros - 1`, so the sum
        // is at most `2^32 - 2`; the conversion is checked because the reader's
        // contract is what keeps it there.
        u32::try_from((1u64 << zeros) - 1 + u64::from(rest)).map_err(|_| {
            crate::media::util::MediaError("h264: EXP-Golomb value wider than 32 bits".into())
        })
    }

    pub fn se(&mut self) -> Result<i32> {
        let k = self.ue()? as i64;
        let v = if k % 2 == 1 { (k + 1) / 2 } else { -(k / 2) };
        i32::try_from(v).map_err(|_| {
            crate::media::util::MediaError(format!("h264: signed Exp-Golomb value {v} does not fit i32"))
        })
    }

    pub fn te(&mut self, range: u32) -> Result<u32> {
        if range == 0 {
            return Ok(0);
        }
        if range == 1 {
            return Ok(1 - self.u(1)?);
        }
        let v = self.ue()?;
        if v > range {
            return err(format!(
                "h264: te(v) read {v} above the range {range} the syntax allows, so the stream is misaligned"
            ));
        }
        Ok(v)
    }

    pub fn more_rbsp_data(&self) -> bool {
        let total = self.d.len() * 8;
        if self.bit >= total { return false; }
        self.last_one > self.bit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asking whether data remains must not cost a walk of the buffer.
    ///
    /// A picture's slice is tens of kilobytes and the macroblock loop asks this
    /// once per macroblock: 3600 macroblocks over a 40 KB picture, each walking
    /// to the end of the buffer, was 770 ms of a single 720p frame in release
    /// while the answer never changed. The bound is loose enough that a slow
    /// machine passes and tight enough that a walk of the buffer fails: the old
    /// code is 2000 walks of two million bits.
    #[test]
    fn asking_whether_data_remains_does_not_walk_the_rest_of_the_buffer() {
        let mut data = vec![0u8; 256 * 1024];
        if let Some(last) = data.last_mut() {
            *last = 0x80;
        }
        let mut r = Rbsp::new(&data);
        let start = std::time::Instant::now();
        for _ in 0..2000 {
            assert!(r.u(1).is_ok());
            assert!(
                r.more_rbsp_data(),
                "the last bit of the buffer is still ahead of the read position"
            );
        }
        let took = start.elapsed();
        assert!(
            took < std::time::Duration::from_millis(200),
            "2000 questions about a 256 KB buffer took {took:?}, so each one walks the buffer"
        );
    }

    /// The answer itself is unchanged: data remains while a 1 bit is at or after
    /// the read position, and stops at the last one.
    #[test]
    fn data_remains_until_the_last_set_bit() {
        let data = [0x00u8, 0x00, 0x40, 0x00];
        let mut r = Rbsp::new(&data);
        assert!(r.more_rbsp_data());
        while r.u(1).is_ok_and(|b| b == 0) {}
        assert!(!r.more_rbsp_data(), "the last 1 bit has been read");
    }
}
