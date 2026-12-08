use crate::crc::crc32;
use crate::deflate;

pub const MAX_ENTRIES: usize = 20_000;

pub const MAX_BYTES: u64 = u32::MAX as u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooManyEntries(usize),
    TooLarge(u64),
    BadName,
    /// An alignment that is not a power of two between 1 and 65536.
    BadAlignment(usize),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::TooManyEntries(n) => write!(f, "a zip cannot hold more than {n} entries"),
            Error::TooLarge(n) => write!(f, "a zip entry or archive of {n} bytes needs ZIP64, which is not written"),
            Error::BadName => write!(f, "a zip entry needs a name with forward slashes and no leading slash"),
            Error::BadAlignment(n) => write!(
                f,
                "an entry can only be aligned to a power of two up to 65536, not {n}"
            ),
        }
    }
}

impl std::error::Error for Error {}

pub struct ZipWriter {
    out: Vec<u8>,
    central: Vec<u8>,
    count: usize,
}

impl Default for ZipWriter {
    fn default() -> Self {
        ZipWriter::new()
    }
}

impl ZipWriter {
    pub fn new() -> ZipWriter {
        ZipWriter { out: Vec::new(), central: Vec::new(), count: 0 }
    }

    pub fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), Error> {
        self.add_with(name, bytes, true)
    }

    pub fn add_with(&mut self, name: &str, bytes: &[u8], compress: bool) -> Result<(), Error> {
        self.add_entry(name, bytes, compress, None)
    }

    /// Add a file stored as it is, with its bytes starting at a multiple of
    /// `alignment` in the archive.
    ///
    /// A packaged Android application needs this: the shared object it loads has
    /// to sit on a page boundary. The only room a zip has for padding is the
    /// extra field of the local header, and that is what the alignment record
    /// fills, so the padding lives there and nowhere else. The central
    /// directory records no extra field for such an entry, which is what a
    /// reader that only looks at the directory expects.
    pub fn add_aligned(&mut self, name: &str, bytes: &[u8], alignment: usize) -> Result<(), Error> {
        if alignment == 0 || !alignment.is_power_of_two() || alignment > 65_536 {
            return Err(Error::BadAlignment(alignment));
        }
        self.add_entry(name, bytes, false, Some(alignment))
    }

    fn add_entry(
        &mut self,
        name: &str,
        bytes: &[u8],
        compress: bool,
        alignment: Option<usize>,
    ) -> Result<(), Error> {
        if name.is_empty() || name.starts_with('/') || name.contains('\\') {
            return Err(Error::BadName);
        }
        if self.count >= MAX_ENTRIES {
            return Err(Error::TooManyEntries(MAX_ENTRIES));
        }
        
        let packed;
        let (data, method): (&[u8], u16) = if compress {
            let (p, deflated) = deflate::deflate_or_stored(bytes);
            packed = p;
            if deflated { (&packed, 8) } else { (bytes, 0) }
        } else {
            (bytes, 0)
        };
        if bytes.len() as u64 > MAX_BYTES || data.len() as u64 > MAX_BYTES {
            return Err(Error::TooLarge(bytes.len().max(data.len()) as u64));
        }
        let offset = self.out.len() as u64;
        if offset > MAX_BYTES {
            return Err(Error::TooLarge(offset));
        }
        let crc = crc32(bytes);
        let name_bytes = name.as_bytes();
        let name_len = u16::try_from(name_bytes.len()).map_err(|_| Error::BadName)?;

        // How much padding the local header needs so the bytes start on the
        // boundary asked for. A zip extra field is a list of records, so a
        // non-empty padding is at least one record: four bytes of header and
        // the rest as zeros.
        let extra: Vec<u8> = match alignment {
            None => Vec::new(),
            Some(a) => {
                let fixed = self
                    .out
                    .len()
                    .checked_add(30)
                    .and_then(|n| n.checked_add(name_bytes.len()))
                    .ok_or(Error::TooLarge(offset))?;
                let mut pad = (a - (fixed % a)) % a;
                if pad != 0 && pad < 4 {
                    pad = pad.saturating_add(a);
                }
                if pad > 65_535 {
                    return Err(Error::TooLarge(pad as u64));
                }
                let mut e: Vec<u8> = Vec::with_capacity(pad);
                if pad > 0 {
                    e.extend_from_slice(&0xd935u16.to_le_bytes());
                    e.extend_from_slice(&((pad - 4) as u16).to_le_bytes());
                    e.resize(pad, 0);
                }
                e
            }
        };
        let extra_len = u16::try_from(extra.len()).map_err(|_| Error::BadName)?;

        self.out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        self.out.extend_from_slice(&20u16.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&method.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&crc.to_le_bytes());
        self.out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        self.out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        self.out.extend_from_slice(&name_len.to_le_bytes());
        self.out.extend_from_slice(&extra_len.to_le_bytes());
        self.out.extend_from_slice(name_bytes);
        self.out.extend_from_slice(&extra);
        self.out.extend_from_slice(data);

        self.central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        self.central.extend_from_slice(&20u16.to_le_bytes());
        self.central.extend_from_slice(&20u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&method.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&crc.to_le_bytes());
        self.central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        self.central.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        self.central.extend_from_slice(&name_len.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u16.to_le_bytes());
        self.central.extend_from_slice(&0u32.to_le_bytes());
        self.central.extend_from_slice(&(offset as u32).to_le_bytes());
        self.central.extend_from_slice(name_bytes);

        self.count += 1;
        Ok(())
    }

    pub fn finish(self) -> Result<Vec<u8>, Error> {
        self.finish_with(&[])
    }

    /// Finish, writing `block` between the last entry and the central
    /// directory.
    ///
    /// That is where a signing block lives: it has to cover the entries and be
    /// covered by nothing, and the directory that points at those entries is
    /// the one thing it must not include. An empty block writes the archive a
    /// plain zip would be.
    pub fn finish_with(mut self, block: &[u8]) -> Result<Vec<u8>, Error> {
        self.out.extend_from_slice(block);
        let dir_offset = self.out.len() as u64;
        let dir = std::mem::take(&mut self.central);
        self.out.extend_from_slice(&dir);
        let dir_len = dir.len() as u64;
        if dir_offset > MAX_BYTES || dir_len > MAX_BYTES {
            return Err(Error::TooLarge(dir_offset.max(dir_len)));
        }
        self.out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(&(self.count as u16).to_le_bytes());
        self.out.extend_from_slice(&(self.count as u16).to_le_bytes());
        self.out.extend_from_slice(&(dir_len as u32).to_le_bytes());
        self.out.extend_from_slice(&(dir_offset as u32).to_le_bytes());
        self.out.extend_from_slice(&0u16.to_le_bytes());
        Ok(self.out)
    }
}

