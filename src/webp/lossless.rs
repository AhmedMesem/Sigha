

































use super::Picture;


const MAX_CODE_LEN: u32 = 15;




const PLANE_CODES: [(i8, i8); 120] = [
    (0, 1), (1, 0), (1, 1), (-1, 1), (0, 2), (2, 0), (1, 2), (-1, 2),
    (2, 1), (-2, 1), (2, 2), (-2, 2), (0, 3), (3, 0), (1, 3), (-1, 3),
    (3, 1), (-3, 1), (2, 3), (-2, 3), (3, 2), (-3, 2), (0, 4), (4, 0),
    (1, 4), (-1, 4), (4, 1), (-4, 1), (3, 3), (-3, 3), (2, 4), (-2, 4),
    (4, 2), (-4, 2), (0, 5), (3, 4), (-3, 4), (4, 3), (-4, 3), (5, 0),
    (1, 5), (-1, 5), (5, 1), (-5, 1), (2, 5), (-2, 5), (5, 2), (-5, 2),
    (4, 4), (-4, 4), (3, 5), (-3, 5), (5, 3), (-5, 3), (0, 6), (6, 0),
    (1, 6), (-1, 6), (6, 1), (-6, 1), (2, 6), (-2, 6), (6, 2), (-6, 2),
    (4, 5), (-4, 5), (5, 4), (-5, 4), (3, 6), (-3, 6), (6, 3), (-6, 3),
    (0, 7), (7, 0), (1, 7), (-1, 7), (5, 5), (-5, 5), (7, 1), (-7, 1),
    (4, 6), (-4, 6), (6, 4), (-6, 4), (2, 7), (-2, 7), (7, 2), (-7, 2),
    (3, 7), (-3, 7), (7, 3), (-7, 3), (5, 6), (-5, 6), (6, 5), (-6, 5),
    (8, 0), (4, 7), (-4, 7), (7, 4), (-7, 4), (8, 1), (8, 2), (6, 6),
    (-6, 6), (8, 3), (5, 7), (-5, 7), (7, 5), (-7, 5), (8, 4), (6, 7),
    (-6, 7), (7, 6), (-7, 6), (8, 5), (7, 7), (-7, 7), (8, 6), (8, 7),
];





pub fn decode(body: &[u8]) -> Result<Picture, String> {
    let mut bits = Bits::new(body);
    if bits.read(8)? != 0x2f {
        return Err("vp8l: the bitstream does not begin with the 0x2f signature".to_string());
    }
    let width = bits.read(14)? + 1;
    let height = bits.read(14)? + 1;
    let alpha_flag = bits.read(1)? == 1;
    let version = bits.read(3)?;
    if version != 0 {
        return Err(format!(
            "vp8l: bitstream version {version}; the format defines only version 0"
        ));
    }
    if width as u64 * height as u64 > crate::util::MAX_PIXELS {
        return Err(format!(
            "vp8l: the header claims {width} x {height} pixels, past the {} megapixel limit",
            crate::util::MAX_PIXELS / 1_000_000
        ));
    }

    let (pixels, decoded_width) = stream(&mut bits, width, height, true)?;
    if decoded_width != width || pixels.len() != width as usize * height as usize {
        return Err(format!(
            "vp8l: the bitstream decodes to {} x {} pixels, its header says {width} x {height}",
            decoded_width,
            pixels.len() / decoded_width.max(1) as usize
        ));
    }

    
    
    
    
    let mut alpha = alpha_flag;
    let mut rgba = Vec::with_capacity(pixels.len() * 4);
    for &p in &pixels {
        let a = (p >> 24) as u8;
        if a != 255 {
            alpha = true;
        }
        rgba.push((p >> 16) as u8);
        rgba.push((p >> 8) as u8);
        rgba.push(p as u8);
        rgba.push(a);
    }
    Ok(Picture { width, height, rgba, alpha })
}








