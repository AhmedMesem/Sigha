








use crate::formats::crc::crc32;
use crate::formats::deflate;

pub const MAX_ENTRIES: usize = 20_000;

pub const MAX_BYTES: u64 = u32::MAX as u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    TooManyEntries(usize),
    TooLarge(u64),
    BadName,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::TooManyEntries(n) => write!(f, "a zip cannot hold more than {n} entries"),
            Error::TooLarge(n) => write!(f, "a zip entry or archive of {n} bytes needs ZIP64, which is not written"),
            Error::BadName => write!(f, "a zip entry needs a name with forward slashes and no leading slash"),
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
        self.out.extend_from_slice(&0u16.to_le_bytes());
        self.out.extend_from_slice(name_bytes);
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

    
    pub fn finish(mut self) -> Result<Vec<u8>, Error> {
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
