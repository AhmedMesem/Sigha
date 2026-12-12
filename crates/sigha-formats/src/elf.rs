//! An ELF file, read.
//!
//! A Unix executable, a shared object, or a relocatable object is a header that
//! says which machine and which byte order it is for, a table of segments the
//! loader maps, a table of sections a linker reads, and the tables those point
//! at: the dynamic entries that name the libraries it needs, and the symbols it
//! defines and asks for.
//!
//! Everything here is read from the bytes. A field the file does not carry is
//! reported as absent, never filled in from what a file like this usually has:
//! an object with no dynamic section needs no library, and a table that points
//! outside the file is malformed rather than empty.

use std::fmt;

const MAGIC: [u8; 4] = [0x7f, b'E', b'L', b'F'];

const CLASS_32: u8 = 1;
const CLASS_64: u8 = 2;
const DATA_LSB: u8 = 1;
const DATA_MSB: u8 = 2;

const ET_REL: u16 = 1;
const ET_EXEC: u16 = 2;
const ET_DYN: u16 = 3;
const ET_CORE: u16 = 4;

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_INTERP: u32 = 3;
const PT_NOTE: u32 = 4;
const PT_PHDR: u32 = 6;
const PT_TLS: u32 = 7;
const PT_GNU_STACK: u32 = 0x6474_e551;
const PT_GNU_RELRO: u32 = 0x6474_e552;

const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_RELA: u32 = 4;
const SHT_HASH: u32 = 5;
const SHT_DYNAMIC: u32 = 6;
const SHT_NOTE: u32 = 7;
const SHT_NOBITS: u32 = 8;
const SHT_REL: u32 = 9;
const SHT_DYNSYM: u32 = 11;
const SHT_GNU_HASH: u32 = 0x6fff_fff6;

const SHF_WRITE: u64 = 1;
const SHF_ALLOC: u64 = 2;
const SHF_EXECINSTR: u64 = 4;

const STB_GLOBAL: u8 = 1;
const STB_WEAK: u8 = 2;

const STT_NOTYPE: u8 = 0;
const STT_OBJECT: u8 = 1;
const STT_FUNC: u8 = 2;
const STT_TLS: u8 = 6;

const DT_NULL: i64 = 0;
const DT_NEEDED: i64 = 1;
const DT_STRTAB: i64 = 5;
const DT_STRSZ: i64 = 10;
const DT_SONAME: i64 = 14;
const DT_RPATH: i64 = 15;
const DT_RUNPATH: i64 = 29;

const SHN_UNDEF: u16 = 0;
const SHN_XINDEX: u16 = 0xffff;
const PN_XNUM: u16 = 0xffff;

/// The note type the GNU tools use for a build identifier.
const NT_GNU_BUILD_ID: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElfError {
    /// The bytes are not an ELF file, and this says where that was noticed.
    NotElf(&'static str),
    /// The file ends before a field it declares: what was needed, where, and
    /// how long the file is.
    Truncated { at: usize, need: usize, len: usize },
    /// The bytes are an ELF file and contradict themselves.
    Malformed(String),
}

impl fmt::Display for ElfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ElfError::NotElf(why) => write!(f, "not an ELF file: {why}"),
            ElfError::Truncated { at, need, len } => {
                write!(f, "the file ends early: {need} bytes needed at {at}, the file is {len}")
            }
            ElfError::Malformed(why) => write!(f, "malformed ELF: {why}"),
        }
    }
}

/// One segment: what the loader maps, and with what rights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub kind: u32,
    pub flags: u32,
    /// Where the bytes are in the file.
    pub offset: u64,
    /// Where the loader puts them in memory.
    pub vaddr: u64,
    pub file_size: u64,
    /// How much the segment occupies once loaded, which exceeds the file size
    /// when the rest is zero fill.
    pub mem_size: u64,
    pub align: u64,
}