fn stream(bits: &mut Bits, width: u32, height: u32, top: bool) -> Result<(Vec<u32>, u32), String> {
    if width == 0 || height == 0 {
        return Err(format!("vp8l: an image of {width} x {height} pixels"));
    }
    if width as u64 * height as u64 > crate::util::MAX_PIXELS {
        return Err("vp8l: a sub-image past the megapixel limit".to_string());
    }

    let mut w = width;
    let mut transforms: Vec<Transform> = Vec::new();
    if top {
        let mut seen = [false; 4];
        while bits.read(1)? == 1 {
            let kind = bits.read(2)?;
            if seen[kind as usize] {
                return Err(format!("vp8l: transform {kind} appears twice in one picture"));
            }
            seen[kind as usize] = true;
            match kind {
                0 | 1 => {
                    let size_bits = bits.read(3)? + 2;
                    let tw = subsample(w, size_bits);
                    let th = subsample(height, size_bits);
                    let (data, _) = stream(bits, tw, th, false)?;
                    transforms.push(if kind == 0 {
                        Transform::Predictor { size_bits, tw, data }
                    } else {
                        Transform::CrossColour { size_bits, tw, data }
                    });
                }
                2 => transforms.push(Transform::SubtractGreen),
                _ => {
                    let colours = bits.read(8)? + 1;
                    let (table, _) = stream(bits, colours, 1, false)?;
                    
                    
                    let mut table = table;
                    for i in 1..table.len() {
                        table[i] = add_argb(table[i], table[i - 1]);
                    }
                    
                    
                    let width_bits = if colours > 16 {
                        0
                    } else if colours > 4 {
                        1
                    } else if colours > 2 {
                        2
                    } else {
                        3
                    };
                    transforms.push(Transform::Palette { width_bits, table, width: w });
                    w = subsample(w, width_bits);
                }
            }
        }
    }

    let cache_bits = if bits.read(1)? == 1 {
        let n = bits.read(4)?;
        if !(1..=11).contains(&n) {
            return Err(format!("vp8l: a colour cache of {n} bits; the format allows 1 to 11"));
        }
        n
    } else {
        0
    };

    let groups = read_groups(bits, w, height, cache_bits, top)?;
    let mut pixels = read_pixels(bits, w, height, cache_bits, &groups)?;

    let mut current = w;
    for transform in transforms.iter().rev() {
        match transform {
            Transform::Palette { width_bits, table, width } => {
                pixels = expand_palette(&pixels, *width, height, *width_bits, table);
                current = *width;
            }
            Transform::SubtractGreen => undo_subtract_green(&mut pixels),
            Transform::CrossColour { size_bits, tw, data } => {
                undo_cross_colour(&mut pixels, current as usize, height, *size_bits, *tw, data)
            }
            Transform::Predictor { size_bits, tw, data } => {
                undo_predictor(&mut pixels, current as usize, height, *size_bits, *tw, data)
            }
        }
    }
    Ok((pixels, current))
}


enum Transform {
    
    Predictor { size_bits: u32, tw: u32, data: Vec<u32> },
    
    CrossColour { size_bits: u32, tw: u32, data: Vec<u32> },
    
    SubtractGreen,
    
    Palette { width_bits: u32, table: Vec<u32>, width: u32 },
}



struct Groups {
    list: Vec<Group>,
    meta: Option<Meta>,
}

struct Group {
    green: Huff,
    red: Huff,
    blue: Huff,
    alpha: Huff,
    dist: Huff,
}

struct Meta {
    bits: u32,
    w: usize,
    map: Vec<u16>,
}


fn read_groups(
    bits: &mut Bits,
    w: u32,
    height: u32,
    cache_bits: u32,
    top: bool,
) -> Result<Groups, String> {
    
    
    let green_alphabet = 256 + 24 + if cache_bits > 0 { 1 << cache_bits } else { 0 };

    let mut meta = None;
    let mut count = 1usize;
    if top && bits.read(1)? == 1 {
        let size_bits = bits.read(3)? + 2;
        let mw = subsample(w, size_bits);
        let mh = subsample(height, size_bits);
        let (data, _) = stream(bits, mw, mh, false)?;
        
        let mut map = Vec::with_capacity(data.len());
        let mut highest = 0u16;
        for &p in &data {
            let group = ((((p >> 16) & 0xff) as u16) << 8) | (((p >> 8) & 0xff) as u16);
            if group > highest {
                highest = group;
            }
            map.push(group);
        }
        count = highest as usize + 1;
        meta = Some(Meta { bits: size_bits, w: mw as usize, map });
    }

    let mut list = Vec::with_capacity(count);
    for _ in 0..count {
        list.push(Group {
            green: read_code(bits, green_alphabet)?,
            red: read_code(bits, 256)?,
            blue: read_code(bits, 256)?,
            alpha: read_code(bits, 256)?,
            dist: read_code(bits, 40)?,
        });
    }
    Ok(Groups { list, meta })
}







