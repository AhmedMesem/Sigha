use crate::ccitt;

#[derive(Clone)]
pub struct Bitmap {
    pub w: usize,
    pub h: usize,
    
    pub d: Vec<u8>,
}

impl Bitmap {
    fn new(w: usize, h: usize, fill: u8) -> Bitmap {
        Bitmap { w, h, d: vec![fill; w * h] }
    }
    #[inline]
    fn get(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            0
        } else {
            self.d[y as usize * self.w + x as usize] as u32
        }
    }
    
    fn combine(&mut self, src: &Bitmap, x: i32, y: i32, op: u8) {
        for sy in 0..src.h as i32 {
            let dy = y + sy;
            if dy < 0 || dy as usize >= self.h {
                continue;
            }
            for sx in 0..src.w as i32 {
                let dx = x + sx;
                if dx < 0 || dx as usize >= self.w {
                    continue;
                }
                let s = src.d[sy as usize * src.w + sx as usize];
                let p = &mut self.d[dy as usize * self.w + dx as usize];
                *p = match op {
                    0 => *p | s,
                    1 => *p & s,
                    2 => *p ^ s,
                    3 => 1 - (*p ^ s),
                    _ => s,
                };
            }
        }
    }
}

static QE: [(u32, u8, u8, u8); 47] = [
    (0x5601, 1, 1, 1), (0x3401, 2, 6, 0), (0x1801, 3, 9, 0), (0x0AC1, 4, 12, 0),
    (0x0521, 5, 29, 0), (0x0221, 38, 33, 0), (0x5601, 7, 6, 1), (0x5401, 8, 14, 0),
    (0x4801, 9, 14, 0), (0x3801, 10, 14, 0), (0x3001, 11, 17, 0), (0x2401, 12, 18, 0),
    (0x1C01, 13, 20, 0), (0x1601, 29, 21, 0), (0x5601, 15, 14, 1), (0x5401, 16, 14, 0),
    (0x5101, 17, 15, 0), (0x4801, 18, 16, 0), (0x3801, 19, 17, 0), (0x3401, 20, 18, 0),
    (0x3001, 21, 19, 0), (0x2801, 22, 19, 0), (0x2401, 23, 20, 0), (0x2201, 24, 21, 0),
    (0x1C01, 25, 22, 0), (0x1801, 26, 23, 0), (0x1601, 27, 24, 0), (0x1401, 28, 25, 0),
    (0x1201, 29, 26, 0), (0x1101, 30, 27, 0), (0x0AC1, 31, 28, 0), (0x09C1, 32, 29, 0),
    (0x08A1, 33, 30, 0), (0x0521, 34, 31, 0), (0x0441, 35, 32, 0), (0x02A1, 36, 33, 0),
    (0x0221, 37, 34, 0), (0x0141, 38, 35, 0), (0x0111, 39, 36, 0), (0x0085, 40, 37, 0),
    (0x0049, 41, 38, 0), (0x0025, 42, 39, 0), (0x0015, 43, 40, 0), (0x0009, 44, 41, 0),
    (0x0005, 45, 42, 0), (0x0001, 45, 43, 0), (0x5601, 46, 46, 0),
];

struct Arith<'a> {
    data: &'a [u8],
    bp: usize,
    chigh: u32,
    clow: u32,
    ct: i32,
    a: u32,
}

impl<'a> Arith<'a> {
    fn new(data: &'a [u8]) -> Arith<'a> {
        let mut d = Arith { data, bp: 0, chigh: 0, clow: 0, ct: 0, a: 0 };
        d.chigh = d.byte(0) as u32;
        d.byte_in();
        d.chigh = ((d.chigh << 7) & 0xFFFF) | ((d.clow >> 9) & 0x7F);
        d.clow = (d.clow << 7) & 0xFFFF;
        d.ct -= 7;
        d.a = 0x8000;
        d
    }
    #[inline]
    fn byte(&self, i: usize) -> u8 {
        *self.data.get(i).unwrap_or(&0xFF)
    }
    fn byte_in(&mut self) {
        if self.byte(self.bp) == 0xFF {
            if self.byte(self.bp + 1) > 0x8F {
                self.clow += 0xFF00;
                self.ct = 8;
            } else {
                self.bp += 1;
                self.clow += (self.byte(self.bp) as u32) << 9;
                self.ct = 7;
            }
        } else {
            self.bp += 1;
            self.clow += if self.bp < self.data.len() { (self.data[self.bp] as u32) << 8 } else { 0xFF00 };
            self.ct = 8;
        }
        if self.clow > 0xFFFF {
            self.chigh += self.clow >> 16;
            self.clow &= 0xFFFF;
        }
    }
    
    fn bit(&mut self, cx: &mut u8) -> u32 {
        let mut idx = (*cx >> 1) as usize;
        let mut mps = (*cx & 1) as u32;
        let (qe, nmps, nlps, sw) = QE[idx];
        let mut a = self.a - qe;
        let d;
        if self.chigh < qe {
            
            if a < qe {
                a = qe;
                d = mps;
                idx = nmps as usize;
            } else {
                a = qe;
                d = 1 ^ mps;
                if sw == 1 {
                    mps = d;
                }
                idx = nlps as usize;
            }
        } else {
            self.chigh -= qe;
            if a & 0x8000 != 0 {
                self.a = a;
                return mps;
            }
            
            if a < qe {
                d = 1 ^ mps;
                if sw == 1 {
                    mps = d;
                }
                idx = nlps as usize;
            } else {
                d = mps;
                idx = nmps as usize;
            }
        }
        loop {
            if self.ct == 0 {
                self.byte_in();
            }
            a <<= 1;
            self.chigh = ((self.chigh << 1) & 0xFFFF) | ((self.clow >> 15) & 1);
            self.clow = (self.clow << 1) & 0xFFFF;
            self.ct -= 1;
            if a & 0x8000 != 0 {
                break;
            }
        }
        self.a = a;
        *cx = ((idx as u8) << 1) | mps as u8;
        d
    }
}

struct IntCtx(Vec<u8>);

impl IntCtx {
    fn new() -> IntCtx {
        IntCtx(vec![0; 512])
    }
    