impl Segment {
    /// Read, write and execute as the loader will apply them, as three marks.
    pub fn permissions(&self) -> String {
        let read = if self.flags & 4 != 0 { 'R' } else { '-' };
        let write = if self.flags & 2 != 0 { 'W' } else { '-' };
        let exec = if self.flags & 1 != 0 { 'X' } else { '-' };
        format!("{read}{write}{exec}")
    }

    /// Where an address inside the segment sits in the file, if it is inside
    /// the part the file holds rather than the zero fill.
    pub fn file_offset(&self, vaddr: u64) -> Option<usize> {
        let within = vaddr.checked_sub(self.vaddr)?;
        if within >= self.file_size {
            return None;
        }
        Some(self.offset.checked_add(within)? as usize)
    }
}

/// One section, as a linker sees the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub kind: u32,
    pub flags: u64,
    pub addr: u64,
    pub offset: u64,
    pub size: u64,
    pub link: u32,
    pub info: u32,
    pub align: u64,
    pub entry_size: u64,
}

impl Section {
    /// Whether the loader keeps the section in memory.
    pub fn is_allocated(&self) -> bool {
        self.flags & SHF_ALLOC != 0
    }

    /// Whether the section takes bytes from the file. A section with no
    /// contents is a size and an address and nothing else.
    pub fn has_bytes(&self) -> bool {
        self.kind != SHT_NOBITS && self.size > 0
    }
}

/// One symbol: a name, where it lives, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub value: u64,
    pub size: u64,
    pub bind: u8,
    pub kind: u8,
    /// The section it is defined in, or `SHN_UNDEF` when it is asked for.
    pub section: u16,
}

impl Symbol {
    /// Whether the object defines the symbol rather than importing it.
    pub fn is_defined(&self) -> bool {
        self.section != SHN_UNDEF
    }

    /// Whether the symbol is one another object can bind to by name.
    pub fn is_exported(&self) -> bool {
        self.is_defined()
            && matches!(self.bind, STB_GLOBAL | STB_WEAK)
            && matches!(self.kind, STT_FUNC | STT_OBJECT | STT_TLS | STT_NOTYPE)
    }
}

/// An ELF file, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elf {
    pub class: u8,
    pub is_64: bool,
    /// The byte order the file declares, which is the order every number in it
    /// is written in.
    pub little: bool,
    pub osabi: u8,
    pub abi_version: u8,
    pub kind: u16,
    pub machine: u16,
    pub version: u32,
    pub entry: u64,
    pub flags: u32,
    pub header_size: u16,
    pub program_header_size: u16,
    pub section_header_size: u16,
    pub segments: Vec<Segment>,
    pub sections: Vec<Section>,
    /// The libraries the object asks the loader for, in the order it asks.
    pub needed: Vec<String>,
    pub soname: Option<String>,
    /// The search path the object carries, which newer files call a run path.
    pub run_path: Option<String>,
    pub interpreter: Option<String>,
    /// Every entry of the symbol table that was read, defined and imported.
    pub symbols: Vec<Symbol>,
    /// Which table the symbols came from: a shared object carries the dynamic
    /// one, a relocatable object the linker's.
    pub symbol_table: &'static str,
    pub build_id: Option<Vec<u8>>,
}

impl Elf {
    /// The segment an address falls in.
    pub fn segment_at(&self, vaddr: u64) -> Option<&Segment> {
        self.segments
            .iter()
            .find(|s| vaddr >= s.vaddr && vaddr < s.vaddr.saturating_add(s.mem_size))
    }

    /// Where an address in the loaded image sits in the file.
    pub fn file_offset(&self, vaddr: u64) -> Option<usize> {
        self.segments.iter().find_map(|s| s.file_offset(vaddr))
    }

    pub fn section_named(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }

    pub fn symbol_named(&self, name: &str) -> Option<&Symbol> {
        self.symbols.iter().find(|s| s.name == name)
    }

    /// The symbols another object can bind to by name.
    pub fn exported(&self) -> Vec<&Symbol> {
        self.symbols.iter().filter(|s| s.is_exported()).collect()
    }

