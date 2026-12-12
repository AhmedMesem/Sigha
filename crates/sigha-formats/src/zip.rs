use std::borrow::Cow;
use std::collections::HashMap;

use crate::crc::crc32;
use crate::inflate::{InflateError, inflate};

const EOCD: &[u8; 4] = b"PK\x05\x06";
const EOCD64_LOCATOR: &[u8; 4] = b"PK\x06\x07";
const EOCD64: &[u8; 4] = b"PK\x06\x06";
const CENTRAL: &[u8; 4] = b"PK\x01\x02";
const LOCAL: &[u8; 4] = b"PK\x03\x04";
const CENTRAL_MIN: u64 = 46;

const MAX_END_RECORDS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_entries: u64,
    pub max_entry_bytes: u64,
    pub max_total_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    NotZip(&'static str),
    TooManyEntries { declared: u64, limit: u64 },
    TooManyEndRecords(usize),
    EntryTooLarge { name: String, limit: u64 },
    
    AmbiguousName { name: String },
    BudgetSpent { name: String, limit: u64 },
    Entry { name: String, msg: String },
}

impl Error {
    pub fn is_limit(&self) -> bool {
        matches!(self, Error::TooManyEntries { .. } | Error::TooManyEndRecords(_) | Error::EntryTooLarge { .. } | Error::BudgetSpent { .. })
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotZip(m) => write!(f, "not a ZIP archive: {m}"),
            Error::TooManyEntries { declared, limit } => write!(f, "the archive declares {declared} entries, more than {limit}"),
            Error::TooManyEndRecords(n) => write!(f, "more than {n} end of central directory records"),
            Error::EntryTooLarge { name, limit } => write!(f, "{name} is larger than {limit} bytes"),
            Error::AmbiguousName { name } => write!(f, "more than one entry could be {name}"),
            Error::BudgetSpent { name, limit } => write!(f, "{name} does not fit in what is left of the {limit} bytes the archive may expand to"),
            Error::Entry { name, msg } => write!(f, "{name}: {msg}"),
        }
    }
}

impl std::error::Error for Error {}

/// `n` bytes at an absolute offset, or None when the end does not fit in a usize or in the
/// slice. The checked form of `b.get(at..at + n)`, which panics on overflow in a debug build.
fn slice_at(b: &[u8], at: usize, n: usize) -> Option<&[u8]> {
    b.get(at..at.checked_add(n)?)
}

use sigha_base::buf::{le16_at as u16_at, le32_at as u32_at, le64_at as u64_at};
use sigha_base::size::Size32;

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    method: u16,
    flags: u16,
    crc: u32,
    compressed: u64,
    size: u64,
    local_offset: u64,
}

impl Entry {
    
    pub fn declared_size(&self) -> u64 {
        self.size
    }
    pub fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
}

struct Records {
    count: u64,
    dir_size: u64,
    dir_offset: u64,
}

fn find_records(bytes: &[u8], max_entries: u64) -> Result<Records, Error> {
    let mut end = bytes.len();
    let mut seen = 0;
    while let Some(at) = bytes.get(..end).and_then(|b| b.windows(4).rposition(|w| w == EOCD)) {
        end = at;
        seen += 1;
        if seen > MAX_END_RECORDS {
            return Err(Error::TooManyEndRecords(MAX_END_RECORDS));
        }
        let Some(comment) = u16_at(bytes, at + 20) else { continue };
        if at + 22 + usize::from(comment) > bytes.len() {
            continue;
        }
        let (Some(total), Some(size), Some(offset)) = (u16_at(bytes, at + 10), u32_at(bytes, at + 12), u32_at(bytes, at + 16)) else { continue };
        let zip64 = total == u16::MAX || size == u32::MAX || offset == u32::MAX;
        if zip64 {
            let Some(locator) = at.checked_sub(20) else { continue };
            if slice_at(bytes, locator, 4) != Some(EOCD64_LOCATOR.as_slice()) {
                continue;
            }
            let Some(rec) = u64_at(bytes, locator + 8).and_then(|o| usize::try_from(o).ok()) else { continue };
            if slice_at(bytes, rec, 4) != Some(EOCD64.as_slice()) {
                continue;
            }
            let (Some(a), Some(b), Some(s), Some(o)) = (u64_at(bytes, rec + 24), u64_at(bytes, rec + 32), u64_at(bytes, rec + 40), u64_at(bytes, rec + 48))
            else {
                continue;
            };
            let count = a.max(b);
            if count > max_entries {
                return Err(Error::TooManyEntries { declared: count, limit: max_entries });
            }
            return Ok(Records { count, dir_size: s, dir_offset: o });
        }
        let count = u64::from(total);
        if count > max_entries {
            return Err(Error::TooManyEntries { declared: count, limit: max_entries });
        }
        return Ok(Records { count, dir_size: u64::from(size), dir_offset: u64::from(offset) });
    }
    Err(Error::NotZip("no end of central directory record"))
}

