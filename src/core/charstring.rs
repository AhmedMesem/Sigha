












use crate::core::cff::Index;
use crate::core::font::{Bbox, OutlineSink};

const MAX_STACK: usize = 48;
const MAX_DEPTH: usize = 10;

const MAX_SEGMENTS: usize = 1 << 20;

enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Curve(f32, f32, f32, f32, f32, f32),
    Close,
}

struct Run<'a> {
    data: &'a [u8],
    gsubrs: &'a Index,
    lsubrs: &'a Index,
    stack: Vec<f32>,
    segs: Vec<Seg>,
    x: f32,
    y: f32,
    stems: usize,
    width_seen: bool,
    
    
    stated_width: Option<f32>,
    open: bool,
    done: bool,
    bbox: Option<Bbox>,
    
    
    seac: Option<Seac>,
}



#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seac {
    pub bchar: u8,
    pub achar: u8,
    pub adx: f32,
    pub ady: f32,
}

fn bias(count: usize) -> i64 {
    if count < 1240 {
        107
    } else if count < 33900 {
        1131
    } else {
        32768
    }
}

impl Run<'_> {
    fn push(&mut self, v: f32) -> Option<()> {
        if self.stack.len() >= MAX_STACK {
            return None;
        }
        self.stack.push(v);
        Some(())
    }

    fn arg(&self, i: usize) -> Option<f32> {
        self.stack.get(i).copied()
    }

    fn grow(&mut self, x: f32, y: f32) {
        let b = self.bbox.get_or_insert(Bbox { x_min: x, y_min: y, x_max: x, y_max: y });
        b.x_min = b.x_min.min(x);
        b.y_min = b.y_min.min(y);
        b.x_max = b.x_max.max(x);
        b.y_max = b.y_max.max(y);
    }

    fn push_seg(&mut self, s: Seg) -> Option<()> {
        if self.segs.len() >= MAX_SEGMENTS {
            return None;
        }
        self.segs.push(s);
        Some(())
    }

    fn close(&mut self) -> Option<()> {
        if self.open {
            self.open = false;
            self.push_seg(Seg::Close)?;
        }
        Some(())
    }

    fn move_by(&mut self, dx: f32, dy: f32) -> Option<()> {
        self.close()?;
        self.x += dx;
        self.y += dy;
        self.grow(self.x, self.y);
        self.open = true;
        self.push_seg(Seg::Move(self.x, self.y))
    }

    fn line_by(&mut self, dx: f32, dy: f32) -> Option<()> {
        if !self.open {
            return None;
        }
        self.x += dx;
        self.y += dy;
        self.grow(self.x, self.y);
        self.push_seg(Seg::Line(self.x, self.y))
    }

    fn curve_by(&mut self, d: [f32; 6]) -> Option<()> {
        if !self.open {
            return None;
        }
        let [dx1, dy1, dx2, dy2, dx3, dy3] = d;
        let (x1, y1) = (self.x + dx1, self.y + dy1);
        let (x2, y2) = (x1 + dx2, y1 + dy2);
        let (x3, y3) = (x2 + dx3, y2 + dy3);
        self.grow(x1, y1);
        self.grow(x2, y2);
        self.grow(x3, y3);
        self.x = x3;
        self.y = y3;
        self.push_seg(Seg::Curve(x1, y1, x2, y2, x3, y3))
    }

    
    
    fn take_width(&mut self, expected: Option<usize>) {
        if self.width_seen {
            return;
        }
        self.width_seen = true;
        let extra = match expected {
            Some(n) => self.stack.len() > n,
            None => self.stack.len() % 2 == 1,
        };
        if extra && !self.stack.is_empty() {
            self.stated_width = Some(self.stack.remove(0));
        }
    }

    fn stems(&mut self) {
        self.take_width(None);
        self.stems += self.stack.len() / 2;
        self.stack.clear();
    }

    fn call(&mut self, code: &[u8], depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        let mut i = 0usize;
        while let Some(&b) = code.get(i) {
            i += 1;
            match b {
                28 => {
                    let v = i16::from_be_bytes([*code.get(i)?, *code.get(i + 1)?]);
                    i += 2;
                    self.push(f32::from(v))?;
                }
                32..=246 => self.push(f32::from(i16::from(b) - 139))?,
                247..=250 => {
                    let v = (i16::from(b) - 247) * 256 + i16::from(*code.get(i)?) + 108;
                    i += 1;
                    self.push(f32::from(v))?;
                }
                251..=254 => {
                    let v = -(i16::from(b) - 251) * 256 - i16::from(*code.get(i)?) - 108;
                    i += 1;
                    self.push(f32::from(v))?;
                }
                255 => {
                    let v = i32::from_be_bytes([
                        *code.get(i)?,
                        *code.get(i + 1)?,
                        *code.get(i + 2)?,
                        *code.get(i + 3)?,
                    ]);
                    i += 4;
                    self.push(v as f32 / 65536.0)?;
                }
                1 | 3 | 18 | 23 => self.stems(),
                19 | 20 => {
                    
                    self.stems();
                    i += self.stems.div_ceil(8);
                }
                21 => {
                    self.take_width(Some(2));
                    let (dx, dy) = (self.arg(0)?, self.arg(1)?);
                    self.stack.clear();
                    self.move_by(dx, dy)?;
                }
                22 => {
                    self.take_width(Some(1));
                    let dx = self.arg(0)?;
                    self.stack.clear();
                    self.move_by(dx, 0.0)?;
                }
                4 => {
                    self.take_width(Some(1));
                    let dy = self.arg(0)?;
                    self.stack.clear();
                    self.move_by(0.0, dy)?;
                }
                5 => {
                    if !self.stack.len().is_multiple_of(2) {
                        return None;
                    }
                    let a = std::mem::take(&mut self.stack);
                    for [x, y] in a.as_chunks::<2>().0 {
                        self.line_by(*x, *y)?;
                    }
                }
                6 | 7 => {
                    let mut horizontal = b == 6;
                    let a = std::mem::take(&mut self.stack);
                    if a.is_empty() {
                        return None;
                    }
                    for v in a {
                        if horizontal {
                            self.line_by(v, 0.0)?;
                        } else {
                            self.line_by(0.0, v)?;
                        }
                        horizontal = !horizontal;
                    }
                }
                8 => {
                    if self.stack.is_empty() || !self.stack.len().is_multiple_of(6) {
                        return None;
                    }
                    let a = std::mem::take(&mut self.stack);
                    for c in a.as_chunks::<6>().0 {
                        self.curve_by(*c)?;
                    }
                }
                24 => {
                    
                    let n = self.stack.len();
                    if n < 8 || !(n - 2).is_multiple_of(6) {
                        return None;
                    }
                    let a = std::mem::take(&mut self.stack);
                    let (curves, line) = a.split_at(n - 2);
                    for c in curves.as_chunks::<6>().0 {
                        self.curve_by(*c)?;
                    }
                    self.line_by(*line.first()?, *line.get(1)?)?;
                }
                25 => {
                    
                    let n = self.stack.len();
                    if n < 8 || !(n - 6).is_multiple_of(2) {
                        return None;
                    }
                    let a = std::mem::take(&mut self.stack);
                    let (lines, curve) = a.split_at(n - 6);
                    for [x, y] in lines.as_chunks::<2>().0 {
                        self.line_by(*x, *y)?;
                    }
                    self.curve_by(curve.try_into().ok()?)?;
                }
                26 => {
                    
                    let a = std::mem::take(&mut self.stack);
                    let (mut dx1, rest) = if a.len() % 4 == 1 {
                        (*a.first()?, a.get(1..)?)
                    } else {
                        (0.0, a.as_slice())
                    };
                    if rest.is_empty() || !rest.len().is_multiple_of(4) {
                        return None;
                    }
                    for &[dya, dxb, dyb, dyc] in rest.as_chunks::<4>().0 {
                        self.curve_by([dx1, dya, dxb, dyb, 0.0, dyc])?;
                        dx1 = 0.0;
                    }
                }
                27 => {
                    
                    let a = std::mem::take(&mut self.stack);
                    let (mut dy1, rest) = if a.len() % 4 == 1 {
                        (*a.first()?, a.get(1..)?)
                    } else {
                        (0.0, a.as_slice())
                    };
                    if rest.is_empty() || !rest.len().is_multiple_of(4) {
                        return None;
                    }
                    for &[dxa, dxb, dyb, dxc] in rest.as_chunks::<4>().0 {
                        self.curve_by([dxa, dy1, dxb, dyb, dxc, 0.0])?;
                        dy1 = 0.0;
                    }
                }
                30 | 31 => {
                    let mut horizontal = b == 31;
                    let a = std::mem::take(&mut self.stack);
                    if a.len() < 4 || !(a.len().is_multiple_of(4) || a.len() % 4 == 1) {
                        return None;
                    }
                    let mut at = 0usize;
                    while a.len() - at >= 4 {
                        let rem = a.len() - at;
                        let g = |k: usize| a.get(at + k).copied();
                        let tail = if rem == 5 { g(4)? } else { 0.0 };
                        let (v0, v1, v2, v3) = (g(0)?, g(1)?, g(2)?, g(3)?);
                        if horizontal {
                            self.curve_by([v0, 0.0, v1, v2, tail, v3])?;
                        } else {
                            self.curve_by([0.0, v0, v1, v2, v3, tail])?;
                        }
                        horizontal = !horizontal;
                        at += 4;
                        if rem == 5 {
                            at += 1;
                        }
                    }
                }
                10 | 29 => {
                    let subrs = if b == 10 { self.lsubrs } else { self.gsubrs };
                    let n = self.stack.pop()?;
                    if !n.is_finite() {
                        return None;
                    }
                    let idx = n as i64 + bias(subrs.len());
                    let sub = subrs.get(usize::try_from(idx).ok()?, self.data)?;
                    self.call(sub, depth + 1)?;
                    if self.done {
                        return Some(());
                    }
                }
                11 => return Some(()),
                14 => {
                    
                    
                    
                    
                    let n = self.endchar_args();
                    self.take_width(Some(n));
                    if self.stack.len() == 4 {
                        let a = std::mem::take(&mut self.stack);
                        let g = |k: usize| a.get(k).copied();
                        let (adx, ady, bchar, achar) = (g(0)?, g(1)?, g(2)?, g(3)?);
                        let code = |v: f32| -> Option<u8> {
                            if v.fract() != 0.0 || !(0.0..=255.0).contains(&v) {
                                return None;
                            }
                            Some(v as u8)
                        };
                        self.seac = Some(Seac { bchar: code(bchar)?, achar: code(achar)?, adx, ady });
                    } else if !self.stack.is_empty() {
                        return None;
                    }
                    self.close()?;
                    self.done = true;
                    return Some(());
                }
                12 => {
                    let e = *code.get(i)?;
                    i += 1;
                    self.escape(e)?;
                }
                _ => return None,
            }
        }
        Some(())
    }

    
    
    
    fn endchar_args(&self) -> usize {
        if self.stack.len() >= 4 { 4 } else { 0 }
    }

    fn escape(&mut self, e: u8) -> Option<()> {
        let a = std::mem::take(&mut self.stack);
        let g = |k: usize| a.get(k).copied();
        match e {
            
            34 if a.len() == 7 => {
                let (dx1, dx2, dy2, dx3, dx4, dx5, dx6) = (g(0)?, g(1)?, g(2)?, g(3)?, g(4)?, g(5)?, g(6)?);
                self.curve_by([dx1, 0.0, dx2, dy2, dx3, 0.0])?;
                self.curve_by([dx4, 0.0, dx5, -dy2, dx6, 0.0])
            }
            
            35 if a.len() == 13 => {
                let c1 = [g(0)?, g(1)?, g(2)?, g(3)?, g(4)?, g(5)?];
                let c2 = [g(6)?, g(7)?, g(8)?, g(9)?, g(10)?, g(11)?];
                self.curve_by(c1)?;
                self.curve_by(c2)
            }
            
            36 if a.len() == 9 => {
                let (dx1, dy1, dx2, dy2, dx3, dx4, dx5, dy5, dx6) =
                    (g(0)?, g(1)?, g(2)?, g(3)?, g(4)?, g(5)?, g(6)?, g(7)?, g(8)?);
                self.curve_by([dx1, dy1, dx2, dy2, dx3, 0.0])?;
                self.curve_by([dx4, 0.0, dx5, dy5, dx6, -(dy1 + dy2 + dy5)])
            }
            
            37 if a.len() == 11 => {
                let (mut sx, mut sy) = (0.0f32, 0.0f32);
                for k in 0..5 {
                    sx += g(2 * k)?;
                    sy += g(2 * k + 1)?;
                }
                let d6 = g(10)?;
                let (dx6, dy6) = if sx.abs() > sy.abs() { (d6, -sy) } else { (-sx, d6) };
                self.curve_by([g(0)?, g(1)?, g(2)?, g(3)?, g(4)?, g(5)?])?;
                self.curve_by([g(6)?, g(7)?, g(8)?, g(9)?, dx6, dy6])
            }
            
            
            
            
            
            
            0 => Some(()),
            _ => None,
        }
    }
}





