//! Moving the bytes.
//!
//! One mechanism for both shapes. A playlist's segments and a single file cut
//! into chunks are both a list of pieces with an address and an optional byte
//! range, so resume, retries and the journal are written once.
//!
//! Nothing here decides that a download worked. It reports the pieces it has
//! and the pieces it could not get, and `verify` decides.

use super::end::{Gap, refuse};
use super::state::{self, Journal};
use super::transport::Transport;
use crate::base::refusal::Res;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub uri: String,
    /// (length, offset)
    pub range: Option<(u64, u64)>,
}

impl Piece {
    pub fn whole(uri: impl Into<String>) -> Piece {
        Piece { uri: uri.into(), range: None }
    }

    pub fn slice(uri: impl Into<String>, length: u64, offset: u64) -> Piece {
        Piece { uri: uri.into(), range: Some((length, offset)) }
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    pub attempts: u32,
    pub workers: usize,
    /// The size of one piece when a single resource is cut into chunks.
    pub chunk: u64,
}

impl Default for Options {
    fn default() -> Self {
        Options { attempts: 3, workers: 4, chunk: 8 << 20 }
    }
}

pub struct Fetched {
    /// One path per piece, in order, for the pieces that arrived.
    pub parts: Vec<String>,
    /// The index, path and byte count of every piece that is on disk, so the
    /// caller can say whether a piece is whole rather than only that it is
    /// present.
    pub sizes: Vec<(usize, String, u64)>,
    pub bytes: u64,
    /// The pieces that did not arrive, in order, with the last error each gave.
    pub gaps: Vec<Gap>,
}

/// Fetch every piece into `dir`, resuming from the journal.
pub fn pieces(t: &dyn Transport, batch: &[Piece], dir: &str, journal: &Journal, opts: &Options) -> Res<Fetched> {
    std::fs::create_dir_all(dir).map_err(|e| refuse(format!("transfer: {dir}: {e}")))?;
    let recorded = journal.load();
    let mut have: Vec<Option<String>> = vec![None; batch.len()];
    let mut bytes = 0u64;
    let mut todo: Vec<usize> = Vec::new();
    for (i, _) in batch.iter().enumerate() {
        let path = part_path(dir, i);
        let keep = recorded.iter().find(|e| e.index == i).is_some_and(|e| state::matches(&path, e));
        if keep {
            bytes += std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            have[i] = Some(path);
        } else {
            todo.push(i);
        }
    }

    let next = AtomicUsize::new(0);
    let added = AtomicU64::new(0);
    let failures: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());
    let workers = opts.workers.clamp(1, 32).min(todo.len().max(1));
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                if k >= todo.len() {
                    break;
                }
                let i = todo[k];
                match one(t, &batch[i], &part_path(dir, i), i, journal, opts) {
                    Ok(n) => {
                        added.fetch_add(n, Ordering::Relaxed);
                    }
                    Err(e) => {
                        failures.lock().map(|mut f| f.push((i, e.message().to_string()))).ok();
                        break;
                    }
                }
            });
        }
    });

    let mut gaps: Vec<Gap> = Vec::new();
    {
        let f = failures.into_inner().unwrap_or_default();
        for (i, why) in f {
            gaps.push(Gap { at: format!("piece {i}"), what: why });
        }
    }
    for (i, p) in batch.iter().enumerate() {
        if have[i].is_none() {
            let path = part_path(dir, i);
            if gaps.iter().any(|g| g.at == format!("piece {i}")) {
                continue;
            }
            if std::path::Path::new(&path).exists() {
                have[i] = Some(path);
            } else {
                let _ = p;
            }
        }
    }
    // A piece that failed is reported once, and the pieces that did arrive are
    // still returned so the caller can assemble what it has and call it
    // partial instead of losing an hour of transfer to one bad segment.
    gaps.sort_by(|a, b| a.at.cmp(&b.at));
    let mut sizes: Vec<(usize, String, u64)> = Vec::new();
    for (i, h) in have.iter().enumerate() {
        if let Some(path) = h {
            let n = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            sizes.push((i, path.clone(), n));
        }
    }
    let parts: Vec<String> = have.into_iter().flatten().collect();
    bytes += added.load(Ordering::Relaxed);
    Ok(Fetched { parts, sizes, bytes, gaps })
}

/// Fetch one resource whole, or cut into chunks when it is large.
pub fn progressive(
    t: &dyn Transport,
    uri: &str,
    expected: Option<u64>,
    dir: &str,
    journal: &Journal,
    opts: &Options,
) -> Res<Fetched> {
    let size = match t.size(uri)? {
        Some(n) => Some(n),
        None => expected,
    };
    match size {
        Some(n) if n > opts.chunk && n > 0 => {
            let mut batch = Vec::new();
            let mut off = 0u64;
            while off < n {
                let len = opts.chunk.min(n - off);
                batch.push(Piece::slice(uri, len, off));
                off += len;
            }
            pieces(t, &batch, dir, journal, opts)
        }
        _ => pieces(t, &[Piece::whole(uri)], dir, journal, opts),
    }
}

fn part_path(dir: &str, i: usize) -> String {
    format!("{dir}/piece-{i:05}.bin")
}

