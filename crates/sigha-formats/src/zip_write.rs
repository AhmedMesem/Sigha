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
