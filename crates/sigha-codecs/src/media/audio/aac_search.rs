























use super::aac_enc::Codebook;
use super::aac_quant::{dequantise, quantise, sf_to_fit};
use super::aac_tables::{LAV, NUM_SWB_LONG, SWB_LONG, UNSIGNED};


pub struct Bands {
    
    pub edges: Vec<u16>,
}

impl Bands {
    
    pub fn long(fs_index: usize) -> Bands {
        let n = NUM_SWB_LONG[fs_index] as usize;
        let row = SWB_LONG[fs_index];
        Bands { edges: row[..=n].to_vec() }
    }

    pub fn len(&self) -> usize {
        self.edges.len() - 1
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}


#[derive(Clone, Debug)]
pub struct BandPlan {
    
    pub sf: u8,
    
    pub book: usize,
    
    pub q: Vec<i16>,
    
    pub bits: usize,
    
    pub err: f64,
}









pub fn book_for(peak: i16, all_non_negative: bool) -> usize {
    let mag = peak.unsigned_abs();
    let mut fallback = 11usize;
    for n in 1..=11usize {
        if (LAV[n] as u16) < mag {
            continue;
        }
        let unsigned = UNSIGNED[n];
        
        
        
        
        if (all_non_negative && unsigned) || (!all_non_negative && !unsigned) {
            return n;
        }
        fallback = fallback.min(n);
    }
    fallback
}






pub fn band_tuples(q: &[i16], book: &Codebook) -> Vec<Vec<i16>> {
    q.chunks(book.dim)
        .map(|chunk| {
            let mut t: Vec<i16> = chunk.iter().map(|&v| if book.unsigned { v.abs() } else { v }).collect();
            while t.len() < book.dim {
                t.push(0);
            }
            t
        })
        .collect()
}





fn band_fits(q: &[i16], book: &Codebook) -> bool {
    band_tuples(q, book).iter().all(|t| book.fits(t))
}



fn band_rate(q: &[i16], book: &Codebook) -> Option<usize> {
    let mut bits = 0usize;
    for t in band_tuples(q, book) {
        let (len, _) = book.code(&t)?;
        bits += len as usize;
        if book.unsigned {
            bits += t.iter().filter(|&&v| v != 0).count();
        }
    }
    Some(bits)
}


fn plan_band(x: &[f32], sf: u8, book_no: usize, book: &Codebook) -> Option<BandPlan> {
    let q: Vec<i16> = x.iter().map(|&v| quantise(v, sf) as i16).collect();
    if !band_fits(&q, book) {
        return None;
    }
    let bits = band_rate(&q, book)?;
    let mut err = 0.0f64;
    for (i, &v) in x.iter().enumerate() {
        let d = v as f64 - dequantise(q[i] as i32, sf) as f64;
        err += d * d;
    }
    Some(BandPlan { sf, book: book_no, q, bits, err })
}


#[derive(Debug)]
pub struct FramePlan {
    pub bands: Vec<BandPlan>,
    pub bits: usize,
    pub err: f64,
}





pub(crate) fn plan_band_at_offset(x: &[f32], offset: i32, books: &[Codebook]) -> Option<BandPlan> {
    let peak = x.iter().fold(0f32, |a, &v| a.max(v.abs()));
    if peak == 0.0 {
        return Some(BandPlan { sf: 0, book: 0, q: vec![0; x.len()], bits: 0, err: 0.0 });
    }
    let all_pos = x.iter().all(|&v| v >= 0.0);
    let tight = sf_to_fit(peak, 16)?;
    let sf = (tight as i32 + offset).clamp(0, 255) as u8;
    let q: Vec<i16> = x.iter().map(|&v| quantise(v, sf) as i16).collect();
    let qmax = q.iter().map(|v| v.abs()).max().unwrap_or(0);
    let mut book_no = book_for(qmax, all_pos);
    while !band_fits(&q, &books[book_no - 1]) && book_no < 11 {
        book_no += 1;
    }
    plan_band(x, sf, book_no, &books[book_no - 1])
}














fn allocate(spec: &[f32; 1024], bands: &Bands, budget: usize) -> Option<FramePlan> {
    let books: Vec<Codebook> = (1..=11).map(Codebook::new).collect();
    let menus: Vec<Vec<BandPlan>> = (0..bands.len())
        .map(|b| {
            let x = &spec[bands.edges[b] as usize..bands.edges[b + 1] as usize];
            (0..=64).filter_map(|o| plan_band_at_offset(x, o, &books)).collect()
        })
        .collect();
    if menus.iter().any(|m| m.is_empty()) {
        return None;
    }
    let pick = |lambda: f64| -> (Vec<usize>, usize) {
        let mut idx = Vec::with_capacity(menus.len());
        let mut bits = 0usize;
        for m in &menus {
            let mut best = 0usize;
            let mut cost = f64::INFINITY;
            for (i, p) in m.iter().enumerate() {
                let c = p.err + lambda * p.bits as f64;
                if c < cost {
                    cost = c;
                    best = i;
                }
            }
            bits += m[best].bits;
            idx.push(best);
        }
        (idx, bits)
    };
    let (mut lo, mut hi) = (0.0f64, 1.0f64); 
    while pick(hi).1 > budget {
        hi *= 4.0;
        if hi > 1e30 {
            return None;
        }
    }
    let (idx0, bits0) = pick(lo);
    let idx = if bits0 <= budget {
        idx0
    } else {
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if pick(mid).1 <= budget {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        pick(hi).0
    };
    let mut plan_bands = Vec::with_capacity(menus.len());
    let (mut bits, mut err) = (0usize, 0.0f64);
    for (m, &i) in menus.iter().zip(idx.iter()) {
        bits += m[i].bits;
        err += m[i].err;
        plan_bands.push(m[i].clone());
    }
    Some(FramePlan { bands: plan_bands, bits, err })
}





pub fn search_frame(spec: &[f32; 1024], bands: &Bands, budget: usize) -> Option<FramePlan> {
    let plan = allocate(spec, bands, budget)?;
    if relative_error(spec, &plan) > MAX_RELATIVE_ERROR {
        return None;
    }
    Some(plan)
}






















pub const MAX_RELATIVE_ERROR: f64 = 0.01;




pub const CATASTROPHIC_ERROR: f64 = 1.0;



pub fn relative_error(spec: &[f32; 1024], plan: &FramePlan) -> f64 {
    let energy: f64 = spec.iter().map(|&v| (v as f64) * (v as f64)).sum();
    if energy == 0.0 {
        return 0.0;
    }
    plan.err / energy
}




pub fn search_frame_checked(spec: &[f32; 1024], bands: &Bands, budget: usize) -> Result<FramePlan, String> {
    match search_frame(spec, bands, budget) {
        Some(p) => Ok(p),
        None => {
            let energy: f64 = spec.iter().map(|&v| (v as f64) * (v as f64)).sum();
            let best = plan_error_at_budget(spec, bands, budget);
            Err(format!(
                "aac: this frame cannot be coded in {budget} spectral bits. The best plan that fits \
                 leaves a squared error of {best:.0} against a signal energy of {energy:.0} ({:.1}% \
                 of the signal, and the limit is {:.0}%), so writing it would produce a frame that \
                 is not this audio. Raise the budget: per-band allocation already put the bits \
                 where the energy is, and this is the best it could do.",
                if energy > 0.0 { 100.0 * best / energy } else { 0.0 },
                100.0 * MAX_RELATIVE_ERROR
            ))
        }
    }
}




fn plan_error_at_budget(spec: &[f32; 1024], bands: &Bands, budget: usize) -> f64 {
    match allocate(spec, bands, budget) {
        Some(p) => p.err,
        None => spec.iter().map(|&v| (v as f64) * (v as f64)).sum(),
    }
}