    /// The symbols the object asks something else to provide.
    pub fn imported(&self) -> Vec<&Symbol> {
        self.symbols
            .iter()
            .filter(|s| !s.name.is_empty() && !s.is_defined() && matches!(s.bind, STB_GLOBAL | STB_WEAK))
            .collect()
    }
}

/// Reads numbers out of the file in the order the file declares.
struct Reader<'a> {
    bytes: &'a [u8],
    little: bool,
    is_64: bool,
}

impl<'a> Reader<'a> {
    fn slice(&self, at: usize, len: usize) -> Result<&'a [u8], ElfError> {
        let end = at
            .checked_add(len)
            .ok_or_else(|| ElfError::Malformed(format!("a field at {at} claims {len} bytes")))?;
        self.bytes
            .get(at..end)
            .ok_or(ElfError::Truncated { at, need: len, len: self.bytes.len() })
    }

    fn u8(&self, at: usize) -> Result<u8, ElfError> {
        let s = self.slice(at, 1)?;
        s.first().copied().ok_or(ElfError::Truncated { at, need: 1, len: self.bytes.len() })
    }

    fn u16(&self, at: usize) -> Result<u16, ElfError> {
        let s = self.slice(at, 2)?;
        let mut a = [0u8; 2];
        a.copy_from_slice(s);
        Ok(if self.little { u16::from_le_bytes(a) } else { u16::from_be_bytes(a) })
    }

    fn u32(&self, at: usize) -> Result<u32, ElfError> {
        let s = self.slice(at, 4)?;
        let mut a = [0u8; 4];
        a.copy_from_slice(s);
        Ok(if self.little { u32::from_le_bytes(a) } else { u32::from_be_bytes(a) })
    }

    fn u64(&self, at: usize) -> Result<u64, ElfError> {
        let s = self.slice(at, 8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        Ok(if self.little { u64::from_le_bytes(a) } else { u64::from_be_bytes(a) })
    }


    /// A string table entry: the bytes from `at` to the next zero, or nothing
    /// when the offset is outside the table.
    fn string(&self, table: &[u8], at: u64) -> String {
        let start = at as usize;
        let Some(rest) = table.get(start..) else {
            return String::new();
        };
        let end = rest.iter().position(|b| *b == 0).unwrap_or(rest.len());
        match rest.get(..end) {
            Some(b) => String::from_utf8_lossy(b).into_owned(),
            None => String::new(),
        }
    }
}

/// A section header before its name is resolved.
struct RawSection {
    name: u32,
    kind: u32,
    flags: u64,
    addr: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    align: u64,
    entry_size: u64,
}

fn raw_section(r: &Reader, at: usize) -> Result<RawSection, ElfError> {
    if r.is_64 {
        Ok(RawSection {
            name: r.u32(at)?,
            kind: r.u32(at + 4)?,
            flags: r.u64(at + 8)?,
            addr: r.u64(at + 16)?,
            offset: r.u64(at + 24)?,
            size: r.u64(at + 32)?,
            link: r.u32(at + 40)?,
            info: r.u32(at + 44)?,
            align: r.u64(at + 48)?,
            entry_size: r.u64(at + 56)?,
        })
    } else {
        Ok(RawSection {
            name: r.u32(at)?,
            kind: r.u32(at + 4)?,
            flags: u64::from(r.u32(at + 8)?),
            addr: u64::from(r.u32(at + 12)?),
            offset: u64::from(r.u32(at + 16)?),
            size: u64::from(r.u32(at + 20)?),
            link: r.u32(at + 24)?,
            info: r.u32(at + 28)?,
            align: u64::from(r.u32(at + 32)?),
            entry_size: u64::from(r.u32(at + 36)?),
        })
    }
}