    fn decode(&mut self, ar: &mut Arith) -> Option<i32> {
        let mut prev: usize = 1;
        let mut read = |n: u32, ar: &mut Arith, cx: &mut Vec<u8>| -> i64 {
            let mut v: i64 = 0;
            for _ in 0..n {
                let b = ar.bit(&mut cx[prev]) as usize;
                prev = if prev < 256 { (prev << 1) | b } else { (((prev << 1) | b) & 511) | 256 };
                v = (v << 1) | b as i64;
            }
            v
        };
        let s = read(1, ar, &mut self.0);
        let v = if read(1, ar, &mut self.0) == 0 {
            read(2, ar, &mut self.0)
        } else if read(1, ar, &mut self.0) == 0 {
            read(4, ar, &mut self.0) + 4
        } else if read(1, ar, &mut self.0) == 0 {
            read(6, ar, &mut self.0) + 20
        } else if read(1, ar, &mut self.0) == 0 {
            read(8, ar, &mut self.0) + 84
        } else if read(1, ar, &mut self.0) == 0 {
            read(12, ar, &mut self.0) + 340
        } else {
            read(32, ar, &mut self.0) + 4436
        };
        if s == 0 {
            Some(v as i32)
        } else if v > 0 {
            Some(-(v as i32))
        } else {
            None
        }
    }
}

struct IaId {
    cx: Vec<u8>,
    len: u32,
}

impl IaId {
    fn new(len: u32) -> IaId {
        IaId { cx: vec![0; 1usize << (len + 1)], len }
    }
    fn decode(&mut self, ar: &mut Arith) -> usize {
        let mut prev: usize = 1;
        for _ in 0..self.len {
            let b = ar.bit(&mut self.cx[prev]) as usize;
            prev = (prev << 1) | b;
        }
        prev - (1usize << self.len)
    }
}

struct GenericParams {
    mmr: bool,
    w: usize,
    h: usize,
    template: u8,
    tpgdon: bool,
    at: [(i32, i32); 4],
}

fn generic_region(p: &GenericParams, data: &[u8], ar: Option<&mut Arith<'_>>, cx: &mut [u8]) -> Option<Bitmap> {
    if p.mmr {
        let bits = ccitt::decode(data, -1, p.w, p.h, true, false)?;
        let stride = p.w.div_ceil(8);
        let mut bm = Bitmap::new(p.w, p.h, 0);
        for y in 0..p.h {
            for x in 0..p.w {
                bm.d[y * p.w + x] = (bits.get(y * stride + x / 8).copied().unwrap_or(0) >> (7 - x % 8)) & 1;
            }
        }
        return Some(bm);
    }
    match ar {
        Some(a) => generic_arith(p, a, cx),
        None => {
            let mut own = Arith::new(data);
            generic_arith(p, &mut own, cx)
        }
    }
}

fn generic_arith(p: &GenericParams, ar: &mut Arith, cx: &mut [u8]) -> Option<Bitmap> {
    let mut bm = Bitmap::new(p.w, p.h, 0);
    let mut ltp = 0u32;
    let sltp_cx: usize = match p.template {
        0 => 0x9B25,
        1 => 0x0795,
        2 => 0x00E5,
        _ => 0x0195,
    };
    for y in 0..p.h as i32 {
        if p.tpgdon {
            ltp ^= ar.bit(&mut cx[sltp_cx]);
            if ltp == 1 {
                if y > 0 {
                    let (a, b) = bm.d.split_at_mut(y as usize * p.w);
                    b[..p.w].copy_from_slice(&a[(y as usize - 1) * p.w..]);
                }
                continue;
            }
        }
        for x in 0..p.w as i32 {
            let g = |dx: i32, dy: i32| bm.get(x + dx, y + dy);
            let at = &p.at;
            let c: u32 = match p.template {
                0 => {
                    g(-1, 0)
                        | g(-2, 0) << 1
                        | g(-3, 0) << 2
                        | g(-4, 0) << 3
                        | g(at[0].0, at[0].1) << 4
                        | g(2, -1) << 5
                        | g(1, -1) << 6
                        | g(0, -1) << 7
                        | g(-1, -1) << 8
                        | g(-2, -1) << 9
                        | g(at[1].0, at[1].1) << 10
                        | g(at[2].0, at[2].1) << 11
                        | g(1, -2) << 12
                        | g(0, -2) << 13
                        | g(-1, -2) << 14
                        | g(at[3].0, at[3].1) << 15
                }
                1 => {
                    g(-1, 0)
                        | g(-2, 0) << 1
                        | g(-3, 0) << 2
                        | g(at[0].0, at[0].1) << 3
                        | g(2, -1) << 4
                        | g(1, -1) << 5
                        | g(0, -1) << 6
                        | g(-1, -1) << 7
                        | g(-2, -1) << 8
                        | g(2, -2) << 9
                        | g(1, -2) << 10
                        | g(0, -2) << 11
                        | g(-1, -2) << 12
                }
                2 => {
                    g(-1, 0)
                        | g(-2, 0) << 1
                        | g(at[0].0, at[0].1) << 2
                        | g(1, -1) << 3
                        | g(0, -1) << 4
                        | g(-1, -1) << 5
                        | g(-2, -1) << 6
                        | g(1, -2) << 7
                        | g(0, -2) << 8
                        | g(-1, -2) << 9
                }
                _ => {
                    g(-1, 0)
                        | g(-2, 0) << 1
                        | g(-3, 0) << 2
                        | g(-4, 0) << 3
                        | g(at[0].0, at[0].1) << 4
                        | g(1, -1) << 5
                        | g(0, -1) << 6
                        | g(-1, -1) << 7
                        | g(-2, -1) << 8
                        | g(-3, -1) << 9
                }
            };
            let b = ar.bit(&mut cx[c as usize]);
            bm.d[y as usize * p.w + x as usize] = b as u8;
        }
    }
    Some(bm)
}

fn generic_ctx_size(template: u8) -> usize {
    match template {
        0 => 1 << 16,
        1 => 1 << 13,
        _ => 1 << 10,
    }
}

struct RefineParams<'b> {
    w: usize,
    h: usize,
    template: u8,
    reference: &'b Bitmap,
    dx: i32,
    dy: i32,
    tpgron: bool,
    at: [(i32, i32); 2],
}

fn refine_region(p: &RefineParams, ar: &mut Arith, cx: &mut [u8]) -> Bitmap {
    let mut bm = Bitmap::new(p.w, p.h, 0);
    let r = p.reference;
    let mut ltp = 0u32;
    
    let start_cx: usize = if p.template == 1 { 0x80 } else { 0x100 };
    for y in 0..p.h as i32 {
        if p.tpgron {
            ltp ^= ar.bit(&mut cx[start_cx]);
        }
        for x in 0..p.w as i32 {
            let rx = x - p.dx;
            let ry = y - p.dy;
            if ltp == 1 {
                
                let v = r.get(rx, ry);
                let mut same = true;
                'o: for j in -1..=1 {
                    for i in -1..=1 {
                        if r.get(rx + i, ry + j) != v {
                            same = false;
                            break 'o;
                        }
                    }
                }
                if same {
                    bm.d[y as usize * p.w + x as usize] = v as u8;
                    continue;
                }
            }
            let g = |dx: i32, dy: i32| bm.get(x + dx, y + dy);
            let c: u32 = if p.template == 0 {
                g(-1, 0)
                    | g(1, -1) << 1
                    | g(0, -1) << 2
                    | g(p.at[0].0, p.at[0].1) << 3
                    | r.get(rx + 1, ry + 1) << 4
                    | r.get(rx, ry + 1) << 5
                    | r.get(rx - 1, ry + 1) << 6
                    | r.get(rx + 1, ry) << 7
                    | r.get(rx, ry) << 8
                    | r.get(rx - 1, ry) << 9
                    | r.get(rx + 1, ry - 1) << 10
                    | r.get(rx, ry - 1) << 11
                    | r.get(rx + p.at[1].0, ry + p.at[1].1) << 12
            } else {
                g(-1, 0)
                    | g(1, -1) << 1
                    | g(0, -1) << 2
                    | g(-1, -1) << 3
                    | r.get(rx + 1, ry + 1) << 4
                    | r.get(rx, ry + 1) << 5
                    | r.get(rx + 1, ry) << 6
                    | r.get(rx, ry) << 7
                    | r.get(rx - 1, ry) << 8
                    | r.get(rx, ry - 1) << 9
            };
            let b = ar.bit(&mut cx[c as usize]);
            bm.d[y as usize * p.w + x as usize] = b as u8;
        }
    }
    bm
}

fn refine_ctx_size(template: u8) -> usize {
    if template == 0 {
        1 << 13
    } else {
        1 << 10
    }
}

struct TextParams<'b> {
    w: usize,
    h: usize,
    num_instances: u32,
    strips: u32,
    syms: Vec<&'b Bitmap>,
    def_pixel: u8,
    comb_op: u8,
    transposed: bool,
    ref_corner: u8,
    ds_offset: i32,
    refine: bool,
    r_template: u8,
    r_at: [(i32, i32); 2],
}

struct TextCtx {
    iadt: IntCtx,
    iafs: IntCtx,
    iads: IntCtx,
    iait: IntCtx,
    iari: IntCtx,
    iardw: IntCtx,
    iardh: IntCtx,
    iardx: IntCtx,
    iardy: IntCtx,
    iaid: IaId,
}

impl TextCtx {
    fn new(code_len: u32) -> TextCtx {
        TextCtx {
            iadt: IntCtx::new(),
            iafs: IntCtx::new(),
            iads: IntCtx::new(),
            iait: IntCtx::new(),
            iari: IntCtx::new(),
            iardw: IntCtx::new(),
            iardh: IntCtx::new(),
            iardx: IntCtx::new(),
            iardy: IntCtx::new(),
            iaid: IaId::new(code_len),
        }
    }
}

fn text_region(p: &TextParams, ar: &mut Arith, tc: &mut TextCtx, gr_cx: &mut [u8]) -> Option<Bitmap> {
    let mut bm = Bitmap::new(p.w, p.h, p.def_pixel);
    let mut stript: i64 = -(tc.iadt.decode(ar)? as i64) * p.strips as i64;
    let mut firsts: i64 = 0;
    let mut n: u32 = 0;
    while n < p.num_instances {
        let dt = tc.iadt.decode(ar)? as i64;
        stript += dt * p.strips as i64;
        let mut first = true;
        let mut curs: i64 = 0;
        loop {
            if first {
                let dfs = tc.iafs.decode(ar)? as i64;
                firsts += dfs;
                curs = firsts;
                first = false;
            } else {
                
                match tc.iads.decode(ar) {
                    None => break,
                    Some(ids) => {
                        if n >= p.num_instances {
                            return None;
                        }
                        curs += ids as i64 + p.ds_offset as i64;
                    }
                }
            }
            let curt: i64 = if p.strips == 1 { 0 } else { tc.iait.decode(ar)? as i64 };
            let ti = stript + curt;
            let id = tc.iaid.decode(ar);
            let sym = *p.syms.get(id)?;
            let mut refined: Option<Bitmap> = None;
            if p.refine {
                let ri = tc.iari.decode(ar)?;
                if ri != 0 {
                    let rdw = tc.iardw.decode(ar)?;
                    let rdh = tc.iardh.decode(ar)?;
                    let rdx = tc.iardx.decode(ar)?;
                    let rdy = tc.iardy.decode(ar)?;
                    let nw = sym.w as i32 + rdw;
                    let nh = sym.h as i32 + rdh;
                    if !refine_fits(nw as i64, nh as i64) {
                        return None;
                    }
                    let rp = RefineParams {
                        w: nw as usize,
                        h: nh as usize,
                        template: p.r_template,
                        reference: sym,
                        dx: ((rdw >> 1) + rdx) as i32,
                        dy: ((rdh >> 1) + rdy) as i32,
                        tpgron: false,
                        at: p.r_at,
                    };
                    refined = Some(refine_region(&rp, ar, gr_cx));
                }
            }
            let ib: &Bitmap = refined.as_ref().unwrap_or(sym);
            let (wi, hi) = (ib.w as i64, ib.h as i64);
            
            let right = p.ref_corner == 2 || p.ref_corner == 3;
            let bottom = p.ref_corner == 0 || p.ref_corner == 2;
            if !p.transposed && right {
                curs += wi - 1;
            } else if p.transposed && bottom {
                curs += hi - 1;
            }
            let (s, t) = (curs, ti);
            let (x, y) = if !p.transposed { (s, t) } else { (t, s) };
            let (px, py) = match p.ref_corner {
                1 => (x, y),
                3 => (x - wi + 1, y),
                0 => (x, y - hi + 1),
                _ => (x - wi + 1, y - hi + 1),
            };
            bm.combine(ib, px as i32, py as i32, p.comb_op);
            if !p.transposed && !right {
                curs += wi - 1;
            } else if p.transposed && !bottom {
                curs += hi - 1;
            }
            n += 1;
        }
    }
    Some(bm)
}

