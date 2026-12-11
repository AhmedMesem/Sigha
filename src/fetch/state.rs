//! The journal.
//!
//! The only file in this tree written for durability rather than atomicity: a
//! transfer that is interrupted must know exactly which pieces are on disk and
//! be able to prove it. So every line carries the byte count and the hash of
//! the piece it describes, the line is flushed and the directory is flushed
//! behind it, and on resume each recorded piece is re-hashed from the disk
//! before it is trusted.
//!
//! A resume that trusts a stale journal is the same lie as a download that
//! reports success early, so a piece that does not re-hash is fetched again.

use super::end::refuse;
use crate::base::hash::sha2::sha256;
use crate::base::refusal::Res;
use std::io::Write;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub index: usize,
    pub bytes: u64,
    pub hash: String,
}

pub struct Journal {
    path: String,
}

impl Journal {
    pub fn at(path: &str) -> Journal {
        Journal { path: path.to_string() }
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    /// The pieces the journal claims are on disk.
    ///
    /// A crash can only tear the last line, so the first line that does not
    /// parse ends the journal there: everything after it describes pieces
    /// whose records were never completed.
    pub fn load(&self) -> Vec<Entry> {
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(_) => return Vec::new(),
        };
        let mut out = Vec::new();
        for line in text.lines() {
            let mut it = line.split_whitespace();
            let (Some("piece"), Some(i), Some(n), Some(h)) = (it.next(), it.next(), it.next(), it.next()) else {
                break;
            };
            match (i.parse::<usize>(), n.parse::<u64>()) {
                (Ok(index), Ok(bytes)) if h.len() == 64 => out.push(Entry { index, bytes, hash: h.to_string() }),
                _ => break,
            }
        }
        out
    }

    /// Record a piece that is now on disk, hashing the bytes that were
    /// written so the record cannot disagree with the file.
    ///
    /// One line, written once, under a lock. Two workers record at the same
    /// time, and `writeln!` on a file is not one write: it formats into several
    /// writes, and two of those interleaved produce a line that does not parse.
    /// `load` stops at the first line that does not parse, so one interleaved
    /// line silently drops every piece recorded after it, and the next run
    /// fetches them again. A torn journal is the same lie as a download that
    /// reports success early.
    pub fn record(&self, index: usize, bytes: &[u8]) -> Res<Entry> {
        static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let entry = Entry { index, bytes: bytes.len() as u64, hash: hex(&sha256(bytes)) };
        let line = format!("piece {} {} {}\n", entry.index, entry.bytes, entry.hash);
        let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(|e| refuse(format!("journal: {}: {e}", self.path)))?;
        f.write_all(line.as_bytes())
            .map_err(|e| refuse(format!("journal: {}: {e}", self.path)))?;
        f.sync_all().map_err(|e| refuse(format!("journal: {}: {e}", self.path)))?;
        sync_dir(Path::new(&self.path));
        Ok(entry)
    }

    pub fn remove(&self) -> Res<()> {
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(refuse(format!("journal: {}: {e}", self.path))),
        }
    }
}

/// Whether a piece the journal recorded is still the piece on disk.
pub fn matches(path: &str, entry: &Entry) -> bool {
    match std::fs::read(path) {
        Ok(b) => b.len() as u64 == entry.bytes && hex(&sha256(&b)) == entry.hash,
        Err(_) => false,
    }
}

pub fn hex(b: &[u8]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push(D[(x >> 4) as usize] as char);
        s.push(D[(x & 15) as usize] as char);
    }
    s
}

/// The rename is only durable if the directory entry is flushed too.
fn sync_dir(p: &Path) {
    #[cfg(not(unix))]
    let _ = p;
    #[cfg(unix)]
    if let Some(dir) = p.parent()
        && let Ok(f) = std::fs::File::open(dir)
    {
        let _ = f.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sigha-fetch-journal-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn what_is_recorded_is_what_load_returns() {
        let d = tmp("roundtrip");
        let j = Journal::at(d.join("j").to_str().unwrap());
        j.record(0, b"first").unwrap();
        j.record(7, b"seventh").unwrap();
        let got = j.load();
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].index, 7);
        assert_eq!(got[1].bytes, 7);
        assert_eq!(got[1].hash, hex(&sha256(b"seventh")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_torn_last_line_ends_the_journal_and_keeps_what_was_complete() {
        let d = tmp("torn");
        let p = d.join("j");
        let j = Journal::at(p.to_str().unwrap());
        j.record(0, b"aaaa").unwrap();
        let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        f.write_all(b"piece 1 4 dead").unwrap();
        drop(f);
        assert_eq!(j.load().len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_piece_whose_bytes_changed_no_longer_matches_its_record() {
        let d = tmp("changed");
        let j = Journal::at(d.join("j").to_str().unwrap());
        let e = j.record(0, b"good bytes").unwrap();
        let piece = d.join("piece-0");
        std::fs::write(&piece, b"good bytes").unwrap();
        assert!(matches(piece.to_str().unwrap(), &e));
        std::fs::write(&piece, b"bad bytes!").unwrap();
        assert!(!matches(piece.to_str().unwrap(), &e));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn records_written_from_several_workers_at_once_all_come_back() {
        let d = tmp("racing");
        let j = Journal::at(d.join("j").to_str().unwrap());
        std::thread::scope(|s| {
            for i in 0..16usize {
                let j = &j;
                s.spawn(move || {
                    j.record(i, format!("piece-{i}-bytes").as_bytes()).unwrap();
                });
            }
        });
        let entries = j.load();
        assert_eq!(entries.len(), 16, "a record was lost to an interleaved line: {entries:?}");
        for i in 0..16usize {
            assert!(entries.iter().any(|e| e.index == i), "piece {i} missing from {entries:?}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
