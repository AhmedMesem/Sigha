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
    /// How long to wait before a piece is tried again.
    pub backoff: Backoff,
}

impl Default for Options {
    fn default() -> Self {
        Options { attempts: 3, workers: 4, chunk: 8 << 20, backoff: Backoff::default() }
    }
}

/// The wait between one attempt at a piece and the next.
///
/// The schedule is a value on `Options` rather than three numbers read where
/// the sleep happens, because a test that proves a failed piece is tried again
/// should not spend the real wait to prove it. The retry path is the same code
/// either way, and the numbers below are the ones a user's download gets.
#[derive(Clone, Copy, Debug)]
pub struct Backoff {
    /// The wait after the first failure.
    pub after_first: std::time::Duration,
    /// The wait after the second.
    pub after_second: std::time::Duration,
    /// The wait after every failure past the second.
    pub after_rest: std::time::Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Backoff {
            after_first: std::time::Duration::from_millis(250),
            after_second: std::time::Duration::from_millis(1000),
            after_rest: std::time::Duration::from_millis(4000),
        }
    }
}

impl Backoff {
    /// No wait at all, for a test that is proving the retry and not the delay.
    pub const fn at_once() -> Self {
        Backoff {
            after_first: std::time::Duration::ZERO,
            after_second: std::time::Duration::ZERO,
            after_rest: std::time::Duration::ZERO,
        }
    }

    /// The wait after `attempt` failed, counting from zero.
    fn wait(&self, attempt: u32) -> std::time::Duration {
        match attempt {
            0 => self.after_first,
            1 => self.after_second,
            _ => self.after_rest,
        }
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
                match one(t, &batch[i], &part_path(dir, i), i, journal, opts, true) {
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
        Some(_) => pieces(t, &[Piece::whole(uri)], dir, journal, opts),
        // The source will not say how long it is. Fetching it as one piece
        // would throw away the resume granularity the journal exists for, so it
        // is asked for in chunks until a chunk comes back short.
        None => streamed(t, uri, dir, journal, opts),
    }
}

/// Fetch a resource whose length the source will not state, one chunk at a
/// time, stopping at the first chunk that comes back short.
///
/// The length is what decides where the pieces end, so a source that will not
/// say is asked until it stops giving. Each chunk is a piece with a record in
/// the journal, so an interrupted download resumes at a chunk boundary rather
/// than at zero: the granularity is the chunk even when the total is unknown,
/// and the journal keeps meaning what it was built to mean.
pub fn streamed(
    t: &dyn Transport,
    uri: &str,
    dir: &str,
    journal: &Journal,
    opts: &Options,
) -> Res<Fetched> {
    std::fs::create_dir_all(dir).map_err(|e| refuse(format!("transfer: {dir}: {e}")))?;
    let recorded = journal.load();
    let chunk = opts.chunk.max(1);
    let mut parts: Vec<String> = Vec::new();
    let mut sizes: Vec<(usize, String, u64)> = Vec::new();
    let mut gaps: Vec<Gap> = Vec::new();
    let mut bytes = 0u64;
    let mut off = 0u64;
    let mut index = 0usize;
    loop {
        let path = part_path(dir, index);
        let kept = recorded
            .iter()
            .find(|e| e.index == index)
            .filter(|e| state::matches(&path, e))
            .is_some();
        let n = if kept {
            std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0)
        } else {
            let piece = Piece::slice(uri, chunk, off);
            match one(t, &piece, &path, index, journal, opts, false) {
                Ok(n) => n,
                Err(e) => {
                    gaps.push(Gap { at: format!("piece {index}"), what: e.message().to_string() });
                    break;
                }
            }
        };
        bytes += n;
        sizes.push((index, path.clone(), n));
        parts.push(path);
        if n < chunk {
            break;
        }
        off += n;
        index += 1;
    }
    Ok(Fetched { parts, sizes, bytes, gaps })
}

fn part_path(dir: &str, i: usize) -> String {
    format!("{dir}/piece-{i:05}.bin")
}

fn one(
    t: &dyn Transport,
    p: &Piece,
    path: &str,
    index: usize,
    journal: &Journal,
    opts: &Options,
    must_fill: bool,
) -> Res<u64> {
    let mut last: Option<crate::base::refusal::Refusal> = None;
    for attempt in 0..opts.attempts.max(1) {
        match t.get(&p.uri, p.range) {
            Ok(bytes) => {
                if bytes.is_empty() {
                    return Err(refuse(format!("transfer: {} answered with no bytes", p.uri)));
                }
                // A piece cut from a stated length is exactly that long, so a
                // short answer means the source has less than the length it
                // declared. That is a fact about the source, and it is said in
                // those words rather than left to look like a dropped
                // connection.
                if must_fill
                    && let Some((len, off)) = p.range
                    && bytes.len() as u64 != len
                {
                    return Err(refuse(format!(
                        "the source sent {} bytes for the {len} asked for at {off}, so it has less than the length it declared",
                        bytes.len()
                    )));
                }
                crate::util::write_atomic(path, &bytes)
                    .map_err(crate::base::refusal::Refusal::write_failed)?;
                journal.record(index, &bytes)?;
                return Ok(bytes.len() as u64);
            }
            Err(e) => {
                last = Some(e);
                if attempt + 1 < opts.attempts.max(1) {
                    std::thread::sleep(opts.backoff.wait(attempt));
                }
            }
        }
    }
    Err(last.unwrap_or_else(|| refuse(format!("transfer: {} was never tried", p.uri))))
}
