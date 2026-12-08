//! Where the bytes come from.
//!
//! One trait, so the whole path can be run against a directory of files with
//! no network at all, and the same code runs against the network when the
//! network implementation lands behind the same three methods.

use super::end::refuse;
use crate::base::refusal::Res;
use std::path::PathBuf;

pub trait Transport: Sync {
    /// Where the bytes came from, in one word, for the sentence a person reads
    /// at the end of a download.
    fn kind(&self) -> &'static str {
        "file"
    }
    /// What the source did that the report has to carry, in its own words.
    ///
    /// A source that says one thing and does another is not a detail to log:
    /// the pieces were cut to what it said, so a file built on it is built on a
    /// claim this program now knows is false, and the sentence has to say so.
    fn notes(&self) -> Vec<String> {
        Vec::new()
    }
    /// The size of the resource when the source can say, without fetching it.
    fn size(&self, uri: &str) -> Res<Option<u64>>;
    /// Fetch a whole resource, or `length` bytes from `offset`.
    fn get(&self, uri: &str, range: Option<(u64, u64)>) -> Res<Vec<u8>>;
}

/// A directory of files: the transport the tests and the fixtures use.
pub struct Directory {
    root: PathBuf,
}

impl Directory {
    pub fn new(root: &str) -> Directory {
        Directory { root: PathBuf::from(root) }
    }

    /// The address a document names is content, not a command: it may not
    /// leave the directory it was fetched with.
    fn path(&self, uri: &str) -> Res<PathBuf> {
        if uri.is_empty() {
            return Err(refuse("transport: an empty address"));
        }
        if uri.starts_with('/') || uri.starts_with('\\') || uri.contains("..") || uri.contains(':') {
            return Err(refuse(format!(
                "transport: the address `{uri}` leaves the download directory, so it is refused"
            )));
        }
        Ok(self.root.join(uri))
    }
}

impl Transport for Directory {
    fn size(&self, uri: &str) -> Res<Option<u64>> {
        let p = self.path(uri)?;
        match std::fs::metadata(&p) {
            Ok(m) => Ok(Some(m.len())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(refuse(format!("transport: {uri}: {e}"))),
        }
    }

    fn get(&self, uri: &str, range: Option<(u64, u64)>) -> Res<Vec<u8>> {
        let p = self.path(uri)?;
        let all = std::fs::read(&p).map_err(|e| refuse(format!("transport: {uri}: {e}")))?;
        match range {
            None => Ok(all),
            Some((len, off)) => {
                let a = off as usize;
                let b = a.saturating_add(len as usize);
                if b > all.len() {
                    return Err(refuse(format!(
                        "transport: {uri}: asked for {} bytes at {off}, but the resource is {} bytes",
                        len,
                        all.len()
                    )));
                }
                Ok(all[a..b].to_vec())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_that_leaves_the_directory_is_refused() {
        let d = Directory::new("/tmp/nowhere");
        for bad in ["../secret", "/etc/passwd", "a/../../b", "C:/windows"] {
            let e = d.get(bad, None).unwrap_err();
            assert!(e.message().contains("leaves the download directory"), "{bad}: {}", e.message());
        }
    }

    #[test]
    fn a_range_past_the_end_is_refused_with_both_numbers() {
        let dir = std::env::temp_dir().join("sigha-fetch-transport-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.bin"), b"0123456789").unwrap();
        let d = Directory::new(dir.to_str().unwrap());
        assert_eq!(d.get("a.bin", Some((4, 2))).unwrap(), b"2345");
        let e = d.get("a.bin", Some((40, 0))).unwrap_err();
        assert!(e.message().contains("40 bytes"), "{}", e.message());
        assert!(e.message().contains("10 bytes"), "{}", e.message());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