fn raw_segment(r: &Reader, at: usize) -> Result<Segment, ElfError> {
    if r.is_64 {
        Ok(Segment {
            kind: r.u32(at)?,
            flags: r.u32(at + 4)?,
            offset: r.u64(at + 8)?,
            vaddr: r.u64(at + 16)?,
            file_size: r.u64(at + 32)?,
            mem_size: r.u64(at + 40)?,
            align: r.u64(at + 48)?,
        })
    } else {
        Ok(Segment {
            kind: r.u32(at)?,
            offset: u64::from(r.u32(at + 4)?),
            vaddr: u64::from(r.u32(at + 8)?),
            file_size: u64::from(r.u32(at + 16)?),
            mem_size: u64::from(r.u32(at + 20)?),
            flags: r.u32(at + 24)?,
            align: u64::from(r.u32(at + 28)?),
        })
    }
}

/// Read an ELF file.
pub fn read(bytes: &[u8]) -> Result<Elf, ElfError> {
    let head = bytes.get(..4).ok_or(ElfError::NotElf("the file is shorter than the four bytes it must start with"))?;
    if head != MAGIC {
        return Err(ElfError::NotElf("it does not start with 0x7f E L F"));
    }
    let len = bytes.len();
    let class = bytes.get(4).copied().ok_or(ElfError::Truncated { at: 4, need: 1, len })?;
    let data = bytes.get(5).copied().ok_or(ElfError::Truncated { at: 5, need: 1, len })?;
    let osabi = bytes.get(7).copied().ok_or(ElfError::Truncated { at: 7, need: 1, len })?;
    let abi_version = bytes.get(8).copied().ok_or(ElfError::Truncated { at: 8, need: 1, len })?;
    let is_64 = match class {
        CLASS_32 => false,
        CLASS_64 => true,
        other => return Err(ElfError::Malformed(format!("class {other} is neither 32 nor 64 bit"))),
    };
    let little = match data {
        DATA_LSB => true,
        DATA_MSB => false,
        other => return Err(ElfError::Malformed(format!("byte order {other} is neither little nor big endian"))),
    };
    let r = Reader { bytes, little, is_64 };

    let kind = r.u16(16)?;
    let machine = r.u16(18)?;
    let version = r.u32(20)?;
    let (entry, phoff, shoff, flags, header_size, phentsize, mut phnum, shentsize, mut shnum, mut shstrndx) =
        if is_64 {
            (
                r.u64(24)?,
                r.u64(32)?,
                r.u64(40)?,
                r.u32(48)?,
                r.u16(52)?,
                r.u16(54)?,
                r.u16(56)?,
                r.u16(58)?,
                r.u16(60)?,
                r.u16(62)?,
            )
        } else {
            (
                u64::from(r.u32(24)?),
                u64::from(r.u32(28)?),
                u64::from(r.u32(32)?),
                r.u32(36)?,
                r.u16(40)?,
                r.u16(42)?,
                r.u16(44)?,
                r.u16(46)?,
                r.u16(48)?,
                r.u16(50)?,
            )
        };

    // A file with more sections than the header can count keeps the real
    // numbers in the first section header, which is otherwise unused.
    let table_zero = |r: &Reader| -> Result<RawSection, ElfError> { raw_section(r, shoff as usize) };
    if (shnum == 0 || shstrndx == SHN_XINDEX || phnum == PN_XNUM) && shoff != 0 {
        let zero = table_zero(&r)?;
        if shnum == 0 {
            shnum = u16::try_from(zero.size).unwrap_or(u16::MAX);
            if zero.size > u64::from(u16::MAX) {
                return Err(ElfError::Malformed(format!("{} sections is more than this reader counts", zero.size)));
            }
        }
        if shstrndx == SHN_XINDEX {
            shstrndx = u16::try_from(zero.link).unwrap_or(u16::MAX);
        }
        if phnum == PN_XNUM {
            phnum = u16::try_from(zero.info).unwrap_or(u16::MAX);
        }
    }

    // A table that runs past the end of the file is a contradiction in the
    // file itself, not a short read, and it is worth saying so before looping.
    let table_end = |off: u64, count: u16, entry: u16, what: &str| -> Result<usize, ElfError> {
        let span = u64::from(count).saturating_mul(u64::from(entry));
        let end = off.saturating_add(span);
        if end > len as u64 {
            return Err(ElfError::Malformed(format!(
                "the {what} table runs to {end}, past the {len} bytes the file has"
            )));
        }
        Ok(end as usize)
    };
    let mut segments: Vec<Segment> = Vec::new();
    if phnum > 0 {
        if phentsize == 0 {
            return Err(ElfError::Malformed("the file declares program headers but no size for them".into()));
        }
        table_end(phoff, phnum, phentsize, "program header")?;
        for i in 0..usize::from(phnum) {
            let at = phoff as usize + i * usize::from(phentsize);
            segments.push(raw_segment(&r, at)?);
        }
    }
    let mut raw_sections: Vec<RawSection> = Vec::new();
    if shnum > 0 {
        if shentsize == 0 {
            return Err(ElfError::Malformed("the file declares sections but no size for their headers".into()));
        }
        table_end(shoff, shnum, shentsize, "section header")?;
        for i in 0..usize::from(shnum) {
            let at = shoff as usize + i * usize::from(shentsize);
            raw_sections.push(raw_section(&r, at)?);
        }
    }
    // The name table is a section, so a header that points the names at
    // something that is not one of the file's sections is a header that
    // contradicts itself. Left alone it would report every section as having
    // no name, which says something false about the file rather than about
    // the header.
    let names: &[u8] = if shstrndx == SHN_UNDEF {
        &[]
    } else {
        let Some(sh) = raw_sections.get(usize::from(shstrndx)) else {
            return Err(ElfError::Malformed(format!(
                "the section name table is section {shstrndx}, and the file has {} sections",
                raw_sections.len()
            )));
        };
        r.slice(sh.offset as usize, sh.size as usize).map_err(|e| match e {
            ElfError::Truncated { .. } => ElfError::Malformed(format!(
                "the section name table starts at {} and runs {} bytes, past the {} bytes the file has",
                sh.offset,
                sh.size,
                r.bytes.len()
            )),
            other => other,
        })?
    };
    // A section that takes bytes from the file has to have them. A section of
    // type NOBITS is a size and an address with no bytes in the file at all:
    // its offset is not a place to read and is not held to one.
    for (i, s) in raw_sections.iter().enumerate() {
        if s.kind != SHT_NOBITS && s.size > 0 && s.offset.saturating_add(s.size) > r.bytes.len() as u64 {
            return Err(ElfError::Malformed(format!(
                "section {i} starts at {} and runs {} bytes, past the {} bytes the file has",
                s.offset,
                s.size,
                r.bytes.len()
            )));
        }
    }
    let sections: Vec<Section> = raw_sections
        .iter()
        .map(|s| Section {
            name: r.string(names, u64::from(s.name)),
            kind: s.kind,
            flags: s.flags,
            addr: s.addr,
            offset: s.offset,
            size: s.size,
            link: s.link,
            info: s.info,
            align: s.align,
            entry_size: s.entry_size,
        })
        .collect();

    let mut elf = Elf {
        class,
        is_64,
        little,
        osabi,
        abi_version,
        kind,
        machine,
        version,
        entry,
        flags,
        header_size,
        program_header_size: phentsize,
        section_header_size: shentsize,
        segments,
        sections,
        needed: Vec::new(),
        soname: None,
        run_path: None,
        interpreter: None,
        symbols: Vec::new(),
        symbol_table: "none",
        build_id: None,
    };

    // The program interpreter: the loader that maps this file, when it asks for
    // one by name rather than being the kernel's own image.
    for seg in &elf.segments {
        if seg.kind == PT_INTERP && seg.file_size > 0
            && let Some(bytes) = r.slice(seg.offset as usize, seg.file_size as usize).ok() {
                let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
                elf.interpreter = bytes.get(..end).map(|b| String::from_utf8_lossy(b).into_owned());
            }
    }

    // A build identifier, when the file carries one, is how a binary is named
    // in a crash report: it is read from the notes.
    for seg in &elf.segments {
        if seg.kind == PT_NOTE
            && let Ok(bytes) = r.slice(seg.offset as usize, seg.file_size as usize) {
                elf.build_id = notes_build_id(&r, seg.offset as usize, bytes).or(elf.build_id);
            }
    }
    for sec in &elf.sections {
        if sec.kind == SHT_NOTE && sec.has_bytes() && elf.build_id.is_none()
            && let Ok(bytes) = r.slice(sec.offset as usize, sec.size as usize) {
                elf.build_id = notes_build_id(&r, sec.offset as usize, bytes);
            }
    }

    read_dynamic(&r, &mut elf);
    read_symbols(&r, &mut elf);
    Ok(elf)
}

