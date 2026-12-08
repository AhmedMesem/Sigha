
































use super::mdct::Imdct;
use super::ogg;
use super::vorbis_tables::FLOOR1_DB;
use super::{core_err, stream_float, AudioBlock, AudioBuffer, AudioInfo, Format};
use crate::codecs::media::util::{err, Result};













struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
    overrun: bool,
    
    
    over_wide: Option<u32>,
}

impl<'a> Bits<'a> {
    fn new(d: &'a [u8]) -> Bits<'a> {
        Bits { d, pos: 0, overrun: false, over_wide: None }
    }

    
    
    
    fn read(&mut self, n: u32) -> u32 {
        if n > 32 {
            self.over_wide = Some(n);
            self.overrun = true;
            return 0;
        }
        let mut v = 0u32;
        for i in 0..n {
            let bit = self.bit();
            v |= bit << i;
        }
        v
    }

    
    
    
    
    
    
    
    fn skip(&mut self, n: u32) {
        for _ in 0..n {
            self.bit();
        }
    }

    fn bit(&mut self) -> u32 {
        let byte = self.pos / 8;
        if byte >= self.d.len() {
            self.overrun = true;
            return 0;
        }
        let b = (self.d[byte] >> (self.pos % 8)) & 1;
        self.pos += 1;
        b as u32
    }

}


fn ilog(x: u32) -> u32 {
    32 - x.leading_zeros()
}




fn float32_unpack(x: u32) -> f32 {
    let mantissa = (x & 0x1f_ffff) as f64;
    let sign = x & 0x8000_0000;
    let exponent = ((x & 0x7fe0_0000) >> 21) as i32;
    let v = mantissa * (2.0f64).powi(exponent - 788);
    (if sign != 0 { -v } else { v }) as f32
}


fn lookup1_values(entries: usize, dims: usize) -> usize {
    if dims == 0 {
        return 0;
    }
    let mut r = 0usize;
    while (r + 1).checked_pow(dims as u32).map(|p| p <= entries).unwrap_or(false) {
        r += 1;
    }
    r
}









#[derive(Clone, Debug, Default)]
struct Huff {
    
    
    
    nodes: Vec<[i32; 2]>,
}

impl Huff {
    
    
    
    
    
    
    
    
    fn build(lengths: &[Option<u8>]) -> Result<Huff> {
        let mut marker = [0u32; 33];
        let mut codes: Vec<(usize, u32, u8)> = Vec::new();
        for (entry, l) in lengths.iter().enumerate() {
            let length = match l {
                Some(l) => *l as usize,
                None => continue,
            };
            if length == 0 || length > 32 {
                return err(format!("vorbis: a codebook entry has codeword length {length}"));
            }
            let mut code = marker[length];
            if length < 32 && (code >> length) != 0 {
                return err(format!("vorbis: the codebook overpopulates the tree at length {length}"));
            }
            codes.push((entry, code, length as u8));
            
            let mut j = length;
            while j > 0 {
                if marker[j] & 1 != 0 {
                    if j == 1 {
                        marker[1] += 1;
                    } else {
                        marker[j] = marker[j - 1] << 1;
                    }
                    break;
                }
                marker[j] += 1;
                j -= 1;
            }
            
            let mut j = length + 1;
            while j < 33 {
                if (marker[j] >> 1) == code {
                    code = marker[j];
                    marker[j] = marker[j - 1] << 1;
                    j += 1;
                } else {
                    break;
                }
            }
        }
        if codes.is_empty() {
            return err("vorbis: a codebook has no used entries, so it can decode nothing");
        }
        
        
        if !(codes.len() == 1 && marker[2] == 2) {
            for (i, m) in marker.iter().enumerate().skip(1) {
                if m & (u32::MAX >> (32 - i)) != 0 {
                    return err("vorbis: the codebook underpopulates the tree, so it is not a prefix code");
                }
            }
        }
        if codes.len() == 1 && codes[0].2 == 1 {
            
            
            let leaf = -(codes[0].0 as i32 + 1);
            return Ok(Huff { nodes: vec![[leaf, leaf]] });
        }
        let mut nodes: Vec<[i32; 2]> = vec![[0, 0]];
        for &(entry, code, length) in &codes {
            let mut node = 0usize;
            for b in (0..length).rev() {
                let bit = ((code >> b) & 1) as usize;
                if b == 0 {
                    if nodes[node][bit] != 0 {
                        return err("vorbis: two codewords share a leaf");
                    }
                    nodes[node][bit] = -(entry as i32 + 1);
                } else {
                    if nodes[node][bit] < 0 {
                        return err("vorbis: a codeword is a prefix of another");
                    }
                    if nodes[node][bit] == 0 {
                        nodes.push([0, 0]);
                        nodes[node][bit] = nodes.len() as i32 - 1;
                    }
                    node = nodes[node][bit] as usize;
                }
            }
        }
        Ok(Huff { nodes })
    }