struct SymDict {
    exported: Vec<Bitmap>,
    
    retained: Option<(Vec<u8>, Vec<u8>)>,
}

fn ceil_log2(n: usize) -> u32 {
    let mut l = 0;
    while (1usize << l) < n {
        l += 1;
    }
    l
}

fn symbol_dict(data: &[u8], input: &[&Bitmap], reuse: Option<&(Vec<u8>, Vec<u8>)>) -> Option<SymDict> {
    let flags = u16::from_be_bytes([*data.first()?, *data.get(1)?]);
    let huff = flags & 1 != 0;
    let refagg = flags & 2 != 0;
    if huff {
        return None;
    }
    let template = ((flags >> 10) & 3) as u8;
    let r_template = ((flags >> 12) & 1) as u8;
    let mut pos = 2;
    let n_at = if template == 0 { 4 } else { 1 };
    let mut at = [(0i32, 0i32); 4];
    for slot in at.iter_mut().take(n_at) {
        *slot = (*data.get(pos)? as i8 as i32, *data.get(pos + 1)? as i8 as i32);
        pos += 2;
    }
    let mut r_at = [(0i32, 0i32); 2];
    if refagg && r_template == 0 {
        for slot in r_at.iter_mut() {
            *slot = (*data.get(pos)? as i8 as i32, *data.get(pos + 1)? as i8 as i32);
            pos += 2;
        }
    }
    let be32 = |p: usize| -> Option<u32> { Some(u32::from_be_bytes([*data.get(p)?, *data.get(p + 1)?, *data.get(p + 2)?, *data.get(p + 3)?])) };
    let num_ex = be32(pos)? as usize;
    let num_new = be32(pos + 4)? as usize;
    pos += 8;
    if num_new > 1 << 20 || num_ex > 1 << 21 {
        return None;
    }
    let mut ar = Arith::new(data.get(pos..)?);
    let mut gb_cx = vec![0u8; generic_ctx_size(template)];
    let mut gr_cx = vec![0u8; refine_ctx_size(r_template)];
    if flags & 0x100 != 0
        && let Some((g, r)) = reuse
            && g.len() == gb_cx.len() && r.len() == gr_cx.len() {
                gb_cx = g.clone();
                gr_cx = r.clone();
            }
    let (mut iadh, mut iadw, mut iaex, mut iaai) = (IntCtx::new(), IntCtx::new(), IntCtx::new(), IntCtx::new());
    let code_len = ceil_log2(input.len() + num_new);
    let mut tc = TextCtx::new(code_len);
    let mut new_syms: Vec<Bitmap> = Vec::with_capacity(num_new);
    let mut hcheight: i64 = 0;
    while new_syms.len() < num_new {
        hcheight += iadh.decode(&mut ar)? as i64;
        if !(0..=65535).contains(&hcheight) {
            return None;
        }
        let mut symwidth: i64 = 0;
        loop {
            let dw = match iadw.decode(&mut ar) {
                None => break,
                Some(v) => v as i64,
            };
            if new_syms.len() >= num_new {
                return None;
            }
            symwidth += dw;
            if !(0..=65535).contains(&symwidth) {
                return None;
            }
            let (sw, sh) = (symwidth as usize, hcheight as usize);
            let bm = if !refagg {
                let gp = GenericParams { mmr: false, w: sw, h: sh, template, tpgdon: false, at };
                generic_region(&gp, &[], Some(&mut ar), &mut gb_cx)?
            } else {
                let ninst = iaai.decode(&mut ar)?;
                let all: Vec<&Bitmap> = input.iter().copied().chain(new_syms.iter()).collect();
                if ninst == 1 {
                    let id = tc.iaid.decode(&mut ar);
                    let rdx = tc.iardx.decode(&mut ar)?;
                    let rdy = tc.iardy.decode(&mut ar)?;
                    let reference = *all.get(id)?;
                    let rp = RefineParams { w: sw, h: sh, template: r_template, reference, dx: rdx, dy: rdy, tpgron: false, at: r_at };
                    refine_region(&rp, &mut ar, &mut gr_cx)
                } else {
                    let tp = TextParams {
                        w: sw,
                        h: sh,
                        num_instances: ninst as u32,
                        strips: 1,
                        syms: all,
                        def_pixel: 0,
                        comb_op: 0,
                        transposed: false,
                        ref_corner: 1,
                        ds_offset: 0,
                        refine: true,
                        r_template,
                        r_at,
                    };
                    text_region(&tp, &mut ar, &mut tc, &mut gr_cx)?
                }
            };
            new_syms.push(bm);
        }
    }
    
    let total = input.len() + new_syms.len();
    let mut flags_ex = vec![false; total];
    let mut idx = 0usize;
    let mut cur = false;
    while idx < total {
        let run = iaex.decode(&mut ar)?;
        if run < 0 || idx + run as usize > total {
            return None;
        }
        for k in 0..run as usize {
            flags_ex[idx + k] = cur;
        }
        idx += run as usize;
        cur = !cur;
    }
    let mut exported = Vec::with_capacity(num_ex);
    for (i, f) in flags_ex.iter().enumerate() {
        if *f {
            exported.push(if i < input.len() { input[i].clone() } else { new_syms[i - input.len()].clone() });
        }
    }
    let retained = if flags & 0x200 != 0 { Some((gb_cx, gr_cx)) } else { None };
    Some(SymDict { exported, retained })
}

struct Segment<'d> {
    number: u32,
    kind: u8,
    refs: Vec<u32>,
    data: &'d [u8],
}

type Header = (u32, u8, Vec<u32>, Option<usize>, usize);

fn parse_header(d: &[u8], start: usize) -> Option<Header> {
    let be = |p: usize| -> Option<u32> { Some(u32::from_be_bytes([*d.get(p)?, *d.get(p + 1)?, *d.get(p + 2)?, *d.get(p + 3)?])) };
    let number = be(start)?;
    let flags = *d.get(start + 4)?;
    let kind = flags & 0x3F;
    let page_assoc_long = flags & 0x40 != 0;
    let mut pos = start + 5;
    let mut count = (*d.get(pos)? >> 5) as usize;
    if count == 7 {
        count = (be(pos)? & 0x1FFF_FFFF) as usize;
        pos += 4 + (count + 8) / 8;
    } else {
        pos += 1;
    }
    if count > 1 << 16 {
        return None;
    }
    let rsize = if number <= 256 { 1 } else if number <= 65536 { 2 } else { 4 };
    let mut refs = Vec::with_capacity(count);
    for _ in 0..count {
        let s = d.get(pos..pos + rsize)?;
        refs.push(match rsize {
            1 => s[0] as u32,
            2 => u16::from_be_bytes([s[0], s[1]]) as u32,
            _ => u32::from_be_bytes([s[0], s[1], s[2], s[3]]),
        });
        pos += rsize;
    }
    pos += if page_assoc_long { 4 } else { 1 };
    let len = be(pos)?;
    pos += 4;
    Some((number, kind, refs, if len == 0xFFFF_FFFF { None } else { Some(len as usize) }, pos))
}

fn unknown_length(d: &[u8], pos: usize) -> Option<usize> {
    
    let mmr = d.get(pos + 17)? & 1 != 0;
    let marker: [u8; 2] = if mmr { [0, 0] } else { [0xFF, 0xAC] };
    let mut i = pos + 18;
    while i + 1 < d.len() {
        if d[i] == marker[0] && d[i + 1] == marker[1] {
            return Some(i + 2 + 4 - pos);
        }
        i += 1;
    }
    None
}

