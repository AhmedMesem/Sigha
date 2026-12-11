use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub use crate::base::refusal::RepairKind;

pub struct Repaired {
    pub what: RepairKind,
    
    pub path: PathBuf,
    
    pub sentence: String,
}

/// Repair a damaged file into `dest`, when this build knows a way to.
///
/// A repair that rebuilds a table appends it: the copy still carries the table
/// the damaged file had, and that table describes bytes that are no longer where
/// it says they are. The rebuilt table is the last one in the file, so anything
/// reading a repaired file has to take the last table and the last /Size. The
/// first table is the stale one, and reading it gives a confident wrong answer
/// rather than an error.
/// Why a repair this build knows how to do did not happen.
#[derive(Clone, Debug, PartialEq)]
pub enum Miss {
    /// Nothing in this file needs repairing, or this build has no way to repair
    /// it, so the refusal the conversion already gave stands unchanged.
    NotNeeded,
    /// The repair built a copy and could not place it in the folder it was
    /// asked to write into. The run stopped because of the folder and not the
    /// file, and the sentence a person reads has to say so: a message that
    /// blames the file sends them looking for another tool when the file has
    /// already been repaired and only needs somewhere to be written.
    NotWritten { what: RepairKind, folder: PathBuf, reason: String },
}

/// An absence that means this file needs no repair, as opposed to a repair that
/// was built and could not be written. Keeping the two apart is what lets the
/// sentence a person reads name the folder instead of the file.
trait Needed<T> {
    fn needed(self) -> Result<T, Miss>;
}

impl<T> Needed<T> for Option<T> {
    fn needed(self) -> Result<T, Miss> {
        self.ok_or(Miss::NotNeeded)
    }
}

pub fn attempt(kind: &str, path: &Path, dest: &Path) -> Result<Repaired, Miss> {
    match kind {
        "pdf" => repair_pdf(path, dest),
        // A file whose first repair refuses because it needs none is still worth
        // the second: a JPEG is not a PNG and says so by refusing, not by
        // failing, and a copy that could not be written must not be retried as
        // the other kind, which would report a second folder it never used.
        "image" => repair_png(path, dest).or_else(|e| match e {
            Miss::NotNeeded => repair_jpeg(path, dest),
            other => Err(other),
        }),
        
        "zip" | "docx" | "xlsx" | "pptx" => repair_zip(path, dest),
        "txt" | "md" | "html" => repair_text(path, dest),
        _ => Err(Miss::NotNeeded),
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", n, if n == 1 { one } else { many })
}

fn target_in(dest: &Path, path: &Path, suffix: &str) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "repaired".to_string());
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let name = if ext.is_empty() {
        format!("{stem}{suffix}")
    } else {
        format!("{stem}{suffix}.{ext}")
    };
    dest.join(name)
}

/// Write the repaired copy under a temporary name first, then bring the final
/// name into existence in one step, so an interruption leaves a temporary nobody
/// has been told about and never a half-written copy under the name a person is
/// about to open.
///
/// Where the filesystem has no links, the final name is created and written in
/// place instead. There the copy does appear at its final name while it is being
/// written, so an interruption can leave it truncated, and the walk over
/// `.repaired`, `.repaired-2` and so on is not race-free.
///
/// A name already holding these exact bytes is this repair's own earlier copy,
/// so it is replaced: repairing the same file twice leaves one copy. A name
/// holding anything else is somebody's file, and the next name is used. Every filesystem this
/// build has met so far has links; the fallback exists so that a rescue on one
/// that does not still happens instead of failing with nothing to show.
///
/// A folder that refuses the copy is not a file that cannot be read, so the
/// failure comes back carrying the operating system's own words. The sentence a
/// person reads has to name the folder and say why it was refused: a refusal
/// whose text blames the file leaves them believing it is unfixable and deleting
/// something that has already been repaired.
fn write_into(dest: &Path, path: &Path, suffix: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    write_into_stopped(dest, path, suffix, bytes, crate::util::Stop::NONE)
}

