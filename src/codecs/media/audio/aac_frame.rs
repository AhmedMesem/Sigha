


























use super::aac_bits::BitWriter;
use super::aac_enc::{adts_frame, Codebook};
use super::aac_search::{band_tuples, search_frame_checked, Bands, FramePlan};
use super::aac_tables::HCOD_SF;
use super::mdct;
use crate::codecs::media::util::{err, Result};











pub const SPECTRAL_FULL_SCALE: f32 = 65536.0;







pub fn encode_adts_frame(
    pcm: &[f32; 2048],
    bands: &Bands,
    budget: usize,
    rate: u32,
    channels: u8,
) -> std::result::Result<Vec<u8>, String> {
    let window = mdct::sine_window(mdct::LONG_BLOCK);
    let block: Vec<f32> = pcm.iter().zip(window.iter()).map(|(&x, &w)| x * SPECTRAL_FULL_SCALE * w).collect();
    let coef = mdct::mdct(&block);
    let mut spec = [0f32; 1024];
    spec.copy_from_slice(&coef);
    let plan = search_frame_checked(&spec, bands, budget)?;
    let mut w = BitWriter::new();
    write_sce(&mut w, bands, &plan).map_err(|e| e.to_string())?;
    let payload = w.finish();
    adts_frame(&payload, 2, rate, channels).map_err(|e| e.to_string())
}



pub const MAX_SF_DELTA: i32 = 60;






pub fn write_sce(w: &mut BitWriter, bands: &Bands, plan: &FramePlan) -> Result<()> {
    if plan.bands.len() != bands.len() {
        return err(format!(
            "aac: a plan of {} bands cannot be written against {} bands of table",
            plan.bands.len(),
            bands.len()
        ));
    }
    
    
    let max_sfb = plan.bands.iter().rposition(|b| b.book != 0).map(|i| i + 1).unwrap_or(0);
    if max_sfb == 0 {
        return err("aac: a frame with no spectral content has nothing to write");
    }
    let global_gain = plan.bands.iter().find(|b| b.book != 0).map(|b| b.sf).unwrap_or(100);

    w.put(0, 3); 
    w.put(0, 4); 
    w.put(global_gain as u32, 8);
    w.put(0, 1); 
    w.put(0, 2); 
    w.put(0, 1); 
    w.put(max_sfb as u32, 6);
    w.put(0, 1); 

    
    for b in 0..max_sfb {
        let book = plan.bands[b].book;
        if book > 11 {
            return err(format!("aac: band {b} names codebook {book}, which is not a codebook"));
        }
        w.put(book as u32, 4);
        w.put(1, 5); 
    }

    
    let mut last = global_gain as i32;
    for (b, band) in plan.bands.iter().enumerate().take(max_sfb) {
        if band.book == 0 {
            continue; 
        }
        let delta = band.sf as i32 - last;
        if delta.abs() > MAX_SF_DELTA {
            return err(format!(
                "aac: band {b} moves its scalefactor by {delta}, which the delta table cannot code \
                 (it covers -{MAX_SF_DELTA}..={MAX_SF_DELTA}); the search has to keep neighbouring \
                 bands closer than that"
            ));
        }
        let (len, code) = HCOD_SF[(delta + MAX_SF_DELTA) as usize];
        w.put(code, len as u32);
        last = band.sf as i32;
    }

    w.put(0, 1); 
    w.put(0, 1); 
    w.put(0, 1); 

    
    
    let books: Vec<Codebook> = (1..=11).map(Codebook::new).collect();
    for (b, band) in plan.bands.iter().enumerate().take(max_sfb) {
        if band.book == 0 {
            continue;
        }
        let book = &books[band.book - 1];
        
        
        
        
        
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

    w.put(7, 3); 
    Ok(())
}