fn parse_segments(d: &[u8]) -> Option<Vec<Segment<'_>>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + 11 <= d.len() {
        let (number, kind, refs, len, dp) = parse_header(d, pos)?;
        let len = match len {
            Some(l) => l,
            None => unknown_length(d, dp)?,
        };
        let data = d.get(dp..dp.checked_add(len)?)?;
        out.push(Segment { number, kind, refs, data });
        pos = dp + len;
    }
    Some(out)
}

fn parse_file(d: &[u8]) -> Option<Vec<Segment<'_>>> {
    if d.len() < 9 || d[..8] != [0x97, 0x4A, 0x42, 0x32, 0x0D, 0x0A, 0x1A, 0x0A] {
        return None;
    }
    let flags = d[8];
    let mut pos = if flags & 2 == 0 { 13 } else { 9 };
    if flags & 1 != 0 {
        return parse_segments(d.get(pos..)?);
    }
    let mut headers = Vec::new();
    loop {
        let h = parse_header(d, pos)?;
        pos = h.4;
        let end = h.1 == 51;
        headers.push(h);
        if end {
            break;
        }
    }
    let mut out = Vec::new();
    for (number, kind, refs, len, _) in headers {
        let len = len?;
        let data = d.get(pos..pos.checked_add(len)?)?;
        out.push(Segment { number, kind, refs, data });
        pos += len;
    }
    Some(out)
}

fn grow(pg: &mut Bitmap, unknown: bool, y: i32, h: usize, def: u8) -> bool {
    if unknown && y >= 0 && y as usize + h > pg.h {
        let new_h = y as usize + h;
        // A page whose height is unknown grows to wherever the next region is
        // placed, and the region's y is a signed 32-bit number read from the
        // file. The page information guard above compares the height it was
        // given - zero, when the height is unknown - so it lets this through and
        // the resize below is the first thing that looks at the real size:
        // 100000 by 1000000001 bytes for the fixture in `fixtures/fuzz`.
        let area = (pg.w as u64).saturating_mul(new_h as u64);
        sigha_guardmax::note(sigha_guardmax::JBIG2_REFINE_AREA, area);
        if area > crate::util::MAX_PIXELS {
            return false;
        }
        pg.h = new_h;
        pg.d.resize(pg.w * pg.h, def);
    }
    true
}

struct RegionInfo {
    w: usize,
    h: usize,
    x: i32,
    y: i32,
    op: u8,
}

fn region_info(d: &[u8]) -> Option<RegionInfo> {
    if d.len() < 17 {
        return None;
    }
    let be = |i: usize| u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
    let (w, h) = (be(0) as usize, be(4) as usize);
    if w > 1 << 16 || h > 1 << 17 || w * h > 1 << 28 {
        return None;
    }
    Some(RegionInfo { w, h, x: be(8) as i32, y: be(12) as i32, op: d[16] & 7 })
}

pub fn decode_bitmap(data: &[u8], globals: Option<&[u8]>, fallback_w: usize, fallback_h: usize) -> Option<Bitmap> {
    let mut segs = Vec::new();
    if let Some(g) = globals {
        segs.extend(parse_segments(g)?);
    }
    
    if data.starts_with(&[0x97, 0x4A, 0x42, 0x32, 0x0D, 0x0A, 0x1A, 0x0A]) {
        segs.extend(parse_file(data)?);
    } else {
        segs.extend(parse_segments(data)?);
    }
    decode_segments(&segs, fallback_w, fallback_h)
}

pub fn decode_file(data: &[u8]) -> Option<Bitmap> {
    let segs = parse_file(data)?;
    decode_segments(&segs, 0, 0)
}

fn huff_guard(syms: usize, instances: u32) -> bool {
    sigha_guardmax::note(
        sigha_guardmax::JBIG2_HUFF_COUNTS,
        (syms as u64).max(u64::from(instances)),
    );
    syms > 65536 || instances > 262144
}

/// Whether a refined region of `nw` x `nh` is small enough to build.
///
/// The product is taken in `u64`. Both sides can be 65535, and 65535 * 65535 is
/// 4,294,836,225, which is past `i32::MAX`: the same comparison written in `i32`
/// wraps to a negative number and lets the region through, and the bitmap it
/// then builds is `nw * nh` bytes.
fn refine_fits(nw: i64, nh: i64) -> bool {
    let inside = nw >= 0 && nh >= 0 && nw <= 65535 && nh <= 65535;
    let area = if inside { (nw as u64) * (nh as u64) } else { u64::MAX };
    sigha_guardmax::note(sigha_guardmax::JBIG2_REFINE_AREA, area);
    inside && area <= 1 << 26
}

fn dbg() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("JBDBG").is_some())
}