#[derive(Debug)]
enum Huff {
    One(u32),
    Table { bits: u32, table: Vec<u32> },
}

impl Huff {
    fn decode(&self, bits: &mut Bits) -> Result<u32, String> {
        match self {
            Huff::One(symbol) => Ok(*symbol),
            Huff::Table { bits: n, table } => {
                let entry = table[bits.peek(*n) as usize];
                let len = entry >> 16;
                if len == 0 {
                    return Err("vp8l: a Huffman code the tree does not define".to_string());
                }
                if len as usize > bits.left() {
                    return Err("vp8l: the bitstream ends inside a Huffman code".to_string());
                }
                bits.skip(len);
                Ok(entry & 0xffff)
            }
        }
    }
}



fn read_code(bits: &mut Bits, alphabet: u32) -> Result<Huff, String> {
    if bits.read(1)? == 1 {
        let symbols = bits.read(1)? + 1;
        let wide = bits.read(1)?;
        let first = bits.read(if wide == 1 { 8 } else { 1 })?;
        if first >= alphabet {
            return Err(format!(
                "vp8l: symbol {first} is outside an alphabet of {alphabet}"
            ));
        }
        if symbols == 1 {
            return Ok(Huff::One(first));
        }
        let second = bits.read(8)?;
        if second >= alphabet {
            return Err(format!(
                "vp8l: symbol {second} is outside an alphabet of {alphabet}"
            ));
        }
        let mut lengths = vec![0u16; alphabet as usize];
        lengths[first as usize] = 1;
        lengths[second as usize] = 1;
        return build(&lengths);
    }

    
    
    
    
    const ORDER: [usize; 19] = [
        17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ];
    let count = bits.read(4)? + 4;
    let mut code_length_lengths = vec![0u16; 19];
    for &slot in ORDER.iter().take(count as usize) {
        code_length_lengths[slot] = bits.read(3)? as u16;
    }
    let tree = build(&code_length_lengths)?;

    
    
    let max_symbol = if bits.read(1)? == 1 {
        let nbits = 2 + 2 * bits.read(3)?;
        let extra = bits.read(nbits)?;
        if extra > alphabet - 2 {
            return Err(format!(
                "vp8l: {extra} code lengths past the end of an alphabet of {alphabet}"
            ));
        }
        2 + extra
    } else {
        alphabet
    };

    let mut lengths = vec![0u16; alphabet as usize];
    let mut previous = 8u16;
    let mut symbol = 0u32;
    let mut left = max_symbol;
    while symbol < alphabet && left > 0 {
        left -= 1;
        let code = tree.decode(bits)?;
        if code < 16 {
            lengths[symbol as usize] = code as u16;
            if code != 0 {
                previous = code as u16;
            }
            symbol += 1;
        } else {
            let (extra_bits, base, repeat_previous) = match code {
                16 => (2, 3, true),
                17 => (3, 3, false),
                18 => (7, 11, false),
                _ => return Err(format!("vp8l: code-length symbol {code} is not defined")),
            };
            let repeat = bits.read(extra_bits)? + base;
            if symbol + repeat > alphabet {
                return Err("vp8l: a code-length run past the end of its alphabet".to_string());
            }
            let value = if repeat_previous { previous } else { 0 };
            for _ in 0..repeat {
                lengths[symbol as usize] = value;
                symbol += 1;
            }
        }
    }
    build(&lengths)
}