/// The same write, stopped where the caller says, so that a test can prove what
/// an interrupted repair leaves behind by driving the write this repair uses.
fn write_into_stopped(
    dest: &Path,
    path: &Path,
    suffix: &str,
    bytes: &[u8],
    stop: crate::util::Stop,
) -> Result<PathBuf, String> {
    use std::io::Write;
    crate::util::sweep_once(dest);
    for n in 1..1000u32 {
        let suf = if n == 1 { suffix.to_string() } else { format!("{suffix}-{n}") };
        let target = target_in(dest, path, &suf);
        // A copy that holds these exact bytes is this repair's own earlier copy,
        // so repairing the same file again replaces it instead of leaving a
        // numbered one behind. A copy that holds anything else is not ours, and
        // is never written over: the next name is taken instead.
        if let Ok(existing) = std::fs::read(&target)
            && existing != bytes {
                continue;
            }
        let name = match target.file_name() {
            Some(s) => s.to_string_lossy().into_owned(),
            None => return Err(format!("{} has no file name", target.display())),
        };
        let mut opened = None;
        let mut why = String::new();
        for t in 0..1000u32 {
            let tmp = dest.join(format!(".{name}.sigha-tmp-{}-{}", std::process::id(), t));
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
                Ok(f) => {
                    opened = Some((tmp, f));
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    why = e.to_string();
                    break;
                }
            }
        }
        let (tmp, mut f) = match opened {
            Some(o) => o,
            None if why.is_empty() => {
                return Err(format!("every temporary name in {} is taken", dest.display()));
            }
            None => return Err(why),
        };
        let body = match stop.after {
            Some(k) if k < bytes.len() => &bytes[..k],
            _ => bytes,
        };
        let written = f.write_all(body).and_then(|_| f.sync_all());
        drop(f);
        if stop.exit_before_rename {
            std::process::exit(70);
        }
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        match std::fs::hard_link(&tmp, &target) {
            Ok(()) => {
                let _ = std::fs::remove_file(&tmp);
                sync_dir(dest);
                return Ok(target);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // The name holds a copy this repair wrote before, byte for byte,
                // so it is replaced in one step instead of being numbered.
                let same = std::fs::read(&target).map(|old| old == body).unwrap_or(false);
                if same && std::fs::rename(&tmp, &target).is_ok() {
                    sync_dir(dest);
                    return Ok(target);
                }
                let _ = std::fs::remove_file(&tmp);
                continue;
            }
            Err(_) => {
                let _ = std::fs::remove_file(&tmp);
                match std::fs::OpenOptions::new().write(true).create_new(true).open(&target) {
                    Ok(mut g) => {
                        let placed = g.write_all(body).and_then(|_| g.sync_all());
                        drop(g);
                        if let Err(e) = placed {
                            let _ = std::fs::remove_file(&target);
                            return Err(e.to_string());
                        }
                        sync_dir(dest);
                        return Ok(target);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.to_string()),
                }
            }
        }
    }
    Err(format!("every name this copy could take in {} is taken", dest.display()))
}

fn sync_dir(dir: &Path) {
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
}