    fn decode(&self, b: &mut Bits) -> Result<usize> {
        let mut node = 0usize;
        loop {
            let bit = b.bit() as usize;
            let next = self.nodes[node][bit];
            if next < 0 {
                return Ok((-next - 1) as usize);
            }
            if next == 0 {
                return err("vorbis: the packet addressed an unused branch of a codebook");
            }
            node = next as usize;
        }
    }
}












#[derive(Clone, Debug)]
struct Lookup {
    vectors: Vec<f32>,
}

#[derive(Clone, Debug)]
struct Codebook {
    dims: usize,
    entries: usize,
    huff: Huff,
    lookup: Option<Lookup>,
}

impl Codebook {
    fn parse(b: &mut Bits) -> Result<Codebook> {
        let sync = b.read(24);
        if sync != 0x56_43_42 {
            return err(format!("vorbis: a codebook does not begin with its sync pattern (read {sync:06x})"));
        }
        let dims = b.read(16) as usize;
        let entries = b.read(24) as usize;
        if dims == 0 || entries == 0 {
            return err(format!("vorbis: a codebook declares {dims} dimensions and {entries} entries"));
        }
        let ordered = b.read(1) == 1;
        let mut lengths: Vec<Option<u8>> = vec![None; entries];
        if ordered {
            let mut current = 0usize;
            let mut len = b.read(5) as u8 + 1;
            while current < entries {
                let number = b.read(ilog((entries - current) as u32)) as usize;
                if current + number > entries {
                    return err("vorbis: a length-ordered codebook runs past its entry count");
                }
                for e in &mut lengths[current..current + number] {
                    *e = Some(len);
                }
                current += number;
                len += 1;
            }
        } else {
            let sparse = b.read(1) == 1;
            for e in 0..entries {
                let present = if sparse { b.read(1) == 1 } else { true };
                lengths[e] = if present { Some(b.read(5) as u8 + 1) } else { None };
            }
        }
        let huff = Huff::build(&lengths)?;

        let kind = b.read(4);
        let lookup = match kind {
            0 => None,
            1 | 2 => {
                let min = float32_unpack(b.read(32));
                let delta = float32_unpack(b.read(32));
                let value_bits = b.read(4) + 1;
                let sequence = b.read(1) == 1;
                let values = if kind == 1 { lookup1_values(entries, dims) } else { entries * dims };
                let mult: Vec<f32> =
                    (0..values).map(|_| b.read(value_bits) as f32).collect();
                let mut vectors = vec![0.0f32; entries * dims];
                for entry in 0..entries {
                    let mut last = 0.0f32;
                    for i in 0..dims {
                        let offset = if kind == 1 {
                            
                            
                            (entry / values.pow(i as u32)) % values
                        } else {
                            entry * dims + i
                        };
                        let v = mult[offset] * delta + min + last;
                        vectors[entry * dims + i] = v;
                        if sequence {
                            last = v;
                        }
                    }
                }
                Some(Lookup { vectors })
            }
            other => return err(format!("vorbis: codebook lookup type {other} is reserved")),
        };
        if let Some(n) = b.over_wide {
            return err(format!(
                "vorbis: a codebook field asked for {n} bits, past the 32 this reader holds, so the header is malformed"
            ));
        }
        if b.overrun {
            return err("vorbis: the setup header ends inside a codebook");
        }
        Ok(Codebook { dims, entries, huff, lookup })
    }

    
    fn scalar(&self, b: &mut Bits) -> Result<usize> {
        let e = self.huff.decode(b)?;
        if e >= self.entries {
            return err("vorbis: a codebook decoded an entry past its end");
        }
        Ok(e)
    }

    
    fn vector(&self, b: &mut Bits, out: &mut [f32]) -> Result<()> {
        let e = self.scalar(b)?;
        let lookup = match &self.lookup {
            Some(l) => l,
            None => return err("vorbis: a codebook with no lookup table was used in a VQ context"),
        };
        let base = e * self.dims;
        let n = out.len().min(self.dims);
        out[..n].copy_from_slice(&lookup.vectors[base..base + n]);
        Ok(())
    }
}





enum FloorState {
    Type0(Floor0State),
    Type1(Floor1State),
}




struct Floor0State;

struct Floor1State {
    final_y: Vec<i32>,
    step2: Vec<bool>,
}

enum Floor {
    Type0(Floor0),
    Type1(Floor1),
}




struct Floor0 {
    order: usize,
    amplitude_bits: u32,
    books: Vec<usize>,
}



struct Floor1 {
    partition_class: Vec<usize>,
    classes: Vec<Floor1Class>,
    multiplier: i32,
    x_list: Vec<i32>,
    
    sorted: Vec<usize>,
    