fn decode_segments(segs: &[Segment], fallback_w: usize, fallback_h: usize) -> Option<Bitmap> {
    let mut page: Option<Bitmap> = None;
    let mut page_op = 0u8;
    let mut unknown_h = false;
    let mut stripe_end: usize = 0;
    let mut page_def = 0u8;
    let mut dicts: Vec<(u32, SymDict)> = Vec::new();
    
    let mut regions: std::collections::HashMap<u32, Bitmap> = std::collections::HashMap::new();
    
    let mut htabs: std::collections::HashMap<u32, HuffTable> = std::collections::HashMap::new();
    for s in segs {
        match s.kind {
            48 => {
                let d = s.data;
                if d.len() < 19 {
                    return None;
                }
                let w = u32::from_be_bytes([d[0], d[1], d[2], d[3]]) as usize;
                let mut h = u32::from_be_bytes([d[4], d[5], d[6], d[7]]) as usize;
                if h == 0xFFFF_FFFF {
                    unknown_h = true;
                    h = fallback_h;
                }
                let fl = d[16];
                let def = (fl >> 2) & 1;
                page_def = def;
                page_op = (fl >> 3) & 3;
                
                if w == 0
                    || (h == 0 && !unknown_h)
                    || (w as u64) * (h as u64) > crate::util::MAX_PIXELS
                {
                    return None;
                }
                page = Some(Bitmap::new(w, h, def));
            }
            0 => {
                let mut input: Vec<&Bitmap> = Vec::new();
                for r in &s.refs {
                    if let Some((_, d)) = dicts.iter().find(|(n, _)| n == r) {
                        input.extend(d.exported.iter());
                    }
                }
                let reuse = s.refs.iter().rev().find_map(|r| dicts.iter().find(|(n, _)| n == r)).and_then(|(_, d)| d.retained.as_ref());
                let huff = s.data.len() >= 2 && s.data[1] & 1 != 0;
                let dict = if huff {
                    let fl = u16::from_be_bytes([s.data[0], s.data[1]]);
                    let tabs = sd_tabs(fl, &s.refs, &htabs);
                    if tabs.is_none() && dbg() { eprintln!("sd {}: user table", s.number); }
                    let d = symbol_dict_huff(s.data, &input, &tabs?);
                    if d.is_none() && dbg() { eprintln!("sd {}: huff body failed (insyms {})", s.number, input.len()); }
                    d?
                } else {
                    symbol_dict(s.data, &input, reuse)?
                };
                dicts.push((s.number, dict));
            }
            36 | 38 | 39 => {
                let ri = region_info(s.data)?;
                let d = &s.data[17..];
                let fl = *d.first()?;
                let mmr = fl & 1 != 0;
                let template = (fl >> 1) & 3;
                let tpgdon = fl & 8 != 0;
                let mut pos = 1;
                let mut at = [(0i32, 0i32); 4];
                if !mmr {
                    let n = if template == 0 { 4 } else { 1 };
                    for slot in at.iter_mut().take(n) {
                        *slot = (*d.get(pos)? as i8 as i32, *d.get(pos + 1)? as i8 as i32);
                        pos += 2;
                    }
                }
                let gp = GenericParams { mmr, w: ri.w, h: ri.h, template, tpgdon, at };
                let mut cx = vec![0u8; generic_ctx_size(template)];
                let bm = generic_region(&gp, d.get(pos..)?, None, &mut cx)?;
                if s.kind == 36 {
                    regions.insert(s.number, bm);
                } else {
                    let pg = page.as_mut()?;
                    if !grow(pg, unknown_h, ri.y, bm.h, page_def) {
                        return None;
                    }
                    pg.combine(&bm, ri.x, ri.y, ri.op);
                }
            }
            40 | 42 | 43 => {
                let ri = region_info(s.data)?;
                let d = &s.data[17..];
                let fl = *d.first()?;
                let template = fl & 1;
                let tpgron = fl & 2 != 0;
                let mut pos = 1;
                let mut at = [(0i32, 0i32); 2];
                if template == 0 {
                    for slot in at.iter_mut() {
                        *slot = (*d.get(pos)? as i8 as i32, *d.get(pos + 1)? as i8 as i32);
                        pos += 2;
                    }
                }
                
                let named = s.refs.iter().find_map(|n| regions.get(n)).cloned();
                let reference = match named {
                    Some(r) => r,
                    None => {
                        let pg = page.as_ref()?;
                        let mut r = Bitmap::new(ri.w, ri.h, 0);
                        for y in 0..ri.h {
                            for x in 0..ri.w {
                                r.d[y * ri.w + x] = pg.get(ri.x + x as i32, ri.y + y as i32) as u8;
                            }
                        }
                        r
                    }
                };
                let mut ar = Arith::new(d.get(pos..)?);
                let mut cx = vec![0u8; refine_ctx_size(template)];
                let rp = RefineParams { w: ri.w, h: ri.h, template, reference: &reference, dx: 0, dy: 0, tpgron, at };
                let bm = refine_region(&rp, &mut ar, &mut cx);
                if s.kind == 40 {
                    regions.insert(s.number, bm);
                } else {
                    let pg = page.as_mut()?;
                    if !grow(pg, unknown_h, ri.y, bm.h, page_def) {
                        return None;
                    }
                    pg.combine(&bm, ri.x, ri.y, ri.op);
                }
            }
            4 | 6 | 7 => {
                let ri = region_info(s.data)?;
                let d = &s.data[17..];
                let fl = u16::from_be_bytes([*d.first()?, *d.get(1)?]);
                let huff = fl & 1 != 0;
                let refine = fl & 2 != 0;
                let strips = 1u32 << ((fl >> 2) & 3);
                let ref_corner = ((fl >> 4) & 3) as u8;
                let transposed = fl & 0x40 != 0;
                let comb_op = ((fl >> 7) & 3) as u8;
                let def_pixel = ((fl >> 9) & 1) as u8;
                let mut ds = ((fl >> 10) & 0x1F) as i32;
                if ds > 15 {
                    ds -= 32;
                }
                let r_template = ((fl >> 15) & 1) as u8;
                let mut pos = 2;
                let mut r_at = [(0i32, 0i32); 2];
                let mut hflags = 0u16;
                if huff {
                    hflags = u16::from_be_bytes([*d.get(pos)?, *d.get(pos + 1)?]);
                    pos += 2;
                }
                if refine && r_template == 0 {
                    for slot in r_at.iter_mut() {
                        *slot = (*d.get(pos)? as i8 as i32, *d.get(pos + 1)? as i8 as i32);
                        pos += 2;
                    }
                }
                let ninst = u32::from_be_bytes([*d.get(pos)?, *d.get(pos + 1)?, *d.get(pos + 2)?, *d.get(pos + 3)?]);
                pos += 4;
                let mut syms: Vec<&Bitmap> = Vec::new();
                for r in &s.refs {
                    if let Some((_, dd)) = dicts.iter().find(|(n, _)| n == r) {
                        syms.extend(dd.exported.iter());
                    }
                }
                let code_len = ceil_log2(syms.len());
                let mut tc = TextCtx::new(code_len);
                let mut gr_cx = vec![0u8; refine_ctx_size(r_template)];
                let tp = TextParams {
                    w: ri.w,
                    h: ri.h,
                    num_instances: ninst,
                    strips,
                    syms,
                    def_pixel,
                    comb_op,
                    transposed,
                    ref_corner,
                    ds_offset: ds,
                    refine,
                    r_template,
                    r_at,
                };
                let bm = if huff {
                    let mut bits = Bits::new(d.get(pos..)?);
                    let tt = tr_tabs(hflags, &s.refs, &htabs);
                    if tt.is_none() && dbg() { eprintln!("tr {}: user table (hflags {:#06x})", s.number, hflags); }
                    let r = text_region_huff(&tp, &mut bits, &tt?);
                    if r.is_none() && dbg() { eprintln!("tr {}: huff body failed (syms {}, inst {})", s.number, tp.syms.len(), ninst); }
                    r?
                } else {
                    let mut ar = Arith::new(d.get(pos..)?);
                    text_region(&tp, &mut ar, &mut tc, &mut gr_cx)?
                };
                if s.kind == 4 {
                    regions.insert(s.number, bm);
                } else {
                    let pg = page.as_mut()?;
                    if !grow(pg, unknown_h, ri.y, bm.h, page_def) {
                        return None;
                    }
                    pg.combine(&bm, ri.x, ri.y, ri.op);
                }
            }
            16 | 20 | 22 | 23 => return None, 
            50 => {
                if s.data.len() >= 4 {
                    stripe_end = u32::from_be_bytes([s.data[0], s.data[1], s.data[2], s.data[3]]) as usize + 1;
                }
            }
            53 => {
                if let Some(t) = custom_table(s.data) {
                    htabs.insert(s.number, t);
                }
            }
            49 | 51 | 52 | 62 => {}
            _ => {}
        }
    }
    let _ = (page_op, fallback_w);
    if unknown_h
        && let Some(pg) = page.as_mut()
            && stripe_end > 0 {
                pg.h = stripe_end;
                pg.d.resize(pg.w * pg.h, page_def);
            }
    page
}

pub fn decode(data: &[u8], globals: Option<&[u8]>, width: usize, height: usize) -> Option<Vec<u8>> {
    let bm = decode_bitmap(data, globals, width, height)?;
    let stride = width.div_ceil(8);
    let mut out = vec![0xFFu8; stride * height];
    for y in 0..height.min(bm.h) {
        for x in 0..width.min(bm.w) {
            if bm.d[y * bm.w + x] == 1 {
                out[y * stride + x / 8] &= !(0x80 >> (x % 8));
            }
        }
    }
    Some(out)
}

#[path = "jbig2_huffdata.rs"]
mod huffdata;

struct Bits<'a> {
    d: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn new(d: &'a [u8]) -> Bits<'a> {
        Bits { d, pos: 0 }
    }
    fn bit(&mut self) -> Option<u32> {
        let byte = *self.d.get(self.pos >> 3)?;
        let v = ((byte >> (7 - (self.pos & 7))) & 1) as u32;
        self.pos += 1;
        Some(v)
    }
    fn bits(&mut self, n: u32) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            v = (v << 1) | self.bit()?;
        }
        Some(v)
    }
    fn align(&mut self) {
        self.pos = (self.pos + 7) & !7;
    }
    
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        self.align();
        let start = self.pos >> 3;
        let s = self.d.get(start..start + n)?;
        self.pos += n * 8;
        Some(s)
    }
}

#[derive(Clone)]
struct HuffTable {
    lines: Vec<(u8, u8, i32)>,
    codes: Vec<(u8, u32, u16)>,
    low: usize,
    oob: Option<usize>,
}

enum HV {
    Oob,
    Val(i64),
}

fn huff_build(lines: &[(u8, u8, i32)], has_oob: bool) -> Option<HuffTable> {
    let n = lines.len();
    if n < 2 {
        return None;
    }
    let low = n - if has_oob { 3 } else { 2 };
    let oob = if has_oob { Some(n - 1) } else { None };
    let mut lencount = [0u32; 33];
    for l in lines {
        if l.0 > 32 {
            return None;
        }
        lencount[l.0 as usize] += 1;
    }
    lencount[0] = 0;
    let mut codes = Vec::with_capacity(n);
    let mut firstcode: u32 = 0;
    for curlen in 1..=32usize {
        firstcode = (firstcode + lencount[curlen - 1]) << 1;
        let mut curcode = firstcode;
        for (i, l) in lines.iter().enumerate() {
            if l.0 as usize == curlen {
                codes.push((curlen as u8, curcode, i as u16));
                curcode += 1;
            }
        }
    }
    Some(HuffTable { lines: lines.to_vec(), codes, low, oob })
}

impl HuffTable {
    fn get(&self, b: &mut Bits) -> Option<HV> {
        let mut code = 0u32;
        let mut len = 0u8;
        loop {
            code = (code << 1) | b.bit()?;
            len += 1;
            if len > 32 {
                return None;
            }
            if let Some(&(_, _, idx)) = self.codes.iter().find(|c| c.0 == len && c.1 == code) {
                let i = idx as usize;
                if self.oob == Some(i) {
                    return Some(HV::Oob);
                }
                let (_, rlen, rlow) = self.lines[i];
                let off = if rlen > 0 { b.bits(rlen as u32)? as i64 } else { 0 };
                let v = if i == self.low { rlow as i64 - off } else { rlow as i64 + off };
                return Some(HV::Val(v));
            }
        }
    }
}

fn hval(b: &mut Bits, t: &HuffTable) -> Option<i64> {
    match t.get(b)? {
        HV::Val(v) => Some(v),
        HV::Oob => None,
    }
}

fn std_tab(i: usize) -> Option<HuffTable> {
    let (oob, lines) = huffdata::STANDARD[i];
    huff_build(lines, oob)
}

