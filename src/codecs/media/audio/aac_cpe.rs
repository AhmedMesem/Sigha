














use super::aac_bits::BitWriter;
use super::aac_enc::Codebook;
use super::aac_search::{band_tuples, plan_band_at_offset, relative_error, BandPlan, Bands, FramePlan};
use super::aac_tables::HCOD_SF;
use crate::codecs::media::util::{err, Result};



pub const MAX_SF_DELTA: i32 = 60;


pub use super::aac_search::MAX_RELATIVE_ERROR;








fn books() -> &'static [Codebook] {
    static B: std::sync::OnceLock<Vec<Codebook>> = std::sync::OnceLock::new();
    B.get_or_init(|| (1..=11).map(Codebook::new).collect())
}





fn write_sect_len(w: &mut BitWriter, mut len: usize) -> Result<()> {
    while len >= 31 {
        w.put(31, 5);
        len -= 31;
    }
    w.put(len as u32, 5);
    Ok(())
}






fn write_sections(w: &mut BitWriter, plan: &FramePlan, max_sfb: usize) -> Result<()> {
    let mut b = 0usize;
    while b < max_sfb {
        let book = plan.bands[b].book;
        if book > 11 {
            return err(format!("aac: band {b} names codebook {book}, which is not a codebook"));
        }
        let mut len = 1usize;
        while b + len < max_sfb && plan.bands[b + len].book == book {
            len += 1;
        }
        w.put(book as u32, 4);
        write_sect_len(w, len)?;
        b += len;
    }
    Ok(())
}






pub fn write_channel(w: &mut BitWriter, plan: &FramePlan, max_sfb: usize, bk: &[Codebook]) -> Result<()> {
    let global_gain = plan.bands.iter().take(max_sfb).find(|b| b.book != 0).map(|b| b.sf).unwrap_or(100);
    w.put(global_gain as u32, 8);
    write_channel_rest(w, plan, max_sfb, bk, global_gain)
}




pub fn write_channel_rest(
    w: &mut BitWriter,
    plan: &FramePlan,
    max_sfb: usize,
    bk: &[Codebook],
    global_gain: u8,
) -> Result<()> {
    write_sections(w, plan, max_sfb)?;

    let mut last = global_gain as i32;
    for b in 0..max_sfb {
        let band = &plan.bands[b];
        if band.book == 0 {
            continue;
        }
        let delta = band.sf as i32 - last;
        if delta.abs() > MAX_SF_DELTA {
            return err(format!(
                "aac: band {b} moves its scalefactor by {delta}, which the delta table cannot code \
                 (it covers -{MAX_SF_DELTA}..={MAX_SF_DELTA})"
            ));
        }
        let (len, code) = HCOD_SF[(delta + MAX_SF_DELTA) as usize];
        w.put(code, len as u32);
        last = band.sf as i32;
    }

    w.put(0, 1); 
    w.put(0, 1); 
    w.put(0, 1); 

    for b in 0..max_sfb {
        let band = &plan.bands[b];
        if band.book == 0 {
            continue;
        }
        let book = &bk[band.book - 1];
        let mut pos = 0usize;
        for t in band_tuples(&band.q, book) {
            let (len, code) = match book.code(&t) {
                Some(c) => c,
                None => return err(format!("aac: band {b} holds a tuple book {} cannot code: {t:?}", band.book)),
            };
            w.put(code as u32, len as u32);
            if book.unsigned {
                for (j, &v) in t.iter().enumerate() {
                    if v != 0 {
                        let orig = band.q.get(pos + j).copied().unwrap_or(0);
                        w.put_bit(orig < 0);
                    }
                }
                if band.book == 11 {
                    for &v in &t {
                        if v.unsigned_abs() == 16 {
                            w.put(0, 1);
                            w.put(0, 4);
                        }
                    }
                }
            }
            pos += book.dim;
        }
    }
    Ok(())
}

fn write_ics_info(w: &mut BitWriter, max_sfb: usize) {
    w.put(0, 1); 
    w.put(0, 2); 
    w.put(0, 1); 
    w.put(max_sfb as u32, 6);
    w.put(0, 1); 
}






