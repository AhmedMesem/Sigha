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
        let opts = Options { backoff: Backoff::at_once(), ..Options::default() };
        let got = pieces(&t, &batch, out.to_str().unwrap(), &j, &opts).unwrap();
        assert_eq!(got.gaps.len(), 1);
        assert_eq!(got.gaps[0].at, "piece 1");
        assert_eq!(got.parts.len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The schedule itself, which is what a download gets and what a test is
    /// allowed to replace. It is asserted here because the waits used to be
    /// three numbers inside the sleep and nothing checked them.
    #[test]
    fn the_wait_between_attempts_is_the_stated_schedule_and_a_test_can_set_it_to_none() {
        let shipped = Backoff::default();
        assert_eq!(shipped.wait(0), std::time::Duration::from_millis(250));
        assert_eq!(shipped.wait(1), std::time::Duration::from_millis(1000));
        assert_eq!(shipped.wait(2), std::time::Duration::from_millis(4000));
        assert_eq!(shipped.wait(99), std::time::Duration::from_millis(4000), "past the second the wait stops growing");
        assert_eq!(
            Options::default().backoff.after_first,
            std::time::Duration::from_millis(250),
            "a download that is not a test still waits"
        );
        let none = Backoff::at_once();
        for attempt in 0..4 {
            assert_eq!(none.wait(attempt), std::time::Duration::ZERO);
        }
    }

    /// The attempt count, which the 1.25 s of real waiting used to be the only
    /// sign of. The wait is zero here and the count is asserted instead.
    #[test]
    fn a_piece_that_keeps_failing_is_tried_exactly_the_number_of_times_the_options_state() {
        let d = fixture("attempts", &[]);
        let out = d.join("out");
        let j = Journal::at(out.join("j").to_str().unwrap());
        let batch = [Piece::whole("gone.bin")];
        let three = Options { backoff: Backoff::at_once(), ..Options::default() };
        let t = Anonymous { body: Vec::new(), seen: std::sync::Mutex::new(Vec::new()), fail_after: 0 };
        let got = pieces(&t, &batch, out.to_str().unwrap(), &j, &three).unwrap();
        assert_eq!(got.gaps.len(), 1);
        assert_eq!(
            t.seen.lock().unwrap_or_else(|e| e.into_inner()).len(),
            3,
            "three attempts is what Options::default() asks for"
        );
        let once = Options { attempts: 1, backoff: Backoff::at_once(), ..Options::default() };
        let t2 = Anonymous { body: Vec::new(), seen: std::sync::Mutex::new(Vec::new()), fail_after: 0 };
        let got = pieces(&t2, &batch, out.to_str().unwrap(), &j, &once).unwrap();
        assert_eq!(got.gaps.len(), 1);
        assert_eq!(
            t2.seen.lock().unwrap_or_else(|e| e.into_inner()).len(),
            1,
            "one attempt is asked for, one is made"
        );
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

    /// A source that will not say how long it is, and can be told to drop the
    /// connection after a number of requests.
    struct Anonymous {
        body: Vec<u8>,
        seen: std::sync::Mutex<Vec<(u64, u64)>>,
        fail_after: usize,
    }

    impl Transport for Anonymous {
        fn size(&self, _uri: &str) -> Res<Option<u64>> {
            Ok(None)
        }

        fn get(&self, _uri: &str, range: Option<(u64, u64)>) -> Res<Vec<u8>> {
            let (len, off) = range.unwrap_or((self.body.len() as u64, 0));
            let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
            seen.push((off, len));
            if seen.len() > self.fail_after {
                return Err(refuse("transport: the connection dropped"));
            }
            let a = (off as usize).min(self.body.len());
            let b = (a + len as usize).min(self.body.len());
            Ok(self.body[a..b].to_vec())
        }
    }

    #[test]
    fn a_source_that_will_not_say_its_length_is_fetched_in_chunks_until_one_is_short() {
        let d = fixture("anonymous", &[]);
        let t = Anonymous {
            body: b"0123456789".to_vec(),
            seen: std::sync::Mutex::new(Vec::new()),
            fail_after: usize::MAX,
        };
        let out = d.join("out");
        let j = Journal::at(out.join("j").to_str().unwrap());
        let opts = Options { chunk: 4, ..Options::default() };
        let got = streamed(&t, "x", out.to_str().unwrap(), &j, &opts).unwrap();
        assert!(got.gaps.is_empty());
        assert_eq!(got.bytes, 10);
        let sizes: Vec<u64> = got.sizes.iter().map(|(_, _, n)| *n).collect();
        assert_eq!(sizes, vec![4, 4, 2], "the last chunk is the short one");
        let joined: Vec<u8> = got.parts.iter().flat_map(|p| std::fs::read(p).unwrap()).collect();
        assert_eq!(joined, b"0123456789");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_streamed_download_resumes_at_a_chunk_boundary_rather_than_at_zero() {
        let d = fixture("anonymous-resume", &[]);
        let out = d.join("out");
        let j = Journal::at(out.join("j").to_str().unwrap());
        let opts = Options { chunk: 4, backoff: Backoff::at_once(), ..Options::default() };
        let first = Anonymous {
            body: b"0123456789".to_vec(),
            seen: std::sync::Mutex::new(Vec::new()),
            fail_after: 2,
        };
        let got = streamed(&first, "x", out.to_str().unwrap(), &j, &opts).unwrap();
        assert_eq!(got.gaps.len(), 1, "the third chunk is the one that failed");
        assert_eq!(got.bytes, 8);
        let second = Anonymous {
            body: b"0123456789".to_vec(),
            seen: std::sync::Mutex::new(Vec::new()),
            fail_after: usize::MAX,
        };
        let again = streamed(&second, "x", out.to_str().unwrap(), &j, &opts).unwrap();
        assert!(again.gaps.is_empty());
        assert_eq!(again.bytes, 10);
        let seen = second.seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(seen, vec![(8, 4)], "the second run asked for the last chunk, not the file");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A source that states a length of its own, which may be a lie in either
    /// direction.
    struct Sized {
        body: Vec<u8>,
        declared: Option<u64>,
        seen: std::sync::Mutex<Vec<(u64, u64)>>,
    }

    impl Transport for Sized {
        fn size(&self, _uri: &str) -> Res<Option<u64>> {
            Ok(Some(self.declared.unwrap_or(self.body.len() as u64)))
        }

        fn get(&self, _uri: &str, range: Option<(u64, u64)>) -> Res<Vec<u8>> {
            let (len, off) = range.unwrap_or((self.body.len() as u64, 0));
            self.seen.lock().unwrap_or_else(|e| e.into_inner()).push((off, len));
            let a = (off as usize).min(self.body.len());
            let b = (a + len as usize).min(self.body.len());
            Ok(self.body[a..b].to_vec())
        }
    }

    #[test]
    fn the_chunks_come_from_the_length_the_source_stated() {
        let d = fixture("sized", &[]);
        let t = Sized {
            body: b"0123456789".to_vec(),
            declared: None,
            seen: std::sync::Mutex::new(Vec::new()),
        };
        let out = d.join("out");
        let j = Journal::at(out.join("j").to_str().unwrap());
        let opts = Options { chunk: 4, workers: 1, ..Options::default() };
        let got = progressive(&t, "x", None, out.to_str().unwrap(), &j, &opts).unwrap();
        assert!(got.gaps.is_empty());
        assert_eq!(got.bytes, 10);
        let seen = t.seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(
            seen,
            vec![(0, 4), (4, 4), (8, 2)],
            "the last piece is cut to the stated length, not to whatever came back"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_source_that_sends_less_than_it_stated_is_partial_and_says_so() {
        let d = fixture("sized-short", &[]);
        let t = Sized {
            body: b"01234".to_vec(),
            declared: Some(10),
            seen: std::sync::Mutex::new(Vec::new()),
        };
        let out = d.join("out");
        let j = Journal::at(out.join("j").to_str().unwrap());
        let opts = Options { chunk: 4, workers: 1, ..Options::default() };
        let got = progressive(&t, "x", None, out.to_str().unwrap(), &j, &opts).unwrap();
        assert_eq!(got.gaps.len(), 1, "{:?}", got.gaps);
        assert!(
            got.gaps[0].what.contains("less than the length it declared"),
            "{}",
            got.gaps[0].what
        );
        let seen = t.seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(
            seen,
            vec![(0, 4), (4, 4)],
            "once the source is shown to be short, the rest of the pieces are not asked for"
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
