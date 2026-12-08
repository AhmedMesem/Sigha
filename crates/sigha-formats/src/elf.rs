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
        if seg.kind == PT_INTERP && seg.file_size > 0 {
            if let Some(bytes) = r.slice(seg.offset as usize, seg.file_size as usize).ok() {
                let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
                elf.interpreter = bytes.get(..end).map(|b| String::from_utf8_lossy(b).into_owned());
            }
        }
    }

    // A build identifier, when the file carries one, is how a binary is named
    // in a crash report: it is read from the notes.
    for seg in &elf.segments {
        if seg.kind == PT_NOTE {
            if let Ok(bytes) = r.slice(seg.offset as usize, seg.file_size as usize) {
                elf.build_id = notes_build_id(&r, seg.offset as usize, bytes).or(elf.build_id);
            }
        }
    }
    for sec in &elf.sections {
        if sec.kind == SHT_NOTE && sec.has_bytes() && elf.build_id.is_none() {
            if let Ok(bytes) = r.slice(sec.offset as usize, sec.size as usize) {
                elf.build_id = notes_build_id(&r, sec.offset as usize, bytes);
            }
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
        if let Some(table) = elf.sections.get(sec.link as usize) {
            if let Ok(b) = r.slice(table.offset as usize, table.size as usize) {
                strings = b.to_vec();
            }
        }
        entries = dynamic_entries(r, sec.offset as usize, sec.size as usize, sec.entry_size);
    } else if let Some(seg) = elf.segments.iter().find(|s| s.kind == PT_DYNAMIC) {
        entries = dynamic_entries(r, seg.offset as usize, seg.file_size as usize, 0);
        // Without a section table the string table is only an address, which is
        // resolved the way the loader resolves it: through the segments.
        let strtab = entries.iter().find(|(t, _)| *t == DT_STRTAB).map(|(_, v)| *v);
        let strsz = entries.iter().find(|(t, _)| *t == DT_STRSZ).map(|(_, v)| *v).unwrap_or(0);
        if let Some(addr) = strtab {
            if let Some(off) = elf.file_offset(addr) {
                if let Ok(b) = r.slice(off, strsz as usize) {
                    strings = b.to_vec();
                }
            }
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;

    fn put(v: &mut [u8], at: usize, bytes: &[u8]) {
        v[at..at + bytes.len()].copy_from_slice(bytes);
    }

    fn le16(v: &mut [u8], at: usize, value: u16) {
        put(v, at, &value.to_le_bytes());
    }

    fn le32(v: &mut [u8], at: usize, value: u32) {
        put(v, at, &value.to_le_bytes());
    }

    fn le64(v: &mut [u8], at: usize, value: u64) {
        put(v, at, &value.to_le_bytes());
    }

    fn be16(v: &mut [u8], at: usize, value: u16) {
        put(v, at, &value.to_be_bytes());
    }

    fn be32(v: &mut [u8], at: usize, value: u32) {
        put(v, at, &value.to_be_bytes());
    }

    fn align8(n: usize) -> usize {
        (n + 7) & !7
    }

    fn name_at(table: &[u8], name: &str) -> u32 {
        let mut from = 0usize;
        while from < table.len() {
            let rest = &table[from..];
            let end = rest.iter().position(|b| *b == 0).unwrap_or(rest.len());
            if &rest[..end] == name.as_bytes() {
                return from as u32;
            }
            from += end + 1;
        }
        panic!("{name} is not in the string table");
    }

    /// The tag that names the symbol table, which the reader follows through
    /// the section table instead.
    const DT_SYMTAB: i64 = 6;

    const DYNSTR: &[u8] = b"\0libc.so\0libx.so\0sigha_main\0strlen\0";
    const SHSTR: &[u8] = b"\0.text\0.dynstr\0.dynsym\0.dynamic\0.note.gnu.build-id\0.shstrtab\0";

    /// A 64-bit little-endian aarch64 shared object: one loadable segment with
    /// code in it, a dynamic section that names a library and a soname, a
    /// dynamic symbol table with one function of its own and one it imports,
    /// and a build id.
    fn sample() -> Vec<u8> {
        let ehsize = 64usize;
        let phsize = 56usize;
        let shsize = 64usize;
        let phnum = 2usize;
        let shnum = 7usize;
        let phoff = ehsize;
        let text_off = phoff + phnum * phsize;
        let text_size = 4usize;
        let dynstr_off = text_off + text_size;
        let dynsym_off = align8(dynstr_off + DYNSTR.len());
        let dynsym_size = 3 * 24;
        let dynamic_off = dynsym_off + dynsym_size;
        let dynamic_size = 6 * 16;
        let note_off = dynamic_off + dynamic_size;
        let note_size = 24usize;
        let shstr_off = note_off + note_size;
        let shoff = align8(shstr_off + SHSTR.len());
        let total = shoff + shnum * shsize;
        let mut v = vec![0u8; total];

        // the header
        put(&mut v, 0, &MAGIC);
        v[4] = CLASS_64;
        v[5] = DATA_LSB;
        v[6] = 1;
        le16(&mut v, 16, ET_DYN);
        le16(&mut v, 18, 183);
        le32(&mut v, 20, 1);
        le64(&mut v, 24, 0);
        le64(&mut v, 32, phoff as u64);
        le64(&mut v, 40, shoff as u64);
        le16(&mut v, 52, ehsize as u16);
        le16(&mut v, 54, phsize as u16);
        le16(&mut v, 56, phnum as u16);
        le16(&mut v, 58, shsize as u16);
        le16(&mut v, 60, shnum as u16);
        le16(&mut v, 62, 6);

        // the segments: everything is mapped, and the dynamic part is writable
        let load = phoff;
        le32(&mut v, load, PT_LOAD);
        le32(&mut v, load + 4, 5);
        le64(&mut v, load + 8, 0);
        le64(&mut v, load + 16, 0);
        le64(&mut v, load + 32, shstr_off as u64);
        le64(&mut v, load + 40, shstr_off as u64);
        le64(&mut v, load + 48, 0x1000);
        let dynph = phoff + phsize;
        le32(&mut v, dynph, PT_DYNAMIC);
        le32(&mut v, dynph + 4, 6);
        le64(&mut v, dynph + 8, dynamic_off as u64);
        le64(&mut v, dynph + 16, dynamic_off as u64);
        le64(&mut v, dynph + 32, dynamic_size as u64);
        le64(&mut v, dynph + 40, dynamic_size as u64);
        le64(&mut v, dynph + 48, 8);

        // the code, the string table and the symbols
        put(&mut v, text_off, &[0x1f, 0x20, 0x03, 0xd5]);
        put(&mut v, dynstr_off, DYNSTR);
        let sym = dynsym_off + 24;
        le32(&mut v, sym, name_at(DYNSTR, "sigha_main"));
        v[sym + 4] = (STB_GLOBAL << 4) | STT_FUNC;
        le16(&mut v, sym + 6, 1);
        le64(&mut v, sym + 8, text_off as u64);
        le64(&mut v, sym + 16, text_size as u64);
        let imported = dynsym_off + 48;
        le32(&mut v, imported, name_at(DYNSTR, "strlen"));
        v[imported + 4] = (STB_GLOBAL << 4) | STT_FUNC;

        // the dynamic entries
        let mut at = dynamic_off;
        for (tag, value) in [
            (DT_NEEDED, u64::from(name_at(DYNSTR, "libc.so"))),
            (DT_SONAME, u64::from(name_at(DYNSTR, "libx.so"))),
            (DT_STRTAB, dynstr_off as u64),
            (DT_STRSZ, DYNSTR.len() as u64),
            (DT_SYMTAB, dynsym_off as u64),
        ] {
            le64(&mut v, at, tag as u64);
            le64(&mut v, at + 8, value);
            at += 16;
        }
        le64(&mut v, at, DT_NULL as u64);

        // the build id
        le32(&mut v, note_off, 4);
        le32(&mut v, note_off + 4, 8);
        le32(&mut v, note_off + 8, NT_GNU_BUILD_ID);
        put(&mut v, note_off + 12, b"GNU\0");
        put(&mut v, note_off + 16, &[0xde, 0xad, 0xbe, 0xef, 0x01, 0x02, 0x03, 0x04]);

        put(&mut v, shstr_off, SHSTR);

        // the section headers
        let section = |v: &mut Vec<u8>, index: usize, name: &str, kind: u32, flags: u64, off: usize, size: usize, link: u32, info: u32, entsize: u64| {
            let at = shoff + index * shsize;
            le32(v, at, name_at(SHSTR, name));
            le32(v, at + 4, kind);
            le64(v, at + 8, flags);
            le64(v, at + 16, off as u64);
            le64(v, at + 24, off as u64);
            le64(v, at + 32, size as u64);
            le32(v, at + 40, link);
            le32(v, at + 44, info);
            le64(v, at + 48, 4);
            le64(v, at + 56, entsize);
        };
        section(&mut v, 1, ".text", SHT_PROGBITS, SHF_ALLOC | SHF_EXECINSTR, text_off, text_size, 0, 0, 0);
        section(&mut v, 2, ".dynstr", SHT_STRTAB, SHF_ALLOC, dynstr_off, DYNSTR.len(), 0, 0, 0);
        section(&mut v, 3, ".dynsym", SHT_DYNSYM, SHF_ALLOC, dynsym_off, dynsym_size, 2, 1, 24);
        section(&mut v, 4, ".dynamic", SHT_DYNAMIC, SHF_ALLOC | SHF_WRITE, dynamic_off, dynamic_size, 2, 0, 16);
        section(&mut v, 5, ".note.gnu.build-id", SHT_NOTE, SHF_ALLOC, note_off, note_size, 0, 0, 0);
        section(&mut v, 6, ".shstrtab", SHT_STRTAB, 0, shstr_off, SHSTR.len(), 0, 0, 0);
        v
    }

    #[test]
    fn a_shared_object_reads_back() {
        let elf = read(&sample()).expect("the sample is an ELF file");
        assert!(elf.is_64);
        assert!(elf.little);
        assert_eq!(elf.machine, 183);
        assert_eq!(machine_name(elf.machine), "aarch64");
        assert_eq!(elf.kind, ET_DYN);
        assert_eq!(type_name(elf.kind), "a shared object");
        assert_eq!(elf.segments.len(), 2);
        assert_eq!(elf.sections.len(), 7);
        assert_eq!(elf.section_named(".text").map(|s| s.size), Some(4));
    }

    #[test]
    fn the_dynamic_section_names_what_the_object_needs() {
        let elf = read(&sample()).expect("read");
        assert_eq!(elf.needed, vec!["libc.so".to_string()]);
        assert_eq!(elf.soname.as_deref(), Some("libx.so"));
        assert_eq!(elf.run_path, None);
    }

    #[test]
    fn symbols_say_what_is_offered_and_what_is_asked_for() {
        let elf = read(&sample()).expect("read");
        assert_eq!(elf.symbol_table, "dynamic");
        let own = elf.symbol_named("sigha_main").expect("the function this object defines");
        assert!(own.is_defined());
        assert!(own.is_exported());
        assert_eq!(own.kind, STT_FUNC);
        assert_eq!(own.value, elf.section_named(".text").expect(".text").offset);
        let wanted = elf.symbol_named("strlen").expect("the function it imports");
        assert!(!wanted.is_defined());
        assert_eq!(elf.exported().len(), 1);
        assert_eq!(elf.imported().len(), 1);
    }

    #[test]
    fn segments_and_sections_carry_their_permissions() {
        let elf = read(&sample()).expect("read");
        assert_eq!(elf.segments.first().expect("a load segment").permissions(), "R-X");
        assert_eq!(elf.segments.get(1).expect("a dynamic segment").permissions(), "RW-");
        let text = elf.section_named(".text").expect(".text");
        assert!(text.is_allocated());
        assert!(text.has_bytes());
        assert_eq!(elf.file_offset(text.offset), Some(text.offset as usize));
        assert_eq!(elf.file_offset(0x10_0000), None);
    }

    #[test]
    fn the_build_id_is_read_from_the_note() {
        let elf = read(&sample()).expect("read");
        assert_eq!(
            elf.build_id.as_deref(),
            Some(&[0xde, 0xad, 0xbe, 0xef, 0x01, 0x02, 0x03, 0x04][..])
        );
    }

    #[test]
    fn the_report_states_the_numbers_it_read() {
        let raw = sample();
        let elf = read(&raw).expect("read");
        let r = elf.report("libx.so", raw.len());
        for line in [
            "class: 64-bit, little endian",
            "type: 3 a shared object",
            "machine: 0x00b7 aarch64",
            "program headers: 2, section headers: 7",
            "LOAD R-X",
            ".text PROGBITS",
            "dynamic: needs libc.so; soname libx.so",
            "symbols: dynamic table, 1 defined of 3, 1 exported, 1 imported",
            "build id: deadbeef01020304",
        ] {
            assert!(r.contains(line), "missing {line:?} in\n{r}");
        }
    }

    #[test]
    fn a_32_bit_big_endian_object_reads_its_numbers_the_way_it_wrote_them() {
        // An arm object in the other byte order: if any number were read the
        // host's way, the section name or the machine would come out wrong.
        let shstr: &[u8] = b"\0.text\0.shstrtab\0";
        let ehsize = 52usize;
        let shsize = 40usize;
        let shnum = 3usize;
        let text_off = ehsize;
        let text_size = 4usize;
        let shstr_off = text_off + text_size;
        let shoff = shstr_off + shstr.len();
        let total = shoff + shnum * shsize;
        let mut v = vec![0u8; total];
        put(&mut v, 0, &MAGIC);
        v[4] = CLASS_32;
        v[5] = DATA_MSB;
        v[6] = 1;
        be16(&mut v, 16, ET_REL);
        be16(&mut v, 18, 40);
        be32(&mut v, 20, 1);
        be32(&mut v, 32, shoff as u32);
        be16(&mut v, 40, ehsize as u16);
        be16(&mut v, 42, 0);
        be16(&mut v, 44, 0);
        be16(&mut v, 46, shsize as u16);
        be16(&mut v, 48, shnum as u16);
        be16(&mut v, 50, 2);
        put(&mut v, text_off, &[0xe1, 0xa0, 0x00, 0x00]);
        put(&mut v, shstr_off, shstr);
        let section = |v: &mut Vec<u8>, index: usize, name: u32, kind: u32, flags: u32, off: usize, size: usize| {
            let at = shoff + index * shsize;
            be32(v, at, name);
            be32(v, at + 4, kind);
            be32(v, at + 8, flags);
            be32(v, at + 16, off as u32);
            be32(v, at + 20, size as u32);
            be32(v, at + 32, 4);
        };
        section(&mut v, 1, name_at(shstr, ".text"), SHT_PROGBITS, 6, text_off, text_size);
        section(&mut v, 2, name_at(shstr, ".shstrtab"), SHT_STRTAB, 0, shstr_off, shstr.len());
        let elf = read(&v).expect("a big-endian arm object");
        assert!(!elf.is_64);
        assert!(!elf.little);
        assert_eq!(machine_name(elf.machine), "arm");
        assert_eq!(type_name(elf.kind), "a relocatable object");
        assert_eq!(elf.sections.len(), 3);
        assert_eq!(elf.section_named(".text").map(|s| s.size), Some(4));
        assert_eq!(elf.sections.get(2).map(|s| s.name.as_str()), Some(".shstrtab"));
        assert!(elf.report("obj.o", v.len()).contains("class: 32-bit, big endian"));
    }

    #[test]
    fn something_that_is_not_an_elf_file_is_refused() {
        assert!(matches!(read(b"hello"), Err(ElfError::NotElf(_))));
        assert!(matches!(read(b"\x7fEL"), Err(ElfError::NotElf(_))));
        assert!(matches!(read(&[0u8; 0x40]), Err(ElfError::NotElf(_))));
        let mut v = sample();
        v[4] = 7;
        assert!(matches!(read(&v), Err(ElfError::Malformed(_))));
        let mut v = sample();
        v[5] = 3;
        assert!(matches!(read(&v), Err(ElfError::Malformed(_))));
    }

    #[test]
    fn a_file_that_stops_early_says_where() {
        let whole = sample();
        match read(&whole[..0x1c]) {
            Err(ElfError::Truncated { at, .. }) => assert_eq!(at, 24, "the entry point is where it stopped"),
            other => panic!("expected a truncation, got {other:?}"),
        }
    }

    #[test]
    fn a_table_that_points_past_the_end_is_malformed_not_short() {
        let mut v = sample();
        le16(&mut v, 60, 0xff);
        match read(&v) {
            Err(ElfError::Malformed(why)) => assert!(why.contains("section header"), "{why}"),
            other => panic!("expected malformed, got {other:?}"),
        }
        let mut v = sample();
        le16(&mut v, 56, 0xff);
        match read(&v) {
            Err(ElfError::Malformed(why)) => assert!(why.contains("program header"), "{why}"),
            other => panic!("expected malformed, got {other:?}"),
        }
    }

    #[test]
    fn an_object_with_no_dynamic_section_needs_nothing() {
        let mut v = sample();
        // take the dynamic section out of the section table and the segments
        le32(&mut v, 64 + 56, PT_NOTE);
        let mut word = [0u8; 8];
        word.copy_from_slice(&v[40..48]);
        let shoff = u64::from_le_bytes(word) as usize;
        le32(&mut v, shoff + 4 * 64 + 4, SHT_PROGBITS);
        let elf = read(&v).expect("read");
        assert!(elf.needed.is_empty());
        assert_eq!(elf.soname, None);
        assert!(elf.report("x.so", v.len()).contains("dynamic: none"));
    }

    /// Where section `i`'s own header starts.
    fn sh_entry(v: &[u8], i: usize) -> usize {
        let mut word = [0u8; 8];
        word.copy_from_slice(&v[40..48]);
        let shoff = u64::from_le_bytes(word) as usize;
        shoff + i * 64
    }

    #[test]
    fn a_section_that_starts_past_the_end_is_refused() {
        let mut v = sample();
        let past = v.len() as u64 + 0x100;
        let at = sh_entry(&v, 1) + 0x18;
        le64(&mut v, at, past);
        match read(&v) {
            Err(ElfError::Malformed(why)) => {
                assert!(why.contains(&format!("section 1 starts at {past}")), "{why}");
                assert!(why.contains(&format!("past the {} bytes", v.len())), "{why}");
            }
            other => panic!("expected malformed, got {other:?}"),
        }
    }

    #[test]
    fn a_section_with_no_bytes_in_the_file_is_not_held_to_its_offset() {
        let mut v = sample();
        // the same offset as the refusal above, on a section whose contents
        // are not in the file: it has an address and a size and no bytes
        let at = sh_entry(&v, 1);
        le32(&mut v, at + 4, SHT_NOBITS);
        let past = v.len() as u64 + 0x100;
        le64(&mut v, at + 0x18, past);
        let elf = read(&v).expect("a NOBITS section is not outside the file, it is not in it");
        assert_eq!(elf.sections.get(1).map(|s| s.kind), Some(SHT_NOBITS));
    }

    #[test]
    fn a_name_table_that_is_not_a_section_is_refused() {
        let mut v = sample();
        le16(&mut v, 62, 99);
        match read(&v) {
            Err(ElfError::Malformed(why)) => {
                assert!(why.contains("section name table is section 99"), "{why}");
                assert!(why.contains("the file has 7 sections"), "{why}");
            }
            other => panic!("expected malformed, got {other:?}"),
        }
    }

    #[test]
    fn a_name_table_outside_the_file_is_refused() {
        let mut v = sample();
        let past = v.len() as u64 + 0x40;
        let at = sh_entry(&v, 6) + 0x18;
        le64(&mut v, at, past);
        match read(&v) {
            Err(ElfError::Malformed(why)) => {
                assert!(why.contains(&format!("section name table starts at {past}")), "{why}");
            }
            other => panic!("expected malformed, got {other:?}"),
        }
    }

    #[test]
    fn a_files_section_names_still_resolve() {
        let v = sample();
        let elf = read(&v).expect("read");
        let names: Vec<&str> = elf.sections.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&".text"), "{names:?}");
        assert!(names.contains(&".shstrtab"), "{names:?}");
        assert!(names.contains(&".dynsym"), "{names:?}");
    }
}
