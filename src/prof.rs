














use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

pub const PARSE: usize = 0;
pub const SHAPE: usize = 1;
pub const LAYOUT: usize = 2;
pub const WRITE: usize = 3;
pub const FIRST_FRAME: usize = 4;

const NAMES: [&str; 5] = ["parse", "shape", "layout", "write", "first frame"];

static ON: OnceLock<bool> = OnceLock::new();
static NS: [AtomicU64; 5] = [
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
    AtomicU64::new(0),
];


pub fn on() -> bool {
    *ON.get_or_init(|| std::env::var_os("SIGHA_PDF_PROF").is_some())
}


pub fn add(stage: usize, ns: u64) {
    if on() {
        NS[stage].fetch_add(ns, Ordering::Relaxed);
    }
}


pub fn stage_ns(stage: usize) -> u64 {
    NS[stage].load(Ordering::Relaxed)
}



pub struct Guard(Option<Instant>, usize);

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(t) = self.0 {
            add(self.1, t.elapsed().as_nanos() as u64);
        }
    }
}

pub fn guard(stage: usize) -> Guard {
    Guard(if on() { Some(Instant::now()) } else { None }, stage)
}



pub fn report() {
    if !on() {
        return;
    }
    let mut parts: Vec<String> = Vec::new();
    for (i, name) in NAMES.iter().enumerate() {
        let ns = NS[i].swap(0, Ordering::Relaxed);
        if ns == 0 {
            continue;
        }
        let ms = ns as f64 / 1e6;
        if ms >= 10.0 {
            parts.push(format!("{name} {ms:.0} ms"));
        } else {
            parts.push(format!("{name} {ms:.1} ms"));
        }
    }
    if !parts.is_empty() {
        eprintln!("{}", parts.join(" | "));
    }
}
