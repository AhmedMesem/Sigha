use fileconv::codecs::ocr::{gguf, ocr, pool, vit, vlimg};

fn die(msg: String) -> ! {
    eprintln!("{msg}");
    std::process::exit(1);
}

/// A bad argument stops the run and names what was wrong with it. A flag whose
/// value cannot be read or parsed is not a request to use the default: the run
/// that follows would answer a question nobody asked, and the person who typed
/// it would have no way to tell.
fn bad_argument(msg: String) -> ! {
    eprintln!("{msg}");
    std::process::exit(2);
}

fn main() {
    if let Err(e) = fileconv::codecs::ocr::knobs::check() {
        die(e);
    }
    if let Some(line) = fileconv::codecs::ocr::knobs::announcement() {
        eprintln!("{line}");
    }
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("ocr") => {
            let (mut model, mut mmproj, mut image) = (None::<String>, None::<String>, None::<String>);
            let mut prompt = ocr::DEFAULT_PROMPT.to_string();
            let mut max_tokens = 2048usize;
            let mut threads: usize = std::env::var("THREADS").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
            let mut ctx: usize = std::env::var("CTX").ok().and_then(|s| s.parse().ok()).unwrap_or(8192);
            let mut ckpt = None::<String>;
            let mut embs: Option<(String, usize, usize)> = None;
            let mut i = 2;
            while i < args.len() {
                let take = |i: &mut usize| -> String {
                    *i += 1;
                    args.get(*i).cloned().unwrap_or_default()
                };
                match args[i].as_str() {
                    "--model" => model = Some(take(&mut i)),
                    "--mmproj" => mmproj = Some(take(&mut i)),
                    "--image" => image = Some(take(&mut i)),
                    "--prompt" => prompt = take(&mut i),
                    "--prompt-file" => {
                        let f = take(&mut i);
                        match std::fs::read_to_string(&f) {
                            Ok(s) => prompt = s,
                            Err(e) => bad_argument(format!("ocr: --prompt-file {f}: {e}")),
                        }
                    }
                    "--max-tokens" => {
                        let v = take(&mut i);
                        max_tokens = match v.parse() {
                            Ok(n) => n,
                            Err(e) => bad_argument(format!("ocr: --max-tokens {v}: {e}")),
                        };
                    }
                    "--threads" => {
                        let v = take(&mut i);
                        threads = match v.parse() {
                            Ok(n) => n,
                            Err(e) => bad_argument(format!("ocr: --threads {v}: {e}")),
                        };
                    }
                    "--ctx" => {
                        let v = take(&mut i);
                        ctx = match v.parse() {
                            Ok(n) => n,
                            Err(e) => bad_argument(format!("ocr: --ctx {v}: {e}")),
                        };
                    }
                    "--ckpt" => ckpt = Some(take(&mut i)),
                    "--embs" => {
                        let p = take(&mut i);
                        i += 1;
                        let nx: usize = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(0);
                        i += 1;
                        let ny: usize = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(0);
                        embs = Some((p, nx, ny));
                    }
                    other => {
                        eprintln!("ocr: unknown flag '{other}'");
                        std::process::exit(2);
                    }
                }
                i += 1;
            }
            let resuming = ckpt.as_ref().is_some_and(|p| std::path::Path::new(p).exists());
            let Some(model) = model else {
                eprintln!("usage: sigha-ocr ocr --model X.gguf --mmproj M.gguf --image page.ppm");
                std::process::exit(2);
            };
            if !resuming && embs.is_none() && (mmproj.is_none() || image.is_none()) {
                eprintln!("ocr: first run needs --mmproj and --image (or --embs)");
                std::process::exit(2);
            }
            let oargs = ocr::OcrArgs {
                model: &model,
                mmproj: mmproj.as_deref(),
                image: image.as_deref(),
                embs: embs.as_ref().map(|(p, x, y)| (p.as_str(), *x, *y)),
                prompt: &prompt,
                max_tokens,
                threads,
                ctx,
                ckpt: ckpt.as_deref(),
            };
            match ocr::run(&oargs) {
                Ok(text) => println!("{text}"),
                Err(e) => die(format!("ocr: {e}")),
            }
        }
        Some("bandwidth") => {
            
            let path = args.get(2).cloned();
            let t = std::time::Instant::now();
            let total: u64 = match path {
                Some(p) => {
                    use std::io::Read;
                    let mut f = std::fs::File::open(&p).unwrap_or_else(|e| die(format!("bandwidth: open {p}: {e}")));
                    let mut buf = vec![0u8; 8 << 20];
                    let mut total = 0u64;
                    loop {
                        let n = f.read(&mut buf).unwrap_or_else(|e| die(format!("bandwidth: read: {e}")));
                        if n == 0 {
                            break;
                        }
                        total += n as u64;
                    }
                    total
                }
                None => {
                    let mut buf = vec![0u8; 1536 << 20];
                    for (i, b) in buf.iter_mut().enumerate() {
                        *b = (i & 0xFF) as u8;
                    }
                    let mut s = 0u64;
                    for c in buf.chunks(8) {
                        s = s.wrapping_add(c[0] as u64);
                    }
                    std::hint::black_box(s);
                    buf.len() as u64
                }
            };
            let secs = t.elapsed().as_secs_f64();
            let gbs = total as f64 / 1e9 / secs;
            println!("read {:.2} GB in {:.3} s = {:.2} GB/s", total as f64 / 1e9, secs, gbs);
            println!("Q8 decode reads ~1.65 GB of weights per token, so the floor here is {:.1} tok/s", gbs / 1.646);
        }
        Some("vitdump") => {
            let (Some(mmp), Some(imgp), Some(outp)) =
                (args.get(2), args.get(3), args.get(4))
            else {
                eprintln!("usage: sigha-ocr vitdump mmproj.gguf image.ppm out.bin [threads]");
                std::process::exit(2);
            };
            let threads: usize = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(4);
            let img = vlimg::load_ppm(imgp).unwrap_or_else(|e| die(format!("vitdump: {e}")));
            let mut g = gguf::Gguf::open(mmp).unwrap_or_else(|e| die(format!("vitdump: {e}")));
            let mean = [0.48145466f32, 0.4578275, 0.40821073];
            let std = [0.26862955f32, 0.2613026, 0.2757771];
            let (rw, rh) = vlimg::smart_resize(img.w, img.h, 28, 8 * 28 * 28, 4096 * 28 * 28);
            let resized = if (rw, rh) == (img.w, img.h) { img } else { vlimg::resize_bicubic(&img, rw, rh) };
            let norm = vlimg::to_f32_norm(&resized, mean, std);
            let v = vit::Vit::load(&mut g).unwrap_or_else(|e| die(format!("vitdump: {e}")));
            let p = pool::Pool::new(threads);
            let (embs, nx, ny) = v.forward(&norm, rw, rh, &p).unwrap_or_else(|e| die(format!("vitdump: {e}")));
            let bytes: &[u8] = unsafe {
                std::slice::from_raw_parts(embs.as_ptr() as *const u8, embs.len() * 4)
            };
            std::fs::write(outp, bytes).unwrap_or_else(|e| die(format!("vitdump: write {outp}: {e}")));
            println!("{} rows x {} dims, merged grid {}x{}", nx * ny, v.out_dim, nx, ny);
        }
        _ => {
            eprintln!("usage: sigha-ocr ocr ... | vitdump ...");
            std::process::exit(2);
        }
    }
}