pub(crate) fn outline(
    code: &[u8],
    data: &[u8],
    gsubrs: &Index,
    lsubrs: &Index,
    sink: &mut dyn OutlineSink,
) -> Option<Bbox> {
    outline_seac(code, data, gsubrs, lsubrs, sink).and_then(|(b, s)| if s.is_some() { None } else { b })
}





pub(crate) fn advance(
    code: &[u8],
    data: &[u8],
    gsubrs: &Index,
    lsubrs: &Index,
    default_width_x: f64,
    nominal_width_x: f64,
) -> f64 {
    let mut r = Run {
        data,
        gsubrs,
        lsubrs,
        stack: Vec::with_capacity(MAX_STACK),
        segs: Vec::new(),
        x: 0.0,
        y: 0.0,
        stems: 0,
        width_seen: false,
        stated_width: None,
        open: false,
        done: false,
        bbox: None,
        seac: None,
    };
    let _ = r.call(code, 0);
    match r.stated_width {
        Some(w) => nominal_width_x + f64::from(w),
        None => default_width_x,
    }
}



pub(crate) fn outline_seac(
    code: &[u8],
    data: &[u8],
    gsubrs: &Index,
    lsubrs: &Index,
    sink: &mut dyn OutlineSink,
) -> Option<(Option<Bbox>, Option<Seac>)> {
    let mut r = Run {
        data,
        gsubrs,
        lsubrs,
        stack: Vec::with_capacity(MAX_STACK),
        segs: Vec::new(),
        x: 0.0,
        y: 0.0,
        stems: 0,
        width_seen: false,
        stated_width: None,
        open: false,
        done: false,
        bbox: None,
        seac: None,
    };
    r.call(code, 0)?;
    r.close()?;
    for s in &r.segs {
        match *s {
            Seg::Move(x, y) => sink.move_to(x, y),
            Seg::Line(x, y) => sink.line_to(x, y),
            Seg::Curve(a, b, c, d, e, f) => sink.curve_to(a, b, c, d, e, f),
            Seg::Close => sink.close(),
        }
    }
    Some((r.bbox, r.seac))
}
