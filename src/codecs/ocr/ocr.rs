








use crate::codecs::ocr::gguf::Gguf;
use crate::codecs::ocr::model::{argmax, Model};
use crate::codecs::ocr::pool::Pool;
use crate::codecs::ocr::vit::Vit;
use crate::codecs::ocr::vlimg;


pub const DEFAULT_PROMPT: &str = "Below is the image of one page of a document, as well as some raw textual content that was previously extracted for it. Just return the plain text representation of this document as if you were reading it naturally. Do not hallucinate.";



const MIN_PIXELS: i64 = 8 * 28 * 28;
const MAX_PIXELS: i64 = 4096 * 28 * 28;

fn f32_arr(g: &Gguf, key: &str) -> Option<Vec<f32>> {
    g.arr_of(key)
        .map(|a| a.iter().filter_map(|v| v.as_f32()).collect())
}

pub struct OcrArgs<'a> {
    pub model: &'a str,
    pub mmproj: Option<&'a str>,
    pub image: Option<&'a str>,
    
    
    pub embs: Option<(&'a str, usize, usize)>,
    pub prompt: &'a str,
    pub max_tokens: usize,
    pub threads: usize,
    pub ctx: usize,
    pub ckpt: Option<&'a str>,
}



fn pack_payload(last_token: u32, text: &str) -> Vec<u8> {
    let mut p = Vec::with_capacity(4 + text.len());
    p.extend_from_slice(&last_token.to_le_bytes());
    p.extend_from_slice(text.as_bytes());
    p
}

fn unpack_payload(p: &[u8]) -> Result<(u32, String), String> {
    if p.len() < 4 {
        return Err("state payload too short".into());
    }
    let tok = u32::from_le_bytes(p[..4].try_into().unwrap());
    let text = String::from_utf8_lossy(&p[4..]).into_owned();
    Ok((tok, text))
}

