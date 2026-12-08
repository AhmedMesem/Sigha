














#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanIdx {
    Diagonal,
    Horizontal,
    Vertical,
}

impl ScanIdx {
    pub fn from_bits(value: u32) -> Option<Self> {
        match value {
            0 => Some(ScanIdx::Diagonal),
            1 => Some(ScanIdx::Horizontal),
            2 => Some(ScanIdx::Vertical),
            _ => None,
        }
    }
}


pub fn diag_scan(blk_size: usize) -> Vec<[usize; 2]> {
    let mut out = Vec::with_capacity(blk_size * blk_size);
    let mut x = 0i64;
    let mut y = 0i64;
    let mut stop = false;
    while !stop {
        
        
        while y >= 0 {
            if x < blk_size as i64 && y < blk_size as i64 {
                out.push([x as usize, y as usize]);
            }
            y -= 1;
            x += 1;
        }
        y = x;
        x = 0;
        if out.len() >= blk_size * blk_size {
            stop = true;
        }
    }
    out
}


pub fn hor_scan(blk_size: usize) -> Vec<[usize; 2]> {
    let mut out = Vec::with_capacity(blk_size * blk_size);
    for y in 0..blk_size {
        for x in 0..blk_size {
            out.push([x, y]);
        }
    }
    out
}


pub fn ver_scan(blk_size: usize) -> Vec<[usize; 2]> {
    let mut out = Vec::with_capacity(blk_size * blk_size);
    for x in 0..blk_size {
        for y in 0..blk_size {
            out.push([x, y]);
        }
    }
    out
}


pub fn scan_order(log2_size: usize, scan_idx: ScanIdx) -> Vec<[usize; 2]> {
    let blk_size = 1usize << log2_size;
    match scan_idx {
        ScanIdx::Diagonal => diag_scan(blk_size),
        ScanIdx::Horizontal => hor_scan(blk_size),
        ScanIdx::Vertical => ver_scan(blk_size),
    }
}