struct SdTabs {
    dh: HuffTable,
    dw: HuffTable,
    bmsize: HuffTable,
    agginst: HuffTable,
}

struct TrTabs {
    fs: HuffTable,
    ds: HuffTable,
    dt: HuffTable,
    rdw: HuffTable,
    rdh: HuffTable,
    rdx: HuffTable,
    rdy: HuffTable,
    rsize: HuffTable,
}

fn custom_table(data: &[u8]) -> Option<HuffTable> {
    if data.len() < 9 {
        return None;
    }
    let fl = data[0];
    let has_oob = fl & 1 != 0;
    let htps = ((fl >> 1) & 7) as u32 + 1;
    let htrs = ((fl >> 4) & 7) as u32 + 1;
    let htl = i32::from_be_bytes([data[1], data[2], data[3], data[4]]) as i64;
    let hth = i32::from_be_bytes([data[5], data[6], data[7], data[8]]) as i64;
    if htl >= hth {
        return None;
    }
    let mut b = Bits::new(&data[9..]);
    let mut lines: Vec<(u8, u8, i32)> = Vec::new();
    let mut cur = htl;
    while cur < hth {
        let pre = b.bits(htps)? as u8;
        let rlen = b.bits(htrs)? as u8;
        if rlen > 31 {
            return None;
        }
        lines.push((pre, rlen, cur as i32));
        cur += 1i64 << rlen;
        sigha_guardmax::note(sigha_guardmax::JBIG2_TABLE_LINES, lines.len() as u64);
        if lines.len() > 4096 {
            return None;
        }
    }
    lines.push((b.bits(htps)? as u8, 32, (htl - 1) as i32));
    lines.push((b.bits(htps)? as u8, 32, hth as i32));
    if has_oob {
        lines.push((b.bits(htps)? as u8, 0, 0));
    }
    huff_build(&lines, has_oob)
}

fn ref_table(refs: &[u32], tables: &std::collections::HashMap<u32, HuffTable>, n: usize) -> Option<HuffTable> {
    refs.iter().filter_map(|r| tables.get(r)).nth(n).cloned()
}

fn sd_tabs(fl: u16, refs: &[u32], tables: &std::collections::HashMap<u32, HuffTable>) -> Option<SdTabs> {
    let mut used = 0usize;
    let dh = match (fl >> 2) & 3 {
        0 => std_tab(3)?,
        1 => std_tab(4)?,
        3 => {
            let t = ref_table(refs, tables, used)?;
            used += 1;
            t
        }
        _ => return None,
    };
    let dw = match (fl >> 4) & 3 {
        0 => std_tab(1)?,
        1 => std_tab(2)?,
        3 => {
            let t = ref_table(refs, tables, used)?;
            used += 1;
            t
        }
        _ => return None,
    };
    let bmsize = if fl & 0x40 != 0 {
        let t = ref_table(refs, tables, used)?;
        used += 1;
        t
    } else {
        std_tab(0)?
    };
    let agginst = if fl & 0x80 != 0 {
        ref_table(refs, tables, used)?
    } else {
        std_tab(0)?
    };
    Some(SdTabs { dh, dw, bmsize, agginst })
}

fn tr_tabs(fl: u16, refs: &[u32], tables: &std::collections::HashMap<u32, HuffTable>) -> Option<TrTabs> {
    let mut used = 0usize;
    let fs = match fl & 3 {
        0 => std_tab(5)?,
        1 => std_tab(6)?,
        3 => {
            let t = ref_table(refs, tables, used)?;
            used += 1;
            t
        }
        _ => return None,
    };
    let ds = match (fl >> 2) & 3 {
        0 => std_tab(7)?,
        1 => std_tab(8)?,
        2 => std_tab(9)?,
        3 => {
            let t = ref_table(refs, tables, used)?;
            used += 1;
            t
        }
        _ => return None,
    };
    let dt = match (fl >> 4) & 3 {
        0 => std_tab(10)?,
        1 => std_tab(11)?,
        2 => std_tab(12)?,
        3 => {
            let t = ref_table(refs, tables, used)?;
            used += 1;
            t
        }
        _ => return None,
    };
    let mut rtab = |sel: u16| -> Option<HuffTable> {
        match sel {
            0 => std_tab(13),
            1 => std_tab(14),
            3 => {
                let t = ref_table(refs, tables, used)?;
                used += 1;
                Some(t)
            }
            _ => None,
        }
    };
    let rdw = rtab((fl >> 6) & 3)?;
    let rdh = rtab((fl >> 8) & 3)?;
    let rdx = rtab((fl >> 10) & 3)?;
    let rdy = rtab((fl >> 12) & 3)?;
    
    let rsize = if fl & 0x4000 != 0 {
        ref_table(refs, tables, used)?
    } else {
        std_tab(0)?
    };
    Some(TrTabs { fs, ds, dt, rdw, rdh, rdx, rdy, rsize })
}

fn symbol_id_table(b: &mut Bits, nsyms: usize) -> Option<HuffTable> {
    if nsyms == 0 {
        return None;
    }
    let mut rl = [(0u8, 0u8, 0i32); 35];
    for (i, r) in rl.iter_mut().enumerate() {
        *r = (b.bits(4)? as u8, 0, i as i32);
    }
    let runcodes = huff_build(&rl, false)?;
    let mut lens: Vec<(u8, u8, i32)> = Vec::with_capacity(nsyms);
    let mut index = 0usize;
    while index < nsyms {
        let code = hval(b, &runcodes)?;
        let (len, range) = if code < 32 {
            (code as u8, 1usize)
        } else if code == 32 {
            if index < 1 {
                return None;
            }
            (lens[index - 1].0, b.bits(2)? as usize + 3)
        } else if code == 33 {
            (0, b.bits(3)? as usize + 3)
        } else if code == 34 {
            (0, b.bits(7)? as usize + 11)
        } else {
            return None;
        };
        let range = range.min(nsyms - index);
        for k in 0..range {
            lens.push((len, 0, (index + k) as i32));
        }
        index += range;
    }
    b.align();
    huff_build(&lens, false)
}

fn text_region_huff(p: &TextParams, b: &mut Bits, t: &TrTabs) -> Option<Bitmap> {
    if huff_guard(0, p.num_instances) || p.w * p.h > 1 << 26 {
        return None;
    }
    let symcodes = symbol_id_table(b, p.syms.len())?;
    let mut bm = Bitmap::new(p.w, p.h, p.def_pixel);
    let log_strips = p.strips.trailing_zeros();
    let mut stript: i64 = -hval(b, &t.dt)? * p.strips as i64;
    let mut firsts: i64 = 0;
    let mut n: u32 = 0;
    while n < p.num_instances {
        let dt = hval(b, &t.dt)?;
        stript += dt * p.strips as i64;
        let mut first = true;
        let mut curs: i64 = 0;
        loop {
            if first {
                firsts += hval(b, &t.fs)?;
                curs = firsts;
                first = false;
            } else {
                let ids = match t.ds.get(b)? {
                    HV::Oob => break,
                    HV::Val(v) => v,
                };
                if n >= p.num_instances {
                    return None;
                }
                curs += ids + p.ds_offset as i64;
            }
            let curt: i64 = if p.strips == 1 { 0 } else { b.bits(log_strips)? as i64 };
            let ti = stript + curt;
            let id = hval(b, &symcodes)?;
            let sym = *p.syms.get(id as usize)?;
            let mut refined: Option<Bitmap> = None;
            if p.refine {
                let ri = b.bit()?;
                if ri != 0 {
                    let rdw = hval(b, &t.rdw)?;
                    let rdh = hval(b, &t.rdh)?;
                    let rdx = hval(b, &t.rdx)?;
                    let rdy = hval(b, &t.rdy)?;
                    let mut bmsize = hval(b, &t.rsize)?;
                    let nw = sym.w as i64 + rdw;
                    let nh = sym.h as i64 + rdh;
                    if !refine_fits(nw, nh) {
                        return None;
                    }
                    if bmsize == 0 {
                        bmsize = (((nw + 7) / 8) * nh) as i64;
                    }
                    let bytes = b.take(bmsize as usize)?;
                    let mut ar = Arith::new(bytes);
                    let mut cx = vec![0u8; refine_ctx_size(p.r_template)];
                    let rp = RefineParams {
                        w: nw as usize,
                        h: nh as usize,
                        template: p.r_template,
                        reference: sym,
                        dx: ((rdw >> 1) + rdx) as i32,
                        dy: ((rdh >> 1) + rdy) as i32,
                        tpgron: false,
                        at: p.r_at,
                    };
                    refined = Some(refine_region(&rp, &mut ar, &mut cx));
                }
            }
            let ib: &Bitmap = refined.as_ref().unwrap_or(sym);
            let (wi, hi) = (ib.w as i64, ib.h as i64);
            let right = p.ref_corner == 2 || p.ref_corner == 3;
            let bottom = p.ref_corner == 0 || p.ref_corner == 2;
            if !p.transposed && right {
                curs += wi - 1;
            } else if p.transposed && bottom {
                curs += hi - 1;
            }
            let (s, tt) = (curs, ti);
            let (x, y) = if !p.transposed { (s, tt) } else { (tt, s) };
            let (px, py) = match p.ref_corner {
                1 => (x, y),
                3 => (x - wi + 1, y),
                0 => (x, y - hi + 1),
                _ => (x - wi + 1, y - hi + 1),
            };
            bm.combine(ib, px as i32, py as i32, p.comb_op);
            if !p.transposed && !right {
                curs += wi - 1;
            } else if p.transposed && !bottom {
                curs += hi - 1;
            }
            n += 1;
        }
    }
    Some(bm)
}

