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
//! counts the faces actually parsed and `lookups` counts every request.
//!
//! The shape follows the two caches already in the tree: a `OnceLock` holding
//! one static, as the system face scan does in `font_source`, and a `Mutex`
//! over a small map, as the "already said" list does there.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use super::font::Font;

/// The bytes a face was parsed from, by content and length.
type Key = (u64, usize);

fn table() -> &'static Mutex<HashMap<Key, Arc<Font>>> {
    static TABLE: OnceLock<Mutex<HashMap<Key, Arc<Font>>>> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn counted(c: &AtomicUsize) -> usize {
    c.load(Ordering::Relaxed)
}

static PARSES: AtomicUsize = AtomicUsize::new(0);
static LOOKUPS: AtomicUsize = AtomicUsize::new(0);

/// How many faces have been parsed since the process started, or since the
/// last reset. The measurement this cache is judged by.
pub fn parses() -> usize {
    counted(&PARSES)
}

/// How many times a face has been asked for, whether it was parsed or served.
pub fn lookups() -> usize {
    counted(&LOOKUPS)
}

/// Put both counters back to zero, for a measurement that starts now.
pub fn reset_counters() {
    PARSES.store(0, Ordering::Relaxed);
    LOOKUPS.store(0, Ordering::Relaxed);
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
    LOOKUPS.fetch_add(1, Ordering::Relaxed);
    let key = (hash(data), data.len());
    if let Some(font) = table().lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return Ok(Arc::clone(font));
    }
    let font = Arc::new(Font::parse(data)?);
    PARSES.fetch_add(1, Ordering::Relaxed);
    table()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, Arc::clone(&font));
    Ok(font)
}

#[cfg(test)]
mod tests {
    use super::hash;

    #[test]
    fn the_same_bytes_hash_the_same_and_different_bytes_do_not() {
        let a = b"a face".as_slice();
        let b = b"a face".as_slice();
        let c = b"a facf".as_slice();
        assert_eq!(hash(a), hash(b), "the same bytes are the same key");
        assert_ne!(hash(a), hash(c), "one byte apart is a different key");
    }
}
