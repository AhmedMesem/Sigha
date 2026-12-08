use sigha_codecs::media::video::color::{self, Matrix, Range};

// The padding bytes are 0xff, not zeroes: reading a padding byte where a
// picture pixel belongs changes the output, so the comparison below tests the
// stride itself instead of passing because both sides happened to be zero.
fn padded(w: usize, h: usize, stride: usize, seed: usize) -> (Vec<u8>, Vec<u8>) {
    let mut plane = vec![0xffu8; stride * h];
    let mut tight = vec![0u8; w * h];
    for j in 0..h {
        for i in 0..w {
            let p = ((i * 7 + j * 13 + seed * 29) % 251) as u8;
            plane[j * stride + i] = p;
            tight[j * w + i] = p;
        }
    }
    (plane, tight)
}

fn main() {
    let cases = [(1366usize, 768usize), (1918, 1080), (1370, 770), (1920, 1080), (704, 288), (3, 5), (1, 1)];
    let mut skew_seen = 0u64;
    for &(w, h) in &cases {
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let stride_y = w.div_ceil(16) * 16;
        let stride_c = (stride_y / 2).max(1);
        let (yp, yt) = padded(w, h, stride_y, 1);
        let (up, ut) = padded(cw, ch, stride_c, 2);
        let (vp, vt) = padded(cw, ch, stride_c, 3);
        for m in [Matrix::Bt601, Matrix::Bt709, Matrix::Bt2020] {
            for r in [Range::Limited, Range::Full] {
                let mut got = vec![0u8; w * h * 3];
                color::yuv420p_to_rgb24(&yp, &up, &vp, w, h, stride_y, stride_c, m, r, &mut got);
                let mut want = vec![0u8; w * h * 3];
                color::yuv420p_to_rgb24(&yt, &ut, &vt, w, h, w, cw, m, r, &mut want);
                assert!(
                    got == want,
                    "a plane padded to {stride_y} rows of {w} must convert to the same picture as the same pixels packed tight ({w}x{h}, {m:?}, {r:?})"
                );
                let mut rgba = vec![0u8; w * h * 4];
                color::yuv420p_to_rgba(&yp, &up, &vp, w, h, stride_y, stride_c, m, r, &mut rgba);
                for p in 0..w * h {
                    assert!(
                        rgba[p * 4] == want[p * 3] && rgba[p * 4 + 1] == want[p * 3 + 1] && rgba[p * 4 + 2] == want[p * 3 + 2],
                        "the alpha conversion must carry the same three channels as the one without alpha ({w}x{h}, {m:?}, {r:?}, pixel {p})"
                    );
                    assert!(rgba[p * 4 + 3] == 255, "the alpha byte must be opaque ({w}x{h}, pixel {p})");
                }
                // Reading the padded plane as if it were tight is what the
                // conversion did before it took strides; the same call with the
                // width as the stride reproduces it exactly.
                let mut skewed = vec![0u8; w * h * 3];
                color::yuv420p_to_rgb24(&yp, &up, &vp, w, h, w, cw, m, r, &mut skewed);
                let diff = got.iter().zip(&skewed).filter(|(a, b)| a != b).count();
                if m == Matrix::Bt709 && r == Range::Limited {
                    println!("{w}x{h} stride {stride_y}/{stride_c}: {diff} of {} bytes differ if the padding is read as picture", w * h * 3);
                }
                skew_seen += diff as u64;
            }
        }
    }
    assert!(skew_seen > 0, "the comparison must catch a tight read of a padded plane, so at least one case has to differ");

    // The per-pixel entry point is rgb_at at eight bits, so it has to agree with
    // the whole-frame conversion for every sample it can be handed.
    let mut checked = 0u32;
    for m in [Matrix::Bt601, Matrix::Bt709, Matrix::Bt2020] {
        for r in [Range::Limited, Range::Full] {
            for y in (0..=255u32).step_by(1) {
                for u in (0..=255u32).step_by(17) {
                    for v in (0..=255u32).step_by(17) {
                        let (yb, ub, vb) = (y as u8, u as u8, v as u8);
                        let mut one = [0u8; 3];
                        color::yuv420p_to_rgb24(&[yb], &[ub], &[vb], 1, 1, 1, 1, m, r, &mut one);
                        let got = color::yuv_pixel(yb, ub, vb, m, r);
                        assert!(
                            got == one,
                            "the per-pixel conversion must agree with the frame conversion ({yb},{ub},{vb}, {m:?}, {r:?}): {got:?} against {one:?}"
                        );
                        checked += 1;
                    }
                }
            }
        }
    }
    println!("color_planes: {} sizes, {checked} pixel triples, no difference", cases.len());
}
