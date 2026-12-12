//! Parsed faces, kept for the life of the process.
//!
//! A face costs more to parse than to use, and the same bytes always give the
//! same font, so parsing them again for every document is work whose answer was
//! already known. The window opens one document after another and asks for the
//! same four faces each time; without this the fourth open parses what the
//! first one parsed.
//!
//! The key is the face's own bytes, so a face replaced on disk is a different
//! key and the entry for the old one is simply never asked for again. The
//! counters exist so the saving can be measured rather than asserted: `parses`
//! counts the faces actually parsed and `lookups` counts every request, each on
//! the thread that did it: nothing in the program reads them, and a test's
//! measurement is its own work rather than every test's at once.
//!
//! The shape follows the two caches already in the tree: a `OnceLock` holding
//! one static, as the system face scan does in `font_source`, and a `Mutex`
//! over a small map, as the "already said" list does there.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::font::Font;

/// The bytes a face was parsed from, by content and length.
type Key = (u64, usize);

fn table() -> &'static Mutex<HashMap<Key, Arc<Font>>> {
    static TABLE: OnceLock<Mutex<HashMap<Key, Arc<Font>>>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

// The counters are read by tests only, and a process-wide count is every
// test's work at once: a test comparing the count before its load with the
// count after it read a face another test parsed as its own parse. Per thread,
// a test's count is its own work. Nothing in the program asks for the total.
thread_local! {
    static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many faces this thread has parsed since it started, or since the last
/// reset on it. The measurement this cache is judged by.
pub fn parses() -> usize {
    PARSES.with(|c| c.get())
}

/// How many times this thread has asked for a face, whether it was parsed or
/// served.
pub fn lookups() -> usize {
    LOOKUPS.with(|c| c.get())
}

/// Put both counters back to zero, for a measurement that starts now.
pub fn reset_counters() {
    PARSES.with(|c| c.set(0));
    LOOKUPS.with(|c| c.set(0));
}

/// The faces that would not parse, by name and reason, one entry per face.
///
/// A refusal is a fact about the face, not about the call that met it, so it is
/// kept beside the cache rather than in a thread-local. The parse that fails can
/// happen on a worker thread while the caller that has to say something about it
/// runs on another, and a per-thread list leaves that caller with nothing to say.
/// One face refused two hundred times is one entry, carrying the first reason.
fn refused() -> &'static Mutex<Vec<(&'static str, &'static str)>> {
    static REFUSED: OnceLock<Mutex<Vec<(&'static str, &'static str)>>> = OnceLock::new();
    REFUSED.get_or_init(|| Mutex::new(Vec::new()))
}

/// Record that a face was refused. The first refusal of a name is the one kept.
pub fn note_refusal(face: &'static str, reason: &'static str) {
    let mut list = refused().lock().unwrap_or_else(|e| e.into_inner());
    if !list.iter().any(|&(f, _)| f == face) {
        list.push((face, reason));
    }
}

/// The face loaded, so whatever was refused under that name is no longer true.
///
/// A font installed while the window is open, or a file replaced by a good copy,
/// is a face that fails once and then loads. Without this the window would keep
/// saying a script cannot be drawn long after it can.
pub fn note_loaded(face: &'static str) {
    refused()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .retain(|&(f, _)| f != face);
}

/// Every face refused so far in this process, in the order they were met.
pub fn refused_faces() -> Vec<(&'static str, &'static str)> {
    refused().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// FNV-1a over the bytes. Two faces of the same length colliding on 64 bits
/// would be two files that both have to be fonts, and the cost of being wrong
/// is a document drawn in the wrong face, so the length is part of the key too.
fn hash(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in data {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// The face in `data`, parsed once per process and shared from then on.
///
/// A face that will not parse is not cached: the error is the answer for these
/// bytes, and a caller that hands over different bytes has to be told about
/// those rather than about the last failure.
pub fn parsed(data: &[u8]) -> Result<Arc<Font>, String> {
    LOOKUPS.with(|c| c.set(c.get() + 1));
    let key = (hash(data), data.len());
    if let Some(font) = table().lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return Ok(Arc::clone(font));
    }
    // The parse happens outside the lock, so two callers can reach this point with
    // the same key and both come back with an `Arc` of their own. Inserting
    // unconditionally let the loser replace the winner's entry: the map then held
    // a different `Arc` from the one the first caller was handed, and a caller
    // comparing the two - as the PDF face cache test does - saw two parses where
    // the process had done the work once. The second caller now gets the entry
    // that is already there, so one key means one `Arc` for the life of the
    // process, however many threads ask at once.
    let font = Arc::new(Font::parse(data)?);
    PARSES.with(|c| c.set(c.get() + 1));
    let mut map = table().lock().unwrap_or_else(|e| e.into_inner());
    match map.entry(key) {
        std::collections::hash_map::Entry::Occupied(e) => Ok(Arc::clone(e.get())),
        std::collections::hash_map::Entry::Vacant(v) => {
            v.insert(Arc::clone(&font));
            Ok(font)
        }
    }
}
