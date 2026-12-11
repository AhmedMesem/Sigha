#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Matrix { Bt601, Bt709, Bt2020 }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Range { Limited, Full }

const ONE: i32 = 1 << 16;

fn coef(m: Matrix) -> (i32, i32, i32, i32, i32) {
    
    match m {
        Matrix::Bt601 => (1164 * ONE / 1000, 1596 * ONE / 1000, 391 * ONE / 1000, 813 * ONE / 1000, 2018 * ONE / 1000),
        Matrix::Bt709 => (1164 * ONE / 1000, 1793 * ONE / 1000, 213 * ONE / 1000, 533 * ONE / 1000, 2120 * ONE / 1000),
        
        Matrix::Bt2020 => (1164 * ONE / 1000, 1679 * ONE / 1000, 187 * ONE / 1000, 650 * ONE / 1000, 2141 * ONE / 1000),
    }
}

pub struct Choice {
    pub matrix: Matrix,
    pub range: Range,
    /// What had to be guessed, in the words the person is shown, or nothing when
    /// the file said both things itself.
    pub note: Option<String>,
}

/// What to believe about a frame's colour, given what its stream declared.
///
/// The two declarations are independent: a stream can carry a matrix without a
/// range flag, or a range without a matrix. Each one that is missing is guessed,
/// and the guess is said out loud. A file that declares both is told nothing,
/// because nothing was assumed about it.
///
/// The guess for a matrix is the height rule: BT.709 from 720 lines up, BT.601
/// below. It is not a claim about the picture. It is the convention of the tool
/// that made most untagged files, so an untagged file reads the way the rest of
/// the world already shows it. ffmpeg picks its own matrix by the same rule and
/// writes nothing: a 1600x1000 file it makes is untagged and 709, a 640x360 one
/// is untagged and 601, and a file scaled down from a tagged source keeps its tag
/// and never reaches this rule.
///
/// The class the rule gets wrong is a file that is untagged, under 720 lines, and
/// actually 709. Three things produce it: a screen recording of a window or a
/// cropped region, where the content was RGB and the encoder was set to 709 with
/// the VUI left out; a small square or vertical export cut from a 709 timeline by
/// an exporter that writes no VUI; and an image sequence or GIF turned into video
/// by a tool that converted with 709 and tagged nothing. On a 480x270 preview of
/// 709 content read as BT.601, the picture lands up to 38 code values from the
/// 709 one. Moving the branch to 709 would buy that class and cost the common one
/// 22, on 601 data at 480 lines read as 709.
///
/// Phone video is not in that class, and this rule is not about it. A phone
/// writes BT.709 in the stream, and portrait video is coded 1080x1920, so the
/// height is the long side and the rule reaches 709 before the tag matters.
pub fn choose(declared: Option<Matrix>, declared_range: Option<Range>, height: usize) -> Choice {
    let range = declared_range.unwrap_or(Range::Limited);
    let matrix = match declared {
        Some(m) => m,
        None => if height >= 720 { Matrix::Bt709 } else { Matrix::Bt601 },
    };
    let name = if matrix == Matrix::Bt709 { "BT.709" } else { "BT.601" };
    let kind = if height >= 720 { "HD" } else { "SD" };
    let note = match (declared, declared_range) {
        (Some(_), Some(_)) => None,
        (None, None) => Some(format!("assumed {name} and limited range for an {kind} frame with no colour metadata")),
        (None, Some(_)) => Some(format!("assumed {name} for an {kind} frame that does not name its matrix")),
        (Some(_), None) => Some("assumed limited range for a frame that does not say its range".to_string()),
    };
    Choice { matrix, range, note }
}

#[inline]
fn clip(x: i32) -> u8 { if x < 0 { 0 } else if x > 255 { 255 } else { x as u8 } }

#[inline]
fn chroma_for(r: Range, c: i32) -> i32 { chroma_for_wide(r, c as i64) as i32 }

#[inline]
fn chroma_for_wide(r: Range, c: i64) -> i64 {
    match r {
        Range::Limited => c,
        Range::Full => c * 224 / 255,
    }
}