pub struct Archive<'a> {
    bytes: Cow<'a, [u8]>,
    entries: Vec<Entry>,
    by_exact: HashMap<String, Vec<usize>>,
    by_lower: HashMap<String, Vec<usize>>,
    duplicates: bool,
    limits: Limits,
    used: u64,
    strict: bool,
    warnings: Vec<String>,
}

impl<'a> Archive<'a> {
    pub fn open(bytes: &'a [u8], limits: Limits) -> Result<Archive<'a>, Error> {
        Archive::open_cow(Cow::Borrowed(bytes), limits)
    }

    pub fn open_owned(bytes: Vec<u8>, limits: Limits) -> Result<Archive<'static>, Error> {
        Archive::open_cow(Cow::Owned(bytes), limits)
    }

    fn open_cow(bytes: Cow<'a, [u8]>, limits: Limits) -> Result<Archive<'a>, Error> {
        let rec = find_records(&bytes, limits.max_entries)?;
        
        if rec.count.saturating_mul(CENTRAL_MIN) > rec.dir_size {
            return Err(Error::NotZip("entry count does not fit the central directory"));
        }
        let dir_start = usize::try_from(rec.dir_offset).map_err(|_| Error::NotZip("directory offset"))?;
        let dir_end = dir_start.checked_add(usize::try_from(rec.dir_size).map_err(|_| Error::NotZip("directory size"))?).ok_or(Error::NotZip("directory size"))?;
        let dir = bytes.get(dir_start..dir_end).ok_or(Error::NotZip("central directory is outside the file"))?;
        let mut entries = Vec::with_capacity(usize::try_from(rec.count).unwrap_or(0));
        let mut by_exact: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_lower: HashMap<String, Vec<usize>> = HashMap::new();
        let mut duplicates = false;
        let mut p = 0usize;
        for _ in 0..rec.count {
            if slice_at(dir, p, 4) != Some(CENTRAL.as_slice()) {
                return Err(Error::NotZip("bad central directory header"));
            }
            let field = |o: usize| (u16_at(dir, p + o), u32_at(dir, p + o));
            let flags = field(8).0.ok_or(Error::NotZip("short header"))?;
            let method = field(10).0.ok_or(Error::NotZip("short header"))?;
            let crc = field(16).1.ok_or(Error::NotZip("short header"))?;
            let mut compressed = u64::from(field(20).1.ok_or(Error::NotZip("short header"))?);
            let mut size = u64::from(field(24).1.ok_or(Error::NotZip("short header"))?);
            let nlen = usize::from(field(28).0.ok_or(Error::NotZip("short header"))?);
            let elen = usize::from(field(30).0.ok_or(Error::NotZip("short header"))?);
            let clen = usize::from(field(32).0.ok_or(Error::NotZip("short header"))?);
            let mut local_offset = u64::from(field(42).1.ok_or(Error::NotZip("short header"))?);
            let name_bytes = slice_at(dir, p + 46, nlen).ok_or(Error::NotZip("name past the directory"))?;
            let extra = slice_at(dir, p + 46 + nlen, elen).ok_or(Error::NotZip("extra past the directory"))?;
            apply_zip64(extra, &mut size, &mut compressed, &mut local_offset);
            let name = String::from_utf8_lossy(name_bytes).replace('\\', "/");
            let index = entries.len();
            let key = name.trim_start_matches('/');
            by_exact.entry(key.to_string()).or_default().push(index);
            let same = by_lower.entry(key.to_ascii_lowercase()).or_default();
            same.push(index);
            duplicates |= same.len() > 1;
            entries.push(Entry { name, method, flags, crc, compressed, size, local_offset });
            p += 46 + nlen + elen + clen;
        }
        Ok(Archive { bytes, entries, by_exact, by_lower, duplicates, limits, used: 0, strict: false, warnings: Vec::new() })
    }

    #[must_use]
    pub fn strict(mut self) -> Self {
        self.strict = true;
        self
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn has_duplicate_names(&self) -> bool {
        self.duplicates
    }

    pub fn find(&self, name: &str) -> Result<Option<usize>, Error> {
        let n = name.replace('\\', "/");
        let n = n.trim_start_matches('/');
        let ambiguous = || Error::AmbiguousName { name: n.to_string() };
        if let Some(v) = self.by_exact.get(n) {
            return match v.as_slice() {
                [one] => Ok(Some(*one)),
                _ => Err(ambiguous()),
            };
        }
        match self.by_lower.get(&n.to_ascii_lowercase()).map(Vec::as_slice) {
            None => Ok(None),
            Some([one]) => Ok(Some(*one)),
            Some(_) => Err(ambiguous()),
        }
    }

    pub fn bytes_used(&self) -> u64 {
        self.used
    }

    pub fn read(&mut self, index: usize) -> Result<Vec<u8>, Error> {
        let e = self.entries.get(index).cloned().ok_or(Error::NotZip("no such entry"))?;
        let bad = |msg: &str| Error::Entry { name: e.name.clone(), msg: msg.to_string() };
        if e.flags & 1 != 0 {
            return Err(bad("encrypted entries are not supported"));
        }
        let entry_limit = self.limits.max_entry_bytes;
        if e.size > entry_limit {
            return Err(Error::EntryTooLarge { name: e.name, limit: entry_limit });
        }
        let left = self.limits.max_total_bytes.saturating_sub(self.used);
        let cap = entry_limit.min(left);
        let cap_usize = usize::try_from(cap).unwrap_or(usize::MAX);
        
        let lo = usize::try_from(e.local_offset).map_err(|_| bad("offset"))?;
        if slice_at(&self.bytes, lo, 4) != Some(LOCAL.as_slice()) {
            return Err(bad("bad local header"));
        }
        let nlen = usize::from(u16_at(&self.bytes, lo + 26).ok_or_else(|| bad("short local header"))?);
        let elen = usize::from(u16_at(&self.bytes, lo + 28).ok_or_else(|| bad("short local header"))?);
        let start = lo + 30 + nlen + elen;
        let csize = usize::try_from(e.compressed).map_err(|_| bad("size"))?;
        let raw = self.bytes.get(start..start.checked_add(csize).ok_or_else(|| bad("size"))?).ok_or_else(|| bad("data is outside the file"))?;
        let out = match e.method {
            0 => {
                if raw.len() > cap_usize {
                    return Err(self.over(&e.name, cap, entry_limit));
                }
                raw.to_vec()
            }
            8 => match inflate(raw, cap_usize) {
                Ok(v) => v,
                Err(InflateError::TooLarge) => return Err(self.over(&e.name, cap, entry_limit)),
                Err(InflateError::Truncated) => return Err(bad("compressed data is cut short")),
                Err(e) => return Err(bad(e.message())),
            },
            m => return Err(bad(&format!("compression method {m} is not supported"))),
        };
        if out.len() as u64 != e.size {
            if self.strict {
                return Err(bad("size does not match the directory"));
            }
            self.warnings.push(crate::warn::Warning::SizeMismatch { name: e.name.clone() }.text());
        }
        if crc32(&out) != e.crc {
            if self.strict {
                return Err(bad("checksum does not match"));
            }
            self.warnings.push(crate::warn::Warning::ChecksumMismatch { name: e.name.clone() }.text());
        }
        self.used = self.used.saturating_add(out.len() as u64);
        Ok(out)
    }

    fn over(&self, name: &str, cap: u64, entry_limit: u64) -> Error {
        if cap < entry_limit {
            Error::BudgetSpent { name: name.to_string(), limit: self.limits.max_total_bytes }
        } else {
            Error::EntryTooLarge { name: name.to_string(), limit: entry_limit }
        }
    }

    pub fn read_by_name(&mut self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        match self.find(name)? {
            Some(i) => self.read(i).map(Some),
            None => Ok(None),
        }
    }
}

fn apply_zip64(mut extra: &[u8], size: &mut u64, compressed: &mut u64, offset: &mut u64) {
    while extra.len() >= 4 {
        let (Some(id), Some(len)) = (u16_at(extra, 0), u16_at(extra, 2)) else { return };
        let Some(data) = extra.get(4..4 + usize::from(len)) else { return };
        if id == 1 {
            let mut at = 0;
            let mut next = |slot: &mut u64, sentinel: bool| {
                if sentinel {
                    if let Some(v) = u64_at(data, at) {
                        *slot = v;
                    }
                    at += 8;
                }
            };
            next(size, *size == u64::from(u32::MAX));
            next(compressed, *compressed == u64::from(u32::MAX));
            next(offset, *offset == u64::from(u32::MAX));
            return;
        }
        extra = extra.get(4 + usize::from(len)..).unwrap_or_default();
    }
}

#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    flags: u16,
    method: u16,
    crc: u32,
    compressed: u64,
    size: u64,
    local: usize,
    record: Vec<u8>,
}

fn eocd_at(bytes: &[u8]) -> Option<usize> {
    let last = bytes.len().checked_sub(22)?;
    (0..=last).rev().find(|i| bytes.get(*i..*i + 4) == Some(EOCD.as_slice()))
}

pub fn read_directory(bytes: &[u8]) -> Result<Vec<Part>, String> {
    let limits = crate::compat::LIMITS;
    let eocd = eocd_at(bytes).ok_or("not a ZIP archive: no end-of-central-directory record")?;
    let count = u64::from(u16_at(bytes, eocd + 10).ok_or("the end-of-central-directory record is cut short")?);
    let cd_size = u64::from(u32_at(bytes, eocd + 12).ok_or("the end-of-central-directory record is cut short")?);
    let cd_at = u64::from(u32_at(bytes, eocd + 16).ok_or("the end-of-central-directory record is cut short")?);
    if cd_at == u64::from(u32::MAX) || cd_size == u64::from(u32::MAX) || count == u64::from(u16::MAX) {
        return Err("the archive is ZIP64, which this editor does not write".to_string());
    }
    if count > limits.max_entries {
        return Err(format!("the archive declares {count} entries, more than {}", limits.max_entries));
    }
    let mut entries = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    let mut at = usize::try_from(cd_at).map_err(|_| "the directory offset does not fit".to_string())?;
    let mut total = 0u64;
    for _ in 0..count {
        if slice_at(bytes, at, 4) != Some(CENTRAL.as_slice()) {
            return Err("the central directory is damaged".to_string());
        }
        let flags = u16_at(bytes, at + 8).ok_or("the central directory is damaged")?;
        let method = u16_at(bytes, at + 10).ok_or("the central directory is damaged")?;
        let crc = u32_at(bytes, at + 16).ok_or("the central directory is damaged")?;
        let compressed = u64::from(u32_at(bytes, at + 20).ok_or("the central directory is damaged")?);
        let size = u64::from(u32_at(bytes, at + 24).ok_or("the central directory is damaged")?);
        let name_len = usize::from(u16_at(bytes, at + 28).ok_or("the central directory is damaged")?);
        let extra_len = usize::from(u16_at(bytes, at + 30).ok_or("the central directory is damaged")?);
        let comment_len = usize::from(u16_at(bytes, at + 32).ok_or("the central directory is damaged")?);
        let local = usize::try_from(u32_at(bytes, at + 42).ok_or("the central directory is damaged")?)
            .map_err(|_| "a part offset does not fit".to_string())?;
        if size > limits.max_entry_bytes || compressed > limits.max_entry_bytes {
            return Err(format!("an entry declares {size} bytes, more than {}", limits.max_entry_bytes));
        }
        total = total.saturating_add(size);
        if total > limits.max_total_bytes {
            return Err(format!("the archive expands past {} bytes", limits.max_total_bytes));
        }
        let name = slice_at(bytes, at + 46, name_len)
            .map(|b| String::from_utf8_lossy(b).replace('\\', "/"))
            .ok_or("the central directory is damaged")?;
        let record_len = 46 + name_len + extra_len + comment_len;
        let record = slice_at(bytes, at, record_len).ok_or("the central directory is damaged")?.to_vec();
        entries.push(Part { name, flags, method, crc, compressed, size, local, record });
        at += record_len;
    }
    Ok(entries)
}

pub fn replace_part(bytes: &[u8], entries: &[Part], replace: usize, content: &[u8]) -> Result<Vec<u8>, String> {
    let eocd = eocd_at(bytes).ok_or("not a ZIP archive: no end-of-central-directory record")?;
    let cd_at = usize::try_from(u32_at(bytes, eocd + 16).ok_or("the end-of-central-directory record is cut short")?)
        .map_err(|_| "the directory offset does not fit".to_string())?;
    let mut starts: Vec<usize> = entries.iter().map(|e| e.local).collect();
    starts.sort_unstable();
    let end_of = |local: usize| -> usize { starts.iter().copied().find(|s| *s > local).unwrap_or(cd_at) };

    let mut out: Vec<u8> = Vec::with_capacity(bytes.len() + content.len());
    let mut placed: Vec<(usize, usize, u16, u16, u32, u64, u64)> = Vec::with_capacity(entries.len());
    for (i, entry) in entries.iter().enumerate() {
        let offset = out.len();
        if i == replace {
            let mut scratch = sigha_compress::deflate::Scratch::new();
            
            let compressed = sigha_compress::deflate::enc::deflate_with(content, &mut scratch);
            let crc = crc32(content);
            let lh = entry.local;
            // defensive: `lh` is a u32 widened to usize, so these sums can only overflow on a
            // 32-bit target; checking the fixed part once keeps every later `lh + k` in range
            if slice_at(bytes, lh, 30).is_none() {
                return Err("a local header is damaged".to_string());
            }
            let name_len = usize::from(u16_at(bytes, lh + 26).ok_or("a local header is damaged")?);
            let extra_len = usize::from(u16_at(bytes, lh + 28).ok_or("a local header is damaged")?);
            let name = slice_at(bytes, lh + 30, name_len).ok_or("a local header is damaged")?;
            let extra = bytes
                .get(lh + 30 + name_len..lh + 30 + name_len + extra_len)
                .ok_or("a local header is damaged")?;
            let time_date = bytes.get(lh + 10..lh + 14).ok_or("a local header is damaged")?;
            
            let flags = entry.flags & !0x0008;
            out.extend_from_slice(LOCAL);
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&flags.to_le_bytes());
            out.extend_from_slice(&8u16.to_le_bytes());
            out.extend_from_slice(time_date);
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&Size32::try_from(compressed.len())?.to_le_bytes());
            out.extend_from_slice(&Size32::try_from(content.len())?.to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&(extra.len() as u16).to_le_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(extra);
            out.extend_from_slice(&compressed);
            placed.push((i, offset, flags, 8, crc, compressed.len() as u64, content.len() as u64));
        } else {
            let section = bytes.get(entry.local..end_of(entry.local)).ok_or("a part runs past the end of the archive")?;
            out.extend_from_slice(section);
            placed.push((i, offset, entry.flags, entry.method, entry.crc, entry.compressed, entry.size));
        }
    }

