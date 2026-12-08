

























use super::vp8_tables as t;


pub const B_PRED: u8 = 4;


#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub width: u32,
    pub height: u32,
    
    pub version: u8,
    pub show_frame: bool,
    
    pub first_partition_size: u32,
    pub colour_space: u32,
    pub clamping: u32,
    pub segmentation: Segmentation,
    pub filter: Filter,
    
    pub partitions: u32,
    pub quantizer: Quantizer,
    pub refresh_entropy_probs: bool,
    
    
    pub coefficient_probs: [u8; t::COEFF_PROB_COUNT],
    
    
    pub skip_enabled: bool,
    pub skip_prob: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Segmentation {
    pub enabled: bool,
    pub update_map: bool,
    
    
    pub absolute: bool,
    
    pub quantizer: [i32; 4],
    pub filter: [i32; 4],
    
    pub tree: [u32; 3],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub simple: bool,
    pub level: u32,
    pub sharpness: u32,
    
    
    pub ref_delta: [i32; 4],
    pub mode_delta: [i32; 4],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quantizer {
    pub base: u32,
    
    pub delta: [i32; 5],
}





pub fn header(data: &[u8]) -> Result<Header, String> {
    begin(data).map(|(header, _)| header)
}



fn begin(data: &[u8]) -> Result<(Header, Bool<'_>), String> {
    if data.len() < 10 {
        return Err(format!("vp8: a {} byte frame, too short for a frame tag", data.len()));
    }
    let tag = u32::from_le_bytes([data[0], data[1], data[2], 0]);
    if tag & 1 != 0 {
        return Err("vp8: the first frame is not a key frame, so it carries no picture".to_string());
    }
    let version = ((tag >> 1) & 7) as u8;
    let show_frame = (tag >> 4) & 1 == 1;
    let first_partition_size = tag >> 5;
    if data[3] != 0x9d || data[4] != 0x01 || data[5] != 0x2a {
        return Err("vp8: the key frame's start code is missing".to_string());
    }
    let width = (u16::from_le_bytes([data[6], data[7]]) & 0x3fff) as u32;
    let height = (u16::from_le_bytes([data[8], data[9]]) & 0x3fff) as u32;
    if width == 0 || height == 0 {
        return Err(format!("vp8: the frame claims {width} x {height} pixels"));
    }

    let start = 10usize;
    let end = start.checked_add(first_partition_size as usize).unwrap_or(usize::MAX);
    if end > data.len() {
        return Err(format!(
            "vp8: the first partition claims {first_partition_size} bytes, the frame holds {}",
            data.len() - start
        ));
    }
    let mut bits = Bool::new(&data[start..end]);

    let colour_space = bits.flag()?;
    let clamping = bits.flag()?;

    let mut segmentation = Segmentation::default();
    segmentation.enabled = bits.flag()? == 1;
    if segmentation.enabled {
        segmentation.update_map = bits.flag()? == 1;
        let update_data = bits.flag()? == 1;
        if update_data {
            segmentation.absolute = bits.flag()? == 1;
            
            
            
            for segment in 0..4 {
                segmentation.quantizer[segment] = bits.optional_signed(7)?;
            }
            for segment in 0..4 {
                segmentation.filter[segment] = bits.optional_signed(6)?;
            }
        }
        if segmentation.update_map {
            for probability in segmentation.tree.iter_mut() {
                *probability = if bits.flag()? == 1 { bits.literal(8)? } else { 255 };
            }
        }
    }

    let mut filter = Filter::default();
    filter.simple = bits.flag()? == 1;
    filter.level = bits.literal(6)?;
    filter.sharpness = bits.literal(3)?;
    
    
    
    
    
    
    
    
    
    
    
    if bits.flag()? == 1 && bits.flag()? == 1 {
        for delta in filter.ref_delta.iter_mut() {
            *delta = bits.optional_signed(6)?;
        }
        for delta in filter.mode_delta.iter_mut() {
            *delta = bits.optional_signed(6)?;
        }
    }

    let partitions = 1 << bits.literal(2)?;
    let quantizer = Quantizer {
        base: bits.literal(7)?,
        delta: [
            bits.optional_signed(4)?,
            bits.optional_signed(4)?,
            bits.optional_signed(4)?,
            bits.optional_signed(4)?,
            bits.optional_signed(4)?,
        ],
    };
    let refresh_entropy_probs = bits.flag()? == 1;

    let mut coefficient_probs = t::DEFAULT_COEFF_PROBS;
    for (index, probability) in coefficient_probs.iter_mut().enumerate() {
        if bits.get(t::COEFF_UPDATE_PROBS[index] as u32) == 1 {
            *probability = bits.literal(8)? as u8;
        }
    }
    let skip_enabled = bits.flag()? == 1;
    let skip_prob = if skip_enabled { bits.literal(8)? as u8 } else { 0 };

    let header = Header {
        width,
        height,
        version,
        show_frame,
        first_partition_size,
        colour_space,
        clamping,
        segmentation,
        filter,
        partitions,
        quantizer,
        refresh_entropy_probs,
        coefficient_probs,
        skip_enabled,
        skip_prob,
    };
    Ok((header, bits))
}





pub fn header_bytes_left(data: &[u8]) -> Result<usize, String> {
    begin(data).map(|(_, bits)| bits.bytes_left())
}


#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Modes {
    pub columns: usize,
    pub rows: usize,
    
    pub segment: Vec<u8>,
    
    pub skip: Vec<bool>,
    
    pub ymode: Vec<u8>,
    
    pub uv_mode: Vec<u8>,
    
    
    
    pub bmode: Vec<[u8; 16]>,
    
    
    
    pub leftover: usize,
}

impl Modes {
    
    pub fn count_ymode(&self, mode: u8) -> usize {
        self.ymode.iter().filter(|m| **m == mode).count()
    }

    
    pub fn count_bmode(&self, mode: u8) -> usize {
        self.bmode.iter().flat_map(|block| block.iter()).filter(|m| **m == mode).count()
    }
}






pub fn modes(data: &[u8]) -> Result<(Header, Modes), String> {
    let (header, mut bits) = begin(data)?;
    let modes = read_modes(&header, &mut bits)?;
    Ok((header, modes))
}


fn read_modes(header: &Header, bits: &mut Bool<'_>) -> Result<Modes, String> {
    let columns = header.width.div_ceil(16) as usize;
    let rows = header.height.div_ceil(16) as usize;
    let macroblocks = columns * rows;
    let mut modes = Modes {
        columns,
        rows,
        segment: vec![0; macroblocks],
        skip: vec![false; macroblocks],
        ymode: vec![0; macroblocks],
        uv_mode: vec![0; macroblocks],
        bmode: vec![[0u8; 16]; macroblocks],
        leftover: 0,
    };
    let segment_probs: [u8; 3] =
        [header.segmentation.tree[0] as u8, header.segmentation.tree[1] as u8, header.segmentation.tree[2] as u8];
    
    
    let mut above = vec![[0u8; 4]; columns];
    for row in 0..rows {
        let mut left = [0u8; 4];
        for column in 0..columns {
            let index = row * columns + column;
            if header.segmentation.enabled && header.segmentation.update_map {
                modes.segment[index] = bits.tree(&t::SEGMENT_TREE, &segment_probs)? as u8;
            }
            if header.skip_enabled {
                modes.skip[index] = bits.get(header.skip_prob as u32) == 1;
            }
            let ymode = bits.tree(&t::YMODE_TREE, &t::YMODE_PROBS)? as u8;
            modes.ymode[index] = ymode;
            if ymode == B_PRED {
                let mut block = [0u8; 16];
                
                
                
                
                let left_edge = left;
                for y in 0..4 {
                    for x in 0..4 {
                        
                        
                        
                        
                        
                        let up = above[column][x];
                        let side = if x > 0 {
                            block[y * 4 + x - 1]
                        } else if column > 0 {
                            left_edge[y]
                        } else {
                            0
                        };
                        let probs = &t::BMODE_PROBS[up as usize][side as usize];
                        let mode = bits.tree(&t::BMODE_TREE, probs)? as u8;
                        block[y * 4 + x] = mode;
                        above[column][x] = mode;
                    }
                }
                
                
                
                left = [block[3], block[7], block[11], block[15]];
                modes.bmode[index] = block;
            } else {
                
                
                
                
                
                
                
                let stand_in = t::YMODE_TO_BMODE[ymode as usize];
                above[column] = [stand_in; 4];
                left = [stand_in; 4];
            }
            let _uv_start = bits.reads();
            modes.uv_mode[index] = bits.tree(&t::UV_MODE_TREE, &t::UV_MODE_PROBS)? as u8;
        }
    }
    modes.leftover = bits.bytes_left();
    Ok(modes)
}