pub fn run(args: &OcrArgs) -> Result<String, String> {
    
    
    
    crate::codecs::ocr::knobs::check()?;
    if let Some(line) = crate::codecs::ocr::knobs::announcement() {
        eprintln!("{line}");
    }
    let ckpt = args.ckpt.filter(|p| std::path::Path::new(p).exists());
    let mut model;

    let (mut logits, mut pos, mut text) = match ckpt {
        Some(path) => {
            
            model = Model::load(args.model, args.threads, args.ctx)?;
            let payload = model.load_state(path)?;
            let (last_token, text) = unpack_payload(&payload)?;
            let pos = model.pos;
            if pos == 0 {
                return Err("state file has pos 0".into());
            }
            eprintln!("resume      : {path} (pos {pos}, {} chars done)", text.len());
            let logits = model.forward(last_token, pos - 1).to_vec();
            (logits, pos, text)
        }
        None => {
            
            let (embs, nx, ny, out_dim);
            if let Some((bin, ex, ey)) = args.embs {
                
                let raw = std::fs::read(bin).map_err(|e| format!("read {bin}: {e}"))?;
                if raw.len() % 4 != 0 || raw.is_empty() {
                    return Err(format!("{bin}: not a raw f32 embedding file"));
                }
                let dim = raw.len() / 4 / (ex * ey);
                let f: Vec<f32> = raw
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                embs = f;
                nx = ex;
                ny = ey;
                out_dim = dim;
                eprintln!("embeddings  : {bin} ({} rows x {dim}, grid {nx}x{ny})", nx * ny);
            } else {
            let (Some(mmp), Some(imgp)) = (args.mmproj, args.image) else {
                return Err("first run needs --mmproj/--image or --embs (later runs resume from --ckpt)".into());
            };
            let img = vlimg::load_ppm(imgp)?;
            let mut mg = Gguf::open(mmp)?;
            let mean: [f32; 3] = f32_arr(&mg, "clip.vision.image_mean")
                .and_then(|v| <[f32; 3]>::try_from(v.as_slice()).ok())
                .unwrap_or([0.48145466, 0.4578275, 0.40821073]);
            let std: [f32; 3] = f32_arr(&mg, "clip.vision.image_std")
                .and_then(|v| <[f32; 3]>::try_from(v.as_slice()).ok())
                .unwrap_or([0.26862955, 0.2613026, 0.2757771]);
            let min_px = mg.u32_of("clip.vision.image_min_pixels").unwrap_or(MIN_PIXELS as u32) as i64;
            let max_px = mg.u32_of("clip.vision.image_max_pixels").unwrap_or(MAX_PIXELS as u32) as i64;
            let (rw, rh) = vlimg::smart_resize(img.w, img.h, 28, min_px, max_px);
            eprintln!(
                "image       : {}x{} -> {}x{} ({} merged tokens)",
                img.w, img.h, rw, rh,
                (rw / 28) * (rh / 28)
            );
            let resized = if (rw, rh) == (img.w, img.h) { img } else { vlimg::resize_bicubic(&img, rw, rh) };
            let norm = vlimg::to_f32_norm(&resized, mean, std);

            
            if let Ok(prefix) = std::env::var("RUTRIX_VIT_DUMP") {
                let mut b = Vec::with_capacity(norm.len() * 4);
                for v in &norm {
                    b.extend_from_slice(&v.to_le_bytes());
                }
                let _ = std::fs::write(format!("{prefix}.inp"), &b);
            }
            let t0 = std::time::Instant::now();
            let r = {
                let vit = Vit::load(&mut mg)?;
                let vpool = Pool::new(args.threads);
                let (embs, nx, ny) = vit.forward(&norm, rw, rh, &vpool)?;
                (embs, nx, ny, vit.out_dim)
            };
            drop(mg);
            drop(norm);
            drop(resized);
            embs = r.0;
            nx = r.1;
            ny = r.2;
            out_dim = r.3;
            eprintln!(
                "vision      : {}x{} merged grid, {} embeddings x {out_dim} in {:.1} s",
                nx, ny,
                nx * ny,
                t0.elapsed().as_secs_f64()
            );
            }
            let n_img = nx * ny;
            
            model = Model::load(args.model, args.threads, args.ctx)?;
            if std::env::var("RUTRIX_HEAD").as_deref() == Ok("arabic") {
                if let Some((k, n)) = model.restrict_head_arabic() {
                    eprintln!("head        : restricted to {k} of {n} vocabulary rows");
                }
            }
            if model.cfg.n_embd != out_dim {
                return Err(format!(
                    "mmproj output width {out_dim} != model embedding width {}",
                    model.cfg.n_embd
                ));
            }

            
            let pad_id = model
                .tok
                .id_of("<|image_pad|>")
                .ok_or("tokenizer has no <|image_pad|> token")?;
            let sys = if std::env::var("RUTRIX_NO_SYS").is_ok() {
                String::new()
            } else {
                "<|im_start|>system\nYou are a helpful assistant.<|im_end|>\n".to_string()
            };
            let prefix = model.tok.encode(&format!("{sys}<|im_start|>user\n<|vision_start|>"));
            let suffix = model.tok.encode(&format!(
                "<|vision_end|>{}<|im_end|>\n<|im_start|>assistant\n",
                args.prompt
            ));
            let p0 = prefix.len();
            let m = p0 + n_img + suffix.len();
            if m + args.max_tokens > model.max_ctx {
                return Err(format!(
                    "prompt {m} + max_tokens {} exceeds ctx {}",
                    args.max_tokens, model.max_ctx
                ));
            }
            let mut ids = Vec::with_capacity(m);
            ids.extend_from_slice(&prefix);
            ids.extend(std::iter::repeat(pad_id).take(n_img));
            ids.extend_from_slice(&suffix);

            
            
            let mut pos3 = Vec::with_capacity(m);
            for i in 0..p0 {
                pos3.push((i as i64, i as i64, i as i64));
            }
            for i in 0..n_img {
                pos3.push((p0 as i64, (p0 + i / nx) as i64, (p0 + i % nx) as i64));
            }
            let after0 = p0 as i64 + nx.max(ny) as i64;
            for j in 0..suffix.len() {
                pos3.push((after0 + j as i64, after0 + j as i64, after0 + j as i64));
            }
            if std::env::var("RUTRIX_VL_FLAT").is_ok() {
                
                for i in 0..m {
                    pos3[i] = (i as i64, i as i64, i as i64);
                }
            }

            let scale: f32 = std::env::var("RUTRIX_EMB_SCALE")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1.0);
            let emb_over: Vec<(usize, Vec<f32>)> = (0..n_img)
                .map(|i| (p0 + i, embs[i * out_dim..(i + 1) * out_dim].iter().map(|v| v * scale).collect()))
                .collect();

            let t1 = std::time::Instant::now();
            let pre = model.prefill_vl(&ids, &emb_over, &pos3);
            
            model.rope_delta = if std::env::var("RUTRIX_VL_FLAT").is_ok() {
                0
            } else {
                after0 + suffix.len() as i64 - m as i64
            };
            let last = pre.hidden.len() - model.cfg.n_embd;
            let logits = model.hidden_logits(&pre.hidden[last..]).to_vec();
            eprintln!(
                "prefill     : {m} tokens in {:.1} s ({:.1} tok/s)",
                t1.elapsed().as_secs_f64(),
                m as f64 / t1.elapsed().as_secs_f64()
            );
            if let Some(path) = args.ckpt {
                model.pos = m;
                model.save_state(path, &pack_payload(ids[m - 1], ""))?;
            }
            (logits, m, String::new())
        }
    };

    
    if std::env::var("RUTRIX_TOP").is_ok() {
        let mut idx: Vec<usize> = (0..logits.len()).collect();
        idx.sort_by(|&a, &b| logits[b].partial_cmp(&logits[a]).unwrap());
        for &i in idx.iter().take(5) {
            let mut p = Vec::new();
            model.tok.decode_into(i as u32, &mut p);
            eprintln!("top: {:>8} {:>9.3} {:?}", i, logits[i], String::from_utf8_lossy(&p));
        }
    }
    let eos = model.tok.eos;
    let t2 = std::time::Instant::now();
    let mut n_gen = 0usize;
    let mut gen_ids: Vec<u32> = Vec::new();
    let mut out_bytes: Vec<u8> = Vec::new();
    let mut piece = Vec::new();
    let mut done = false;
    let mut last_token: Option<u32> = None;
    let top_all = std::env::var("RUTRIX_TOP_ALL").is_ok();
    for gen_i in 0..args.max_tokens {
        if top_all && (gen_i % 8 == 0 || gen_i > args.max_tokens.saturating_sub(40)) {
            let mut idx: Vec<usize> = (0..logits.len()).collect();
            idx.sort_by(|&a, &b| logits[b].partial_cmp(&logits[a]).unwrap());
            let mut line = String::new();
            for &i in idx.iter().take(5) {
                let mut p = Vec::new();
                model.tok.decode_into(i as u32, &mut p);
                line.push_str(&format!(" {}={:.2} {:?}", i, logits[i], String::from_utf8_lossy(&p)));
            }
            eprintln!("TOPK gen={gen_i} pos={pos}{line}");
        }
        let t_s = std::time::Instant::now();
        let next = argmax(&logits);
        crate::codecs::ocr::model::prof_add(11, t_s.elapsed());
        if Some(next) == eos {
            done = true;
            break;
        }
        piece.clear();
        model.tok.decode_into(next, &mut piece);
        text.push_str(&String::from_utf8_lossy(&piece));
        out_bytes.extend_from_slice(&piece);
        n_gen += 1;
        if pos >= model.max_ctx {
            eprintln!("decode      : stopped at the context limit");
            break;
        }
        
        
        
        
        
        
        
        gen_ids.push(next);
        
        
        
        
        
        
        
        
        
        let win_chars: usize = std::env::var("RUTRIX_REPEAT_CHARS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(200);
        let min_chars: usize = std::env::var("RUTRIX_REPEAT_MINCHARS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(400);
        if win_chars >= 40 && n_gen % 8 == 0 && text.chars().count() >= min_chars {
            let cs: Vec<char> = text.chars().collect();
            let l = cs.len();
            let tail = &cs[l - win_chars..];
            let mut q: Option<usize> = None;
            for i in 0..l - win_chars {
                if &cs[i..i + win_chars] == tail {
                    q = Some(i);
                    break;
                }
            }
            if std::env::var("RUTRIX_REPDEBUG").is_ok() {
                eprintln!("REPCHECK gen={n_gen} len={l} tail_at={q:?}");
            }
            if let Some(q) = q {
                let pass = (l - win_chars) - q;
                let cut: Vec<char> = cs[..pass].to_vec();
                text = cut.into_iter().collect();
                out_bytes = text.as_bytes().to_vec();
                eprintln!(
                    "decode      : stopped on repetition (last {win_chars} chars repeat {pass} chars back, gen {n_gen}) -> kept first copy, {} chars",
                    text.chars().count()
                );
                break;
            }
        }
        let page_cap: usize = std::env::var("RUTRIX_PAGE_CAP")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1024);
        if n_gen >= page_cap {
            eprintln!("decode      : stopped at page cap ({page_cap} tokens)");
            break;
        }
        let t_f = std::time::Instant::now();
        logits = model.forward(next, pos).to_vec();
        crate::codecs::ocr::model::prof_add(12, t_f.elapsed());
        pos += 1;
        model.pos = pos;
        last_token = Some(next);
        if n_gen % 64 == 0 {
            if let Some(path) = args.ckpt {
                model.save_state(path, &pack_payload(next, &text))?;
            }
            
            println!("--- {n_gen} tokens ---\n{text}");
        }
    }
    if let Some(path) = args.ckpt {
        if done {
            
            let _ = std::fs::remove_file(path);
        } else {
            
            if let Some(lt) = last_token {
                model.save_state(path, &pack_payload(lt, &text))?;
            }
        }
    }
    if let Ok(path) = std::env::var("RUTRIX_OUT") {
        let _ = std::fs::write(&path, &out_bytes);
    }
    if std::env::var("RUTRIX_PROFILE").is_ok() {
        crate::codecs::ocr::model::prof_report(n_gen);
    }
    let gs = t2.elapsed().as_secs_f64();
    eprintln!(
        "decode      : {n_gen} tokens in {gs:.1} s ({:.1} tok/s)",
        n_gen as f64 / gs.max(1e-9)
    );
    if text.trim().is_empty() {
        
        return Err(if done && n_gen == 0 {
            "model emitted end-of-turn as its first token: no text read from this image".to_string()
        } else {
            format!("model produced no text ({n_gen} tokens generated, all whitespace)")
        });
    }
    Ok(text)
}