    values: usize,
}

struct Floor1Class {
    dims: usize,
    subclasses: u32,
    masterbook: Option<usize>,
    books: Vec<Option<usize>>,
}

impl Floor {
    fn parse(b: &mut Bits, books: usize) -> Result<Floor> {
        let kind = b.read(16);
        match kind {
            0 => {
                let order = b.read(8) as usize;
                b.read(16); 
                b.read(16); 
                let amplitude_bits = b.read(6);
                b.read(8); 
                let n_books = b.read(4) as usize + 1;
                let mut list = Vec::with_capacity(n_books);
                for _ in 0..n_books {
                    let book = b.read(8) as usize;
                    if book >= books {
                        return err(format!("vorbis: floor 0 names codebook {book} of {books}"));
                    }
                    list.push(book);
                }
                Ok(Floor::Type0(Floor0 { order, amplitude_bits, books: list }))
            }
            1 => {
                let partitions = b.read(5) as usize;
                let partition_class: Vec<usize> = (0..partitions).map(|_| b.read(4) as usize).collect();
                let maximum = partition_class.iter().copied().max().unwrap_or(0);
                let mut classes = Vec::with_capacity(maximum + 1);
                for _ in 0..=maximum {
                    let dims = b.read(3) as usize + 1;
                    let subclasses = b.read(2);
                    let masterbook = if subclasses > 0 {
                        let m = b.read(8) as usize;
                        if m >= books {
                            return err(format!("vorbis: floor 1 class names master codebook {m} of {books}"));
                        }
                        Some(m)
                    } else {
                        None
                    };
                    let mut class_books = Vec::with_capacity(1 << subclasses);
                    for _ in 0..(1usize << subclasses) {
                        let book = b.read(8) as i32 - 1;
                        if book >= books as i32 {
                            return err(format!("vorbis: floor 1 class names codebook {book} of {books}"));
                        }
                        class_books.push(if book < 0 { None } else { Some(book as usize) });
                    }
                    classes.push(Floor1Class { dims, subclasses, masterbook, books: class_books });
                }
                let multiplier = b.read(2) as i32 + 1;
                let rangebits = b.read(4);
                let mut x_list = vec![0i32, 1 << rangebits];
                for &class in &partition_class {
                    for _ in 0..classes[class].dims {
                        x_list.push(b.read(rangebits) as i32);
                    }
                }
                let values = x_list.len();
                let mut sorted: Vec<usize> = (0..values).collect();
                sorted.sort_by_key(|&i| x_list[i]);
                if b.overrun {
                    return err("vorbis: the setup header ends inside a floor");
                }
                Ok(Floor::Type1(Floor1 { partition_class, classes, multiplier, x_list, sorted, values }))
            }
            other => err(format!("vorbis: floor type {other} is not defined in Vorbis I")),
        }
    }

    
    
    
    fn decode(&self, b: &mut Bits, books: &[Codebook]) -> Result<Option<FloorState>> {
        match self {
            Floor::Type0(f) => {
                let amplitude = b.read(f.amplitude_bits);
                if amplitude == 0 || b.overrun {
                    return Ok(None);
                }
                let book_number = b.read(ilog(f.books.len() as u32)) as usize;
                if book_number >= f.books.len() {
                    return err(format!("vorbis: floor 0 packet names book {book_number} of {}", f.books.len()));
                }
                let book = &books[f.books[book_number]];
                let mut read = 0usize;
                let mut temp = vec![0.0f32; book.dims];
                while read < f.order {
                    book.vector(b, &mut temp)?;
                    read += book.dims;
                }
                Ok(Some(FloorState::Type0(Floor0State)))
            }
            Floor::Type1(f) => {
                let nonzero = b.read(1) == 1;
                if !nonzero || b.overrun {
                    return Ok(None);
                }
                let range = [256i32, 128, 86, 64][(f.multiplier - 1) as usize];
                let mut y = vec![0i32; f.values];
                y[0] = b.read(ilog(range as u32 - 1)) as i32;
                y[1] = b.read(ilog(range as u32 - 1)) as i32;
                let mut offset = 2;
                for &class in &f.partition_class {
                    let c = &f.classes[class];
                    let csub = (1i32 << c.subclasses) - 1;
                    let mut cval = 0i32;
                    if c.subclasses > 0 {
                        let master = c.masterbook.expect("a class with subclasses has a master book");
                        cval = books[master].scalar(b)? as i32;
                    }
                    for j in 0..c.dims {
                        let book = c.books[(cval & csub) as usize];
                        cval >>= c.subclasses;
                        let idx = j + offset;
                        y[idx] = match book {
                            Some(bk) => books[bk].scalar(b)? as i32,
                            None => 0,
                        };
                    }
                    offset += c.dims;
                }
                if b.overrun {
                    
                    
                    return Ok(None);
                }
                let (final_y, step2) = f.unwrap(y, range);
                Ok(Some(FloorState::Type1(Floor1State { final_y, step2 })))
            }
        }
    }
}

impl Floor1 {
    
    
    