/// The identifier in a note section, when one of the notes is a build id.
fn notes_build_id(r: &Reader, base: usize, bytes: &[u8]) -> Option<Vec<u8>> {
    let mut at = 0usize;
    while at + 12 <= bytes.len() {
        let name_size = r.u32(base + at).ok()? as usize;
        let desc_size = r.u32(base + at + 4).ok()? as usize;
        let kind = r.u32(base + at + 8).ok()?;
        let name_end = at + 12 + name_size;
        let desc_at = (name_end + 3) & !3;
        let desc_end = desc_at.checked_add(desc_size)?;
        let desc = bytes.get(desc_at..desc_end)?;
        if kind == NT_GNU_BUILD_ID && !desc.is_empty() {
            return Some(desc.to_vec());
        }
        at = (desc_end + 3) & !3;
    }
    None
}

/// The dynamic entries, in the order the file lists them, up to the one that
/// ends the list.
fn dynamic_entries(r: &Reader, at: usize, size: usize, entry_size: u64) -> Vec<(i64, u64)> {
    let step = if entry_size > 0 {
        entry_size as usize
    } else if r.is_64 {
        16
    } else {
        8
    };
    let mut out: Vec<(i64, u64)> = Vec::new();
    let mut i = 0usize;
    while i.saturating_add(step) <= size {
        let tag = if r.is_64 {
            r.u64(at + i).ok().map(|v| v as i64)
        } else {
            r.u32(at + i).ok().map(i64::from)
        };
        let value = if r.is_64 { r.u64(at + i + 8) } else { r.u32(at + i + 4).map(u64::from) };
        let (Some(tag), Ok(value)) = (tag, value) else { break };
        if tag == DT_NULL {
            break;
        }
        out.push((tag, value));
        i = i.saturating_add(step);
    }
    out
}