fn one(t: &dyn Transport, p: &Piece, path: &str, index: usize, journal: &Journal, opts: &Options) -> Res<u64> {
    let mut last: Option<crate::base::refusal::Refusal> = None;
    for attempt in 0..opts.attempts.max(1) {
        match t.get(&p.uri, p.range) {
            Ok(bytes) => {
                if bytes.is_empty() {
                    return Err(refuse(format!("transfer: {} answered with no bytes", p.uri)));
                }
                crate::util::write_atomic(path, &bytes)
                    .map_err(crate::base::refusal::Refusal::write_failed)?;
                journal.record(index, &bytes)?;
                return Ok(bytes.len() as u64);
            }
            Err(e) => {
                last = Some(e);
                if attempt + 1 < opts.attempts.max(1) {
                    std::thread::sleep(backoff(attempt));
                }
            }
        }
    }
    Err(last.unwrap_or_else(|| refuse(format!("transfer: {} was never tried", p.uri))))
}

fn backoff(attempt: u32) -> std::time::Duration {
    match attempt {
        0 => std::time::Duration::from_millis(250),
        1 => std::time::Duration::from_millis(1000),
        _ => std::time::Duration::from_millis(4000),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::transport::Directory;

    fn fixture(name: &str, files: &[(&str, &[u8])]) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sigha-fetch-transfer-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::create_dir_all(d.join("out")).unwrap();
        for (n, b) in files {
            std::fs::write(d.join("src").join(n), b).unwrap();
        }
        d
    }

    #[test]
    fn every_piece_lands_in_order_and_the_total_is_the_sum() {
        let d = fixture("order", &[("a.bin", b"aaa"), ("b.bin", b"bb"), ("c.bin", b"c")]);
        let t = Directory::new(d.join("src").to_str().unwrap());
        let out = d.join("out");
        let j = Journal::at(out.join("j").to_str().unwrap());
        let batch = [Piece::whole("a.bin"), Piece::whole("b.bin"), Piece::whole("c.bin")];
        let got = pieces(&t, &batch, out.to_str().unwrap(), &j, &Options::default()).unwrap();
        assert!(got.gaps.is_empty());
        assert_eq!(got.bytes, 6);
        let joined: Vec<u8> = got.parts.iter().flat_map(|p| std::fs::read(p).unwrap()).collect();
        assert_eq!(joined, b"aaabbc");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_second_run_fetches_nothing_that_is_already_recorded_and_matching() {
        let d = fixture("resume", &[("a.bin", b"hello"), ("b.bin", b"world")]);
        let t = Directory::new(d.join("src").to_str().unwrap());
        let out = d.join("out");
        let j = Journal::at(out.join("j").to_str().unwrap());
        let batch = [Piece::whole("a.bin"), Piece::whole("b.bin")];
        pieces(&t, &batch, out.to_str().unwrap(), &j, &Options::default()).unwrap();
        // Take the source away: a resume that refetches would now fail.
        std::fs::remove_file(d.join("src").join("a.bin")).unwrap();
        std::fs::remove_file(d.join("src").join("b.bin")).unwrap();
        let again = pieces(&t, &batch, out.to_str().unwrap(), &j, &Options::default()).unwrap();
        assert!(again.gaps.is_empty());
        assert_eq!(again.bytes, 10);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_piece_whose_bytes_were_damaged_is_fetched_again_rather_than_trusted() {
        let d = fixture("damaged", &[("a.bin", b"good")]);
        let t = Directory::new(d.join("src").to_str().unwrap());
        let out = d.join("out");
        let j = Journal::at(out.join("j").to_str().unwrap());
        let batch = [Piece::whole("a.bin")];
        pieces(&t, &batch, out.to_str().unwrap(), &j, &Options::default()).unwrap();
        std::fs::write(out.join("piece-00000.bin"), b"gone").unwrap();
        let again = pieces(&t, &batch, out.to_str().unwrap(), &j, &Options::default()).unwrap();
        assert!(again.gaps.is_empty());
        assert_eq!(std::fs::read(&again.parts[0]).unwrap(), b"good");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_missing_piece_is_a_gap_named_by_index_and_the_rest_still_arrives() {
        let d = fixture("gap", &[("a.bin", b"a"), ("c.bin", b"c")]);
        let t = Directory::new(d.join("src").to_str().unwrap());
        let out = d.join("out");
        let j = Journal::at(out.join("j").to_str().unwrap());
        let batch = [Piece::whole("a.bin"), Piece::whole("b.bin"), Piece::whole("c.bin")];
        let got = pieces(&t, &batch, out.to_str().unwrap(), &j, &Options::default()).unwrap();
        assert_eq!(got.gaps.len(), 1);
        assert_eq!(got.gaps[0].at, "piece 1");
        assert_eq!(got.parts.len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_large_resource_is_cut_into_chunks_and_joined_byte_for_byte() {
        let body: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let d = fixture("chunks", &[("big.bin", &body)]);
        let t = Directory::new(d.join("src").to_str().unwrap());
        let out = d.join("out");
        let j = Journal::at(out.join("j").to_str().unwrap());
        let opts = Options { chunk: 128, ..Options::default() };
        let got = progressive(&t, "big.bin", None, out.to_str().unwrap(), &j, &opts).unwrap();
        assert_eq!(got.parts.len(), 8);
        let joined: Vec<u8> = got.parts.iter().flat_map(|p| std::fs::read(p).unwrap()).collect();
        assert_eq!(joined, body);
        let _ = std::fs::remove_dir_all(&d);
    }
}
