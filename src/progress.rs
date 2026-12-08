use std::sync::{Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    None,
    Reading,
    Cleaning,
    Recognizing,
    Assembling,
    
    Encoding,
    Page { n: usize, of: usize },
}

static CELL: OnceLock<Mutex<(f32, Stage)>> = OnceLock::new();

fn cell() -> &'static Mutex<(f32, Stage)> {
    CELL.get_or_init(|| Mutex::new((0.0, Stage::None)))
}

pub fn set(p: f32, stage: Stage) {
    if let Ok(mut g) = cell().lock() {
        *g = (p.clamp(0.0, 1.0), stage);
    }
}

pub fn get() -> (f32, Stage) {
    match cell().lock() {
        Ok(g) => *g,
        Err(_) => (0.0, Stage::None),
    }
}

pub fn reset() {
    set(0.0, Stage::None);
}