/// Reads the dynamic section: the libraries the object needs, its own name, and
/// the path it wants searched.
fn read_dynamic(r: &Reader, elf: &mut Elf) {
    let mut entries: Vec<(i64, u64)> = Vec::new();
    let mut strings: Vec<u8> = Vec::new();
    if let Some(sec) = elf.sections.iter().find(|s| s.kind == SHT_DYNAMIC && s.has_bytes()) {
        if let Some(table) = elf.sections.get(sec.link as usize)
            && let Ok(b) = r.slice(table.offset as usize, table.size as usize) {
                strings = b.to_vec();
            }
        entries = dynamic_entries(r, sec.offset as usize, sec.size as usize, sec.entry_size);
    } else if let Some(seg) = elf.segments.iter().find(|s| s.kind == PT_DYNAMIC) {
        entries = dynamic_entries(r, seg.offset as usize, seg.file_size as usize, 0);
        // Without a section table the string table is only an address, which is
        // resolved the way the loader resolves it: through the segments.
        let strtab = entries.iter().find(|(t, _)| *t == DT_STRTAB).map(|(_, v)| *v);
        let strsz = entries.iter().find(|(t, _)| *t == DT_STRSZ).map(|(_, v)| *v).unwrap_or(0);
        if let Some(addr) = strtab
            && let Some(off) = elf.file_offset(addr)
                && let Ok(b) = r.slice(off, strsz as usize) {
                    strings = b.to_vec();
                }
    }
    if entries.is_empty() {
        return;
    }
    for (tag, value) in entries {
        let name = r.string(&strings, value);
        match tag {
            DT_NEEDED => elf.needed.push(name),
            DT_SONAME => elf.soname = Some(name),
            DT_RPATH | DT_RUNPATH => elf.run_path = Some(name),
            _ => {}
        }
    }
}