fn repair_pdf(path: &Path, dest: &Path) -> Result<Repaired, Miss> {
    let bytes = std::fs::read(path).map_err(|_| Miss::NotNeeded)?;
    if !bytes.starts_with(b"%PDF-") {
        return Err(Miss::NotNeeded);
    }
    let mut offsets: BTreeMap<u32, usize> = BTreeMap::new();
    let mut i = 0usize;
    while let Some(pos) = find(&bytes[i..], b"obj") {
        let at = i + pos;
        
        if let Some((num, r#gen, start)) = header_before(&bytes, at)
            && r#gen < 65536 {
                offsets.entry(num).or_insert(start);
            }
        i = at + 3;
    }
    if offsets.is_empty() {
        return Err(Miss::NotNeeded);
    }
    let root = find_root(&bytes, &offsets).needed()?;

    let mut out = bytes.clone();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    let xref_at = out.len();
    out.extend_from_slice(b"xref\n");
    // One entry per object number below /Size, in number order, because that is
    // how a reader indexes the table: the entry at n describes object n. A
    // number the file does not carry is written free rather than skipped, which
    // would move every entry after it onto the wrong object. The padding is
    // bounded because a stray run of digits in a damaged file can name an object
    // near the top of the range, and padding up to there is gigabytes of table
    // for a document that holds a handful of objects: a file shaped like that is
    // refused rather than half-repaired.
    const MAX_FREE_ENTRIES: u64 = 1 << 16;
    let highest = u64::from(offsets.keys().next_back().copied().unwrap_or(0));
    let size = highest + 1;
    if size - offsets.len() as u64 > MAX_FREE_ENTRIES {
        return Err(Miss::NotNeeded);
    }
    out.extend_from_slice(format!("0 {}\n", size).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    let mut recovered = 0usize;
    for num in 1..size {
        match offsets.get(&(num as u32)) {
            Some(off) => {
                out.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
                recovered += 1;
            }
            None => out.extend_from_slice(b"0000000000 00001 f \n"),
        }
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root {} 0 R >>\nstartxref\n{}\n%%EOF\n",
            size, root, xref_at
        )
        .as_bytes(),
    );

    let target = write_into(dest, path, ".repaired", &out).map_err(|reason| Miss::NotWritten {
        what: RepairKind::Xref { objects: recovered },
        folder: dest.to_path_buf(),
        reason,
    })?;
    Ok(Repaired {
        what: RepairKind::Xref { objects: recovered },
        path: target,
        sentence: format!("rebuilt xref, {} recovered", count(recovered, "object", "objects")),
    })
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn header_before(bytes: &[u8], at: usize) -> Option<(u32, u32, usize)> {
    let start = at.saturating_sub(40);
    let window = &bytes[start..at];
    let text = String::from_utf8_lossy(window);
    let mut nums: Vec<(usize, String)> = Vec::new();
    let mut cur = String::new();
    let mut cur_at = 0usize;
    for (i, c) in text.char_indices() {
        if c.is_ascii_digit() {
            if cur.is_empty() {
                cur_at = i;
            }
            cur.push(c);
        } else if !cur.is_empty() {
            nums.push((cur_at, std::mem::take(&mut cur)));
        }
    }
    if !cur.is_empty() {
        nums.push((cur_at, cur));
    }
    
    if nums.len() < 2 {
        return None;
    }
    let (gen_at, r#gen) = nums.last()?.clone();
    let (num_at, num) = nums.get(nums.len() - 2)?.clone();
    let tail = &text[gen_at + r#gen.len()..];
    if !tail.trim().is_empty() {
        return None;
    }
    Some((num.parse().ok()?, r#gen.parse().ok()?, start + num_at))
}

fn find_root(bytes: &[u8], offsets: &BTreeMap<u32, usize>) -> Option<u32> {
    let text = String::from_utf8_lossy(bytes);
    if let Some(pos) = text.rfind("/Root") {
        let after = &text[pos + 5..];
        let num: String = after
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if let Ok(n) = num.parse::<u32>()
            && offsets.contains_key(&n) {
                return Some(n);
            }
    }
    for (num, off) in offsets {
        let end = bytes.len().min(off + 4096);
        let body = String::from_utf8_lossy(&bytes[*off..end]);
        if body.contains("/Type /Catalog") || body.contains("/Type/Catalog") {
            return Some(*num);
        }
    }
    None
}

fn repair_png(path: &Path, dest: &Path) -> Result<Repaired, Miss> {
    let bytes = std::fs::read(path).map_err(|_| Miss::NotNeeded)?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(Miss::NotNeeded);
    }
    let mut out = bytes[..8].to_vec();
    let mut i = 8usize;
    let mut fixed = 0usize;
    let mut dropped = 0usize;
    let mut saw_idat = false;
    while i + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
        let end = i + 12 + len;
        if end > bytes.len() {
            break; 
        }
        let kind = &bytes[i + 4..i + 8];
        let data = &bytes[i + 8..i + 8 + len];
        let stored = u32::from_be_bytes([
            bytes[i + 8 + len],
            bytes[i + 9 + len],
            bytes[i + 10 + len],
            bytes[i + 11 + len],
        ]);
        let want = crc32(&bytes[i + 4..i + 8 + len]);
        if kind == b"IDAT" {
            saw_idat = true;
        }
        
        let keep = matches!(kind, b"IHDR" | b"PLTE" | b"IDAT" | b"IEND") || kind[0] & 0x20 != 0;
        if keep {
            out.extend_from_slice(&bytes[i..i + 4]);
            out.extend_from_slice(kind);
            out.extend_from_slice(data);
            out.extend_from_slice(&want.to_be_bytes());
            if want != stored {
                fixed += 1;
            }
        } else {
            dropped += 1;
        }
        i = end;
    }
    if !saw_idat || out.len() <= 8 {
        return Err(Miss::NotNeeded);
    }
    
    if out == bytes {
        return Err(Miss::NotNeeded);
    }
    let target = write_into(dest, path, ".repaired", &out).map_err(|reason| Miss::NotWritten {
        what: RepairKind::PngCrc { fixed, dropped },
        folder: dest.to_path_buf(),
        reason,
    })?;
    let mut sentence = format!("CRC recomputed on {}", count(fixed, "chunk", "chunks"));
    if dropped > 0 {
        sentence.push_str(&format!(", {} dropped", count(dropped, "unreadable chunk", "unreadable chunks")));
    }
    Ok(Repaired { what: RepairKind::PngCrc { fixed, dropped }, path: target, sentence })
}

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (n, slot) in table.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *slot = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for b in data {
        crc = table[((crc ^ *b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

fn repair_jpeg(path: &Path, dest: &Path) -> Result<Repaired, Miss> {
    let bytes = std::fs::read(path).map_err(|_| Miss::NotNeeded)?;
    if !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Err(Miss::NotNeeded);
    }
    if bytes.len() >= 2 && bytes[bytes.len() - 2..] == [0xFF, 0xD9] {
        return Err(Miss::NotNeeded); 
    }
    let mut out = bytes.clone();
    out.extend_from_slice(&[0xFF, 0xD9]);
    let target = write_into(dest, path, ".repaired", &out).map_err(|reason| Miss::NotWritten {
        what: RepairKind::JpegTail,
        folder: dest.to_path_buf(),
        reason,
    })?;
    Ok(Repaired {
        what: RepairKind::JpegTail,
        path: target,
        sentence: "closed a truncated tail with an end-of-image marker (2 bytes added)".to_string(),
    })
}

const CP1256: [char; 128] = ['\u{20AC}', '\u{067E}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0679}', '\u{2039}', '\u{0152}', '\u{0686}', '\u{0698}', '\u{0688}', '\u{06AF}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{06A9}', '\u{2122}', '\u{0691}', '\u{203A}', '\u{0153}', '\u{200C}', '\u{200D}', '\u{06BA}', '\u{00A0}', '\u{060C}', '\u{00A2}', '\u{00A3}', '\u{00A4}', '\u{00A5}', '\u{00A6}', '\u{00A7}', '\u{00A8}', '\u{00A9}', '\u{06BE}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{00AF}', '\u{00B0}', '\u{00B1}', '\u{00B2}', '\u{00B3}', '\u{00B4}', '\u{00B5}', '\u{00B6}', '\u{00B7}', '\u{00B8}', '\u{00B9}', '\u{061B}', '\u{00BB}', '\u{00BC}', '\u{00BD}', '\u{00BE}', '\u{061F}', '\u{06C1}', '\u{0621}', '\u{0622}', '\u{0623}', '\u{0624}', '\u{0625}', '\u{0626}', '\u{0627}', '\u{0628}', '\u{0629}', '\u{062A}', '\u{062B}', '\u{062C}', '\u{062D}', '\u{062E}', '\u{062F}', '\u{0630}', '\u{0631}', '\u{0632}', '\u{0633}', '\u{0634}', '\u{0635}', '\u{0636}', '\u{00D7}', '\u{0637}', '\u{0638}', '\u{0639}', '\u{063A}', '\u{0640}', '\u{0641}', '\u{0642}', '\u{0643}', '\u{00E0}', '\u{0644}', '\u{00E2}', '\u{0645}', '\u{0646}', '\u{0647}', '\u{0648}', '\u{00E7}', '\u{00E8}', '\u{00E9}', '\u{00EA}', '\u{00EB}', '\u{0649}', '\u{064A}', '\u{00EE}', '\u{00EF}', '\u{064B}', '\u{064C}', '\u{064D}', '\u{064E}', '\u{00F4}', '\u{064F}', '\u{0650}', '\u{00F7}', '\u{0651}', '\u{00F9}', '\u{0652}', '\u{00FB}', '\u{00FC}', '\u{200E}', '\u{200F}', '\u{06D2}'];

fn repair_text(path: &Path, dest: &Path) -> Result<Repaired, Miss> {
    let bytes = std::fs::read(path).map_err(|_| Miss::NotNeeded)?;
    if std::str::from_utf8(&bytes).is_ok() {
        return Err(Miss::NotNeeded);
    }
    let (text, what, sentence) = decode_text(&bytes).needed()?;
    let target = write_into(dest, path, ".repaired", text.as_bytes()).map_err(|reason| Miss::NotWritten {
        what,
        folder: dest.to_path_buf(),
        reason,
    })?;
    Ok(Repaired { what, path: target, sentence })
}

pub fn text_of_bytes(bytes: &[u8]) -> Option<String> {
    match std::str::from_utf8(bytes) {
        Ok(t) => Some(t.strip_prefix('\u{FEFF}').unwrap_or(t).to_string()),
        Err(_) => decode_text(bytes).map(|(t, _, _)| t),
    }
}

pub(crate) fn decode_text(bytes: &[u8]) -> Option<(String, RepairKind, String)> {
    
    if bytes.len() >= 2 && (bytes[..2] == [0xFF, 0xFE] || bytes[..2] == [0xFE, 0xFF]) && bytes.len().is_multiple_of(2) {
        let le = bytes[0] == 0xFF;
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>().0.iter()
            .map(|p| if le { u16::from_le_bytes([p[0], p[1]]) } else { u16::from_be_bytes([p[0], p[1]]) })
            .collect();
        if let Ok(t) = String::from_utf16(&units)
            && !t.is_empty() && !t.contains('\u{FFFD}') {
                let n = t.chars().count();
                return Some((t, RepairKind::Utf16 { chars: n }, format!("read as UTF-16 ({} read)", count(n, "character", "characters"))));
            }
    }
    
    let high: Vec<u8> = bytes.iter().copied().filter(|b| *b >= 0x80).collect();
    if !high.is_empty() {
        let letters = high
            .iter()
            .filter(|b| ('\u{0621}'..='\u{064A}').contains(&CP1256[(**b - 0x80) as usize]))
            .count();
        if high.len() >= 4 && letters * 10 >= high.len() * 9 {
            let t: String = bytes.iter().map(|&b| if b < 0x80 { b as char } else { CP1256[(b - 0x80) as usize] }).collect();

            let n = t.chars().count();
            return Some((
                t,
                RepairKind::Cp1256 { chars: n },
                format!("read as Windows-1256 Arabic, assumed ({} decoded)", count(n, "character", "characters")),
            ));
        }
    }
    
    let text = String::from_utf8_lossy(bytes).to_string();
    let bad = text.matches('\u{FFFD}').count();
    let total = text.chars().count();
    if bad > 0 && (bad <= 3 || bad * 50 <= total) && bad * 2 < total {
        return Some((text, RepairKind::Utf8 { replaced: bad }, format!("decoded as UTF-8, {}", count(bad, "replacement character", "replacement characters"))));
    }
    None
}

struct LocalEntry {
    name: Vec<u8>,
    /// The length the local header stated, kept as the u16 it was read as, so the
    /// rebuilt central directory repeats that number instead of measuring the
    /// name again.
    name_len: u16,
    version: u16,
    flags: u16,
    method: u16,
    time: u16,
    date: u16,
    crc: u32,
    compressed: u32,
    uncompressed: u32,
    offset: u32,
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(at)?,
        *b.get(at + 1)?,
        *b.get(at + 2)?,
        *b.get(at + 3)?,
    ]))
}

const LOCAL_SIG: u32 = 0x0403_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const END_SIG: u32 = 0x0605_4b50;

fn has_end_record(bytes: &[u8]) -> bool {
    let mut from = 0usize;
    while let Some(p) = find(&bytes[from..], b"PK\x05\x06") {
        let at = from + p;
        if at + 22 <= bytes.len() {
            let size = u32_at(bytes, at + 12).unwrap_or(u32::MAX) as usize;
            let off = u32_at(bytes, at + 16).unwrap_or(u32::MAX) as usize;
            if off.checked_add(size).is_some_and(|e| e <= at) {
                return true;
            }
        }
        from = at + 4;
    }
    false
}

fn repair_zip(path: &Path, dest: &Path) -> Result<Repaired, Miss> {
    let bytes = std::fs::read(path).map_err(|_| Miss::NotNeeded)?;
    if bytes.len() < 4 || u32_at(&bytes, 0).needed()? != LOCAL_SIG {
        return Err(Miss::NotNeeded);
    }
    
    if has_end_record(&bytes) {
        return Err(Miss::NotNeeded);
    }

    let mut entries: Vec<LocalEntry> = Vec::new();
    let mut at = 0usize;
    while at + 30 <= bytes.len() && u32_at(&bytes, at) == Some(LOCAL_SIG) {
        let flags = u16_at(&bytes, at + 6).needed()?;
        let method = u16_at(&bytes, at + 8).needed()?;
        let name_len = u16_at(&bytes, at + 26).needed()?;
        let extra_len = u16_at(&bytes, at + 28).needed()? as usize;
        let name_at = at + 30;
        let name_end = name_at.checked_add(name_len as usize).needed()?;
        if name_len == 0 || name_end > bytes.len() {
            break;
        }
        
        if flags & 0x0008 != 0 {
            return Err(Miss::NotNeeded);
        }
        let compressed = u32_at(&bytes, at + 18).needed()?;
        let data_end = name_end
            .checked_add(extra_len).needed()?
            .checked_add(compressed as usize).needed()?;
        if data_end > bytes.len() {
            
            break;
        }
        entries.push(LocalEntry {
            name: bytes[name_at..name_end].to_vec(),
            name_len,
            version: u16_at(&bytes, at + 4).needed()?,
            flags,
            method,
            time: u16_at(&bytes, at + 10).needed()?,
            date: u16_at(&bytes, at + 12).needed()?,
            crc: u32_at(&bytes, at + 14).needed()?,
            compressed,
            uncompressed: u32_at(&bytes, at + 22).needed()?,
            offset: at as u32,
        });
        at = data_end;
    }
    if entries.is_empty() || entries.len() > u16::MAX as usize {
        return Err(Miss::NotNeeded);
    }

    let mut out = bytes.clone();
    let cd_at = out.len();
    for e in &entries {
        out.extend_from_slice(&CENTRAL_SIG.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); 
        out.extend_from_slice(&e.version.to_le_bytes());
        out.extend_from_slice(&e.flags.to_le_bytes());
        out.extend_from_slice(&e.method.to_le_bytes());
        out.extend_from_slice(&e.time.to_le_bytes());
        out.extend_from_slice(&e.date.to_le_bytes());
        out.extend_from_slice(&e.crc.to_le_bytes());
        out.extend_from_slice(&e.compressed.to_le_bytes());
        out.extend_from_slice(&e.uncompressed.to_le_bytes());
        out.extend_from_slice(&e.name_len.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); 
        out.extend_from_slice(&0u16.to_le_bytes()); 
        out.extend_from_slice(&0u16.to_le_bytes()); 
        out.extend_from_slice(&0u16.to_le_bytes()); 
        out.extend_from_slice(&0u32.to_le_bytes()); 
        out.extend_from_slice(&e.offset.to_le_bytes());
        out.extend_from_slice(&e.name);
    }
    let cd_size = (out.len() - cd_at) as u32;
    let n = entries.len() as u16;
    out.extend_from_slice(&END_SIG.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); 
    out.extend_from_slice(&0u16.to_le_bytes()); 
    out.extend_from_slice(&n.to_le_bytes()); 
    out.extend_from_slice(&n.to_le_bytes()); 
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&(cd_at as u32).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); 

    let target = write_into(dest, path, ".repaired", &out).map_err(|reason| Miss::NotWritten {
        what: RepairKind::ZipDirectory { entries: entries.len() },
        folder: dest.to_path_buf(),
        reason,
    })?;
    Ok(Repaired {
        what: RepairKind::ZipDirectory { entries: entries.len() },
        path: target,
        sentence: format!("rebuilt central directory, {} recovered", count(entries.len(), "entry", "entries")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guessed_text_is_counted_by_its_own_characters() {
        let arabic = (0x80u8..=0xFF)
            .find(|b| ('\u{0621}'..='\u{064A}').contains(&CP1256[(b - 0x80) as usize]))
            .expect("the table must map some byte to an Arabic letter");
        let mut bytes = vec![b'a'; 960];
        bytes.extend(std::iter::repeat_n(arabic, 40));
        let (text, what, sentence) =
            decode_text(&bytes).expect("a mostly Arabic tail is read as that guess");
        assert_eq!(text.chars().count(), 1000, "one byte decodes to one character here");
        assert_eq!(
            what,
            RepairKind::Cp1256 { chars: 1000 },
            "the count must be the text's characters, not only the bytes that needed guessing"
        );
        assert!(sentence.contains("1000"), "the sentence must carry the same number: {sentence}");
    }

    #[test]
    fn plain_ascii_is_never_guessed() {
        assert!(decode_text(b"plain ascii text with no high bytes").is_none());
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-repair-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The route a person takes: the file is named by the same sniffer the
    /// conversion uses, and the name it returns is what the repair is asked for.
    /// Nothing here calls a repair function by name.
    fn repaired(kind: &str, src: &std::path::Path, dest: &std::path::Path) -> Result<Repaired, Miss> {
        let path = src.to_string_lossy().into_owned();
        let id = crate::sniff::identify(&path).expect("the file is identified");
        let named = id.kind("pdf").expect("the file is named");
        assert_eq!(named, kind, "the sniffer names the file what the repair is asked for");
        attempt(named, src, dest)
    }

    /// Walk the table a repair appended. The entry a reader finds at object
    /// number n has to describe object n, a number the file does not carry has to
    /// be marked free, and the table has to hold one entry for every number below
    /// /Size.
    fn walk_the_rebuilt_table(out: &[u8], free: &[usize]) {
        let text = String::from_utf8_lossy(out).into_owned();
        let at = text.rfind("\nxref\n").expect("the repair appends a table") + 1;
        let mut lines = text[at..].lines();
        assert_eq!(lines.next(), Some("xref"));
        let head: Vec<&str> = lines.next().expect("the subsection header").split(' ').collect();
        let first: usize = head[0].parse().expect("a first object number");
        let count: usize = head[1].parse().expect("a count of entries");
        assert_eq!(first, 0, "the table starts at object 0");
        let entries: Vec<&str> = lines.take(count).collect();
        assert_eq!(entries.len(), count, "the table must hold the count it declares");

        let after = &text[text.rfind("/Size").expect("the trailer") + 5..];
        let size: usize = after
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .expect("a size");
        assert_eq!(count, size, "there is one entry per object number below /Size");

        for (n, line) in entries.iter().enumerate() {
            let field: Vec<&str> = line.split(' ').collect();
            let off: usize = field[0].parse().expect("an offset");
            let in_use = field[2] == "n";
            if free.contains(&n) {
                assert!(!in_use, "object {n} is not in the file, so its entry is free");
                continue;
            }
            assert!(in_use, "object {n} is in the file and must be in use");
            let want = format!("{n} 0 obj");
            assert!(
                text[off..].starts_with(&want),
                "the entry at {n} points at {:?}, not at {want}",
                &text[off..(off + 12).min(text.len())]
            );
        }
    }

    /// The objects a file carries: the number, and the offset of its digits,
    /// which is where the table's entry for it has to point.
    fn objects(bytes: &[u8]) -> Vec<(u32, usize)> {
        let mut found = Vec::new();
        let mut i = 0usize;
        while let Some(p) = find(&bytes[i..], b" 0 obj") {
            let at = i + p;
            let mut start = at;
            while start > 0 && bytes[start - 1].is_ascii_digit() {
                start -= 1;
            }
            if start < at
                && let Ok(n) = std::str::from_utf8(&bytes[start..at]).unwrap_or("").parse::<u32>() {
                    found.push((n, start));
                }
            i = at + 6;
        }
        found
    }

    #[test]
    fn a_gap_in_the_object_numbers_does_not_shift_the_table() {
        let dir = scratch("gap");
        let src = dir.join("gap.pdf");
        // Object numbers 3 and 4 are not in the file, the way a file that lost a
        // chunk of itself reads.
        std::fs::write(
            &src,
            "%PDF-1.4\n\
             1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
             2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n\
             5 0 obj\n<< /Length 0 >>\nstream\n\nendstream\nendobj\n",
        )
        .unwrap();

        let made = repaired("pdf", &src, &dir).expect("a file with object headers is repaired");
        let out = std::fs::read(&made.path).unwrap();
        walk_the_rebuilt_table(&out, &[0, 3, 4]);
    }

    /// A real page, written by this build's own writer and opened by its own
    /// reader, then one whole object cut out of the middle of it the way a file
    /// that lost a chunk of itself reads.
    #[test]
    fn a_real_pdf_with_an_object_cut_out_is_repaired_onto_the_right_objects() {
        let dir = scratch("real");
        let whole = dir.join("whole.pdf");
        let lines = [
            crate::pdf_write::PageLine { x0: 40.0, y0: 40.0, x1: 555.0, y1: 802.0, w: 1.0, rgb: [0, 0, 0] },
            crate::pdf_write::PageLine { x0: 40.0, y0: 802.0, x1: 555.0, y1: 40.0, w: 1.0, rgb: [200, 30, 30] },
        ];
        crate::pdf_write::render_page(&lines, (595.0, 842.0), &whole.to_string_lossy())
            .expect("a page of strokes");
        let whole_s = whole.to_string_lossy().into_owned();
        assert_eq!(
            crate::pdf_read::page_count(&whole_s).expect("this build's reader opens its own page"),
            1,
            "the file the writer made is a PDF this build can read"
        );

        let bytes = std::fs::read(&whole).unwrap();
        let carried = objects(&bytes);
        assert!(carried.len() >= 4, "the writer makes a handful of objects: {carried:?}");
        // Cut an object that is neither the catalog nor the page tree, so what is
        // left is still a file a repair can name a root for.
        let (cut, start) = carried
            .iter()
            .copied()
            .skip(1)
            .find(|(_, at)| {
                let body = String::from_utf8_lossy(&bytes[*at..bytes.len().min(at + 400)]);
                !body.contains("/Type /Catalog") && !body.contains("/Type /Pages")
            })
            .expect("an object that is not the catalog or the page tree");
        let end = find(&bytes[start..], b"endobj").expect("the object's end") + start + 6;
        let mut damaged = bytes[..start].to_vec();
        damaged.extend_from_slice(&bytes[end..]);
        let broken = dir.join("broken.pdf");
        std::fs::write(&broken, &damaged).unwrap();

        let made = repaired("pdf", &broken, &dir).expect("a file with objects left in it is repaired");
        let out = std::fs::read(&made.path).unwrap();
        walk_the_rebuilt_table(&out, &[0, cut as usize]);
    }

    /// A number far above the count is not a file this repair can serve: the
    /// table has to hold one entry per number below /Size, so padding a gap that
    /// wide is gigabytes of writing for a table nobody can use. It is refused
    /// rather than half-repaired, and the highest number there is does not
    /// overflow the count on the way.
    #[test]
    fn a_number_at_the_top_of_the_range_is_refused_not_written_out() {
        let dir = scratch("stray");
        let src = dir.join("stray.pdf");
        std::fs::write(
            &src,
            "%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\n\
             4294967295 0 obj\n<< /Length 0 >>\nstream\n\nendstream\nendobj\n",
        )
        .unwrap();
        assert!(
            repaired("pdf", &src, &dir).is_err(),
            "a table that would be four billion free entries is not a repair"
        );
    }

}

#[cfg(test)]
mod write_tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-repair-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_repaired_copy_replaces_an_identical_one_and_never_a_different_one() {
        let dir = scratch("whole");
        let src = dir.join("book.pdf");
        let bytes = b"repaired bytes";

        let first = write_into(&dir, &src, ".repaired", bytes).expect("the copy must be made");
        assert_eq!(std::fs::read(&first).unwrap(), bytes, "the copy must hold what was written");

        // The same repair again: the same bytes, so the copy replaces itself and
        // the directory does not fill with numbered copies of one file.
        let again = write_into(&dir, &src, ".repaired", bytes).expect("a second copy must be made");
        assert_eq!(again, first, "an identical copy is the one that is replaced");
        assert_eq!(std::fs::read(&again).unwrap(), bytes);

        // Different bytes are not this repair's copy, so they are left alone.
        let other = write_into(&dir, &src, ".repaired", b"something else").expect("a third copy");
        assert_ne!(other, first, "a different copy must not be written over");
        assert!(other.to_string_lossy().contains(".repaired-2"), "{other:?}");
        assert_eq!(
            std::fs::read(&first).unwrap(),
            bytes,
            "the copy that was there still holds what it held"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_interrupted_repair_leaves_nothing_under_the_repaired_name() {
        let dir = scratch("crash");
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "repair::write_tests::a_repair_that_is_stopped_part_way", "--nocapture"])
            .env("SIGHA_WRITE_STOP_AFTER", "4")
            .env("SIGHA_REPAIR_DIR", dir.to_string_lossy().to_string())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(70), "the child must stop the way the hook stops it: {out:?}");
        assert!(
            !dir.join("book.repaired.pdf").exists(),
            "no copy may exist under the name a person is about to open"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The folder, not the file, is what stopped the run, and the two answers
    /// have to be different answers rather than one sentence worded two ways:
    /// what comes back carries the folder and the operating system's own reason,
    /// so the sentence built from it can name the folder. A file with nothing to
    /// repair answers the other way, and the conversion's own refusal stands.
    ///
    /// This is the case the tool got wrong before this test existed. A folder
    /// that refused the copy produced the file's own refusal, unamended, so a
    /// person was told their file could not be read when the file had already
    /// been repaired and the folder had refused it.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_refuses_the_copy_is_reported_as_the_folder() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("refused");
        let src = dir.join("refused.pdf");
        std::fs::write(
            &src,
            "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
             2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n",
        )
        .unwrap();
        let dest = dir.join("locked");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o555)).unwrap();
        let answer = attempt("pdf", &src, &dest);
        // Put the folder back before asserting, so a failing assertion still
        // leaves something the test runner can remove.
        std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755)).unwrap();
        match answer {
            Err(Miss::NotWritten { what, folder, reason }) => {
                assert_eq!(folder, dest, "the folder the copy was refused by");
                assert!(
                    matches!(what, RepairKind::Xref { .. }),
                    "the kind says what was repaired, so the sentence can say the repair worked"
                );
                assert!(
                    reason.to_lowercase().contains("denied"),
                    "the operating system's own words, not ours: {reason}"
                );
            }
            Ok(rep) => panic!("a folder that refuses writes cannot receive a copy, yet {} appeared", rep.path.display()),
            Err(Miss::NotNeeded) => panic!(
                "this file needs repairing, so a folder that refused the copy is not an absence of repair"
            ),
        }
        // The other answer, from the same call: a file with nothing to repair.
        let whole = dir.join("whole.txt");
        std::fs::write(&whole, "plain text, nothing to repair\n").unwrap();
        assert!(
            matches!(attempt("txt", &whole, &dir), Err(Miss::NotNeeded)),
            "a file that needs no repair must not be reported as a copy that could not be written"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_repair_that_is_stopped_part_way() {
        let Ok(dir) = std::env::var("SIGHA_REPAIR_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let src = dir.join("book.pdf");
        let stop = match std::env::var("SIGHA_WRITE_STOP_AFTER").ok().and_then(|v| v.parse::<usize>().ok()) {
            Some(after) => crate::util::Stop::part_way(after),
            None => return,
        };
        let _ = write_into_stopped(&dir, &src, ".repaired", b"repaired bytes", stop);
    }
}