pub struct Bool<'a> {
    data: &'a [u8],
    
    value: u32,
    
    range: u32,
    
    shifted: u32,
    
    
    
    
    past_end: usize,
    
    
    
    reads: usize,
}

impl<'a> Bool<'a> {
    pub fn new(data: &'a [u8]) -> Bool<'a> {
        let mut bits = Bool { data, value: 0, range: 255, shifted: 0, past_end: 0, reads: 0 };
        for _ in 0..2 {
            bits.value = (bits.value << 8) | bits.next_byte() as u32;
        }
        bits
    }

    fn next_byte(&mut self) -> u8 {
        let byte = self.data.first().copied().unwrap_or(0);
        if self.data.is_empty() {
            self.past_end += 1;
        } else {
            self.data = &self.data[1..];
        }
        byte
    }

    
    pub fn get(&mut self, probability: u32) -> u32 {
        self.reads += 1;
        let split = 1 + (((self.range - 1) * probability) >> 8);
        let big_split = split << 8;
        let bit;
        if self.value >= big_split {
            bit = 1;
            self.range -= split;
            self.value -= big_split;
        } else {
            bit = 0;
            self.range = split;
        }
        while self.range < 128 {
            self.value <<= 1;
            self.range <<= 1;
            self.shifted += 1;
            if self.shifted == 8 {
                self.shifted = 0;
                self.value |= self.next_byte() as u32;
            }
        }
        bit
    }

    
    
    pub fn tree(&mut self, tree: &[i8], probs: &[u8]) -> Result<i32, String> {
        self.tree_from(tree, probs, 0)
    }

    
    
    
    
    
    
    
    
    
    
    pub fn tree_from(&mut self, tree: &[i8], probs: &[u8], start: usize) -> Result<i32, String> {
        let mut node = start;
        loop {
            if node + 1 >= tree.len() {
                return Err(format!("vp8: tree node {node} runs past a {} entry tree", tree.len()));
            }
            let index = node >> 1;
            let probability = *probs
                .get(index)
                .ok_or_else(|| format!("vp8: tree node {node} wants probability {index} of {}", probs.len()))?;
            let bit = self.get(probability as u32) as usize;
            let next = tree[node + bit] as i32;
            if next <= 0 {
                return Ok(-next);
            }
            node = next as usize;
        }
    }

    
    pub fn bytes_left(&self) -> usize {
        self.data.len()
    }

    
    
    
    
    
    
    
    pub fn bits_left(&self) -> usize {
        
        
        
        (self.data.len() * 8).saturating_sub(self.shifted as usize)
    }

    
    pub fn reads(&self) -> usize {
        self.reads
    }

    
    pub fn past_end(&self) -> usize {
        self.past_end
    }

    
    pub fn flag(&mut self) -> Result<u32, String> {
        Ok(self.get(128))
    }

    
    pub fn literal(&mut self, n: u32) -> Result<u32, String> {
        if n > 32 {
            return Err(format!("vp8: a {n} bit literal"));
        }
        let mut value = 0u32;
        for _ in 0..n {
            value = (value << 1) | self.get(128);
        }
        Ok(value)
    }

    
    
    
    
    pub fn optional_signed(&mut self, n: u32) -> Result<i32, String> {
        if self.flag()? == 0 {
            return Ok(0);
        }
        let magnitude = self.literal(n)? as i32;
        Ok(if self.flag()? == 1 { -magnitude } else { magnitude })
    }
}



#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tokens {
    
    
    
    
    pub blocks_read: usize,
    
    pub blocks_with_coefficients: usize,
    
    pub coefficients: usize,
    
    
    pub largest: i32,
}












#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FirstPartition {
    pub header: Header,
    pub modes: Modes,
    pub tokens: Tokens,
    
    pub leftover: usize,
    
    
    
    
    pub bits_left: usize,
    
    
    
    pub past_end: usize,
}


pub fn first_partition(data: &[u8]) -> Result<FirstPartition, String> {
    let (header, mut bits) = begin(data)?;
    let modes = read_modes(&header, &mut bits)?;
    let leftover = bits.bytes_left();
    let bits_left = bits.bits_left();
    let mode_overrun = bits.past_end();
    let mut tokens_bits = token_readers(data, &header)?;
    let tokens = read_tokens(&header, &modes, &mut tokens_bits, None)?;
    Ok(FirstPartition {
        header,
        modes,
        tokens,
        leftover,
        bits_left,
        past_end: mode_overrun + token_overrun(&tokens_bits),
    })
}














pub fn token_readers<'a>(data: &'a [u8], header: &Header) -> Result<Vec<Bool<'a>>, String> {
    let count = header.partitions as usize;
    let first_end = 10usize
        .checked_add(header.first_partition_size as usize)
        .ok_or_else(|| "vp8: the first partition runs past the frame".to_string())?;
    if first_end > data.len() {
        return Err(format!(
            "vp8: the first partition ends at {first_end}, past the {} byte frame",
            data.len()
        ));
    }
    if count <= 1 {
        return Ok(vec![Bool::new(&data[first_end..])]);
    }
    let table = 3 * (count - 1);
    let table_end = first_end
        .checked_add(table)
        .filter(|end| *end <= data.len())
        .ok_or_else(|| {
            format!(
                "vp8: the {count} partition sizes need {table} bytes at {first_end}, past the {} byte frame",
                data.len()
            )
        })?;
    let mut readers = Vec::with_capacity(count);
    let mut at = table_end;
    for index in 0..count - 1 {
        let entry = first_end + 3 * index;
        let size = data[entry] as usize
            | (data[entry + 1] as usize) << 8
            | (data[entry + 2] as usize) << 16;
        let end = at.checked_add(size).filter(|end| *end <= data.len()).ok_or_else(|| {
            format!(
                "vp8: partition {index} is {size} bytes at {at}, past the {} byte frame",
                data.len()
            )
        })?;
        readers.push(Bool::new(&data[at..end]));
        at = end;
    }
    readers.push(Bool::new(&data[at..]));
    Ok(readers)
}



fn lookahead_excess(past_end: usize) -> usize {
    past_end.saturating_sub(1)
}