pub fn yuv420p_to_rgb24(y: &[u8], u: &[u8], v: &[u8], w: usize, h: usize, stride_y: usize, stride_c: usize, m: Matrix, r: Range, out: &mut [u8]) {
    if w == 0 || h == 0 {
        return;
    }
    let cw = w.div_ceil(2);
    let ch = h.div_ceil(2);
    assert!(stride_y >= w, "luma stride is narrower than the picture");
    assert!(stride_c >= cw, "chroma stride is narrower than the picture");
    assert!(y.len() >= stride_y * (h - 1) + w, "luma plane too short");
    assert!(u.len() >= stride_c * (ch - 1) + cw, "chroma plane too short");
    assert!(v.len() >= stride_c * (ch - 1) + cw, "chroma plane too short");
    assert!(out.len() >= w * h * 3, "rgb24 buffer too short");
    let (yc, rv, gu, gv, bu) = coef(m);
    let (y_off, y_scale) = match r {
        Range::Limited => (16, yc),
        
        Range::Full => (0, ONE),
    };
    let (rv, gu, gv, bu) = (chroma_for(r, rv), chroma_for(r, gu), chroma_for(r, gv), chroma_for(r, bu));
    for j in 0..h {
        let yrow = j * stride_y;
        let crow = (j / 2) * stride_c;
        for i in 0..w {
            let c = crow + i / 2;
            let yt = (y[yrow + i] as i32 - y_off) * y_scale;
            let uu = u[c] as i32 - 128;
            let vv = v[c] as i32 - 128;
            let rr = (yt + rv * vv + ONE / 2) >> 16;
            let gg = (yt - gu * uu - gv * vv + ONE / 2) >> 16;
            let bb = (yt + bu * uu + ONE / 2) >> 16;
            let o = (j * w + i) * 3;
            out[o] = clip(rr);
            out[o + 1] = clip(gg);
            out[o + 2] = clip(bb);
        }
    }
}

// The presentation path needs the same conversion with an alpha byte, and
// writing it here beats writing rgb24 and expanding it afterwards: the second
// pass over pixels that were just written costs more than the extra store. It
// is a sibling rather than a flag or a layout parameter on the function above,
// so that the numbers on that measured path cannot move.
pub fn yuv420p_to_rgba(y: &[u8], u: &[u8], v: &[u8], w: usize, h: usize, stride_y: usize, stride_c: usize, m: Matrix, r: Range, out: &mut [u8]) {
    if w == 0 || h == 0 {
        return;
    }
    let cw = w.div_ceil(2);
    let ch = h.div_ceil(2);
    assert!(stride_y >= w, "luma stride is narrower than the picture");
    assert!(stride_c >= cw, "chroma stride is narrower than the picture");
    assert!(y.len() >= stride_y * (h - 1) + w, "luma plane too short");
    assert!(u.len() >= stride_c * (ch - 1) + cw, "chroma plane too short");
    assert!(v.len() >= stride_c * (ch - 1) + cw, "chroma plane too short");
    assert!(out.len() >= w * h * 4, "rgba buffer too short");
    let (yc, rv, gu, gv, bu) = coef(m);
    let (y_off, y_scale) = match r {
        Range::Limited => (16, yc),
        Range::Full => (0, ONE),
    };
    let (rv, gu, gv, bu) = (chroma_for(r, rv), chroma_for(r, gu), chroma_for(r, gv), chroma_for(r, bu));
    for j in 0..h {
        let yrow = j * stride_y;
        let crow = (j / 2) * stride_c;
        for i in 0..w {
            let c = crow + i / 2;
            let yt = (y[yrow + i] as i32 - y_off) * y_scale;
            let uu = u[c] as i32 - 128;
            let vv = v[c] as i32 - 128;
            let rr = (yt + rv * vv + ONE / 2) >> 16;
            let gg = (yt - gu * uu - gv * vv + ONE / 2) >> 16;
            let bb = (yt + bu * uu + ONE / 2) >> 16;
            let o = (j * w + i) * 4;
            out[o] = clip(rr);
            out[o + 1] = clip(gg);
            out[o + 2] = clip(bb);
            out[o + 3] = 255;
        }
    }
}


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Subsampling {
    
    S420,
    
    S422,
    
    S444,
}