pub fn write_sce(w: &mut BitWriter, plan: &FramePlan) -> Result<()> {
    let bk = books();
    let last = plan.bands.iter().rposition(|b| b.book != 0).map(|i| i + 1).unwrap_or(0);
    let max_sfb = last.max(1);
    w.put(0, 3); 
    w.put(0, 4); 
    
    let global_gain = plan.bands.iter().take(max_sfb).find(|b| b.book != 0).map(|b| b.sf).unwrap_or(100);
    w.put(global_gain as u32, 8);
    write_ics_info(w, max_sfb);
    write_channel_rest(w, plan, max_sfb, &bk, global_gain)?;
    w.put(7, 3); 
    Ok(())
}


pub fn write_cpe(w: &mut BitWriter, left: &FramePlan, right: &FramePlan, ms_used: &[bool], max_sfb: usize) -> Result<()> {
    let bk = books();
    w.put(1, 3); 
    w.put(0, 4); 
    w.put(1, 1); 
    write_ics_info(w, max_sfb);
    w.put(1, 2); 
    for b in 0..max_sfb {
        w.put_bit(*ms_used.get(b).unwrap_or(&false));
    }
    write_channel(w, left, max_sfb, &bk)?;
    write_channel(w, right, max_sfb, &bk)?;
    w.put(7, 3); 
    Ok(())
}



pub fn max_sfb_of(left: &FramePlan, right: &FramePlan) -> usize {
    let a = left.bands.iter().rposition(|b| b.book != 0).map(|i| i + 1).unwrap_or(0);
    let b = right.bands.iter().rposition(|b| b.book != 0).map(|i| i + 1).unwrap_or(0);
    a.max(b).max(1)
}





pub struct Menus {
    chans: Vec<Vec<Vec<BandPlan>>>,
}

impl Menus {
    
    pub fn new(s0: &[f32; 1024], s1: Option<&[f32; 1024]>, bands: &Bands) -> Option<Menus> {
        let bk = books();
        let build = |spec: &[f32; 1024]| -> Vec<Vec<BandPlan>> {
            (0..bands.len())
                .map(|b| {
                    let x = &spec[bands.edges[b] as usize..bands.edges[b + 1] as usize];
                    (0..=64).filter_map(|o| plan_band_at_offset(x, o, &bk)).collect()
                })
                .collect()
        };
        let mut chans = vec![build(s0)];
        if let Some(s) = s1 {
            chans.push(build(s));
        }
        if chans.iter().any(|c| c.iter().any(|m| m.is_empty())) {
            return None;
        }
        Some(Menus { chans })
    }

    pub fn channels(&self) -> usize {
        self.chans.len()
    }

    
    
    
    pub fn pick(&self, specs: &[&[f32; 1024]], budget: usize) -> Option<Vec<FramePlan>> {
        self.pick_inner(specs, budget, true)
    }

    
    
    
    
    pub fn pick_any(&self, specs: &[&[f32; 1024]], budget: usize) -> Option<Vec<FramePlan>> {
        self.pick_inner(specs, budget, false)
    }

    fn pick_inner(&self, specs: &[&[f32; 1024]], budget: usize, guard: bool) -> Option<Vec<FramePlan>> {
        let pick = |lambda: f64| -> (Vec<Vec<usize>>, usize) {
            let mut idx = Vec::with_capacity(self.chans.len());
            let mut bits = 0usize;
            for m in &self.chans {
                let mut v = Vec::with_capacity(m.len());
                for band in m.iter() {
                    let mut best = 0usize;
                    let mut cost = f64::INFINITY;
                    for (i, p) in band.iter().enumerate() {
                        let c = p.err + lambda * p.bits as f64;
                        if c < cost {
                            cost = c;
                            best = i;
                        }
                    }
                    bits += band[best].bits;
                    v.push(best);
                }
                idx.push(v);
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
        let mut out = Vec::with_capacity(self.chans.len());
        for (c, (m, ix)) in self.chans.iter().zip(idx.iter()).enumerate() {
            let mut plan_bands = Vec::with_capacity(m.len());
            let (mut bits, mut e) = (0usize, 0.0f64);
            for (band, &i) in m.iter().zip(ix.iter()) {
                bits += band[i].bits;
                e += band[i].err;
                plan_bands.push(band[i].clone());
            }
            let plan = FramePlan { bands: plan_bands, bits, err: e };
            if guard && relative_error(specs[c], &plan) > MAX_RELATIVE_ERROR {
                return None;
            }
            out.push(plan);
        }
        Some(out)
    }
}