/// Reads the symbol table: the dynamic one a shared object carries, or the
/// linker's when the file is an object rather than a loaded image.
fn read_symbols(r: &Reader, elf: &mut Elf) {
    let pick = elf
        .sections
        .iter()
        .position(|s| s.kind == SHT_DYNSYM && s.has_bytes())
        .map(|i| (i, "dynamic"))
        .or_else(|| {
            elf.sections
                .iter()
                .position(|s| s.kind == SHT_SYMTAB && s.has_bytes())
                .map(|i| (i, "static"))
        });
    let Some((index, which)) = pick else { return };
    let Some(sec) = elf.sections.get(index) else { return };
    let strings: Vec<u8> = match elf.sections.get(sec.link as usize) {
        Some(t) => r.slice(t.offset as usize, t.size as usize).unwrap_or(&[]).to_vec(),
        None => Vec::new(),
    };
    let step = if sec.entry_size > 0 {
        sec.entry_size as usize
    } else if r.is_64 {
        24
    } else {
        16
    };
    let end = (sec.offset as usize).saturating_add(sec.size as usize);
    let mut at = sec.offset as usize;
    let mut symbols: Vec<Symbol> = Vec::new();
    while at.saturating_add(step) <= end {
        let (name_at, value, size, info, section) = if r.is_64 {
            let (Ok(name_at), Ok(info), Ok(section), Ok(value), Ok(size)) =
                (r.u32(at), r.u8(at + 4), r.u16(at + 6), r.u64(at + 8), r.u64(at + 16))
            else {
                break;
            };
            (name_at, value, size, info, section)
        } else {
            let (Ok(name_at), Ok(value), Ok(size), Ok(info), Ok(section)) = (
                r.u32(at),
                r.u32(at + 4),
                r.u32(at + 8),
                r.u8(at + 12),
                r.u16(at + 14),
            ) else {
                break;
            };
            (name_at, u64::from(value), u64::from(size), info, section)
        };
        symbols.push(Symbol {
            name: r.string(&strings, u64::from(name_at)),
            value,
            size,
            bind: info >> 4,
            kind: info & 0x0f,
            section,
        });
        at = at.saturating_add(step);
    }
    elf.symbols = symbols;
    elf.symbol_table = which;
}

/// The name of a machine, as the format numbers it.
pub fn machine_name(machine: u16) -> &'static str {
    match machine {
        0 => "none",
        2 => "sparc",
        3 => "x86",
        8 => "mips",
        20 => "powerpc",
        21 => "powerpc64",
        22 => "s390",
        40 => "arm",
        43 => "sparc64",
        50 => "ia64",
        62 => "x86-64",
        183 => "aarch64",
        243 => "riscv",
        258 => "loongarch",
        _ => "unknown",
    }
}

/// What the file is, as the header says.
pub fn type_name(kind: u16) -> &'static str {
    match kind {
        0 => "no declared type",
        ET_REL => "a relocatable object",
        ET_EXEC => "an executable",
        ET_DYN => "a shared object",
        ET_CORE => "a core file",
        _ => "an unrecognised type",
    }
}

pub fn segment_kind_name(kind: u32) -> String {
    match kind {
        PT_LOAD => "LOAD".into(),
        PT_DYNAMIC => "DYNAMIC".into(),
        PT_INTERP => "INTERP".into(),
        PT_NOTE => "NOTE".into(),
        PT_PHDR => "PHDR".into(),
        PT_TLS => "TLS".into(),
        PT_GNU_STACK => "GNU_STACK".into(),
        PT_GNU_RELRO => "GNU_RELRO".into(),
        other => format!("0x{other:x}"),
    }
}