impl Subsampling {
    
    pub fn chroma_size(self, w: usize, h: usize) -> (usize, usize) {
        match self {
            Subsampling::S420 => (w.div_ceil(2), h.div_ceil(2)),
            Subsampling::S422 => (w.div_ceil(2), h),
            Subsampling::S444 => (w, h),
        }
    }

    #[inline]
    fn index(self, i: usize, j: usize, cw: usize) -> usize {
        match self {
            Subsampling::S420 => (j / 2) * cw + i / 2,
            Subsampling::S422 => j * cw + i / 2,
            Subsampling::S444 => j * cw + i,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plane { Luma, Chroma }

fn coefs_at(m: Matrix, depth: u8) -> (i64, i64, i64, i64, i64) {
    let (yc8, rv8, gu8, gv8, bu8) = coef(m);
    if depth == 8 {
        
        return (yc8 as i64, rv8 as i64, gu8 as i64, gv8 as i64, bu8 as i64);
    }
    let s = (depth as i64) - 8;
    let max = (1i64 << depth) - 1;
    let luma = ((max << 16) + (219 << s) / 2) / (219 << s);
    let chroma = |c: i32| -> i64 { ((c as i64) * max + (255 << s) / 2) / (255 << s) };
    (luma, chroma(rv8), chroma(gu8), chroma(gv8), chroma(bu8))
}

fn rgb_at(y: i64, u: i64, v: i64, depth: u8, m: Matrix, r: Range) -> (i64, i64, i64) {
    let (luma, rv, gu, gv, bu) = coefs_at(m, depth);
    
    let (rv, gu, gv, bu) = (chroma_for_wide(r, rv), chroma_for_wide(r, gu), chroma_for_wide(r, gv), chroma_for_wide(r, bu));
    let s = (depth as i64) - 8;
    let max = (1i64 << depth) - 1;
    let (y_off, y_scale) = match r {
        Range::Limited => (16i64 << s, luma),
        
        Range::Full => (0i64, 1i64 << 16),
    };
    let c_off = 128i64 << s;
    let yt = (y - y_off) * y_scale;
    let uu = u - c_off;
    let vv = v - c_off;
    let rr = (yt + rv * vv + (1 << 15)) >> 16;
    let gg = (yt - gu * uu - gv * vv + (1 << 15)) >> 16;
    let bb = (yt + bu * uu + (1 << 15)) >> 16;
    (rr.clamp(0, max), gg.clamp(0, max), bb.clamp(0, max))
}

// The same arithmetic as rgb_at at eight bits, for callers that sample a plane
// pixel by pixel rather than converting a whole frame.
pub fn yuv_pixel(y: u8, u: u8, v: u8, m: Matrix, r: Range) -> [u8; 3] {
    let (rr, gg, bb) = rgb_at(y as i64, u as i64, v as i64, 8, m, r);
    [rr as u8, gg as u8, bb as u8]
}


pub fn yuv_to_rgb24(y: &[u8], u: &[u8], v: &[u8], w: usize, h: usize, sub: Subsampling, m: Matrix, r: Range, out: &mut [u8]) {
    assert!(y.len() >= w * h, "luma plane too short");
    let (cw, ch) = sub.chroma_size(w, h);
    assert!(u.len() >= cw * ch && v.len() >= cw * ch, "chroma plane too short");
    assert!(out.len() >= w * h * 3, "rgb buffer too short");
    for j in 0..h {
        for i in 0..w {
            let c = sub.index(i, j, cw);
            let (rr, gg, bb) = rgb_at(y[j * w + i] as i64, u[c] as i64, v[c] as i64, 8, m, r);
            let o = (j * w + i) * 3;
            out[o] = rr as u8;
            out[o + 1] = gg as u8;
            out[o + 2] = bb as u8;
        }
    }
}

pub fn yuv16_to_rgb48(y: &[u16], u: &[u16], v: &[u16], w: usize, h: usize, sub: Subsampling, depth: u8, m: Matrix, r: Range, out: &mut [u16]) {
    assert!((8..=16).contains(&depth), "depth {depth} is outside 8..=16");
    assert!(y.len() >= w * h, "luma plane too short");
    let (cw, ch) = sub.chroma_size(w, h);
    assert!(u.len() >= cw * ch && v.len() >= cw * ch, "chroma plane too short");
    assert!(out.len() >= w * h * 3, "rgb buffer too short");
    let max = (1i64 << depth) - 1;
    for j in 0..h {
        for i in 0..w {
            let c = sub.index(i, j, cw);
            let (rr, gg, bb) = rgb_at(y[j * w + i] as i64, u[c] as i64, v[c] as i64, depth, m, r);
            let o = (j * w + i) * 3;
            for (k, v16) in [rr, gg, bb].into_iter().enumerate() {
                out[o + k] = ((v16 * 65535 + max / 2) / max) as u16;
            }
        }
    }
}

pub fn rgb48_to_rgb24(src: &[u16], out: &mut [u8]) {
    assert!(out.len() >= src.len(), "rgb24 buffer too short");
    for (i, &s) in src.iter().enumerate() {
        out[i] = ((s as u32 * 255 + 32767) / 65535) as u8;
    }
}

fn div_round(a: i64, b: i64) -> i64 {
    if a >= 0 { (a + b / 2) / b } else { -((-a + b / 2) / b) }
}

pub fn convert_range(src: &[u16], depth: u8, plane: Plane, from: Range, to: Range, out: &mut [u16]) {
    assert!((8..=16).contains(&depth), "depth {depth} is outside 8..=16");
    assert!(out.len() >= src.len(), "range buffer too short");
    let s = (depth as i64) - 8;
    let max = (1i64 << depth) - 1;
    let (lo, hi, center) = match plane {
        Plane::Luma => (16i64 << s, 235i64 << s, 0i64),
        Plane::Chroma => (16i64 << s, 240i64 << s, 1i64 << (depth - 1)),
    };
    let span = hi - lo;
    for (i, &x) in src.iter().enumerate() {
        let x = x as i64;
        let v = match (from, to) {
            (Range::Limited, Range::Full) if plane == Plane::Luma => div_round((x - lo) * max, span),
            (Range::Full, Range::Limited) if plane == Plane::Luma => lo + div_round(x * span, max),
            (Range::Limited, Range::Full) => center + div_round((x - center) * max, span),
            (Range::Full, Range::Limited) => center + div_round((x - center) * span, max),
            _ => x,
        };
        out[i] = v.clamp(0, max) as u16;
    }
}

fn weights(m: Matrix) -> (f64, f64) {
    match m {
        Matrix::Bt601 => (0.299, 0.114),
        Matrix::Bt709 => (0.2126, 0.0722),
        Matrix::Bt2020 => (0.2627, 0.0593),
    }
}

fn rgb_from_yuv(y: f64, u: f64, v: f64, m: Matrix) -> (f64, f64, f64) {
    let (kr, kb) = weights(m);
    let kg = 1.0 - kr - kb;
    let r = y + 2.0 * (1.0 - kr) * v;
    let b = y + 2.0 * (1.0 - kb) * u;
    let g = (y - kr * r - kb * b) / kg;
    (r, g, b)
}

fn yuv_from_rgb(r: f64, g: f64, b: f64, m: Matrix) -> (f64, f64, f64) {
    let (kr, kb) = weights(m);
    let kg = 1.0 - kr - kb;
    let y = kr * r + kg * g + kb * b;
    (y, (b - y) / (2.0 * (1.0 - kb)), (r - y) / (2.0 * (1.0 - kr)))
}

pub fn convert_matrix(y: &[u16], u: &[u16], v: &[u16], w: usize, h: usize, sub: Subsampling, depth: u8, from: Matrix, to: Matrix, out_y: &mut [u16], out_u: &mut [u16], out_v: &mut [u16]) {
    assert!((8..=16).contains(&depth), "depth {depth} is outside 8..=16");
    let (cw, ch) = sub.chroma_size(w, h);
    assert!(y.len() >= w * h && out_y.len() >= w * h, "luma plane too short");
    assert!(u.len() >= cw * ch && v.len() >= cw * ch, "chroma plane too short");
    assert!(out_u.len() >= cw * ch && out_v.len() >= cw * ch, "chroma plane too short");
    let max = (1i64 << depth) - 1;
    let c = (1i64 << (depth - 1)) as f64;
    let clamp = |x: f64| -> u16 { (x.round().clamp(0.0, max as f64)) as u16 };
    let px = |yy: u16, uu: u16, vv: u16| -> (u16, u16, u16) {
        if from == to {
            return (yy, uu, vv);
        }
        let (r, g, b) = rgb_from_yuv(yy as f64, uu as f64 - c, vv as f64 - c, from);
        let (ny, nu, nv) = yuv_from_rgb(r, g, b, to);
        (clamp(ny), clamp(nu + c), clamp(nv + c))
    };
    for j in 0..h {
        for i in 0..w {
            let (ny, _, _) = px(y[j * w + i], u[sub.index(i, j, cw)], v[sub.index(i, j, cw)]);
            out_y[j * w + i] = ny;
        }
    }
    for j in 0..ch {
        for i in 0..cw {
            let k = j * cw + i;
            let (_, nu, nv) = px(y[j.min(h - 1) * w + i.min(w - 1)], u[k], v[k]);
            out_u[k] = nu;
            out_v[k] = nv;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The defect this fixes: a file that declares its matrix and its range was
    /// told the range had been assumed, and told it had no colour metadata at all.
    #[test]
    fn a_frame_that_declares_its_matrix_and_range_is_told_nothing() {
        let c = choose(Some(Matrix::Bt709), Some(Range::Limited), 720);
        assert_eq!(c.matrix, Matrix::Bt709);
        assert_eq!(c.range, Range::Limited);
        assert!(c.note.is_none(), "a file that declared both was told {:?}", c.note);
    }

    #[test]
    fn a_frame_that_declares_a_full_range_is_told_nothing() {
        let c = choose(Some(Matrix::Bt709), Some(Range::Full), 720);
        assert_eq!(c.range, Range::Full);
        assert!(c.note.is_none(), "a file that declared both was told {:?}", c.note);
    }

    #[test]
    fn a_frame_that_declares_only_its_range_is_not_told_its_range_was_assumed() {
        let c = choose(None, Some(Range::Limited), 720);
        assert_eq!(c.matrix, Matrix::Bt709);
        let note = c.note.expect("the matrix was guessed, and that has to be said");
        assert!(!note.contains("range"), "the range was declared and the note talks about it anyway: {note}");
    }

    #[test]
    fn a_frame_that_declares_only_its_matrix_is_not_told_its_matrix_was_assumed() {
        let c = choose(Some(Matrix::Bt601), None, 720);
        assert_eq!(c.matrix, Matrix::Bt601, "a declared matrix is not a guess, whatever the height says");
        assert_eq!(c.range, Range::Limited);
        let note = c.note.expect("the range was guessed, and that has to be said");
        assert!(!note.contains("BT."), "the matrix was declared and the note talks about it anyway: {note}");
    }

    #[test]
    fn a_frame_with_no_metadata_is_told_which_two_things_were_guessed() {
        let c = choose(None, None, 480);
        assert_eq!(c.matrix, Matrix::Bt601);
        assert_eq!(c.range, Range::Limited);
        let note = c.note.expect("two things were guessed, and both have to be said");
        assert!(note.contains("BT.601") && note.contains("limited range"), "{note}");
    }

    #[test]
    fn the_height_rule_still_switches_at_720_lines() {
        assert_eq!(choose(None, None, 480).matrix, Matrix::Bt601);
        assert_eq!(choose(None, None, 719).matrix, Matrix::Bt601);
        assert_eq!(choose(None, None, 720).matrix, Matrix::Bt709);
        assert_eq!(choose(None, None, 1080).matrix, Matrix::Bt709);
    }
}