fn build(lengths: &[u16]) -> Result<Huff, String> {
    let mut count = [0u32; MAX_CODE_LEN as usize + 1];
    let mut symbols = 0usize;
    let mut only = 0u32;
    let mut longest = 0u32;
    for (symbol, &len) in lengths.iter().enumerate() {
        if len == 0 {
            continue;
        }
        if len > MAX_CODE_LEN as u16 {
            return Err(format!("vp8l: a Huffman code of {len} bits; the format allows 15"));
        }
        count[len as usize] += 1;
        symbols += 1;
        only = symbol as u32;
        if len as u32 > longest {
            longest = len as u32;
        }
    }
    if symbols == 0 {
        return Err("vp8l: a Huffman tree with no symbols".to_string());
    }
    if symbols == 1 {
        return Ok(Huff::One(only));
    }
    let mut used = 0u64;
    for len in 1..=longest as usize {
        used += (count[len] as u64) << (longest as usize - len);
    }
    if used != 1u64 << longest {
        return Err("vp8l: a Huffman tree that does not fill its code space".to_string());
    }

    let mut next = [0u32; MAX_CODE_LEN as usize + 1];
    let mut code = 0u32;
    for len in 1..=MAX_CODE_LEN as usize {
        code = (code + count[len - 1]) << 1;
        next[len] = code;
    }

    let size = 1usize << longest;
    let mut table = vec![0u32; size];
    for (symbol, &len) in lengths.iter().enumerate() {
        if len == 0 {
            continue;
        }
        let len = len as u32;
        let canonical = next[len as usize];
        next[len as usize] += 1;
        let reversed = reverse(canonical, len);
        let entry = (len << 16) | symbol as u32;
        let step = 1usize << len;
        let mut at = reversed as usize;
        while at < size {
            table[at] = entry;
            at += step;
        }
    }
    Ok(Huff::Table { bits: longest, table })
}


fn reverse(mut value: u32, n: u32) -> u32 {
    let mut out = 0u32;
    for _ in 0..n {
        out = (out << 1) | (value & 1);
        value >>= 1;
    }
    out
}


fn read_pixels(
    bits: &mut Bits,
    w: u32,
    height: u32,
    cache_bits: u32,
    groups: &Groups,
) -> Result<Vec<u32>, String> {
    let width = w as usize;
    let total = width * height as usize;
    let mut out = vec![0u32; total];

    let cache_len = if cache_bits > 0 { 1usize << cache_bits } else { 0 };
    let mut cache = vec![0u32; cache_len];
    let cache_shift = 32 - cache_bits;

    let mut group = 0usize;
    let mut trees = &groups.list[0];
    let mut at = 0usize;
    while at < total {
        if let Some(meta) = &groups.meta {
            let x = at % width;
            let y = at / width;
            let found = meta.map[(y >> meta.bits) * meta.w + (x >> meta.bits)] as usize;
            if found != group {
                group = found;
                trees = groups.list.get(group).ok_or_else(|| {
                    format!("vp8l: the meta-Huffman map names group {group}, the file has {}", groups.list.len())
                })?;
            }
        }

        let code = trees.green.decode(bits)?;
        if code < 256 {
            let red = trees.red.decode(bits)?;
            let blue = trees.blue.decode(bits)?;
            let alpha = trees.alpha.decode(bits)?;
            let pixel = (alpha << 24) | (red << 16) | (code << 8) | blue;
            out[at] = pixel;
            if cache_bits > 0 {
                cache[(pixel.wrapping_mul(0x1e35_a7bd) >> cache_shift) as usize] = pixel;
            }
            at += 1;
        } else if code < 280 {
            let length = prefix_value(bits, code - 256)? as usize;
            let distance_symbol = trees.dist.decode(bits)?;
            let distance_code = prefix_value(bits, distance_symbol)?;
            let distance = plane_distance(distance_code, width)?;
            if distance > at {
                return Err(format!(
                    "vp8l: a backward reference reaches {distance} pixels back at pixel {at}"
                ));
            }
            if at + length > total {
                return Err(format!(
                    "vp8l: a backward reference of {length} pixels runs past the picture at pixel {at}"
                ));
            }
            for step in 0..length {
                let pixel = out[at + step - distance];
                out[at + step] = pixel;
                if cache_bits > 0 {
                    cache[(pixel.wrapping_mul(0x1e35_a7bd) >> cache_shift) as usize] = pixel;
                }
            }
            at += length;
        } else {
            let index = (code - 280) as usize;
            if index >= cache.len() {
                return Err(format!(
                    "vp8l: colour cache index {index}, the cache holds {} entries",
                    cache.len()
                ));
            }
            out[at] = cache[index];
            at += 1;
        }
    }
    Ok(out)
}