    let cd_start = out.len();
    for (i, offset, flags, method, crc, compressed, size) in &placed {
        let source = entries.get(*i).ok_or("the directory changed while writing")?;
        let mut record = source.record.clone();
        
        record.get_mut(8..10).ok_or("a directory record is damaged")?.copy_from_slice(&flags.to_le_bytes());
        record.get_mut(10..12).ok_or("a directory record is damaged")?.copy_from_slice(&method.to_le_bytes());
        record.get_mut(16..20).ok_or("a directory record is damaged")?.copy_from_slice(&crc.to_le_bytes());
        record.get_mut(20..24).ok_or("a directory record is damaged")?.copy_from_slice(&Size32::try_from(*compressed)?.to_le_bytes());
        record.get_mut(24..28).ok_or("a directory record is damaged")?.copy_from_slice(&Size32::try_from(*size)?.to_le_bytes());
        record.get_mut(42..46).ok_or("a directory record is damaged")?.copy_from_slice(&Size32::try_from(*offset)?.to_le_bytes());
        out.extend_from_slice(&record);
    }
    let cd_size = out.len() - cd_start;
    let comment_len = usize::from(u16_at(bytes, eocd + 20).ok_or("the end-of-central-directory record is cut short")?);
    let comment = slice_at(bytes, eocd + 22, comment_len).ok_or("the archive comment is cut short")?;
    out.extend_from_slice(EOCD);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(placed.len() as u16).to_le_bytes());
    out.extend_from_slice(&(placed.len() as u16).to_le_bytes());
    out.extend_from_slice(&Size32::try_from(cd_size)?.to_le_bytes());
    out.extend_from_slice(&Size32::try_from(cd_start)?.to_le_bytes());
    out.extend_from_slice(&(comment.len() as u16).to_le_bytes());
    out.extend_from_slice(comment);
    Ok(out)
}