fn symbol_dict_huff(data: &[u8], input: &[&Bitmap], t: &SdTabs) -> Option<SymDict> {
    let fl = u16::from_be_bytes([*data.first()?, *data.get(1)?]);
    let refagg = fl & 2 != 0;
    let template = ((fl >> 10) & 3) as u8;
    let r_template = ((fl >> 12) & 1) as u8;
    let mut pos = 2;
    
    let n_at = if template == 0 { 4 } else { 1 };
    let mut at = [(0i32, 0i32); 4];
    if refagg {
        for slot in at.iter_mut().take(n_at) {
            *slot = (*data.get(pos)? as i8 as i32, *data.get(pos + 1)? as i8 as i32);
            pos += 2;
        }
    }
    let mut r_at = [(0i32, 0i32); 2];
    if refagg && r_template == 0 {
        for slot in r_at.iter_mut() {
            *slot = (*data.get(pos)? as i8 as i32, *data.get(pos + 1)? as i8 as i32);
            pos += 2;
        }
    }
    let be32 = |p: usize| -> Option<u32> { Some(u32::from_be_bytes([*data.get(p)?, *data.get(p + 1)?, *data.get(p + 2)?, *data.get(p + 3)?])) };
    let num_ex = be32(pos)? as usize;
    let num_new = be32(pos + 4)? as usize;
    pos += 8;
    if num_new > 1 << 20 || num_ex > 1 << 21 {
        return None;
    }
    
    if huff_guard(num_new, 0) {
        return None;
    }
    let body = data.get(pos..)?;
    if dbg() { eprintln!("sdh: refagg {} tpl {} pos {} numex {} numnew {}", refagg, template, pos, num_ex, num_new); }
    let mut b = Bits::new(body);
    let mut new_syms: Vec<Bitmap> = Vec::with_capacity(num_new);
    let mut hcheight: i64 = 0;
    while new_syms.len() < num_new {
        let hcdh = hval(&mut b, &t.dh);
        if hcdh.is_none() && dbg() { eprintln!("sdh: HCDH failed at sym {}", new_syms.len()); }
        hcheight += hcdh?;
        if !(0..=65535).contains(&hcheight) {
            return None;
        }
        let hc = hcheight as usize;
        let mut symwidth: i64 = 0;
        let mut totwidth: i64 = 0;
        let mut widths: Vec<usize> = Vec::new();
        loop {
            let dw = match t.dw.get(&mut b)? {
                HV::Oob => break,
                HV::Val(v) => v,
            };
            symwidth += dw;
            if !(0..=65535).contains(&symwidth) {
                return None;
            }
            totwidth += symwidth;
            if new_syms.len() + widths.len() > num_new {
                return None;
            }
            if refagg {
                let (sw, sh) = (symwidth as usize, hc);
                let ninst = hval(&mut b, &t.agginst)?;
                if ninst <= 0 {
                    return None;
                }
                if sw * sh > 1 << 26 {
                    return None;
                }
                let bm = {
                    let all: Vec<&Bitmap> = input.iter().copied().chain(new_syms.iter()).collect();
                    if ninst > 1 {
                        let tp = TextParams {
                            w: sw,
                            h: sh,
                            num_instances: ninst as u32,
                            strips: 1,
                            syms: all,
                            def_pixel: 0,
                            comb_op: 0,
                            transposed: false,
                            ref_corner: 1,
                            ds_offset: 0,
                            refine: true,
                            r_template,
                            r_at,
                        };
                        let tt = TrTabs {
                            fs: std_tab(5)?,
                            ds: std_tab(7)?,
                            dt: std_tab(10)?,
                            rdw: std_tab(13)?,
                            rdh: std_tab(13)?,
                            rdx: std_tab(13)?,
                            rdy: std_tab(13)?,
                            rsize: std_tab(0)?,
                        };
                        text_region_huff(&tp, &mut b, &tt)?
                    } else {
                        
                        let code_len = ceil_log2(input.len() + num_new);
                        let id = b.bits(code_len)? as usize;
                        let rdx = hval(&mut b, &std_tab(13)?)?;
                        let rdy = hval(&mut b, &std_tab(13)?)?;
                        let mut bmsize = hval(&mut b, &std_tab(0)?)?;
                        let reference = *all.get(id)?;
                        if bmsize == 0 {
                            bmsize = (reference.w.div_ceil(8) * reference.h) as i64;
                        }
                        let bytes = b.take(bmsize as usize)?;
                        let mut ar = Arith::new(bytes);
                        let mut cx = vec![0u8; refine_ctx_size(r_template)];
                        let rp = RefineParams {
                            w: sw,
                            h: sh,
                            template: r_template,
                            reference,
                            dx: rdx as i32,
                            dy: rdy as i32,
                            tpgron: false,
                            at: r_at,
                        };
                        refine_region(&rp, &mut ar, &mut cx)
                    }
                };
                new_syms.push(bm);
            } else {
                widths.push(symwidth as usize);
            }
        }
        if !refagg {
            let tw = totwidth as usize;
            if tw == 0 || tw * hc > 1 << 26 {
                return None;
            }
            let bmsize = hval(&mut b, &t.bmsize);
            if bmsize.is_none() && dbg() { eprintln!("sdh: BMSIZE failed, widths {:?}", widths); }
            let bmsize = bmsize?;
            let coll = if bmsize == 0 {
                let stride = tw.div_ceil(8);
                let rows = b.take(hc * stride)?;
                let mut bm = Bitmap::new(tw, hc, 0);
                for y in 0..hc {
                    for x in 0..tw {
                        bm.d[y * tw + x] = (rows[y * stride + x / 8] >> (7 - (x & 7))) & 1;
                    }
                }
                bm
            } else {
                let bytes = b.take(bmsize as usize)?;
                let gp = GenericParams { mmr: true, w: tw, h: hc, template: 0, tpgdon: false, at: [(0, 0); 4] };
                generic_region(&gp, bytes, None, &mut Vec::new())?
            };
            let mut x = 0usize;
            for w in &widths {
                let mut s = Bitmap::new(*w, hc, 0);
                for y in 0..hc {
                    for xx in 0..*w {
                        s.d[y * w + xx] = coll.d[y * tw + x + xx];
                    }
                }
                new_syms.push(s);
                x += *w;
            }
        }
    }
    
    let total = input.len() + new_syms.len();
    let mut flags_ex = vec![false; total];
    let b1 = std_tab(0)?;
    let mut idx = 0usize;
    let mut cur = false;
    let mut guard = 0usize;
    while idx < total {
        guard += 1;
        if guard > 2 * total + 4 {
            return None;
        }
        let run = hval(&mut b, &b1)?;
        if run < 0 || idx + run as usize > total {
            return None;
        }
        for k in 0..run as usize {
            flags_ex[idx + k] = cur;
        }
        idx += run as usize;
        cur = !cur;
    }
    let mut exported = Vec::with_capacity(num_ex);
    for (i, f) in flags_ex.iter().enumerate() {
        if *f {
            exported.push(if i < input.len() { input[i].clone() } else { new_syms[i - input.len()].clone() });
        }
    }
    Some(SymDict { exported, retained: None })
}

// The fixture is built here rather than committed, for the reason the 140-byte
// CID-keyed CFF and the 138-byte TIFF are built in their tests: the format is
// small enough to write honestly, and a stream written next to its assertions
// says which field each one depends on.
#[allow(clippy::expect_used, clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
#[cfg(test)]
mod jbig2_fixture {
    use super::*;

    /// A refined region of 65535 by 65535 is refused before anything is built.
    ///
    /// `nw` and `nh` are the symbol's size plus a delta the stream carries, so a
    /// small symbol and a large delta reach the top of the range: both sides can
    /// be 65535, and the product is 4,294,836,225. The guard read it in `i32`,
    /// where that product wraps to a negative number and passes, and the bitmap
    /// it then built is `nw * nh` bytes.
    #[test]
    fn a_refined_region_of_65535_by_65535_is_refused() {
        assert!(!refine_fits(65535, 65535), "65535 x 65535 is 4,294,836,225 pixels");
        assert!(!refine_fits(65535, 46341), "46341 x 65535 is past 2^31 and past 2^26");
        assert!(refine_fits(8192, 8192), "8192 x 8192 is exactly 2^26, which the guard allows");
        assert!(!refine_fits(8192, 8193), "one row past 2^26 is refused");
        assert!(!refine_fits(-1, 10), "a negative side is refused");
        assert!(!refine_fits(65536, 1), "a side past 65535 is refused");
    }