pub fn section_kind_name(kind: u32) -> String {
    match kind {
        SHT_PROGBITS => "PROGBITS".into(),
        SHT_SYMTAB => "SYMTAB".into(),
        SHT_STRTAB => "STRTAB".into(),
        SHT_RELA => "RELA".into(),
        SHT_HASH => "HASH".into(),
        SHT_DYNAMIC => "DYNAMIC".into(),
        SHT_NOTE => "NOTE".into(),
        SHT_NOBITS => "NOBITS".into(),
        SHT_REL => "REL".into(),
        SHT_DYNSYM => "DYNSYM".into(),
        SHT_GNU_HASH => "GNU_HASH".into(),
        other => format!("0x{other:x}"),
    }
}

/// Read, write and execute as a section's flags allow, as three marks.
fn section_marks(flags: u64) -> String {
    let read = if flags & SHF_ALLOC != 0 { 'R' } else { '-' };
    let write = if flags & SHF_WRITE != 0 { 'W' } else { '-' };
    let exec = if flags & SHF_EXECINSTR != 0 { 'X' } else { '-' };
    format!("{read}{write}{exec}")
}

impl Elf {
    /// The report a person reads.
    pub fn report(&self, path: &str, len: usize) -> String {
        let mut out = String::new();
        out.push_str(&format!("{path}: {len} bytes\n"));
        out.push_str(&format!(
            "class: {}-bit, {} endian\n",
            if self.is_64 { 64 } else { 32 },
            if self.little { "little" } else { "big" }
        ));
        out.push_str(&format!("type: {} {}\n", self.kind, type_name(self.kind)));
        out.push_str(&format!(
            "machine: 0x{:04x} {}\n",
            self.machine,
            machine_name(self.machine)
        ));
        out.push_str(&format!("entry point: 0x{:x}\n", self.entry));
        out.push_str(&format!(
            "program headers: {}, section headers: {}\n",
            self.segments.len(),
            self.sections.len()
        ));
        if let Some(i) = &self.interpreter {
            out.push_str(&format!("interpreter: {i}\n"));
        }
        if !self.segments.is_empty() {
            out.push_str("segments:\n");
            for s in &self.segments {
                out.push_str(&format!(
                    "  {} {} offset 0x{:x} vaddr 0x{:x} file 0x{:x} memory 0x{:x} align 0x{:x}\n",
                    segment_kind_name(s.kind),
                    s.permissions(),
                    s.offset,
                    s.vaddr,
                    s.file_size,
                    s.mem_size,
                    s.align
                ));
            }
        }
        if !self.sections.is_empty() {
            out.push_str("sections:\n");
            for s in &self.sections {
                if s.kind == 0 && s.name.is_empty() {
                    continue;
                }
                out.push_str(&format!(
                    "  {} {} at 0x{:x}, 0x{:x} bytes, {}\n",
                    if s.name.is_empty() { "(no name)" } else { &s.name },
                    section_kind_name(s.kind),
                    s.offset,
                    s.size,
                    section_marks(s.flags)
                ));
            }
        }
        let mut dyn_parts: Vec<String> = Vec::new();
        if !self.needed.is_empty() {
            dyn_parts.push(format!("needs {}", self.needed.join(", ")));
        }
        if let Some(s) = &self.soname {
            dyn_parts.push(format!("soname {s}"));
        }
        if let Some(p) = &self.run_path {
            dyn_parts.push(format!("search path {p}"));
        }
        out.push_str(&format!(
            "dynamic: {}\n",
            if dyn_parts.is_empty() { "none".to_string() } else { dyn_parts.join("; ") }
        ));
        let defined = self.symbols.iter().filter(|s| s.is_defined()).count();
        out.push_str(&format!(
            "symbols: {} table, {defined} defined of {}, {} exported, {} imported\n",
            self.symbol_table,
            self.symbols.len(),
            self.exported().len(),
            self.imported().len()
        ));
        if let Some(id) = &self.build_id {
            let hex: String = id.iter().map(|b| format!("{b:02x}")).collect();
            out.push_str(&format!("build id: {hex}\n"));
        }
        out
    }
}