    fn unwrap(&self, y: Vec<i32>, range: i32) -> (Vec<i32>, Vec<bool>) {
        let mut final_y = y;
        let mut step2 = vec![false; self.values];
        step2[0] = true;
        step2[1] = true;
        for i in 2..self.values {
            let lo = low_neighbor(&self.x_list, i);
            let hi = high_neighbor(&self.x_list, i);
            let predicted = render_point(self.x_list[lo], final_y[lo], self.x_list[hi], final_y[hi], self.x_list[i]);
            let val = final_y[i];
            let highroom = range - predicted;
            let lowroom = predicted;
            let room = if highroom < lowroom { highroom * 2 } else { lowroom * 2 };
            if val != 0 {
                step2[lo] = true;
                step2[hi] = true;
                step2[i] = true;
                final_y[i] = if val >= room {
                    if highroom > lowroom {
                        val - lowroom + predicted
                    } else {
                        predicted - val + highroom - 1
                    }
                } else if val % 2 == 1 {
                    predicted - (val + 1) / 2
                } else {
                    predicted + val / 2
                };
            } else {
                step2[i] = false;
                final_y[i] = predicted;
            }
        }
        (final_y, step2)
    }

    
    
    fn curve(&self, state: &Floor1State, n: usize) -> Vec<f32> {
        let mut floor = vec![0i32; n];
        let mut hx = 0usize;
        let mut hy = state.final_y[self.sorted[0]] * self.multiplier;
        let mut lx = 0usize;
        let mut ly = hy;
        for &i in self.sorted.iter().skip(1) {
            if !state.step2[i] {
                continue;
            }
            hy = state.final_y[i] * self.multiplier;
            hx = self.x_list[i] as usize;
            render_line(lx, ly, hx, hy, &mut floor);
            lx = hx;
            ly = hy;
        }
        if hx < n {
            render_line(hx, hy, n, hy, &mut floor);
        }
        let mut out = vec![0.0f32; n];
        for (i, o) in out.iter_mut().enumerate() {
            let v = floor[i].clamp(0, 255) as usize;
            *o = FLOOR1_DB[v];
        }
        out
    }
}

impl Floor0 {
    
    
    
    
    
    
    
    
    
    
    
    
    fn curve(&self, _state: &Floor0State, _n: usize) -> Result<Vec<f32>> {
        err("vorbis: this stream uses floor 0, whose curve this decoder does not compute \
             (no encoder writes floor 0, so there is nothing to check it against); \
             floor 1 streams decode")
    }
}





fn low_neighbor(v: &[i32], x: usize) -> usize {
    let mut best: Option<usize> = None;
    for n in 0..x {
        if v[n] < v[x] && best.map_or(true, |b| v[n] > v[b]) {
            best = Some(n);
        }
    }
    best.unwrap_or(0)
}


fn high_neighbor(v: &[i32], x: usize) -> usize {
    
    
    
    let mut best: Option<usize> = None;
    for n in 0..x {
        if v[n] > v[x] && best.map_or(true, |b| v[n] < v[b]) {
            best = Some(n);
        }
    }
    best.unwrap_or(0)
}


fn render_point(x0: i32, y0: i32, x1: i32, y1: i32, x: i32) -> i32 {
    let dy = y1 - y0;
    let adx = x1 - x0;
    let ady = dy.abs();
    let err = ady * (x - x0);
    let off = if adx == 0 { 0 } else { err / adx };
    if dy < 0 {
        y0 - off
    } else {
        y0 + off
    }
}



fn render_line(x0: usize, y0: i32, x1: usize, y1: i32, v: &mut [i32]) {
    if x1 <= x0 || x0 >= v.len() {
        return;
    }
    let dy = y1 - y0;
    let adx = (x1 - x0) as i32;
    let ady = dy.abs();
    let base = dy / adx;
    let mut y = y0;
    let mut err = 0i32;
    let sy = if dy < 0 { base - 1 } else { base + 1 };
    let ady = ady - base.abs() * adx;
    v[x0] = y;
    for x in (x0 + 1)..x1 {
        err += ady;
        if err >= adx {
            err -= adx;
            y += sy;
        } else {
            y += base;
        }
        if x < v.len() {
            v[x] = y;
        }
    }
}






struct Residue {
    kind: u8,
    begin: usize,
    end: usize,
    partition_size: usize,
    classifications: usize,
    classbook: usize,
    books: Vec<[Option<usize>; 8]>,
}

impl Residue {
    fn parse(b: &mut Bits, books: usize) -> Result<Residue> {
        let kind = b.read(16) as u8;
        if kind > 2 {
            return err(format!("vorbis: residue type {kind} is not defined in Vorbis I"));
        }
        let begin = b.read(24) as usize;
        let end = b.read(24) as usize;
        let partition_size = b.read(24) as usize + 1;
        let classifications = b.read(6) as usize + 1;
        let classbook = b.read(8) as usize;
        if classbook >= books {
            return err(format!("vorbis: residue names classbook {classbook} of {books}"));
        }
        
        
        
        
        
        let mut cascades = Vec::with_capacity(classifications);
        for _ in 0..classifications {
            let low = b.read(3);
            let high = if b.read(1) == 1 { b.read(5) } else { 0 };
            cascades.push(high * 8 + low);
        }
        let mut book_list = Vec::with_capacity(classifications);
        for cascade in cascades {
            let mut passes = [None; 8];
            for (j, p) in passes.iter_mut().enumerate() {
                if cascade & (1 << j) != 0 {
                    let v = b.read(8) as usize;
                    if v >= books {
                        return err(format!("vorbis: residue names codebook {v} of {books}"));
                    }
                    *p = Some(v);
                }
            }
            book_list.push(passes);
        }
        if b.overrun {
            return err("vorbis: the setup header ends inside a residue");
        }
        Ok(Residue { kind, begin, end, partition_size, classifications, classbook, books: book_list })
    }

    
    
    
    
    
    fn decode(&self, b: &mut Bits, out: &mut [Vec<f32>], skip: &[bool], n: usize, books: &[Codebook]) -> Result<()> {
        let ch = out.len();
        let half = n / 2;
        for v in out.iter_mut() {
            v.clear();
            v.resize(half, 0.0);
        }
        let classbook = &books[self.classbook];
        let classwords = classbook.dims;
        if classwords == 0 {
            return err("vorbis: the residue classbook has no dimensions");
        }
        
        
        
        let actual_size = if self.kind == 2 { half * ch } else { half };
        let begin = self.begin.min(actual_size);
        let end = self.end.min(actual_size);
        let n_to_read = end.saturating_sub(begin);
        let partitions = n_to_read / self.partition_size;
        if partitions == 0 || skip.iter().all(|&s| s) {
            return Ok(());
        }

        if self.kind == 2 && ch > 1 {
            
            
            
            
            let mut interleaved = vec![0.0f32; actual_size];
            let mut classes = vec![0usize; partitions];
            for pass in 0..8 {
                let mut pcount = 0usize;
                while pcount < partitions {
                    if pass == 0 {
                        let mut temp = classbook.scalar(b)?;
                        for i in (0..classwords).rev() {
                            if pcount + i < partitions {
                                classes[pcount + i] = temp % self.classifications;
                            }
                            temp /= self.classifications;
                        }
                    }
                    for _ in 0..classwords {
                        if pcount >= partitions {
                            break;
                        }
                        let vqclass = classes[pcount];
                        if let Some(vqbook) = self.books[vqclass][pass] {
                            let offset = begin + pcount * self.partition_size;
                            self.decode_partition(b, &mut interleaved, offset, vqbook, books);
                        }
                        pcount += 1;
                    }
                    if b.overrun {
                        break;
                    }
                }
                if b.overrun {
                    break;
                }
            }
            for (z, &v) in interleaved.iter().enumerate() {
                let c = z % ch;
                let p = z / ch;
                if p < half {
                    out[c][p] += v;
                }
            }
            return Ok(());
        }

        let mut classes = vec![vec![0usize; partitions]; ch];
        for pass in 0..8 {
            let mut pcount = 0usize;
            while pcount < partitions {
                if pass == 0 {
                    for j in 0..ch {
                        if skip[j] {
                            continue;
                        }
                        let mut temp = classbook.scalar(b)?;
                        for i in (0..classwords).rev() {
                            if pcount + i < partitions {
                                classes[j][pcount + i] = temp % self.classifications;
                            }
                            temp /= self.classifications;
                        }
                    }
                }
                for _ in 0..classwords {
                    if pcount >= partitions {
                        break;
                    }
                    for j in 0..ch {
                        if skip[j] {
                            continue;
                        }
                        let vqclass = classes[j][pcount];
                        if let Some(vqbook) = self.books[vqclass][pass] {
                            let offset = begin + pcount * self.partition_size;
                            self.decode_partition(b, &mut out[j], offset, vqbook, books);
                        }
                    }
                    pcount += 1;
                }
                if b.overrun {
                    
                    
                    
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    
    
    
    fn decode_partition(&self, b: &mut Bits, v: &mut [f32], offset: usize, book: usize, books: &[Codebook]) {
        let cb = &books[book];
        let dims = cb.dims;
        if dims == 0 {
            return;
        }
        let mut temp = vec![0.0f32; dims];
        match self.kind {
            0 => {
                let step = self.partition_size / dims;
                for i in 0..step {
                    if cb.vector(b, &mut temp).is_err() {
                        return;
                    }
                    for (k, &t) in temp.iter().enumerate() {
                        let idx = offset + i + k * step;
                        if idx < v.len() {
                            v[idx] += t;
                        }
                    }
                }
            }
            _ => {
                let mut i = 0usize;
                while i < self.partition_size {
                    if cb.vector(b, &mut temp).is_err() {
                        return;
                    }
                    for &t in temp.iter() {
                        let idx = offset + i;
                        if idx < v.len() {
                            v[idx] += t;
                        }
                        i += 1;
                    }
                }
            }
        }
    }
}



struct Mapping {
    coupling: Vec<(usize, usize)>,
    mux: Vec<usize>,
    submap_floor: Vec<usize>,
    submap_residue: Vec<usize>,
}

struct Mode {
    blockflag: bool,
    mapping: usize,
}

struct Setup {
    books: Vec<Codebook>,
    floors: Vec<Floor>,
    residues: Vec<Residue>,
    mappings: Vec<Mapping>,
    modes: Vec<Mode>,
}

impl Setup {
    fn parse(d: &[u8], channels: usize) -> Result<Setup> {
        let mut b = Bits::new(d);
        
        
        b.read(8);
        b.skip(8 * 6);
        let n_books = b.read(8) as usize + 1;
        let mut books = Vec::with_capacity(n_books);
        for _ in 0..n_books {
            books.push(Codebook::parse(&mut b)?);
        }
        let n_time = b.read(6) as usize + 1;
        for _ in 0..n_time {
            if b.read(16) != 0 {
                return err("vorbis: a time domain transform placeholder is not zero");
            }
        }
        let n_floors = b.read(6) as usize + 1;
        let mut floors = Vec::with_capacity(n_floors);
        for _ in 0..n_floors {
            floors.push(Floor::parse(&mut b, books.len())?);
        }
        let n_residues = b.read(6) as usize + 1;
        let mut residues = Vec::with_capacity(n_residues);
        for _ in 0..n_residues {
            residues.push(Residue::parse(&mut b, books.len())?);
        }
        let n_mappings = b.read(6) as usize + 1;
        let mut mappings = Vec::with_capacity(n_mappings);
        for _ in 0..n_mappings {
            let kind = b.read(16);
            if kind != 0 {
                return err(format!("vorbis: mapping type {kind} is not defined in Vorbis I"));
            }
            let submaps = if b.read(1) == 1 { b.read(4) as usize + 1 } else { 1 };
            let mut coupling = Vec::new();
            if b.read(1) == 1 {
                let steps = b.read(8) as usize + 1;
                for _ in 0..steps {
                    let magnitude = b.read(ilog(channels as u32 - 1)) as usize;
                    let angle = b.read(ilog(channels as u32 - 1)) as usize;
                    if angle == magnitude || magnitude >= channels || angle >= channels {
                        return err(format!("vorbis: coupling step {magnitude}/{angle} is not a channel pair of {channels}"));
                    }
                    coupling.push((magnitude, angle));
                }
            }
            if b.read(2) != 0 {
                return err("vorbis: a mapping's reserved field is not zero");
            }
            let mut mux = vec![0usize; channels];
            if submaps > 1 {
                for m in mux.iter_mut() {
                    *m = b.read(4) as usize;
                    if *m >= submaps {
                        return err(format!("vorbis: channel mux {} names submap {submaps}", *m));
                    }
                }
            }
            let mut submap_floor = Vec::with_capacity(submaps);
            let mut submap_residue = Vec::with_capacity(submaps);
            for _ in 0..submaps {
                b.read(8); 
                let f = b.read(8) as usize;
                if f >= floors.len() {
                    return err(format!("vorbis: submap names floor {f} of {}", floors.len()));
                }
                let r = b.read(8) as usize;
                if r >= residues.len() {
                    return err(format!("vorbis: submap names residue {r} of {}", residues.len()));
                }
                submap_floor.push(f);
                submap_residue.push(r);
            }
            mappings.push(Mapping { coupling, mux, submap_floor, submap_residue });
        }
        let n_modes = b.read(6) as usize + 1;
        let mut modes = Vec::with_capacity(n_modes);
        for _ in 0..n_modes {
            let blockflag = b.read(1) == 1;
            let window = b.read(16);
            let transform = b.read(16);
            let mapping = b.read(8) as usize;
            if window != 0 || transform != 0 {
                return err("vorbis: a mode names a window or transform type Vorbis I does not define");
            }
            if mapping >= mappings.len() {
                return err(format!("vorbis: mode names mapping {mapping} of {}", mappings.len()));
            }
            modes.push(Mode { blockflag, mapping });
        }
        if b.read(1) != 1 {
            return err("vorbis: the setup header does not end with its framing bit");
        }
        Ok(Setup { books, floors, residues, mappings, modes })
    }
}



struct Info {
    channels: usize,
    rate: u32,
    bs0: usize,
    bs1: usize,
}


pub struct Vorbis {
    info: Info,
    setup: Setup,
    imdct: [Imdct; 2],
}










fn window(n: usize, blockflag: bool, prev_short: bool, next_short: bool, bs0: usize) -> Vec<f32> {
    let mut w = vec![1.0f32; n];
    let (lstart, lend) = if blockflag && prev_short {
        (n / 4 - bs0 / 4, n / 4 + bs0 / 4)
    } else {
        (0, n / 2)
    };
    let (rstart, rend) = if blockflag && next_short {
        (n * 3 / 4 - bs0 / 4, n * 3 / 4 + bs0 / 4)
    } else {
        (n / 2, n)
    };
    
    
    
    let lhalf = (lend - lstart) as f64;
    let rhalf = (rend - rstart) as f64;
    for (i, v) in w.iter_mut().enumerate() {
        if i < lstart {
            *v = 0.0;
        } else if i < lend {
            let x = (i - lstart) as f64 + 0.5;
            *v = (std::f64::consts::FRAC_PI_2 * (std::f64::consts::PI * x / (2.0 * lhalf)).sin().powi(2)).sin() as f32;
        } else if i < rstart {
            *v = 1.0;
        } else if i < rend {
            let x = (i - rstart) as f64 + 0.5;
            *v = (std::f64::consts::FRAC_PI_2 * (std::f64::consts::PI * (rhalf - x) / (2.0 * rhalf)).sin().powi(2)).sin() as f32;
        } else {
            *v = 0.0;
        }
    }
    w
}

impl Vorbis {
    
    pub fn parse(ident: &[u8], _comment: &[u8], setup: &[u8]) -> Result<Vorbis> {
        if ident.len() < 30 || ident[0] != 1 || &ident[1..7] != b"vorbis" {
            return err("vorbis: the identification header is not one");
        }
        let mut b = Bits::new(ident);
        b.read(8);
        b.skip(8 * 6);
        let version = b.read(32);
        if version != 0 {
            return err(format!("vorbis: stream version {version}, only 0 is defined"));
        }
        let channels = b.read(8) as usize;
        let rate = b.read(32);
        if channels == 0 || rate == 0 {
            return err(format!("vorbis: {channels} channels at {rate} Hz"));
        }
        b.read(32);
        b.read(32);
        b.read(32);
        let bs0 = 1usize << b.read(4);
        let bs1 = 1usize << b.read(4);
        if b.read(1) != 1 {
            return err("vorbis: the identification header does not end with its framing bit");
        }
        if bs0 < 64 || bs1 > 8192 || bs0 > bs1 {
            return err(format!("vorbis: block sizes {bs0} and {bs1} are outside 64..8192 or out of order"));
        }
        let setup = Setup::parse(setup, channels)?;
        Ok(Vorbis {
            info: Info { channels, rate, bs0, bs1 },
            imdct: [Imdct::new(bs0 / 2), Imdct::new(bs1 / 2)],
            setup,
        })
    }

    pub fn rate(&self) -> u32 { self.info.rate }
    pub fn channels(&self) -> usize { self.info.channels }

    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    
    pub fn decode_packets(&mut self, packets: &[ogg::Packet]) -> Result<Vec<f32>> {
        let channels = self.info.channels;
        let mut out: Vec<Vec<f32>> = vec![Vec::new(); channels];
        let mut prev: Vec<Vec<f32>> = vec![Vec::new(); channels];
        let mut last_granule: Option<u64> = None;
        let mut first_n = 0usize;
        for (index, pkt) in packets.iter().enumerate() {
            if let Some(g) = pkt.granule {
                last_granule = Some(g);
            }
            self.decode_one(&pkt.data, &mut prev, &mut out, index == 0)?;
            if index == 0 {
                first_n = prev[0].len();
            }
        }
        let total = match last_granule {
            Some(g) => (g.saturating_sub(first_n as u64 / 2) as usize).min(out[0].len()),
            None => out[0].len(),
        };
        let mut inter = Vec::with_capacity(total * channels);
        for i in 0..total {
            for ch in 0..channels {
                inter.push(out[ch][i]);
            }
        }
        Ok(inter)
    }

    
    
    fn decode_one(&mut self, data: &[u8], prev: &mut [Vec<f32>], out: &mut [Vec<f32>], priming: bool) -> Result<()> {
        let channels = self.info.channels;
        let mut b = Bits::new(data);
        if b.read(1) != 0 {
            
            
            return Ok(());
        }
        let mode_number = b.read(ilog(self.setup.modes.len() as u32 - 1)) as usize;
        let mode = match self.setup.modes.get(mode_number) {
            Some(m) => m,
            None => return err(format!("vorbis: packet names mode {mode_number} of {}", self.setup.modes.len())),
        };
        let n = if mode.blockflag { self.info.bs1 } else { self.info.bs0 };
        let (prev_short, next_short) = if mode.blockflag {
            (b.read(1) == 0, b.read(1) == 0)
        } else {
            (false, false)
        };
        let win = window(n, mode.blockflag, prev_short, next_short, self.info.bs0);
        let mapping = &self.setup.mappings[mode.mapping];

        
        let mut floors: Vec<Option<FloorState>> = Vec::with_capacity(channels);
        for ch in 0..channels {
            let submap = mapping.mux[ch];
            let floor = &self.setup.floors[mapping.submap_floor[submap]];
            floors.push(floor.decode(&mut b, &self.setup.books)?);
        }
        
        
        let mut used: Vec<bool> = floors.iter().map(|f| f.is_some()).collect();
        for &(m, a) in &mapping.coupling {
            if used[m] || used[a] {
                used[m] = true;
                used[a] = true;
            }
        }

        
        let mut residue: Vec<Vec<f32>> = vec![Vec::new(); channels];
        for submap in 0..mapping.submap_floor.len() {
            let chans: Vec<usize> = (0..channels).filter(|&c| mapping.mux[c] == submap).collect();
            if chans.is_empty() {
                continue;
            }
            let skip: Vec<bool> = chans.iter().map(|&c| !used[c]).collect();
            let residue_cfg = &self.setup.residues[mapping.submap_residue[submap]];
            let mut bundle: Vec<Vec<f32>> = vec![Vec::new(); chans.len()];
            residue_cfg.decode(&mut b, &mut bundle, &skip, n, &self.setup.books)?;
            for (k, &c) in chans.iter().enumerate() {
                residue[c] = std::mem::take(&mut bundle[k]);
            }
        }
        for v in residue.iter_mut() {
            v.resize(n / 2, 0.0);
        }

        
        for &(m, a) in mapping.coupling.iter().rev() {
            let (mv, av) = {
                let (left, right) = residue.split_at_mut(a.max(m));
                if m < a {
                    (&mut left[m], &mut right[0])
                } else {
                    (&mut right[0], &mut left[a])
                }
            };
            for (mm, aa) in mv.iter_mut().zip(av.iter_mut()) {
                let (m_val, a_val) = (*mm, *aa);
                if m_val > 0.0 {
                    if a_val > 0.0 {
                        *mm = m_val;
                        *aa = m_val - a_val;
                    } else {
                        *aa = m_val;
                        *mm = m_val + a_val;
                    }
                } else if a_val > 0.0 {
                    *mm = m_val;
                    *aa = m_val + a_val;
                } else {
                    *aa = m_val;
                    *mm = m_val - a_val;
                }
            }
        }

        
        let half = n / 2;
        let imdct = &mut self.imdct[if mode.blockflag { 1 } else { 0 }];
        let mut block: Vec<f32> = vec![0.0; n];
        for ch in 0..channels {
            let spectrum: Vec<f32> = match &floors[ch] {
                None => vec![0.0; half],
                Some(FloorState::Type1(st)) => {
                    let curve = match &self.setup.floors[mapping.submap_floor[mapping.mux[ch]]] {
                        Floor::Type1(f) => f.curve(st, half),
                        Floor::Type0(_) => return err("vorbis: internal: a floor 1 state on a floor 0"),
                    };
                    curve.iter().zip(&residue[ch]).map(|(c, r)| c * r).collect()
                }
                Some(FloorState::Type0(st)) => {
                    let curve = match &self.setup.floors[mapping.submap_floor[mapping.mux[ch]]] {
                        Floor::Type0(f) => f.curve(st, half)?,
                        Floor::Type1(_) => return err("vorbis: internal: a floor 0 state on a floor 1"),
                    };
                    curve.iter().zip(&residue[ch]).map(|(c, r)| c * r).collect()
                }
            };
            imdct.process(&spectrum, &mut block);
            for (i, v) in block.iter_mut().enumerate() {
                *v *= win[i];
            }
            
            
            
            let prev_n = prev[ch].len();
            if prev_n > 0 && !priming {
                let count = (prev_n + n) / 4;
                let cur_start = (n as isize - prev_n as isize) / 4;
                for t in 0..count {
                    let pi = prev_n / 2 + t;
                    let ci = cur_start + t as isize;
                    let mut s = 0.0f32;
                    if pi < prev_n {
                        s += prev[ch][pi];
                    }
                    if ci >= 0 && (ci as usize) < n {
                        s += block[ci as usize];
                    }
                    out[ch].push(s);
                }
            }
            prev[ch].clear();
            prev[ch].extend_from_slice(&block);
        }
        Ok(())
    }
}




pub fn decode(d: &[u8]) -> Result<AudioBuffer> {
    let streams = ogg::logical(d)?;
    let stream = match ogg::first_stream(&streams, is_vorbis) {
        Some(s) => s,
        None => return err("vorbis: no Ogg stream in this file begins with a Vorbis identification header"),
    };
    if stream.packets.len() < 4 {
        return err(format!(
            "vorbis: the stream holds {} packets, and a Vorbis stream needs three headers and one audio packet",
            stream.packets.len()
        ));
    }
    let mut dec = Vorbis::parse(&stream.packets[0].data, &stream.packets[1].data, &stream.packets[2].data)?;
    let rate = dec.rate();
    let channels = dec.channels() as u16;
    let pcm = dec.decode_packets(&stream.packets[3..])?;
    let frames = (pcm.len() / channels.max(1) as usize) as u64;
    let f = stream_float(rate, channels)?.with_total_frames(frames);
    AudioBlock::from_float(f, pcm).map_err(core_err)
}


pub fn probe(d: &[u8]) -> Result<AudioInfo> {
    let streams = ogg::logical(d)?;
    let stream = match ogg::first_stream(&streams, is_vorbis) {
        Some(s) => s,
        None => return err("vorbis: no Ogg stream in this file begins with a Vorbis identification header"),
    };
    let ident = &stream.packets[0].data;
    let mut b = Bits::new(ident);
    b.read(8);
    b.skip(8 * 6);
    b.read(32);
    let channels = b.read(8) as u16;
    let rate = b.read(32);
    let frames = stream.packets.last().and_then(|p| p.granule);
    Ok(AudioInfo { format: Format::OggVorbis, sample_rate: rate, channels, bits: 32, frames })
}

fn is_vorbis(p: &[u8]) -> bool {
    p.len() >= 7 && p[0] == 1 && &p[1..7] == b"vorbis"
}

