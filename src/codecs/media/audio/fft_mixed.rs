



















use std::f64::consts::PI;

use crate::codecs::media::audio::mdct::Fft;


const R: usize = 15;





#[derive(Clone, Debug)]
pub struct FftMixed {
    n: usize,
    n2: usize,
    pow2: Option<Fft>,
    
    
    tw: Vec<(f64, f64)>,
    
    
    dft: Vec<(f64, f64)>,
}

impl FftMixed {
    
    
    
    
    
    pub fn new(n: usize) -> FftMixed {
        assert!(
            n >= R && n % R == 0 && (n / R).is_power_of_two(),
            "a mixed-radix length is 15 * 2^k, and {n} is not"
        );
        let n2 = n / R;
        let pow2 = if n2 > 1 { Some(Fft::new(n2)) } else { None };
        let mut tw = Vec::with_capacity(R * n2);
        for n1 in 0..R {
            for k2 in 0..n2 {
                let a = 2.0 * PI * (n1 * k2) as f64 / n as f64;
                tw.push((a.cos(), a.sin()));
            }
        }
        let mut dft = Vec::with_capacity(R * R);
        for n1 in 0..R {
            for k1 in 0..R {
                let a = 2.0 * PI * ((n1 * k1) % R) as f64 / R as f64;
                dft.push((a.cos(), a.sin()));
            }
        }
        FftMixed { n, n2, pow2, tw, dft }
    }

    pub fn len(&self) -> usize { self.n }

    
    
    
    
    
    
    
    
    
    
    
    
    pub fn forward(&self, re: &mut [f32], im: &mut [f32]) {
        let (n, n2) = (self.n, self.n2);
        assert!(re.len() == n && im.len() == n, "a {n}-point transform, not {}", re.len());
        let mut a_re = vec![0.0f32; n];
        let mut a_im = vec![0.0f32; n];
        for n1 in 0..R {
            let mut s_re: Vec<f32> = (0..n2).map(|j| re[n1 + R * j]).collect();
            let mut s_im: Vec<f32> = (0..n2).map(|j| im[n1 + R * j]).collect();
            if let Some(p) = &self.pow2 {
                p.forward(&mut s_re, &mut s_im);
            }
            a_re[n1 * n2..n1 * n2 + n2].copy_from_slice(&s_re);
            a_im[n1 * n2..n1 * n2 + n2].copy_from_slice(&s_im);
        }
        for k2 in 0..n2 {
            let mut b_re = [0.0f64; R];
            let mut b_im = [0.0f64; R];
            for n1 in 0..R {
                let (wr, wi) = self.tw[n1 * n2 + k2];
                let ar = a_re[n1 * n2 + k2] as f64;
                let ai = a_im[n1 * n2 + k2] as f64;
                b_re[n1] = ar * wr - ai * wi;
                b_im[n1] = ar * wi + ai * wr;
            }
            for k1 in 0..R {
                let (mut sr, mut si) = (0.0f64, 0.0f64);
                for n1 in 0..R {
                    let (c, s) = self.dft[n1 * R + k1];
                    sr += b_re[n1] * c - b_im[n1] * s;
                    si += b_re[n1] * s + b_im[n1] * c;
                }
                let k = k2 + n2 * k1;
                re[k] = sr as f32;
                im[k] = si as f32;
            }
        }
    }

    
    
    
    
    pub fn inverse(&self, re: &mut [f32], im: &mut [f32]) {
        for v in im.iter_mut() {
            *v = -*v;
        }
        self.forward(re, im);
        let s = 1.0 / self.n as f32;
        for (r, i) in re.iter_mut().zip(im.iter_mut()) {
            *r *= s;
            *i = -*i * s;
        }
    }
}