pub fn zip(files: &[(&str, &[u8])]) -> Result<Vec<u8>, Error> {
    let mut w = ZipWriter::new();
    for (name, bytes) in files {
        w.add(name, bytes)?;
    }
    w.finish()
}

#[cfg(test)]
mod aligned_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;
    use crate::zip::{Archive, Limits};

    const LIMITS: Limits = crate::compat::LIMITS;

    fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack.windows(needle.len()).position(|w| w == needle)
    }

    /// Where an entry's bytes start in the archive, read back the way a loader
    /// reads it: the local header, its name, then its extra field.
    fn data_offset(out: &[u8], name: &str) -> Option<usize> {
        let mut at = 0usize;
        loop {
            let pos = find(out.get(at..)?, b"PK\x03\x04")?;
            let lh = at + pos;
            let name_len = u16::from_le_bytes(out.get(lh + 26..lh + 28)?.try_into().ok()?) as usize;
            let extra_len = u16::from_le_bytes(out.get(lh + 28..lh + 30)?.try_into().ok()?) as usize;
            if out.get(lh + 30..lh + 30 + name_len)? == name.as_bytes() {
                return Some(lh + 30 + name_len + extra_len);
            }
            at = lh + 4;
        }
    }

    #[test]
    fn an_aligned_entry_starts_on_its_boundary() {
        let mut w = ZipWriter::new();
        w.add("res/values.xml", b"<x/>").expect("add");
        w.add_aligned("lib/arm64-v8a/libx.so", &[7u8; 100], 4096).expect("aligned add");
        let out = w.finish().expect("finish");
        let at = data_offset(&out, "lib/arm64-v8a/libx.so").expect("the entry is in the archive");
        assert_eq!(at % 4096, 0, "the shared object starts at {at}");
        let mut a = Archive::open(&out, LIMITS).expect("our own reader opens it");
        let bytes = a.read_by_name("lib/arm64-v8a/libx.so").expect("read").expect("present");
        assert_eq!(bytes, vec![7u8; 100]);
    }

    #[test]
    fn an_entry_already_on_the_boundary_takes_no_padding() {
        let mut w = ZipWriter::new();
        w.add_aligned("a.so", b"abc", 1).expect("add");
        let out = w.finish().expect("finish");
        let at = data_offset(&out, "a.so").expect("present");
        assert_eq!(at, 30 + 4, "no extra field was written");
    }

    #[test]
    fn a_block_lands_between_the_entries_and_the_directory() {
        let mut w = ZipWriter::new();
        w.add("a.txt", b"hello").expect("add");
        let block = b"APK Sig Block 42";
        let out = w.finish_with(block).expect("finish");
        let block_at = find(&out, block).expect("the block is there");
        let dir_at = find(&out, b"PK\x01\x02").expect("the directory is there");
        assert_eq!(block_at + block.len(), dir_at, "the block sits right before the directory");
        let mut a = Archive::open(&out, LIMITS).expect("opens");
        assert_eq!(a.read_by_name("a.txt").expect("read").expect("present"), b"hello".to_vec());
    }

    #[test]
    fn an_alignment_that_is_not_a_power_of_two_is_refused() {
        let mut w = ZipWriter::new();
        assert!(matches!(w.add_aligned("a.so", b"x", 3), Err(Error::BadAlignment(3))));
        assert!(matches!(w.add_aligned("a.so", b"x", 0), Err(Error::BadAlignment(0))));
        assert!(w.add_aligned("a.so", b"x", 4096).is_ok());
    }
}