    fn segment(number: u32, kind: u8, page: u8, data: &[u8]) -> Vec<u8> {
        let mut s = Vec::new();
        s.extend_from_slice(&number.to_be_bytes());
        s.push(kind);
        s.push(0); // no referred-to segments, so no retention flags
        s.push(page);
        s.extend_from_slice(&(data.len() as u32).to_be_bytes());
        s.extend_from_slice(data);
        s
    }

    fn page_info(w: u32, h: u32) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&w.to_be_bytes());
        d.extend_from_slice(&h.to_be_bytes());
        d.extend_from_slice(&0u32.to_be_bytes()); // x resolution
        d.extend_from_slice(&0u32.to_be_bytes()); // y resolution
        d.push(0); // default pixel 0 (white), default combination operator
        d.push(0); // default striping
        d.push(0); // unused
        d
    }

    /// A generic region coded in the two-dimensional scheme, which is what a
    /// scanned page uses. `bits` is the coded row data.
    fn generic_region_mmr(w: u32, h: u32, x: u32, y: u32, bits: &[u8]) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&w.to_be_bytes());
        d.extend_from_slice(&h.to_be_bytes());
        d.extend_from_slice(&x.to_be_bytes());
        d.extend_from_slice(&y.to_be_bytes());
        d.push(0); // combination operator: or
        d.push(1); // bit 0: the two-dimensional scheme; template 0, no typical prediction
        d.extend_from_slice(bits);
        d
    }

    #[test]
    fn a_page_information_segment_and_one_generic_region_decode_to_a_bitmap() {
        let mut stream = segment(0, 48, 1, &page_info(8, 8));
        // Eight rows of white against an all-white reference line are one
        // vertical-0 code each, so the coded data is eight set bits.
        stream.extend_from_slice(&segment(1, 38, 1, &generic_region_mmr(8, 8, 0, 0, &[0xFF])));

        let bm = decode_bitmap(&stream, None, 0, 0).expect("the stream decodes");
        assert_eq!((bm.w, bm.h), (8, 8), "the page information segment gives the page size");
        assert!(bm.d.iter().all(|&p| p == 0), "eight vertical-0 codes are eight white rows");

        let out = decode(&stream, None, 8, 8).expect("the packed form decodes");
        assert_eq!(out, vec![0xFFu8; 8], "packed white is all bits set");
    }

    /// The coded rows are written as bits so the coding is visible: a horizontal
    /// run for the black row, a horizontal run for the white row that follows it
    /// (the reference line has changed, so that row cannot be a vertical code),
    /// and one vertical-0 code for each of the six white rows after that.
    fn black_row_then_white_rows() -> Vec<u8> {
        let bits = concat!(
            "001", "00110101", "000101", // horizontal: white run 0, black run 8
            "001", "10011", "0000110111", // horizontal: white run 8, black run 0
            "1", "1", "1", "1", "1", "1", // six vertical-0 codes
        );
        let mut out = Vec::new();
        let b = bits.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let mut byte = 0u8;
            for k in 0..8 {
                byte <<= 1;
                if i + k < b.len() && b[i + k] == b'1' {
                    byte |= 1;
                }
            }
            out.push(byte);
            i += 8;
        }
        out
    }

    #[test]
    fn a_generic_region_carries_the_pixels_it_codes() {
        let mut stream = segment(0, 48, 1, &page_info(8, 8));
        stream.extend_from_slice(&segment(
            1,
            38,
            1,
            &generic_region_mmr(8, 8, 0, 0, &black_row_then_white_rows()),
        ));

        let bm = decode_bitmap(&stream, None, 0, 0).expect("the stream decodes");
        assert_eq!((bm.w, bm.h), (8, 8), "the page is eight by eight");
        let row0: Vec<u8> = bm.d[0..8].to_vec();
        assert_eq!(row0, vec![1u8; 8], "the first row is the black row the stream codes");
        assert!(
            bm.d[8..].iter().all(|&p| p == 0),
            "the seven rows after it are white"
        );

        let out = decode(&stream, None, 8, 8).expect("the packed form decodes");
        assert_eq!(out[0], 0x00, "a black first row packs to zero, since black clears the bit");
        assert_eq!(&out[1..], &[0xFFu8; 7], "the rest packs to white");
    }

    /// A stream whose segments are the ones a scanned page uses and this
    /// fixture does not decode: a symbol dictionary, a text region and a
    /// refinement region, each with a header and the shortest body that names
    /// its own fields.
    ///
    /// The bodies are not coded pictures. What this walks is the segment header
    /// and the field reads that follow it, at every truncation, because those
    /// run before any arithmetic decoder is built and a header that reads past
    /// the end is a panic rather than a refusal.
    fn segments_without_coded_bodies() -> Vec<u8> {
        let mut stream = segment(0, 48, 1, &page_info(8, 8));
        let mut sd = Vec::new();
        sd.extend_from_slice(&0u16.to_be_bytes()); // flags: arithmetic, no aggregation
        sd.extend_from_slice(&0u32.to_be_bytes()); // exported symbols
        sd.extend_from_slice(&0u32.to_be_bytes()); // new symbols
        stream.extend_from_slice(&segment(1, 0, 1, &sd));
        let mut tr = Vec::new();
        tr.extend_from_slice(&8u32.to_be_bytes());
        tr.extend_from_slice(&8u32.to_be_bytes());
        tr.extend_from_slice(&0u32.to_be_bytes());
        tr.extend_from_slice(&0u32.to_be_bytes());
        tr.push(0); // combination operator
        tr.extend_from_slice(&0u16.to_be_bytes()); // text region flags
        stream.extend_from_slice(&segment(2, 4, 1, &tr));
        let mut rr = Vec::new();
        rr.extend_from_slice(&8u32.to_be_bytes());
        rr.extend_from_slice(&8u32.to_be_bytes());
        rr.extend_from_slice(&0u32.to_be_bytes());
        rr.extend_from_slice(&0u32.to_be_bytes());
        rr.push(0);
        rr.push(0); // refinement flags: template 0
        stream.extend_from_slice(&segment(3, 40, 1, &rr));
        stream
    }

    #[test]
    fn a_stream_with_symbol_text_and_refinement_segments_is_refused_at_every_cut() {
        let stream = segments_without_coded_bodies();
        for cut in 0..stream.len() {
            let got = std::panic::catch_unwind(|| decode_bitmap(&stream[..cut], None, 0, 0));
            assert!(
                got.is_ok(),
                "a stream cut at {cut} of {} panicked in a segment header",
                stream.len()
            );
        }
        // The whole stream has no coded symbol, so it must be refused rather
        // than answered with a blank page: a decoder that returned an empty
        // bitmap here would report success for a page it never drew.
        assert!(
            decode_bitmap(&stream, None, 0, 0).is_none(),
            "a stream whose symbols are never coded is refused"
        );
    }

    /// Every prefix of the stream, which is a proof about every truncation rather
    /// than a sample of them: a hand-built stream is the only place where every
    /// boundary is under the test's control.
    #[test]
    fn every_truncation_of_the_stream_is_refused_or_decodes_inside_the_page() {
        let mut stream = segment(0, 48, 1, &page_info(8, 8));
        stream.extend_from_slice(&segment(
            1,
            38,
            1,
            &generic_region_mmr(8, 8, 0, 0, &black_row_then_white_rows()),
        ));

        let mut refused = 0usize;
        let mut decoded = 0usize;
        for cut in 0..stream.len() {
            let got = std::panic::catch_unwind(|| decode_bitmap(&stream[..cut], None, 0, 0));
            let got = got.unwrap_or_else(|_| panic!("a stream cut at {cut} of {} panicked", stream.len()));
            match got {
                None => refused += 1,
                Some(bm) => {
                    decoded += 1;
                    assert!(
                        bm.w <= 8 && bm.h <= 8,
                        "a stream cut at {cut} produced a {} by {} bitmap for an eight by eight page",
                        bm.w,
                        bm.h
                    );
                    assert_eq!(bm.d.len(), bm.w * bm.h, "a cut at {cut} left the bitmap short");
                }
            }
        }
        assert!(refused > 0, "no truncation was refused, so the sweep proves nothing");
        assert_eq!(refused + decoded, stream.len(), "every cut is accounted for");
        // The stream is a page segment and a region segment; a cut inside the
        // first must not be read as a page, so the header cut is refused.
        assert!(
            decode_bitmap(&stream[..10], None, 0, 0).is_none(),
            "a cut inside the page segment's header is refused"
        );
    }
}