fn prefix_value(bits: &mut Bits, code: u32) -> Result<u32, String> {
    if code < 4 {
        return Ok(code + 1);
    }
    let extra_bits = (code - 2) >> 1;
    let base = (2 + (code & 1)) << extra_bits;
    Ok(base + bits.read(extra_bits)? + 1)
}




fn plane_distance(code: u32, width: usize) -> Result<usize, String> {
    if code > 120 {
        return Ok(code as usize - 120);
    }
    let (x, y) = PLANE_CODES[code as usize - 1];
    let distance = x as isize + y as isize * width as isize;
    Ok(if distance < 1 { 1 } else { distance as usize })
}


fn expand_palette(packed: &[u32], width: u32, height: u32, width_bits: u32, table: &[u32]) -> Vec<u32> {
    let w = width as usize;
    let per_byte = 1usize << width_bits;
    let bits_per_index = 8 / per_byte;
    let mask = (1u32 << bits_per_index) - 1;
    let packed_width = subsample(width, width_bits) as usize;
    let mut out = vec![0u32; w * height as usize];
    for y in 0..height as usize {
        for x in 0..w {
            
            
            let byte = (packed[y * packed_width + x / per_byte] >> 8) & 0xff;
            let index = (byte >> ((x % per_byte) * bits_per_index)) & mask;
            out[y * w + x] = table.get(index as usize).copied().unwrap_or(0);
        }
    }
    out
}


fn undo_subtract_green(pixels: &mut [u32]) {
    for p in pixels.iter_mut() {
        let green = (*p >> 8) & 0xff;
        let red = (((*p >> 16) & 0xff) + green) & 0xff;
        let blue = ((*p & 0xff) + green) & 0xff;
        *p = (*p & 0xff00_ff00) | (red << 16) | blue;
    }
}




fn undo_cross_colour(pixels: &mut [u32], width: usize, height: u32, size_bits: u32, tw: u32, data: &[u32]) {
    for y in 0..height as usize {
        for x in 0..width {
            let i = y * width + x;
            let p = pixels[i];
            let m = data[(y >> size_bits) * tw as usize + (x >> size_bits)];
            let green = ((p >> 8) & 0xff) as u8 as i8 as i32;
            let green_to_red = (m & 0xff) as u8 as i8 as i32;
            let green_to_blue = ((m >> 8) & 0xff) as u8 as i8 as i32;
            let red_to_blue = ((m >> 16) & 0xff) as u8 as i8 as i32;
            let red = (((p >> 16) & 0xff) as i32 + colour_delta(green_to_red, green)) & 0xff;
            let blue = ((p & 0xff) as i32
                + colour_delta(green_to_blue, green)
                + colour_delta(red_to_blue, red as u8 as i8 as i32))
                & 0xff;
            pixels[i] = (p & 0xff00_ff00) | ((red as u32) << 16) | blue as u32;
        }
    }
}

fn colour_delta(multiplier: i32, colour: i32) -> i32 {
    (multiplier * colour) >> 5
}








fn undo_predictor(pixels: &mut [u32], width: usize, height: u32, size_bits: u32, tw: u32, data: &[u32]) {
    const BLACK: u32 = 0xff00_0000;
    for y in 0..height as usize {
        for x in 0..width {
            let i = y * width + x;
            let predicted = if y == 0 && x == 0 {
                BLACK
            } else if y == 0 {
                pixels[i - 1]
            } else if x == 0 {
                pixels[i - width]
            } else {
                
                
                
                let left = pixels[i - 1];
                let top = pixels[i - width];
                let top_left = pixels[i - width - 1];
                let top_right = pixels[i - width + 1];
                let mode = (data[(y >> size_bits) * tw as usize + (x >> size_bits)] >> 8) & 0xff;
                predict(mode, left, top, top_left, top_right)
            };
            pixels[i] = add_argb(pixels[i], predicted);
        }
    }
}

