





























pub const LONG_BLOCK: usize = 2048;

pub const LONG_COEF: usize = LONG_BLOCK / 2;

pub const SHORT_BLOCK: usize = 256;

pub const SHORT_COEF: usize = SHORT_BLOCK / 2;





pub fn sine_window(n: usize) -> Vec<f32> {
    assert!(n >= 2 && n % 2 == 0, "a window is an even number of samples, not {n}");
    let d = std::f64::consts::PI / n as f64;
    (0..n).map(|i| (d * (i as f64 + 0.5)).sin() as f32).collect()
}







pub fn mdct(x: &[f32]) -> Vec<f32> {
    let two_m = x.len();
    assert!(two_m >= 2 && two_m % 2 == 0, "an MDCT takes an even block, not {two_m}");
    let m = two_m / 2;
    let mut out = vec![0.0f32; m];
    for (k, o) in out.iter_mut().enumerate() {
        let step = std::f64::consts::PI / m as f64 * (k as f64 + 0.5);
        *o = dot_cos(x, step, step * (0.5 + m as f64 / 2.0)) as f32;
    }
    out
}












pub fn imdct(x: &[f32]) -> Vec<f32> {
    let m = x.len();
    assert!(m >= 1, "an IMDCT takes at least one coefficient");
    let two_m = 2 * m;
    let mut out = vec![0.0f32; two_m];
    for (n, o) in out.iter_mut().enumerate() {
        let step = std::f64::consts::PI / m as f64 * (n as f64 + 0.5 + m as f64 / 2.0);
        let mut acc = 0.0f64;
        
        
        
        let d = step;
        let (sd, cd) = d.sin_cos();
        
        let (mut s, mut c) = (step * 0.5).sin_cos();
        for (i, &v) in x.iter().enumerate() {
            if i > 0 {
                let (ns, nc) = (s * cd + c * sd, c * cd - s * sd);
                s = ns;
                c = nc;
                if i % 64 == 0 {
                    let exact = step * (i as f64 + 0.5);
                    s = exact.sin();
                    c = exact.cos();
                }
            }
            acc += v as f64 * c;
        }
        *o = (2.0 / m as f64 * acc) as f32;
    }
    out
}



fn dot_cos(x: &[f32], step: f64, phase: f64) -> f64 {
    let (sd, cd) = step.sin_cos();
    let (mut s, mut c) = phase.sin_cos();
    let mut acc = 0.0f64;
    for (i, &v) in x.iter().enumerate() {
        if i > 0 {
            let (ns, nc) = (s * cd + c * sd, c * cd - s * sd);
            s = ns;
            c = nc;
            if i % 64 == 0 {
                let exact = phase + step * i as f64;
                s = exact.sin();
                c = exact.cos();
            }
        }
        acc += v as f64 * c;
    }
    acc
}



























#[derive(Clone, Debug)]
pub struct Fft {
    n: usize,
    rev: Vec<u32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
}

impl Fft {
    pub fn new(n: usize) -> Fft {
        assert!(n.is_power_of_two() && n >= 2, "an FFT length is a power of two, not {n}");
        let bits = n.trailing_zeros();
        let mut rev = vec![0u32; n];
        for (i, r) in rev.iter_mut().enumerate() {
            *r = (i as u32).reverse_bits() >> (32 - bits);
        }
        let mut cos = vec![0.0f32; n / 2];
        let mut sin = vec![0.0f32; n / 2];
        for k in 0..n / 2 {
            let a = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
            cos[k] = a.cos() as f32;
            sin[k] = a.sin() as f32;
        }
        Fft { n, rev, cos, sin }
    }

    
    pub fn forward(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.n;
        assert!(re.len() == n && im.len() == n);
        for i in 0..n {
            let j = self.rev[i] as usize;
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let step = n / len;
            let mut base = 0;
            while base < n {
                for k in 0..half {
                    let (c, s) = (self.cos[k * step], self.sin[k * step]);
                    let a = base + k;
                    let b = a + half;
                    let tr = re[b] * c - im[b] * s;
                    let ti = re[b] * s + im[b] * c;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
                base += len;
            }
            len <<= 1;
        }
    }
}





#[derive(Clone, Debug)]
pub struct Imdct {
    m: usize,
    big: usize,
    fft: Fft,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl Imdct {
    pub fn new(m: usize) -> Imdct {
        assert!(m >= 2 && m.is_power_of_two(), "an MDCT length is a power of two, not {m}");
        let big = 4 * m;
        Imdct { m, big, fft: Fft::new(big), re: vec![0.0; big], im: vec![0.0; big] }
    }

    pub fn len(&self) -> usize { self.m }

    
    
    
    
    
    
    
    
    pub fn process(&mut self, x: &[f32], out: &mut [f32]) {
        assert!(x.len() == self.m && out.len() == 2 * self.m);
        self.re.fill(0.0);
        self.im.fill(0.0);
        self.re[..self.m].copy_from_slice(x);
        self.fft.forward(&mut self.re, &mut self.im);
        let denom = self.big as f64;
        for (n, o) in out.iter_mut().enumerate() {
            let u = 2 * n + 1 + self.m;
            let j = u % self.big;
            let theta = std::f64::consts::PI * u as f64 / denom;
            *o = (self.re[j] as f64 * theta.cos() - self.im[j] as f64 * theta.sin()) as f32;
        }
    }

    pub fn run(&mut self, x: &[f32]) -> Vec<f32> {
        let mut out = vec![0.0f32; 2 * self.m];
        self.process(x, &mut out);
        out
    }
}















#[derive(Clone, Debug)]
pub struct ImdctMixed {
    m: usize,
    big: usize,
    fft: crate::codecs::media::audio::fft_mixed::FftMixed,
    re: Vec<f32>,
    im: Vec<f32>,
}

impl ImdctMixed {
    
    
    pub fn new(m: usize) -> ImdctMixed {
        assert!(
            m >= 15 && m % 15 == 0 && (m / 15).is_power_of_two(),
            "a CELT transform length is 15 * 2^k, and {m} is not"
        );
        let big = 4 * m;
        ImdctMixed {
            m,
            big,
            fft: crate::codecs::media::audio::fft_mixed::FftMixed::new(big),
            re: vec![0.0; big],
            im: vec![0.0; big],
        }
    }

    pub fn len(&self) -> usize { self.m }

    
    
    pub fn process(&mut self, x: &[f32], out: &mut [f32]) {
        assert!(x.len() == self.m && out.len() == 2 * self.m);
        self.re.fill(0.0);
        self.im.fill(0.0);
        self.re[..self.m].copy_from_slice(x);
        self.fft.forward(&mut self.re, &mut self.im);
        let denom = self.big as f64;
        for (n, o) in out.iter_mut().enumerate() {
            let u = 2 * n + 1 + self.m;
            let j = u % self.big;
            let theta = std::f64::consts::PI * u as f64 / denom;
            *o = (self.re[j] as f64 * theta.cos() - self.im[j] as f64 * theta.sin()) as f32;
        }
    }

    pub fn run(&mut self, x: &[f32]) -> Vec<f32> {
        let mut out = vec![0.0f32; 2 * self.m];
        self.process(x, &mut out);
        out
    }
}