fn token_overrun(parts: &[Bool<'_>]) -> usize {
    parts
        .iter()
        .filter(|partition| partition.reads() > 0)
        .map(|partition| partition.past_end())
        .sum()
}


fn token_overrun_used(parts: &[Bool<'_>]) -> usize {
    parts
        .iter()
        .filter(|partition| partition.reads() > 0)
        .map(|partition| lookahead_excess(partition.past_end()))
        .sum()
}




#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coefficients {
    pub y2: Vec<Option<[i32; 16]>>,
    pub y: Vec<[[i32; 16]; 16]>,
    pub u: Vec<[[i32; 16]; 4]>,
    pub v: Vec<[[i32; 16]; 4]>,
}






fn read_tokens(
    header: &Header,
    modes: &Modes,
    parts: &mut [Bool<'_>],
    mut out: Option<&mut Coefficients>,
) -> Result<Tokens, String> {
    let mut tokens = Tokens::default();
    
    
    
    let _total = parts[0].bytes_left();
    let columns = modes.columns;
    let macroblocks = columns * modes.rows;
    if let Some(coefficients) = out.as_deref_mut() {
        coefficients.y2 = vec![None; macroblocks];
        coefficients.y = vec![[[0i32; 16]; 16]; macroblocks];
        coefficients.u = vec![[[0i32; 16]; 4]; macroblocks];
        coefficients.v = vec![[[0i32; 16]; 4]; macroblocks];
    }
    
    
    
    let mut y_above = vec![[0u8; 4]; columns];
    
    
    let mut u_above = vec![[0u8; 2]; columns];
    let mut v_above = vec![[0u8; 2]; columns];
    let mut y2_above = vec![0u8; columns];
    
    
    
    let partition_count = parts.len();
    for row in 0..modes.rows {
        
        let bits = &mut parts[row % partition_count];
        let mut y_left = [0u8; 4];
        let mut u_left = [0u8; 2];
        let mut v_left = [0u8; 2];
        let mut y2_left = 0u8;
        for column in 0..columns {
            let index = row * columns + column;
            let skipped = modes.skip[index];
            let luma = modes.ymode[index];
            if !skipped {
                if luma != B_PRED {
                    let context = y2_above[column] + y2_left;
                    let mut block = [0i32; 16];
                    let count = read_block(header, 1, context, 0, bits, &mut tokens, &mut block)?;
                    tokens.blocks_read += 1;
                    y2_above[column] = count;
                    y2_left = count;
                    if let Some(coefficients) = out.as_deref_mut() {
                        coefficients.y2[index] = Some(block);
                    }
                }
                for y in 0..4 {
                    for x in 0..4 {
                        let context = y_above[column][x] + y_left[y];
                        let mut block = [0i32; 16];
                        
                        
                        
                        
                        
                        
                        let kind = if luma != B_PRED { 0 } else { 3 };
                        let first = if luma != B_PRED { 1 } else { 0 };
                        let count = read_block(header, kind, context, first, bits, &mut tokens, &mut block)?;
                        tokens.blocks_read += 1;
                        y_above[column][x] = count;
                        y_left[y] = count;
                        if let Some(coefficients) = out.as_deref_mut() {
                            coefficients.y[index][y * 4 + x] = block;
                        }
                    }
                }
                for plane in 0..2 {
                    for y in 0..2 {
                        for x in 0..2 {
                            let context = if plane == 0 {
                                u_above[column][x] + u_left[y]
                            } else {
                                v_above[column][x] + v_left[y]
                            };
                            let mut block = [0i32; 16];
                            
                            let count = read_block(header, 2, context, 0, bits, &mut tokens, &mut block)?;
                            tokens.blocks_read += 1;
                            if plane == 0 {
                                u_above[column][x] = count;
                                u_left[y] = count;
                            } else {
                                v_above[column][x] = count;
                                v_left[y] = count;
                            }
                            if let Some(coefficients) = out.as_deref_mut() {
                                if plane == 0 {
                                    coefficients.u[index][y * 2 + x] = block;
                                } else {
                                    coefficients.v[index][y * 2 + x] = block;
                                }
                            }
                        }
                    }
                }
            } else {
                
                
                
                if luma != B_PRED {
                    y2_above[column] = 0;
                    y2_left = 0;
                }
                y_above[column] = [0; 4];
                y_left = [0; 4];
                u_above[column] = [0; 2];
                u_left = [0; 2];
                v_above[column] = [0; 2];
                v_left = [0; 2];
            }
        }
    }
    Ok(tokens)
}






fn read_block(
    header: &Header,
    kind: usize,
    context: u8,
    first: usize,
    bits: &mut Bool<'_>,
    tokens: &mut Tokens,
    out: &mut [i32; 16],
) -> Result<u8, String> {
    let mut non_zero = 0usize;
    let mut any_token = false;
    
    
    
    
    
    
    let mut category = context.min(2) as usize;
    let _start_bits = bits.reads();
    let mut position = first;
    let mut after_zero = false;
    while position < 16 {
        let band = t::COEFF_BANDS[position] as usize;
        let index = kind * (8 * 3 * 11) + band * (3 * 11) + category * 11;
        let probs = &header.coefficient_probs[index..index + 11];
        let start = if after_zero { 2 } else { 0 };
        let _r0 = bits.reads();
        let token = bits.tree_from(&t::TOKEN_TREE, probs, start)? as usize;
        let _r1 = bits.reads();
        if token == 11 {
            break;
        }
        any_token = true;
        if token == 0 {
            category = 0;
            after_zero = true;
            position += 1;
            continue;
        }
        after_zero = false;
        let mut magnitude = token as i32;
        if token > 4 {
            let category_bits = token - 4;
            let base = t::CAT_BASE[category_bits - 1] as i32;
            let mut extra = 0i32;
            
            
            
            
            for &probability in t::CAT_PROBS[category_bits - 1].iter() {
                if probability == 0 {
                    break;
                }
                extra = (extra << 1) | bits.get(probability as u32) as i32;
            }
            magnitude = base + extra;
        }
        let _r2 = bits.reads();
        let sign = bits.get(128);
        if sign == 1 {
            magnitude = -magnitude;
        }
        tokens.coefficients += 1;
        tokens.largest = tokens.largest.max(magnitude.abs());
        out[position] = magnitude;
        non_zero += 1;
        category = if magnitude.abs() == 1 { 1 } else { 2 };
        position += 1;
    }
    if non_zero > 0 {
        tokens.blocks_with_coefficients += 1;
    }
    
    
    Ok(if any_token { 1 } else { 0 })
}


















const WS_STRIDE: usize = 1 + 16 + 4;
const WS_ROWS: usize = 1 + 16;


const CHROMA_STRIDE: usize = 1 + 8;
const CHROMA_ROWS: usize = 1 + 8;



pub struct Plane {
    stride: usize,
    data: Vec<u8>,
}

impl Plane {
    pub fn new(width: usize, height: usize) -> Plane {
        let stride = width + 2;
        Plane { stride, data: vec![0u8; (height + 2) * stride] }
    }

    
    
    
    
    
    
    
    
    
    
    fn index(&self, x: isize, y: isize) -> usize {
        ((y + 1) as usize) * self.stride + (x + 1) as usize
    }

    pub fn get(&self, x: isize, y: isize) -> u8 {
        self.data[self.index(x, y)]
    }

    pub fn set(&mut self, x: isize, y: isize, value: u8) {
        let index = self.index(x, y);
        self.data[index] = value;
    }

    pub fn width(&self) -> usize {
        self.stride - 2
    }
}








fn luma_workspace(
    plane: &Plane,
    x0: isize,
    y0: isize,
    column: usize,
    row: usize,
    columns: usize,
) -> [u8; WS_STRIDE * WS_ROWS] {
    let mut ws = [0u8; WS_STRIDE * WS_ROWS];
    if row == 0 {
        for x in 1..WS_STRIDE {
            ws[x] = 127;
        }
    } else {
        for x in 0..16 {
            ws[1 + x] = plane.get(x0 + x as isize, y0 - 1);
        }
        
        
        if column + 1 == columns {
            for x in 0..4 {
                ws[17 + x] = ws[16];
            }
        } else {
            for x in 0..4 {
                ws[17 + x] = plane.get(x0 + 16 + x as isize, y0 - 1);
            }
        }
    }
    
    
    for by in 1..4 {
        for x in 17..WS_STRIDE {
            ws[by * 4 * WS_STRIDE + x] = ws[x];
        }
    }
    if column == 0 {
        for y in 1..WS_ROWS {
            ws[y * WS_STRIDE] = 129;
        }
    } else {
        for y in 0..16 {
            ws[(1 + y) * WS_STRIDE] = plane.get(x0 - 1, y0 + y as isize);
        }
    }
    ws[0] = if row == 0 {
        127
    } else if column == 0 {
        129
    } else {
        plane.get(x0 - 1, y0 - 1)
    };
    ws
}



fn chroma_workspace(
    plane: &Plane,
    x0: isize,
    y0: isize,
    column: usize,
    row: usize,
) -> [u8; CHROMA_STRIDE * CHROMA_ROWS] {
    let mut ws = [0u8; CHROMA_STRIDE * CHROMA_ROWS];
    if row == 0 {
        for x in 1..CHROMA_STRIDE {
            ws[x] = 127;
        }
    } else {
        for x in 0..8 {
            ws[1 + x] = plane.get(x0 + x as isize, y0 - 1);
        }
    }
    if column == 0 {
        for y in 1..CHROMA_ROWS {
            ws[y * CHROMA_STRIDE] = 129;
        }
    } else {
        for y in 0..8 {
            ws[(1 + y) * CHROMA_STRIDE] = plane.get(x0 - 1, y0 + y as isize);
        }
    }
    ws[0] = if row == 0 {
        127
    } else if column == 0 {
        129
    } else {
        plane.get(x0 - 1, y0 - 1)
    };
    ws
}

fn avg2(a: u8, b: u8) -> u8 {
    ((a as u16 + b as u16 + 1) >> 1) as u8
}

fn avg3(a: u8, b: u8, c: u8) -> u8 {
    ((a as u16 + 2 * b as u16 + c as u16 + 2) >> 2) as u8
}





fn predict_whole(ws: &mut [u8], stride: usize, size: usize, mode: u8, has_above: bool, has_left: bool) {
    let corner = ws[0];
    match mode {
        0 => {
            
            
            
            let mut sum = 0u32;
            let mut shift = if size == 8 { 2 } else { 3 };
            if has_left {
                for y in 1..=size {
                    sum += ws[y * stride] as u32;
                }
                shift += 1;
            }
            if has_above {
                for x in 1..=size {
                    sum += ws[x] as u32;
                }
                shift += 1;
            }
            let dc = if has_above || has_left {
                ((sum + (1 << (shift - 1))) >> shift) as u8
            } else {
                128
            };
            for y in 1..=size {
                for x in 1..=size {
                    ws[y * stride + x] = dc;
                }
            }
        }
        1 => {
            for y in 1..=size {
                for x in 1..=size {
                    ws[y * stride + x] = ws[x];
                }
            }
        }
        2 => {
            for y in 1..=size {
                let value = ws[y * stride];
                for x in 1..=size {
                    ws[y * stride + x] = value;
                }
            }
        }
        _ => {
            for y in 1..=size {
                for x in 1..=size {
                    let value = ws[x] as i32 + ws[y * stride] as i32 - corner as i32;
                    ws[y * stride + x] = value.clamp(0, 255) as u8;
                }
            }
        }
    }
}





fn predict_4(ws: &mut [u8], stride: usize, x0: usize, y0: usize, mode: u8) {
    let above: [u8; 8] = std::array::from_fn(|i| ws[(y0 - 1) * stride + x0 + i]);
    let left: [u8; 4] = std::array::from_fn(|i| ws[(y0 + i) * stride + x0 - 1]);
    let corner = ws[(y0 - 1) * stride + x0 - 1];
    
    
    
    let edge = [left[3], left[2], left[1], left[0], corner, above[0], above[1], above[2], above[3]];
    let mut out = [[0u8; 4]; 4];
    match mode {
        0 => {
            
            let sum: u32 = above[..4].iter().map(|v| *v as u32).sum::<u32>()
                + left.iter().map(|v| *v as u32).sum::<u32>()
                + 4;
            out = [[(sum >> 3) as u8; 4]; 4];
        }
        1 => {
            for y in 0..4 {
                for x in 0..4 {
                    out[y][x] = (above[x] as i32 + left[y] as i32 - corner as i32).clamp(0, 255) as u8;
                }
            }
        }
        2 => {
            let edges = [
                avg3(corner, above[0], above[1]),
                avg3(above[0], above[1], above[2]),
                avg3(above[1], above[2], above[3]),
                avg3(above[2], above[3], above[4]),
            ];
            for y in 0..4 {
                out[y] = edges;
            }
        }
        3 => {
            let rows = [
                avg3(corner, left[0], left[1]),
                avg3(left[0], left[1], left[2]),
                avg3(left[1], left[2], left[3]),
                avg3(left[2], left[3], left[3]),
            ];
            for y in 0..4 {
                out[y] = [rows[y]; 4];
            }
        }
        4 => {
            let edges = [
                avg3(above[0], above[1], above[2]),
                avg3(above[1], above[2], above[3]),
                avg3(above[2], above[3], above[4]),
                avg3(above[3], above[4], above[5]),
                avg3(above[4], above[5], above[6]),
                avg3(above[5], above[6], above[7]),
                avg3(above[6], above[7], above[7]),
            ];
            for y in 0..4 {
                for x in 0..4 {
                    out[y][x] = edges[y + x];
                }
            }
        }
        5 => {
            let edges = [
                avg3(edge[0], edge[1], edge[2]),
                avg3(edge[1], edge[2], edge[3]),
                avg3(edge[2], edge[3], edge[4]),
                avg3(edge[3], edge[4], edge[5]),
                avg3(edge[4], edge[5], edge[6]),
                avg3(edge[5], edge[6], edge[7]),
                avg3(edge[6], edge[7], edge[8]),
            ];
            for y in 0..4 {
                for x in 0..4 {
                    out[y][x] = edges[3 - y + x];
                }
            }
        }
        6 => {
            out[3][0] = avg3(edge[1], edge[2], edge[3]);
            out[2][0] = avg3(edge[2], edge[3], edge[4]);
            out[3][1] = avg3(edge[3], edge[4], edge[5]);
            out[1][0] = avg3(edge[3], edge[4], edge[5]);
            out[2][1] = avg2(edge[4], edge[5]);
            out[0][0] = avg2(edge[4], edge[5]);
            out[3][2] = avg3(edge[4], edge[5], edge[6]);
            out[1][1] = avg3(edge[4], edge[5], edge[6]);
            out[2][2] = avg2(edge[5], edge[6]);
            out[0][1] = avg2(edge[5], edge[6]);
            out[3][3] = avg3(edge[5], edge[6], edge[7]);
            out[1][2] = avg3(edge[5], edge[6], edge[7]);
            out[2][3] = avg2(edge[6], edge[7]);
            out[0][2] = avg2(edge[6], edge[7]);
            out[1][3] = avg3(edge[6], edge[7], edge[8]);
            out[0][3] = avg2(edge[7], edge[8]);
        }
        7 => {
            out[0][0] = avg2(above[0], above[1]);
            out[1][0] = avg3(above[0], above[1], above[2]);
            out[2][0] = avg2(above[1], above[2]);
            out[0][1] = avg2(above[1], above[2]);
            out[1][1] = avg3(above[1], above[2], above[3]);
            out[3][0] = avg3(above[1], above[2], above[3]);
            out[2][1] = avg2(above[2], above[3]);
            out[0][2] = avg2(above[2], above[3]);
            out[3][1] = avg3(above[2], above[3], above[4]);
            out[1][2] = avg3(above[2], above[3], above[4]);
            out[2][2] = avg2(above[3], above[4]);
            out[0][3] = avg2(above[3], above[4]);
            out[3][2] = avg3(above[3], above[4], above[5]);
            out[1][3] = avg3(above[3], above[4], above[5]);
            out[2][3] = avg3(above[4], above[5], above[6]);
            out[3][3] = avg3(above[5], above[6], above[7]);
        }
        8 => {
            out[3][0] = avg2(edge[0], edge[1]);
            out[3][1] = avg3(edge[0], edge[1], edge[2]);
            out[2][0] = avg2(edge[1], edge[2]);
            out[3][2] = avg2(edge[1], edge[2]);
            out[2][1] = avg3(edge[1], edge[2], edge[3]);
            out[3][3] = avg3(edge[1], edge[2], edge[3]);
            out[2][2] = avg2(edge[2], edge[3]);
            out[1][0] = avg2(edge[2], edge[3]);
            out[2][3] = avg3(edge[2], edge[3], edge[4]);
            out[1][1] = avg3(edge[2], edge[3], edge[4]);
            out[1][2] = avg2(edge[3], edge[4]);
            out[0][0] = avg2(edge[3], edge[4]);
            out[1][3] = avg3(edge[3], edge[4], edge[5]);
            out[0][1] = avg3(edge[3], edge[4], edge[5]);
            out[0][2] = avg3(edge[4], edge[5], edge[6]);
            out[0][3] = avg3(edge[5], edge[6], edge[7]);
        }
        _ => {
            out[0][0] = avg2(left[0], left[1]);
            out[0][1] = avg3(left[0], left[1], left[2]);
            out[0][2] = avg2(left[1], left[2]);
            out[1][0] = avg2(left[1], left[2]);
            out[0][3] = avg3(left[1], left[2], left[3]);
            out[1][1] = avg3(left[1], left[2], left[3]);
            out[1][2] = avg2(left[2], left[3]);
            out[2][0] = avg2(left[2], left[3]);
            out[1][3] = avg3(left[2], left[3], left[3]);
            out[2][1] = avg3(left[2], left[3], left[3]);
            out[2][2] = left[3];
            out[2][3] = left[3];
            out[3][0] = left[3];
            out[3][1] = left[3];
            out[3][2] = left[3];
            out[3][3] = left[3];
        }
    }
    for y in 0..4 {
        for x in 0..4 {
            ws[(y0 + y) * stride + x0 + x] = out[y][x];
        }
    }
}


fn add_residual(ws: &mut [u8], stride: usize, x0: usize, y0: usize, residual: &[i32; 16]) {
    for y in 0..4 {
        for x in 0..4 {
            let index = (y0 + y) * stride + x0 + x;
            ws[index] = (ws[index] as i32 + residual[y * 4 + x]).clamp(0, 255) as u8;
        }
    }
}


fn write_out(plane: &mut Plane, x0: isize, y0: isize, ws: &[u8], stride: usize, size: isize) {
    for y in 0..size {
        for x in 0..size {
            plane.set(x0 + x, y0 + y, ws[(1 + y as usize) * stride + 1 + x as usize]);
        }
    }
}


pub struct Planes {
    pub width: usize,
    pub height: usize,
    pub y: Plane,
    pub u: Plane,
    pub v: Plane,
}






pub fn decode_planes(data: &[u8]) -> Result<Planes, String> {
    let (header, mut bits) = begin(data)?;
    let modes = read_modes(&header, &mut bits)?;
    let mut coefficients = Coefficients::default();
    let mut tokens_bits = token_readers(data, &header)?;
    read_tokens(&header, &modes, &mut tokens_bits, Some(&mut coefficients))?;
    
    
    
    
    
    
    
    
    
    
    
    
    
    let overrun = lookahead_excess(bits.past_end()) + token_overrun_used(&tokens_bits);
    if overrun > 0 {
        return Err(format!(
            "webp: the bitstream asks for {overrun} bytes past the end of its partition"
        ));
    }

    let columns = modes.columns;
    
    
    
    
    let mut y = Plane::new(columns * 16, modes.rows * 16);
    let mut u = Plane::new(columns * 8, modes.rows * 8);
    let mut v = Plane::new(columns * 8, modes.rows * 8);
    for row in 0..modes.rows {
        for column in 0..columns {
            let index = row * columns + column;
            let x0 = (column * 16) as isize;
            let y0 = (row * 16) as isize;
            let has_above = row > 0;
            let has_left = column > 0;
            let dequant = Dequant::for_segment(&header, modes.segment[index] as usize);
            let luma_mode = modes.ymode[index];

            let mut ws = luma_workspace(&y, x0, y0, column, row, columns);
            if luma_mode == B_PRED {
                
                
                
                for by in 0..4 {
                    for bx in 0..4 {
                        let (wx, wy) = (1 + bx * 4, 1 + by * 4);
                        predict_4(&mut ws, WS_STRIDE, wx, wy, modes.bmode[index][by * 4 + bx]);
                        let block = dequantise(
                            &coefficients.y[index][by * 4 + bx],
                            dequant.y1_dc,
                            dequant.y1_ac,
                        );
                        let residual = inverse_dct(&block);
                        add_residual(&mut ws, WS_STRIDE, wx, wy, &residual);
                    }
                }
            } else {
                
                
                
                
                let mut dc_terms = [0i32; 16];
                if let Some(y2) = coefficients.y2[index] {
                    let block = dequantise(&y2, dequant.y2_dc, dequant.y2_ac);
                    dc_terms = inverse_wht(&block);
                }
                predict_whole(&mut ws, WS_STRIDE, 16, luma_mode, has_above, has_left);
                for by in 0..4 {
                    for bx in 0..4 {
                        let (wx, wy) = (1 + bx * 4, 1 + by * 4);
                        let mut block = dequantise(
                            &coefficients.y[index][by * 4 + bx],
                            dequant.y1_dc,
                            dequant.y1_ac,
                        );
                        block[0] = dc_terms[by * 4 + bx];
                        let residual = inverse_dct(&block);
                        add_residual(&mut ws, WS_STRIDE, wx, wy, &residual);
                    }
                }
            }
            write_out(&mut y, x0, y0, &ws, WS_STRIDE, 16);

            let chroma_mode = modes.uv_mode[index];
            for plane in 0..2 {
                let (target, blocks) = if plane == 0 {
                    (&mut u, &coefficients.u[index])
                } else {
                    (&mut v, &coefficients.v[index])
                };
                let cx0 = (column * 8) as isize;
                let cy0 = (row * 8) as isize;
                let mut ws = chroma_workspace(target, cx0, cy0, column, row);
                predict_whole(&mut ws, CHROMA_STRIDE, 8, chroma_mode, has_above, has_left);
                for by in 0..2 {
                    for bx in 0..2 {
                        let block = dequantise(&blocks[by * 2 + bx], dequant.uv_dc, dequant.uv_ac);
                        let residual = inverse_dct(&block);
                        add_residual(&mut ws, CHROMA_STRIDE, 1 + bx * 4, 1 + by * 4, &residual);
                    }
                }
                write_out(target, cx0, cy0, &ws, CHROMA_STRIDE, 8);
            }
        }
    }
    loop_filter(&mut y, &mut u, &mut v, &header, &modes, &coefficients);
    Ok(Planes { width: header.width as usize, height: header.height as usize, y, u, v })
}




fn yuv_to_rgb(y: u8, u: u8, v: u8) -> [u8; 3] {
    let mulhi = |sample: u8, coefficient: u32| ((sample as u32 * coefficient) >> 8) as i32;
    
    
    
    let clip = |value: i32| (value >> 6).clamp(0, 255) as u8;
    let luma = mulhi(y, 19077);
    let red = clip(luma + mulhi(v, 26149) - 14234);
    let green = clip(luma - mulhi(u, 6419) - mulhi(v, 13320) + 8708);
    let blue = clip(luma + mulhi(u, 33050) - 17685);
    [red, green, blue]
}














fn signed_byte(value: i32) -> i32 {
    value.clamp(-128, 127)
}

fn as_signed(sample: u8) -> i32 {
    sample as i32 - 128
}

fn as_sample(value: i32) -> u8 {
    (signed_byte(value) + 128) as u8
}

fn edge_diff(first: u8, second: u8) -> i32 {
    first.abs_diff(second) as i32
}






fn adjust(pixels: &mut [u8], q0: usize, stride: usize, outer_taps: bool) -> i32 {
    let p1 = as_signed(pixels[q0 - 2 * stride]);
    let p0 = as_signed(pixels[q0 - stride]);
    let q = as_signed(pixels[q0]);
    let q1 = as_signed(pixels[q0 + stride]);
    let outer = if outer_taps { signed_byte(p1 - q1) } else { 0 };
    let step = signed_byte(outer + 3 * (q - p0));
    let toward_q = signed_byte(step + 3) >> 3;
    let toward_p = signed_byte(step + 4) >> 3;
    pixels[q0] = as_sample(q - toward_p);
    pixels[q0 - stride] = as_sample(p0 + toward_q);
    toward_p
}



fn simple_threshold(pixels: &[u8], q0: usize, stride: usize, limit: i32) -> bool {
    edge_diff(pixels[q0 - stride], pixels[q0]) * 2
        + edge_diff(pixels[q0 - 2 * stride], pixels[q0 + stride]) / 2
        <= limit
}




fn should_filter(pixels: &[u8], q0: usize, stride: usize, interior: i32, limit: i32) -> bool {
    simple_threshold(pixels, q0, stride, limit)
        && edge_diff(pixels[q0 - 4 * stride], pixels[q0 - 3 * stride]) <= interior
        && edge_diff(pixels[q0 - 3 * stride], pixels[q0 - 2 * stride]) <= interior
        && edge_diff(pixels[q0 - 2 * stride], pixels[q0 - stride]) <= interior
        && edge_diff(pixels[q0 + 3 * stride], pixels[q0 + 2 * stride]) <= interior
        && edge_diff(pixels[q0 + 2 * stride], pixels[q0 + stride]) <= interior
        && edge_diff(pixels[q0 + stride], pixels[q0]) <= interior
}

fn high_edge_variance(pixels: &[u8], q0: usize, stride: usize, threshold: i32) -> bool {
    edge_diff(pixels[q0 - 2 * stride], pixels[q0 - stride]) > threshold
        || edge_diff(pixels[q0 + stride], pixels[q0]) > threshold
}


fn simple_segment(pixels: &mut [u8], q0: usize, stride: usize, limit: i32) {
    if simple_threshold(pixels, q0, stride, limit) {
        adjust(pixels, q0, stride, true);
    }
}



fn subblock_edge(pixels: &mut [u8], q0: usize, stride: usize, hev: i32, interior: i32, limit: i32) {
    if should_filter(pixels, q0, stride, interior, limit) {
        let variance = high_edge_variance(pixels, q0, stride, hev);
        let step = (adjust(pixels, q0, stride, variance) + 1) >> 1;
        if !variance {
            pixels[q0 + stride] = as_sample(as_signed(pixels[q0 + stride]) - step);
            pixels[q0 - 2 * stride] = as_sample(as_signed(pixels[q0 - 2 * stride]) + step);
        }
    }
}




fn macroblock_edge(pixels: &mut [u8], q0: usize, stride: usize, hev: i32, interior: i32, limit: i32) {
    if !should_filter(pixels, q0, stride, interior, limit) {
        return;
    }
    if high_edge_variance(pixels, q0, stride, hev) {
        adjust(pixels, q0, stride, true);
        return;
    }
    let p2 = as_signed(pixels[q0 - 3 * stride]);
    let p1 = as_signed(pixels[q0 - 2 * stride]);
    let p0 = as_signed(pixels[q0 - stride]);
    let q = as_signed(pixels[q0]);
    let q1 = as_signed(pixels[q0 + stride]);
    let q2 = as_signed(pixels[q0 + 2 * stride]);
    let weight = signed_byte(signed_byte(p1 - q1) + 3 * (q - p0));
    let step = signed_byte((27 * weight + 63) >> 7);
    pixels[q0] = as_sample(q - step);
    pixels[q0 - stride] = as_sample(p0 + step);
    let step = signed_byte((18 * weight + 63) >> 7);
    pixels[q0 + stride] = as_sample(q1 - step);
    pixels[q0 - 2 * stride] = as_sample(p1 + step);
    let step = signed_byte((9 * weight + 63) >> 7);
    pixels[q0 + 2 * stride] = as_sample(q2 - step);
    pixels[q0 - 3 * stride] = as_sample(p2 + step);
}



fn has_coefficients(coefficients: &Coefficients, index: usize) -> bool {
    let non_zero = |block: &[i32; 16]| block.iter().any(|&value| value != 0);
    coefficients.y2[index].map_or(false, |block| non_zero(&block))
        || coefficients.y[index].iter().any(non_zero)
        || coefficients.u[index].iter().any(non_zero)
        || coefficients.v[index].iter().any(non_zero)
}



fn filter_parameters(header: &Header, modes: &Modes, index: usize) -> (i32, i32, i32) {
    let mut level = header.filter.level as i32;
    if header.segmentation.enabled {
        let adjustment = header.segmentation.filter[modes.segment[index] as usize];
        level = if header.segmentation.absolute { adjustment } else { level + adjustment };
    }
    level = level.clamp(0, 63);
    level += header.filter.ref_delta[0];
    if modes.ymode[index] == B_PRED {
        level += header.filter.mode_delta[0];
    }
    let level = level.clamp(0, 63);
    if level == 0 {
        return (0, 0, 0);
    }
    let mut interior = level;
    let sharpness = header.filter.sharpness as i32;
    if sharpness > 0 {
        interior >>= if sharpness > 4 { 2 } else { 1 };
        interior = interior.min(9 - sharpness);
    }
    if interior == 0 {
        interior = 1;
    }
    let variance = if level >= 40 {
        2
    } else if level >= 15 {
        1
    } else {
        0
    };
    (level, interior, variance)
}


fn loop_filter(
    y: &mut Plane,
    u: &mut Plane,
    v: &mut Plane,
    header: &Header,
    modes: &Modes,
    coefficients: &Coefficients,
) {
    if header.filter.level == 0 {
        return;
    }
    let simple = header.filter.simple;
    let columns = modes.columns;
    for row in 0..modes.rows {
        for column in 0..columns {
            let index = row * columns + column;
            let (level, interior, variance) = filter_parameters(header, modes, index);
            if level == 0 {
                continue;
            }
            let macroblock_limit = (level + 2) * 2 + interior;
            let subblock_limit = level * 2 + interior;
            let subblocks = modes.ymode[index] == B_PRED
                || (!modes.skip[index] && has_coefficients(coefficients, index));
            let (x0, y0) = ((column * 16) as isize, (row * 16) as isize);
            let (cx0, cy0) = ((column * 8) as isize, (row * 8) as isize);
            let stride = y.stride;
            let chroma_stride = u.stride;

            
            
            
            
            if column > 0 {
                for i in 0..16 {
                    let q0 = y.index(x0, y0 + i as isize);
                    if simple {
                        simple_segment(&mut y.data, q0, 1, macroblock_limit);
                    } else {
                        macroblock_edge(&mut y.data, q0, 1, variance, interior, macroblock_limit);
                    }
                }
                if !simple {
                    for i in 0..8 {
                        let q0 = u.index(cx0, cy0 + i as isize);
                        macroblock_edge(&mut u.data, q0, 1, variance, interior, macroblock_limit);
                        let q0 = v.index(cx0, cy0 + i as isize);
                        macroblock_edge(&mut v.data, q0, 1, variance, interior, macroblock_limit);
                    }
                }
            }
            if subblocks {
                for x in [4isize, 8, 12] {
                    for i in 0..16 {
                        let q0 = y.index(x0 + x, y0 + i as isize);
                        if simple {
                            simple_segment(&mut y.data, q0, 1, subblock_limit);
                        } else {
                            subblock_edge(&mut y.data, q0, 1, variance, interior, subblock_limit);
                        }
                    }
                }
                if !simple {
                    for i in 0..8 {
                        let q0 = u.index(cx0 + 4, cy0 + i as isize);
                        subblock_edge(&mut u.data, q0, 1, variance, interior, subblock_limit);
                        let q0 = v.index(cx0 + 4, cy0 + i as isize);
                        subblock_edge(&mut v.data, q0, 1, variance, interior, subblock_limit);
                    }
                }
            }
            if row > 0 {
                for i in 0..16 {
                    let q0 = y.index(x0 + i as isize, y0);
                    if simple {
                        simple_segment(&mut y.data, q0, stride, macroblock_limit);
                    } else {
                        macroblock_edge(&mut y.data, q0, stride, variance, interior, macroblock_limit);
                    }
                }
                if !simple {
                    for i in 0..8 {
                        let q0 = u.index(cx0 + i as isize, cy0);
                        macroblock_edge(&mut u.data, q0, chroma_stride, variance, interior, macroblock_limit);
                        let q0 = v.index(cx0 + i as isize, cy0);
                        macroblock_edge(&mut v.data, q0, chroma_stride, variance, interior, macroblock_limit);
                    }
                }
            }
            if subblocks {
                for yy in [4isize, 8, 12] {
                    for i in 0..16 {
                        let q0 = y.index(x0 + i as isize, y0 + yy);
                        if simple {
                            simple_segment(&mut y.data, q0, stride, subblock_limit);
                        } else {
                            subblock_edge(&mut y.data, q0, stride, variance, interior, subblock_limit);
                        }
                    }
                }
                if !simple {
                    for i in 0..8 {
                        let q0 = u.index(cx0 + i as isize, cy0 + 4);
                        subblock_edge(&mut u.data, q0, chroma_stride, variance, interior, subblock_limit);
                        let q0 = v.index(cx0 + i as isize, cy0 + 4);
                        subblock_edge(&mut v.data, q0, chroma_stride, variance, interior, subblock_limit);
                    }
                }
            }
        }
    }
}









fn fancy(main: u8, side: u8, other_side: u8, corner: u8) -> u8 {
    let sum = 9 * main as u32 + 3 * side as u32 + 3 * other_side as u32 + corner as u32 + 8;
    (sum / 16) as u8
}





fn write_row(dst: &mut [u8], y: &[u8], main_u: &[u8], main_v: &[u8], far_u: &[u8], far_v: &[u8]) {
    let width = y.len();
    let chroma = main_u.len();
    let mut put = |x: usize, u: u8, v: u8| {
        let [r, g, b] = yuv_to_rgb(y[x], u, v);
        dst[x * 4] = r;
        dst[x * 4 + 1] = g;
        dst[x * 4 + 2] = b;
        dst[x * 4 + 3] = 255;
    };
    put(
        0,
        fancy(main_u[0], main_u[0], far_u[0], far_u[0]),
        fancy(main_v[0], main_v[0], far_v[0], far_v[0]),
    );
    let mut x = 1;
    let mut k = 0;
    while x < width {
        
        
        let k1 = if k + 1 < chroma { k + 1 } else { k };
        put(
            x,
            fancy(main_u[k], main_u[k1], far_u[k], far_u[k1]),
            fancy(main_v[k], main_v[k1], far_v[k], far_v[k1]),
        );
        x += 1;
        if x < width {
            put(
                x,
                fancy(main_u[k1], main_u[k], far_u[k1], far_u[k]),
                fancy(main_v[k1], main_v[k], far_v[k1], far_v[k]),
            );
            x += 1;
        }
        k += 1;
    }
}






pub fn decode(data: &[u8]) -> Result<super::Picture, String> {
    let planes = decode_planes(data)?;
    Ok(picture(&planes, None))
}





pub fn decode_file(data: &[u8]) -> Result<super::Picture, String> {
    let chunks = super::chunks(data)?;
    let body = chunks
        .iter()
        .find_map(|(chunk, body)| match chunk {
            super::Chunk::Vp8 => Some(*body),
            _ => None,
        })
        .ok_or_else(|| "webp: the file carries no lossy bitstream".to_string())?;
    let planes = decode_planes(body)?;
    let alpha = match chunks.iter().find_map(|(chunk, body)| match chunk {
        super::Chunk::Alpha => Some(*body),
        _ => None,
    }) {
        Some(chunk) => Some(alpha_plane(chunk, planes.width, planes.height)?),
        None => None,
    };
    Ok(picture(&planes, alpha.as_deref()))
}










pub fn alpha_plane(chunk: &[u8], width: usize, height: usize) -> Result<Vec<u8>, String> {
    let header = *chunk.first().ok_or_else(|| "webp: empty ALPH chunk".to_string())?;
    let method = header & 3;
    let filter = (header >> 2) & 3;
    let preprocessing = (header >> 4) & 3;
    if preprocessing > 1 {
        
        
        
        
        
        return Err(format!("webp: alpha pre-processing {preprocessing} is not defined"));
    }
    
    
    
    
    
    
    
    
    
    
    let samples = width * height;
    let mut plane = match method {
        0 => {
            let data = &chunk[1..];
            if data.len() < samples {
                return Err(format!(
                    "webp: the ALPH chunk holds {} bytes of uncompressed alpha, {width} x {height} needs {samples}",
                    data.len()
                ));
            }
            data[..samples].to_vec()
        }
        1 => {
            
            
            
            
            
            
            let header_bits = (width as u32 - 1) | ((height as u32 - 1) << 14) | (1 << 28);
            let mut body = Vec::with_capacity(chunk.len() + 5);
            body.push(0x2f);
            body.extend_from_slice(&header_bits.to_le_bytes());
            body.extend_from_slice(&chunk[1..]);
            let decoded = super::lossless::decode(&body)?;
            if decoded.width as usize != width || decoded.height as usize != height {
                return Err(format!(
                    "webp: the alpha plane decodes to {} x {}, the picture is {width} x {height}",
                    decoded.width, decoded.height
                ));
            }
            
            
            decoded.rgba.as_chunks::<4>().0.iter().map(|pixel| pixel[1]).collect()
        }
        other => return Err(format!("webp: alpha compression method {other} is not defined")),
    };
    unfilter_alpha(&mut plane, width, height, filter);
    Ok(plane)
}


fn unfilter_alpha(plane: &mut [u8], width: usize, height: usize, filter: u8) {
    if width == 0 || height == 0 {
        return;
    }
    
    
    
    
    
    
    
    
    
    match filter {
        0 => {}
        1 => {
            for row in 0..height {
                if row > 0 {
                    let index = row * width;
                    plane[index] = plane[index].wrapping_add(plane[index - width]);
                }
                for column in 1..width {
                    let index = row * width + column;
                    plane[index] = plane[index].wrapping_add(plane[index - 1]);
                }
            }
        }
        2 => {
            for column in 1..width {
                plane[column] = plane[column].wrapping_add(plane[column - 1]);
            }
            for row in 1..height {
                for column in 0..width {
                    let index = row * width + column;
                    plane[index] = plane[index].wrapping_add(plane[index - width]);
                }
            }
        }
        _ => {
            
            
            for row in 0..height {
                for column in 0..width {
                    let index = row * width + column;
                    let left = if column > 0 { plane[index - 1] as i32 } else { 0 };
                    let above = if row > 0 { plane[index - width] as i32 } else { 0 };
                    let above_left =
                        if row > 0 && column > 0 { plane[index - width - 1] as i32 } else { 0 };
                    let predicted = (left + above - above_left).clamp(0, 255) as u8;
                    plane[index] = plane[index].wrapping_add(predicted);
                }
            }
        }
    }
}



fn picture(planes: &Planes, alpha: Option<&[u8]>) -> super::Picture {
    let width = planes.width;
    let height = planes.height;
    let chroma_width = width.div_ceil(2);
    let chroma_height = height.div_ceil(2);
    let y_row = |row: usize| -> Vec<u8> {
        (0..width).map(|x| planes.y.get(x as isize, row as isize)).collect()
    };
    let u_row = |row: usize| -> Vec<u8> {
        (0..chroma_width).map(|x| planes.u.get(x as isize, row as isize)).collect()
    };
    let v_row = |row: usize| -> Vec<u8> {
        (0..chroma_width).map(|x| planes.v.get(x as isize, row as isize)).collect()
    };

    let mut rgba = vec![0u8; width * height * 4];
    
    let (u0, v0) = (u_row(0), v_row(0));
    write_row(&mut rgba[..width * 4], &y_row(0), &u0, &v0, &u0, &v0);

    
    
    let mut row = 1;
    while row + 1 < height {
        let near = (row - 1) / 2;
        let far = (near + 1).min(chroma_height - 1);
        let (un, vn) = (u_row(near), v_row(near));
        let (uf, vf) = (u_row(far), v_row(far));
        write_row(&mut rgba[row * width * 4..(row + 1) * width * 4], &y_row(row), &un, &vn, &uf, &vf);
        write_row(
            &mut rgba[(row + 1) * width * 4..(row + 2) * width * 4],
            &y_row(row + 1),
            &uf,
            &vf,
            &un,
            &vn,
        );
        row += 2;
    }
    if row < height {
        
        let last = chroma_height - 1;
        let (ul, vl) = (u_row(last), v_row(last));
        write_row(&mut rgba[row * width * 4..(row + 1) * width * 4], &y_row(row), &ul, &vl, &ul, &vl);
    }
    if let Some(alpha) = alpha {
        for (pixel, &value) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(alpha.iter()) {
            pixel[3] = value;
        }
    }
    super::Picture {
        width: width as u32,
        height: height as u32,
        rgba,
        alpha: alpha.is_some(),
    }
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dequant {
    pub y1_dc: i32,
    pub y1_ac: i32,
    pub y2_dc: i32,
    pub y2_ac: i32,
    pub uv_dc: i32,
    pub uv_ac: i32,
}

impl Dequant {
    
    
    
    pub fn new(header: &Header) -> Dequant {
        Self::for_segment(header, 0)
    }

    
    
    
    
    
    
    
    
    pub fn for_segment(header: &Header, segment: usize) -> Dequant {
        let frame = header.quantizer.base as i32;
        let base = if header.segmentation.enabled {
            let level = header.segmentation.quantizer[segment.min(3)];
            if header.segmentation.absolute { level } else { level + frame }
        } else {
            frame
        };
        let delta = header.quantizer.delta;
        let index = |offset: i32| (base + offset).clamp(0, 127) as usize;
        
        
        let y1_dc = index(delta[0]);
        let y1_ac = index(0);
        let y2_dc = index(delta[1]);
        let y2_ac = index(delta[2]);
        let uv_dc = index(delta[3]);
        let uv_ac = index(delta[4]);
        Dequant {
            y1_dc: t::DC_QUANT[y1_dc] as i32,
            y1_ac: t::AC_QUANT[y1_ac] as i32,
            y2_dc: t::DC_QUANT[y2_dc] as i32 * 2,
            
            
            y2_ac: (t::AC_QUANT[y2_ac] as i32 * 155 / 100).max(8),
            uv_dc: (t::DC_QUANT[uv_dc] as i32).min(132),
            uv_ac: t::AC_QUANT[uv_ac] as i32,
        }
    }
}



pub fn dequantise(block: &[i32; 16], dc: i32, ac: i32) -> [i32; 16] {
    let mut out = [0i32; 16];
    for position in 0..16 {
        let coefficient = block[position];
        if coefficient != 0 {
            let factor = if position == 0 { dc } else { ac };
            out[t::ZIGZAG[position] as usize] = coefficient * factor;
        }
    }
    out
}



pub fn inverse_wht(block: &[i32; 16]) -> [i32; 16] {
    let mut column = [0i32; 16];
    for i in 0..4 {
        let a0 = block[i] + block[12 + i];
        let a1 = block[4 + i] + block[8 + i];
        let a2 = block[4 + i] - block[8 + i];
        let a3 = block[i] - block[12 + i];
        column[i] = a0 + a1;
        column[8 + i] = a0 - a1;
        column[4 + i] = a3 + a2;
        column[12 + i] = a3 - a2;
    }
    let mut out = [0i32; 16];
    for i in 0..4 {
        let dc = column[i * 4] + 3;
        let a0 = dc + column[3 + i * 4];
        let a1 = column[1 + i * 4] + column[2 + i * 4];
        let a2 = column[1 + i * 4] - column[2 + i * 4];
        let a3 = dc - column[3 + i * 4];
        out[i * 4] = (a0 + a1) >> 3;
        out[i * 4 + 1] = (a3 + a2) >> 3;
        out[i * 4 + 2] = (a0 - a1) >> 3;
        out[i * 4 + 3] = (a3 - a2) >> 3;
    }
    out
}



pub fn inverse_dct(block: &[i32; 16]) -> [i32; 16] {
    
    
    let mul1 = |a: i32| ((a * 20091) >> 16) + a;
    let mul2 = |a: i32| (a * 35468) >> 16;
    let mut column = [0i32; 16];
    for i in 0..4 {
        let a = block[i] + block[8 + i];
        let b = block[i] - block[8 + i];
        let c = mul2(block[4 + i]) - mul1(block[12 + i]);
        let d = mul1(block[4 + i]) + mul2(block[12 + i]);
        column[i] = a + d;
        column[4 + i] = b + c;
        column[8 + i] = b - c;
        column[12 + i] = a - d;
    }
    let mut out = [0i32; 16];
    for i in 0..4 {
        let base = i * 4;
        let dc = column[base] + 4;
        let a = dc + column[base + 2];
        let b = dc - column[base + 2];
        let c = mul2(column[base + 1]) - mul1(column[base + 3]);
        let d = mul1(column[base + 1]) + mul2(column[base + 3]);
        out[base] = (a + d) >> 3;
        out[base + 1] = (b + c) >> 3;
        out[base + 2] = (b - c) >> 3;
        out[base + 3] = (a - d) >> 3;
    }
    out
}