fn predict(mode: u32, left: u32, top: u32, top_left: u32, top_right: u32) -> u32 {
    match mode {
        0 => 0xff00_0000,
        1 => left,
        2 => top,
        3 => top_right,
        4 => top_left,
        5 => average(average(left, top_right), top),
        6 => average(left, top_left),
        7 => average(left, top),
        8 => average(top_left, top),
        9 => average(top, top_right),
        10 => average(average(left, top_left), average(top, top_right)),
        11 => select(top, left, top_left),
        12 => clamp_add_subtract(left, top, top_left),
        13 => clamp_add_subtract_half(left, top, top_left),
        
        
        _ => 0,
    }
}


fn average(a: u32, b: u32) -> u32 {
    let mut out = 0u32;
    for shift in [0u32, 8, 16, 24] {
        let x = (a >> shift) & 0xff;
        let y = (b >> shift) & 0xff;
        out |= ((x + y) >> 1) << shift;
    }
    out
}



fn select(top: u32, left: u32, top_left: u32) -> u32 {
    let mut towards_left = 0i32;
    let mut towards_top = 0i32;
    for shift in [0u32, 8, 16, 24] {
        let l = ((left >> shift) & 0xff) as i32;
        let t = ((top >> shift) & 0xff) as i32;
        let tl = ((top_left >> shift) & 0xff) as i32;
        let estimate = l + t - tl;
        towards_left += (estimate - l).abs();
        towards_top += (estimate - t).abs();
    }
    if towards_left < towards_top {
        left
    } else {
        top
    }
}


fn clamp_add_subtract(left: u32, top: u32, top_left: u32) -> u32 {
    let mut out = 0u32;
    for shift in [0u32, 8, 16, 24] {
        let l = ((left >> shift) & 0xff) as i32;
        let t = ((top >> shift) & 0xff) as i32;
        let tl = ((top_left >> shift) & 0xff) as i32;
        out |= ((l + t - tl).clamp(0, 255) as u32) << shift;
    }
    out
}



fn clamp_add_subtract_half(left: u32, top: u32, top_left: u32) -> u32 {
    let mut out = 0u32;
    for shift in [0u32, 8, 16, 24] {
        let l = ((left >> shift) & 0xff) as i32;
        let t = ((top >> shift) & 0xff) as i32;
        let tl = ((top_left >> shift) & 0xff) as i32;
        let mean = (l + t) / 2;
        out |= ((mean + (mean - tl) / 2).clamp(0, 255) as u32) << shift;
    }
    out
}


fn add_argb(a: u32, b: u32) -> u32 {
    let mut out = 0u32;
    for shift in [0u32, 8, 16, 24] {
        let x = ((a >> shift) & 0xff) as u8;
        let y = ((b >> shift) & 0xff) as u8;
        out |= (x.wrapping_add(y) as u32) << shift;
    }
    out
}



fn subsample(size: u32, bits: u32) -> u32 {
    (size + (1 << bits) - 1) >> bits
}


struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8]) -> Bits<'a> {
        Bits { data, pos: 0 }
    }

    fn left(&self) -> usize {
        self.data.len() * 8 - self.pos
    }

    
    
    
    
    fn peek(&self, n: u32) -> u32 {
        let byte = self.pos >> 3;
        let mut window = 0u64;
        for i in 0..5 {
            if let Some(&b) = self.data.get(byte + i) {
                window |= (b as u64) << (8 * i);
            }
        }
        ((window >> (self.pos & 7)) & ((1u64 << n) - 1)) as u32
    }

    fn skip(&mut self, n: u32) {
        self.pos += n as usize;
    }

    fn read(&mut self, n: u32) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        if n as usize > self.left() {
            return Err(format!(
                "vp8l: the bitstream ends {} bits short of the value it promises",
                n as usize - self.left()
            ));
        }
        let value = self.peek(n);
        self.skip(n);
        Ok(value)
    }
}

