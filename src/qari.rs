use std::path::{Path, PathBuf};

use crate::ocr::{OcrOpts, OcrOut};
use crate::util::Res;

pub const PAGE_TOKENS: usize = 1024;

#[cfg(target_arch = "x86_64")]
const CTX: usize = 8192;

#[derive(Clone, Debug, PartialEq)]
pub struct Models {
    pub model: PathBuf,
    pub mmproj: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Unavailable {
    
    NotX86,
    
    NoAvx2,
    
    NoModels(String),
}

impl Unavailable {
    
    pub fn text(&self) -> String {
        match self {
            Unavailable::NotX86 => "qari: needs an x86-64 CPU; this machine is not one".into(),
            Unavailable::NoAvx2 => "qari: this CPU lacks AVX2/FMA, which the engine needs".into(),
            Unavailable::NoModels(looked) => format!("qari: model files not found. {looked}"),
        }
    }
}

pub fn discover() -> Result<Models, Unavailable> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(d) = exe.parent() {
            dirs.push(d.join("qari"));
        }
    if let Some(d) = crate::util::asset_dir("qari") {
        dirs.push(PathBuf::from(d));
    }
    discover_in(
        std::env::var("SIGHA_QARI_MODEL").ok().as_deref(),
        std::env::var("SIGHA_QARI_MMPROJ").ok().as_deref(),
        &dirs,
    )
}

pub fn discover_in(
    env_model: Option<&str>,
    env_mmproj: Option<&str>,
    dirs: &[PathBuf],
) -> Result<Models, Unavailable> {
    let mut looked = String::new();
    match (env_model, env_mmproj) {
        (Some(m), Some(p)) => {
            let (m, p) = (PathBuf::from(m), PathBuf::from(p));
            for (var, f) in [("SIGHA_QARI_MODEL", &m), ("SIGHA_QARI_MMPROJ", &p)] {
                if !f.is_file() {
                    looked.push_str(&format!("{var} points at {}, which is not a file. ", f.display()));
                }
            }
            if looked.is_empty() {
                return Ok(Models { model: m, mmproj: p });
            }
        }
        (Some(_), None) | (None, Some(_)) => {
            looked.push_str("SIGHA_QARI_MODEL and SIGHA_QARI_MMPROJ must be set together. ");
        }
        (None, None) => {}
    }
    for d in dirs {
        match models_in(d) {
            Some(found) => return Ok(found),
            None => looked.push_str(&format!("{} has no model + mmproj pair. ", d.display())),
        }
    }
    looked.push_str(
        "Set SIGHA_QARI_MODEL and SIGHA_QARI_MMPROJ, or put a Qari .gguf and its mmproj .gguf in a qari/ folder next to the program or in assets/qari/. No test has ever run this engine and no build has ever used it, so a model is not a working reader.",
    );
    Err(Unavailable::NoModels(looked))
}

fn models_in(dir: &Path) -> Option<Models> {
    let mut ggufs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "gguf") && p.is_file())
        .collect();
    ggufs.sort();
    let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mmproj = ggufs.iter().find(|p| name(p).contains("mmproj"))?.clone();
    let rest: Vec<&PathBuf> = ggufs.iter().filter(|p| !name(p).contains("mmproj")).collect();
    let model = rest
        .iter()
        .find(|p| name(p).contains("qari"))
        .or_else(|| rest.first())?;
    Some(Models { model: (*model).clone(), mmproj })
}

pub fn status() -> Result<Models, Unavailable> {
    check_cpu()?;
    discover()
}

#[cfg(target_arch = "x86_64")]
fn check_cpu() -> Result<(), Unavailable> {
    if crate::codecs::ocr::avx2_available() {
        Ok(())
    } else {
        Err(Unavailable::NoAvx2)
    }
}

#[cfg(not(target_arch = "x86_64"))]
fn check_cpu() -> Result<(), Unavailable> {
    Err(Unavailable::NotX86)
}

pub fn ocr_image_file(path: &str, o: &OcrOpts) -> Res<OcrOut> {
    let models = status().map_err(|u| u.text())?;
    crate::progress::set(0.1, crate::progress::Stage::Recognizing);
    let (tmp, _own) = crate::ocr::scratch_for(o)?;
    let text = recognise(path, &models, o, &tmp)?;
    let read = if text.trim().is_empty() { 0 } else { 1 };
    Ok(OcrOut { text, mean_conf: 0.0, pages: 1, pages_read: read, tables: Vec::new(), flagged: Vec::new() })
}

pub fn ocr_pdf_file(path: &str, o: &OcrOpts, first: Option<usize>, last: Option<usize>) -> Res<OcrOut> {
    let models = status().map_err(|u| u.text())?;
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    let doc = crate::pdf_raster::Doc::open(path, &bytes)?;
    let total = doc.page_count();
    let from = first.unwrap_or(1).max(1);
    let to = last.unwrap_or(total).min(total);
    let (tmp, _own) = crate::ocr::scratch_for(o)?;
    let mut out = String::new();
    let mut pages = 0usize;
    let mut pages_read = 0usize;
    for p in from..=to {
        crate::progress::set(
            0.05 + 0.9 * (p - from) as f32 / (to - from + 1).max(1) as f32,
            crate::progress::Stage::Page { n: p, of: to },
        );
        let img = crate::pdf_read::page_to_image(&doc, p, o.dpi, &tmp)?;
        
        let text = recognise(&img, &models, o, &tmp).map_err(|e| page_error(path, p, to, &e))?;
        out.push_str(text.trim_end());
        out.push_str("\n\n");
        pages += 1;
        if !text.trim().is_empty() {
            pages_read += 1;
        }
    }
    Ok(OcrOut { text: out.trim_end().to_string(), mean_conf: 0.0, pages, pages_read, tables: Vec::new(), flagged: Vec::new() })
}

fn recognise(path: &str, models: &Models, o: &OcrOpts, tmp: &str) -> Res<String> {
    let img = crate::imgconv::read_picture(path)?.to_rgb8();
    let ppm = Path::new(tmp).join(format!("qari-{}.ppm", std::process::id()));
    let mut bytes = format!("P6\n{} {}\n255\n", img.width(), img.height()).into_bytes();
    bytes.extend_from_slice(img.as_raw());
    std::fs::write(&ppm, bytes).map_err(|e| format!("{}: {e}", ppm.display()))?;
    let result = run_engine(models, &ppm.to_string_lossy(), o);
    let _ = std::fs::remove_file(&ppm);
    result
}

#[cfg(target_arch = "x86_64")]
fn run_engine(models: &Models, ppm: &str, o: &OcrOpts) -> Res<String> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    let model = models.model.to_string_lossy();
    let mmproj = models.mmproj.to_string_lossy();
    if o.verbose {
        eprintln!("  qari: {model} + {mmproj}, {threads} thread(s)");
    }
    crate::codecs::ocr::ocr::run(&crate::codecs::ocr::ocr::OcrArgs {
        model: &model,
        mmproj: Some(&mmproj),
        image: Some(ppm),
        embs: None,
        prompt: crate::codecs::ocr::ocr::DEFAULT_PROMPT,
        max_tokens: PAGE_TOKENS,
        threads,
        ctx: CTX,
        ckpt: None,
    })
    .map_err(|e| format!("qari: {e}"))
}

#[cfg(not(target_arch = "x86_64"))]
fn run_engine(_: &Models, _: &str, _: &OcrOpts) -> Res<String> {
    Err(Unavailable::NotX86.text())
}

fn page_error(path: &str, page: usize, last: usize, e: &str) -> String {
    format!("{path}: page {page} of {last}: {e}")
}
