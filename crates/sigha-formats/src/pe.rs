//! A PE file, read.
//!
//! A Windows executable or library is a container with a long memory: a DOS
//! stub from before the format existed, a signature, a COFF header, an optional
//! header that says where execution starts and what kind of image this is, a
//! table of sections, and directories that point at the imports, the exports and
//! the relocations.
//!
//! Everything here is read from the bytes. A field the file does not carry is
//! reported as absent, never filled in from what a file like this usually has:
//! an image with no export directory has no exports, and one whose section table
//! points outside the file is malformed rather than empty.

use sigha_base::buf;
use std::fmt;

const DOS_MAGIC: u16 = 0x5a4d;
const PE_SIGNATURE: u32 = 0x0000_4550;
const PE32: u16 = 0x010b;
const PE32_PLUS: u16 = 0x020b;
const DOS_MESSAGE: &[u8] = b"This program cannot be run in DOS mode";

/// Directory indices in the optional header, in the order the format numbers
/// them. Only the four this module reads are named.
const DIR_EXPORT: usize = 0;
const DIR_IMPORT: usize = 1;
const DIR_BASERELOC: usize = 5;
const DIR_CLR: usize = 14;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeError {
    /// The bytes are not a PE file, and this says where that was noticed.
    NotPe(&'static str),
    /// The file ends before a field it declares: what was needed, where, and
    /// how long the file is.
    Truncated { at: usize, need: usize, len: usize },
    /// The bytes are a PE file and contradict themselves.
    Malformed(String),
}

impl fmt::Display for PeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PeError::NotPe(why) => write!(f, "not a PE file: {why}"),
            PeError::Truncated { at, need, len } => {
                write!(f, "the file ends early: {need} bytes needed at {at}, the file is {len}")
            }
            PeError::Malformed(why) => write!(f, "malformed PE: {why}"),
        }
    }
}

/// One section of the image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    /// Where the section is loaded, relative to the image base.
    pub virtual_address: u32,
    /// How much of the loaded section is meaningful, which can exceed the bytes
    /// on disk when the rest is zero fill.
    pub virtual_size: u32,
    pub raw_size: u32,
    /// Where the bytes are in the file.
    pub raw_pointer: u32,
    pub characteristics: u32,
}

impl Section {
    /// Read, write and execute as the loader will apply them, as three marks.
    pub fn permissions(&self) -> String {
        let read = if self.characteristics & 0x4000_0000 != 0 { 'R' } else { '-' };
        let write = if self.characteristics & 0x8000_0000 != 0 { 'W' } else { '-' };
        let exec = if self.characteristics & 0x2000_0000 != 0 { 'X' } else { '-' };
        format!("{read}{write}{exec}")
    }

    /// Bytes the section holds in memory when the loader maps it, which is the
    /// larger of the two sizes the header gives.
    pub fn mapped_size(&self) -> u32 {
        self.virtual_size.max(self.raw_size)
    }
}

/// One library the image asks for, and the functions it asks it for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub library: String,
    /// A name, or `#12` when the image asks by ordinal.
    pub functions: Vec<String>,
}

/// One name the image offers to whoever loads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    pub name: String,
    pub ordinal: u32,
    pub rva: u32,
}

/// One page of base relocations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelocBlock {
    pub page_rva: u32,
    /// (type, offset within the page), the type as the format numbers it.
    pub entries: Vec<(u16, u16)>,
}

/// A PE file, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pe {
    /// How many bytes the DOS stub takes before the signature.
    pub stub_len: usize,
    /// Whether the stub still carries the sentence that tells a DOS user the
    /// program will not run there.
    pub stub_message: bool,
    pub signature_offset: usize,
    pub machine: u16,
    pub is_64: bool,
    pub magic: u16,
    pub number_of_sections: u16,
    pub timestamp: u32,
    pub characteristics: u16,
    pub entry_point: u32,
    pub image_base: u64,
    pub section_alignment: u32,
    pub file_alignment: u32,
    pub size_of_image: u32,
    pub size_of_headers: u32,
    pub checksum: u32,
    pub subsystem: u16,
    pub dll_characteristics: u16,
    pub sections: Vec<Section>,
    pub imports: Vec<Import>,
    pub export_name: Option<String>,
    pub exports: Vec<Export>,
    pub relocations: Vec<RelocBlock>,
    /// Whether the image carries a managed (CLR) header.
    pub clr: bool,
}

impl Pe {
    /// The section an address relative to the image base falls in.
    pub fn section_at(&self, rva: u32) -> Option<&Section> {
        self.sections
            .iter()
            .find(|s| rva >= s.virtual_address && rva < s.virtual_address.saturating_add(s.mapped_size()))
    }

    /// Where an address relative to the image base sits in the file, which is
    /// not the same number: the loader lays sections out on its own boundary.
    pub fn file_offset(&self, rva: u32) -> Option<usize> {
        let s = self.section_at(rva)?;
        let within = rva.checked_sub(s.virtual_address)?;
        if within >= s.raw_size {
            return None;
        }
        Some(s.raw_pointer as usize + within as usize)
    }

    /// Every function the image imports, across all libraries.
    pub fn imported_functions(&self) -> usize {
        self.imports.iter().map(|i| i.functions.len()).sum()
    }

    pub fn relocation_entries(&self) -> usize {
        self.relocations.iter().map(|b| b.entries.len()).sum()
    }

    /// The report a person reads.
    pub fn report(&self, path: &str, len: usize) -> String {
        let mut out = String::new();
        out.push_str(&format!("{path}: {len} bytes\n"));
        out.push_str(&format!(
            "dos stub: {} bytes, {}\n",
            self.stub_len,
            if self.stub_message { "the cannot-run-in-DOS sentence is there" } else { "no DOS sentence" }
        ));
        out.push_str(&format!("signature: PE at 0x{:x}\n", self.signature_offset));
        out.push_str(&format!(
            "machine: 0x{:04x} {}\n",
            self.machine,
            machine_name(self.machine)
        ));
        out.push_str(&format!(
            "format: {} (optional header magic 0x{:x})\n",
            if self.is_64 { "PE32+" } else { "PE32" },
            self.magic
        ));
        out.push_str(&format!(
            "timestamp: 0x{:08x} ({} seconds after 1970)\n",
            self.timestamp, self.timestamp
        ));
        out.push_str(&format!(
            "characteristics: 0x{:04x}{}\n",
            self.characteristics,
            flags(self.characteristics, CHARACTERISTICS)
        ));
        out.push_str(&format!(
            "entry point: RVA 0x{:x}, {}\n",
            self.entry_point,
            match self.file_offset(self.entry_point) {
                Some(o) => format!("file offset 0x{o:x}"),
                None => "outside every section".to_string(),
            }
        ));
        out.push_str(&format!("image base: 0x{:x}\n", self.image_base));
        out.push_str(&format!(
            "alignment: sections 0x{:x}, file 0x{:x}\n",
            self.section_alignment, self.file_alignment
        ));
        out.push_str(&format!(
            "image size: {} bytes (0x{:x}), headers {} bytes\n",
            self.size_of_image, self.size_of_image, self.size_of_headers
        ));
        out.push_str(&format!(
            "subsystem: {} {}\n",
            self.subsystem,
            subsystem_name(self.subsystem)
        ));
        out.push_str(&format!(
            "dll characteristics: 0x{:04x}{}\n",
            self.dll_characteristics,
            flags(self.dll_characteristics, DLL_CHARACTERISTICS)
        ));
        out.push_str(&format!("checksum: 0x{:08x}\n", self.checksum));
        out.push_str(&format!("sections: {}\n", self.number_of_sections));
        out.push_str(&format!(
            "  {:<8} {:>10} {:>10} {:>10} {:>10}  {}\n",
            "name", "vaddr", "vsize", "raw size", "raw at", "perm"
        ));
        for s in &self.sections {
            out.push_str(&format!(
                "  {:<8} {:>10} {:>10} {:>10} {:>10}  {}\n",
                s.name,
                format!("0x{:x}", s.virtual_address),
                s.virtual_size,
                s.raw_size,
                format!("0x{:x}", s.raw_pointer),
                s.permissions()
            ));
        }
        let mapped: u64 = self.sections.iter().map(|s| s.mapped_size() as u64).sum();
        out.push_str(&format!("  mapped total: {mapped} bytes\n"));
        out.push_str(&format!(
            "imports: {} {}, {} {}\n",
            self.imports.len(),
            if self.imports.len() == 1 { "library" } else { "libraries" },
            self.imported_functions(),
            if self.imported_functions() == 1 { "function" } else { "functions" }
        ));
        for i in &self.imports {
            out.push_str(&format!("  {}: {}\n", i.library, i.functions.len()));
            for f in &i.functions {
                out.push_str(&format!("    {f}\n"));
            }
        }
        match &self.export_name {
            Some(name) => out.push_str(&format!("exports: {} from {name}\n", self.exports.len())),
            None => out.push_str(&format!("exports: {}\n", self.exports.len())),
        }
        for e in &self.exports {
            out.push_str(&format!("  {} at RVA 0x{:x}, ordinal {}\n", e.name, e.rva, e.ordinal));
        }
        out.push_str(&format!(
            "relocations: {} {}, {} {}{}\n",
            self.relocations.len(),
            if self.relocations.len() == 1 { "block" } else { "blocks" },
            self.relocation_entries(),
            if self.relocation_entries() == 1 { "entry" } else { "entries" },
            self.relocation_kinds()
        ));
        out.push_str(&format!("clr header: {}\n", if self.clr { "present" } else { "absent" }));
        out
    }

    fn relocation_kinds(&self) -> String {
        let mut kinds: Vec<(u16, usize)> = Vec::new();
        for b in &self.relocations {
            for (kind, _) in &b.entries {
                match kinds.iter_mut().find(|(k, _)| k == kind) {
                    Some((_, n)) => *n += 1,
                    None => kinds.push((*kind, 1)),
                }
            }
        }
        if kinds.is_empty() {
            return String::new();
        }
        kinds.sort_by_key(|(k, _)| *k);
        let listed: Vec<String> = kinds
            .iter()
            .map(|(k, n)| format!("{} {n}", reloc_name(*k)))
            .collect();
        format!(" ({})", listed.join(", "))
    }
}

const CHARACTERISTICS: &[(u16, &str)] = &[
    (0x0001, "no relocations"),
    (0x0002, "executable"),
    (0x0020, "large address aware"),
    (0x0100, "32-bit"),
    (0x2000, "a library, not a program"),
];

const DLL_CHARACTERISTICS: &[(u16, &str)] = &[
    (0x0020, "high entropy addresses"),
    (0x0040, "dynamic base"),
    (0x0080, "force integrity"),
    (0x0100, "nx compatible"),
    (0x0400, "no isolation"),
    (0x0800, "no seh"),
    (0x1000, "no bind"),
    (0x2000, "app container"),
    (0x4000, "wdm driver"),
    (0x8000, "control flow guard"),
];

fn flags(value: u16, table: &[(u16, &str)]) -> String {
    let named: Vec<&str> = table
        .iter()
        .filter(|(bit, _)| value & bit != 0)
        .map(|(_, name)| *name)
        .collect();
    if named.is_empty() {
        String::new()
    } else {
        format!(" ({})", named.join(", "))
    }
}

pub fn machine_name(machine: u16) -> &'static str {
    match machine {
        0x014c => "i386",
        0x0162 => "mips",
        0x0166 => "mips16",
        0x0168 => "mipsfpu",
        0x01a2 => "sh3",
        0x01a6 => "sh4",
        0x01c0 => "arm",
        0x01c2 => "thumb",
        0x01c4 => "armv7",
        0x0200 => "ia64",
        0x0266 => "mips16fpu",
        0x0284 => "alpha64",
        0x0366 => "mipsfpu16",
        0x0ebc => "efi byte code",
        0x5032 => "riscv32",
        0x5064 => "riscv64",
        0x5128 => "riscv128",
        0x6232 => "loongarch32",
        0x6264 => "loongarch64",
        0x8664 => "x86-64",
        0xaa64 => "arm64",
        _ => "unknown machine",
    }
}

pub fn subsystem_name(subsystem: u16) -> &'static str {
    match subsystem {
        0 => "unknown",
        1 => "native",
        2 => "windows gui",
        3 => "console",
        5 => "os/2 console",
        7 => "posix console",
        8 => "native windows",
        9 => "windows ce",
        10 => "efi application",
        11 => "efi boot driver",
        12 => "efi runtime driver",
        13 => "efi rom",
        14 => "xbox",
        16 => "windows boot application",
        _ => "unknown subsystem",
    }
}

fn reloc_name(kind: u16) -> &'static str {
    match kind {
        0 => "absolute",
        1 => "high",
        2 => "low",
        3 => "highlow",
        4 => "highadj",
        5 => "mips jump",
        7 => "thumb mov",
        9 => "mips jump 16",
        10 => "dir64",
        _ => "other",
    }
}

// Reading, byte by byte, with every read checked.

fn u16_at(b: &[u8], at: usize) -> Result<u16, PeError> {
    buf::le16_at(b, at).ok_or(PeError::Truncated { at, need: 2, len: b.len() })
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, PeError> {
    buf::le32_at(b, at).ok_or(PeError::Truncated { at, need: 4, len: b.len() })
}

fn u64_at(b: &[u8], at: usize) -> Result<u64, PeError> {
    buf::le64_at(b, at).ok_or(PeError::Truncated { at, need: 8, len: b.len() })
}

/// A NUL-terminated string at an offset, read as UTF-8 with anything that is not
/// UTF-8 replaced rather than dropped.
fn text_at(b: &[u8], at: usize) -> Result<String, PeError> {
    if at >= b.len() {
        return Err(PeError::Truncated { at, need: 1, len: b.len() });
    }
    let rest = b.get(at..).unwrap_or(&[]);
    let end = rest.iter().position(|c| *c == 0).unwrap_or(rest.len());
    let slice = rest.get(..end).unwrap_or(&[]);
    Ok(String::from_utf8_lossy(slice).into_owned())
}

/// Whether the DOS stub still carries the sentence that tells a DOS user this
/// program will not run there.
fn has_dos_message(stub: &[u8]) -> bool {
    stub.windows(DOS_MESSAGE.len()).any(|w| w == DOS_MESSAGE)
}

/// Read a PE file from its bytes.
pub fn read(bytes: &[u8]) -> Result<Pe, PeError> {
    if bytes.len() < 0x40 {
        return Err(PeError::NotPe("too short to hold a DOS header"));
    }
    if u16_at(bytes, 0)? != DOS_MAGIC {
        return Err(PeError::NotPe("the first two bytes are not MZ"));
    }
    let signature_offset = u32_at(bytes, 0x3c)? as usize;
    if signature_offset == 0 || signature_offset >= bytes.len() {
        return Err(PeError::NotPe("the DOS header points past the end of the file"));
    }
    if u32_at(bytes, signature_offset)? != PE_SIGNATURE {
        return Err(PeError::NotPe("there is no PE signature where the DOS header points"));
    }
    let stub = bytes.get(0x40..signature_offset).unwrap_or(&[]);

    let coff = signature_offset.saturating_add(4);
    let machine = u16_at(bytes, coff)?;
    let number_of_sections = u16_at(bytes, coff.saturating_add(2))?;
    let timestamp = u32_at(bytes, coff.saturating_add(4))?;
    let optional_size = u16_at(bytes, coff.saturating_add(16))? as usize;
    let characteristics = u16_at(bytes, coff.saturating_add(18))?;

    let optional = coff.saturating_add(20);
    let magic = u16_at(bytes, optional)?;
    let is_64 = match magic {
        PE32 => false,
        PE32_PLUS => true,
        other => {
            return Err(PeError::Malformed(format!(
                "the optional header magic 0x{other:04x} is neither PE32 nor PE32+"
            )))
        }
    };
    let entry_point = u32_at(bytes, optional.saturating_add(16))?;
    let image_base = if is_64 {
        u64_at(bytes, optional.saturating_add(24))?
    } else {
        u32_at(bytes, optional.saturating_add(28))? as u64
    };
    let section_alignment = u32_at(bytes, optional.saturating_add(32))?;
    let file_alignment = u32_at(bytes, optional.saturating_add(36))?;
    let size_of_image = u32_at(bytes, optional.saturating_add(56))?;
    let size_of_headers = u32_at(bytes, optional.saturating_add(60))?;
    let checksum = u32_at(bytes, optional.saturating_add(64))?;
    let subsystem = u16_at(bytes, optional.saturating_add(68))?;
    let dll_characteristics = u16_at(bytes, optional.saturating_add(70))?;

    let directories_at = if is_64 {
        optional.saturating_add(112)
    } else {
        optional.saturating_add(96)
    };
    let directory_count = if is_64 {
        u32_at(bytes, optional.saturating_add(108))?
    } else {
        u32_at(bytes, optional.saturating_add(92))?
    };
    let mut directories: Vec<(u32, u32)> = Vec::new();
    for i in 0..directory_count.min(16) as usize {
        let at = directories_at.saturating_add(i.saturating_mul(8));
        match (u32_at(bytes, at), u32_at(bytes, at.saturating_add(4))) {
            (Ok(rva), Ok(size)) => directories.push((rva, size)),
            _ => break,
        }
    }

    let section_table = optional.saturating_add(optional_size);
    let mut sections: Vec<Section> = Vec::new();
    for i in 0..number_of_sections as usize {
        let at = section_table.saturating_add(i.saturating_mul(40));
        let name_bytes = bytes
            .get(at..at.saturating_add(8))
            .ok_or(PeError::Truncated { at, need: 8, len: bytes.len() })?;
        let end = name_bytes.iter().position(|c| *c == 0).unwrap_or(name_bytes.len());
        let name = String::from_utf8_lossy(name_bytes.get(..end).unwrap_or(&[])).into_owned();
        sections.push(Section {
            name,
            virtual_size: u32_at(bytes, at.saturating_add(8))?,
            virtual_address: u32_at(bytes, at.saturating_add(12))?,
            raw_size: u32_at(bytes, at.saturating_add(16))?,
            raw_pointer: u32_at(bytes, at.saturating_add(20))?,
            characteristics: u32_at(bytes, at.saturating_add(36))?,
        });
    }

    let mut pe = Pe {
        stub_len: signature_offset.saturating_sub(0x40),
        stub_message: has_dos_message(stub),
        signature_offset,
        machine,
        is_64,
        magic,
        number_of_sections,
        timestamp,
        characteristics,
        entry_point,
        image_base,
        section_alignment,
        file_alignment,
        size_of_image,
        size_of_headers,
        checksum,
        subsystem,
        dll_characteristics,
        sections,
        imports: Vec::new(),
        export_name: None,
        exports: Vec::new(),
        relocations: Vec::new(),
        clr: false,
    };

    let directory = |index: usize| -> Option<(u32, u32)> {
        directories.get(index).copied().filter(|(rva, size)| *rva != 0 && *size != 0)
    };

    if let Some((rva, _)) = directory(DIR_IMPORT) {
        pe.imports = read_imports(bytes, &pe, rva)?;
    }
    if let Some((rva, _)) = directory(DIR_EXPORT) {
        let (name, exports) = read_exports(bytes, &pe, rva)?;
        pe.export_name = name;
        pe.exports = exports;
    }
    if let Some((rva, size)) = directory(DIR_BASERELOC) {
        pe.relocations = read_relocations(bytes, &pe, rva, size)?;
    }
    pe.clr = directory(DIR_CLR).is_some();
    Ok(pe)
}

/// The most functions one image may import, summed over every library. Descriptors can
/// share a thunk table, so without a total the output grows much faster than the file.
pub const MAX_IMPORTED_FUNCTIONS: usize = 65_536;

fn read_imports(bytes: &[u8], pe: &Pe, rva: u32) -> Result<Vec<Import>, PeError> {
    let mut out: Vec<Import> = Vec::new();
    let mut total = 0usize;
    for i in 0..4096usize {
        let descriptor = pe
            .file_offset(rva.saturating_add(i as u32 * 20))
            .ok_or_else(|| PeError::Malformed(format!("an import descriptor at RVA 0x{rva:x} is outside the file")))?;
        let original_first_thunk = u32_at(bytes, descriptor)?;
        let name_rva = u32_at(bytes, descriptor.saturating_add(12))?;
        let first_thunk = u32_at(bytes, descriptor.saturating_add(16))?;
        if original_first_thunk == 0 && name_rva == 0 && first_thunk == 0 {
            break;
        }
        let library = match pe.file_offset(name_rva) {
            Some(at) => text_at(bytes, at)?,
            None => format!("library at RVA 0x{name_rva:x}, outside every section"),
        };
        let thunk_rva = if original_first_thunk != 0 { original_first_thunk } else { first_thunk };
        let mut functions: Vec<String> = Vec::new();
        let step = if pe.is_64 { 8 } else { 4 };
        for n in 0..65536usize {
            let at = match pe.file_offset(thunk_rva.saturating_add(n as u32 * step)) {
                Some(at) => at,
                None => break,
            };
            let value = if pe.is_64 { u64_at(bytes, at)? } else { u32_at(bytes, at)? as u64 };
            if value == 0 {
                break;
            }
            if pe.is_64 {
                if value & (1u64 << 63) != 0 {
                    total = count_import(total)?;
                    functions.push(format!("#{}", value & 0xffff));
                    continue;
                }
            } else if value & (1u64 << 31) != 0 {
                total = count_import(total)?;
                functions.push(format!("#{}", value & 0xffff));
                continue;
            }
            let hint_at = pe
                .file_offset(value as u32)
                .ok_or_else(|| PeError::Malformed(format!("an imported name at RVA 0x{:x} is outside the file", value)))?;
            total = count_import(total)?;
            functions.push(text_at(bytes, hint_at.saturating_add(2))?);
        }
        out.push(Import { library, functions });
    }
    Ok(out)
}

fn read_exports(bytes: &[u8], pe: &Pe, rva: u32) -> Result<(Option<String>, Vec<Export>), PeError> {
    let at = pe
        .file_offset(rva)
        .ok_or_else(|| PeError::Malformed(format!("the export directory at RVA 0x{rva:x} is outside the file")))?;
    let name_rva = u32_at(bytes, at.saturating_add(12))?;
    let base_ordinal = u32_at(bytes, at.saturating_add(16))?;
    let number_of_functions = u32_at(bytes, at.saturating_add(20))?;
    let number_of_names = u32_at(bytes, at.saturating_add(24))?;
    let functions_rva = u32_at(bytes, at.saturating_add(28))?;
    let names_rva = u32_at(bytes, at.saturating_add(32))?;
    let ordinals_rva = u32_at(bytes, at.saturating_add(36))?;
    let dll_name = match pe.file_offset(name_rva) {
        Some(o) => Some(text_at(bytes, o)?),
        None => None,
    };
    let mut exports: Vec<Export> = Vec::new();
    for i in 0..number_of_names.min(65_536) as usize {
        let name_at = pe
            .file_offset(names_rva.saturating_add(i as u32 * 4))
            .ok_or_else(|| PeError::Malformed("an export name table points outside the file".to_string()))?;
        let name_rva = u32_at(bytes, name_at)?;
        let name = match pe.file_offset(name_rva) {
            Some(o) => text_at(bytes, o)?,
            None => format!("RVA 0x{name_rva:x}"),
        };
        let ordinal_at = pe
            .file_offset(ordinals_rva.saturating_add(i as u32 * 2))
            .ok_or_else(|| PeError::Malformed("an export ordinal table points outside the file".to_string()))?;
        let index = u16_at(bytes, ordinal_at)? as u32;
        let function_at = pe
            .file_offset(functions_rva.saturating_add(index.saturating_mul(4)))
            .ok_or_else(|| PeError::Malformed("an export address table points outside the file".to_string()))?;
        let function_rva = u32_at(bytes, function_at)?;
        exports.push(Export { name, ordinal: base_ordinal.saturating_add(index), rva: function_rva });
    }
    let _ = number_of_functions;
    Ok((dll_name, exports))
}

fn count_import(total: usize) -> Result<usize, PeError> {
    if total >= MAX_IMPORTED_FUNCTIONS {
        return Err(PeError::Malformed(format!(
            "the import table lists more than {MAX_IMPORTED_FUNCTIONS} functions, which is the most this reader will build (limit {MAX_IMPORTED_FUNCTIONS})"
        )));
    }
    Ok(total.saturating_add(1))
}

/// The most base-relocation blocks one image may hold. A real binary has a few hundred.
pub const MAX_RELOC_BLOCKS: usize = 65_536;

fn read_relocations(bytes: &[u8], pe: &Pe, rva: u32, size: u32) -> Result<Vec<RelocBlock>, PeError> {
    let mut out: Vec<RelocBlock> = Vec::new();
    let mut at_rva = rva;
    let end = rva.saturating_add(size);
    while at_rva < end {
        let at = match pe.file_offset(at_rva) {
            Some(at) => at,
            None => break,
        };
        let page_rva = u32_at(bytes, at)?;
        let block_size = u32_at(bytes, at.saturating_add(4))?;
        if block_size < 8 {
            break;
        }
        if out.len() >= MAX_RELOC_BLOCKS {
            return Err(PeError::Malformed(format!(
                "the relocation table holds more than {MAX_RELOC_BLOCKS} blocks, which is the most this reader will build (limit {MAX_RELOC_BLOCKS})"
            )));
        }
        let mut entries: Vec<(u16, u16)> = Vec::new();
        let count = (block_size - 8) / 2;
        for i in 0..count.min(4096) {
            let entry_at = at.saturating_add(8).saturating_add(i as usize * 2);
            let entry = u16_at(bytes, entry_at)?;
            entries.push((entry >> 12, entry & 0x0fff));
        }
        out.push(RelocBlock { page_rva, entries });
        at_rva = at_rva.saturating_add(block_size);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;

    fn put16(v: &mut Vec<u8>, at: usize, value: u16) {
        while v.len() < at + 2 {
            v.push(0);
        }
        if let Some(slot) = v.get_mut(at..at + 2) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }

    fn put32(v: &mut Vec<u8>, at: usize, value: u32) {
        while v.len() < at + 4 {
            v.push(0);
        }
        if let Some(slot) = v.get_mut(at..at + 4) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }

    fn put64(v: &mut Vec<u8>, at: usize, value: u64) {
        while v.len() < at + 8 {
            v.push(0);
        }
        if let Some(slot) = v.get_mut(at..at + 8) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }

    fn put_bytes(v: &mut Vec<u8>, at: usize, bytes: &[u8]) {
        while v.len() < at + bytes.len() {
            v.push(0);
        }
        if let Some(slot) = v.get_mut(at..at + bytes.len()) {
            slot.copy_from_slice(bytes);
        }
    }

    fn put_str(v: &mut Vec<u8>, at: usize, text: &str) {
        while v.len() < at + text.len() + 1 {
            v.push(0);
        }
        if let Some(slot) = v.get_mut(at..at + text.len()) {
            slot.copy_from_slice(text.as_bytes());
        }
    }

    /// A PE32+ image with two sections: code at 0x1000 and data at 0x2000, an
    /// import of two functions from one library, one export and one relocation
    /// block. Small enough to read in a test and shaped like the real thing.
    fn sample() -> Vec<u8> {
        let mut v: Vec<u8> = vec![0; 0x400];
        put16(&mut v, 0, DOS_MAGIC);
        put32(&mut v, 0x3c, 0x80);
        put_str(&mut v, 0x40, "This program cannot be run in DOS mode.");
        put32(&mut v, 0x80, PE_SIGNATURE);
        let coff = 0x84;
        put16(&mut v, coff, 0x8664);
        put16(&mut v, coff + 2, 2);
        put32(&mut v, coff + 4, 0x6000_0000);
        put16(&mut v, coff + 16, 240);
        put16(&mut v, coff + 18, 0x0022);
        let opt = coff + 20;
        put16(&mut v, opt, PE32_PLUS);
        put32(&mut v, opt + 16, 0x1000);
        put64(&mut v, opt + 24, 0x1_4000_0000);
        put32(&mut v, opt + 32, 0x1000);
        put32(&mut v, opt + 36, 0x200);
        put32(&mut v, opt + 56, 0x3000);
        put32(&mut v, opt + 60, 0x400);
        put32(&mut v, opt + 64, 0x1234);
        put16(&mut v, opt + 68, 3);
        put16(&mut v, opt + 70, 0x8160);
        put32(&mut v, opt + 108, 16);
        // directory 0: exports at 0x2028, 40 bytes
        put32(&mut v, opt + 112, 0x2028);
        put32(&mut v, opt + 116, 40);
        // directory 1: imports at 0x2000, 40 bytes
        put32(&mut v, opt + 120, 0x2000);
        put32(&mut v, opt + 124, 40);
        // directory 5: base relocations at 0x2050, 12 bytes
        put32(&mut v, opt + 152, 0x2050);
        put32(&mut v, opt + 156, 12);
        let table = opt + 240;
        put_bytes(&mut v, table, b".text\0\0\0");
        put32(&mut v, table + 8, 0x100);
        put32(&mut v, table + 12, 0x1000);
        put32(&mut v, table + 16, 0x200);
        put32(&mut v, table + 20, 0x400);
        put32(&mut v, table + 36, 0x6000_0020);
        let second = table + 40;
        put_bytes(&mut v, second, b".data\0\0\0");
        put32(&mut v, second + 8, 0x80);
        put32(&mut v, second + 12, 0x2000);
        put32(&mut v, second + 16, 0x200);
        put32(&mut v, second + 20, 0x600);
        put32(&mut v, second + 36, 0xc000_0040);

        // the data section is at file 0x600, mapped at 0x2000
        let data = 0x600;
        // import descriptor at 0x2000, terminated by an empty one
        put32(&mut v, data, 0x20a0);
        put32(&mut v, data + 12, 0x2080);
        put32(&mut v, data + 16, 0x20a0);
        put32(&mut v, data + 20, 0);
        // export directory at 0x2028
        put32(&mut v, data + 0x28 + 12, 0x2070);
        put32(&mut v, data + 0x28 + 16, 1);
        put32(&mut v, data + 0x28 + 20, 1);
        put32(&mut v, data + 0x28 + 24, 1);
        put32(&mut v, data + 0x28 + 28, 0x20c0);
        put32(&mut v, data + 0x28 + 32, 0x20c8);
        put32(&mut v, data + 0x28 + 36, 0x20cc);
        // one relocation block at 0x2050: one dir64 and one absolute
        put32(&mut v, data + 0x50, 0x1000);
        put32(&mut v, data + 0x54, 12);
        put16(&mut v, data + 0x58, 0xa010);
        put16(&mut v, data + 0x5a, 0x0030);
        put_str(&mut v, data + 0x70, "sample.dll");
        put_str(&mut v, data + 0x80, "KERNEL32.dll");
        // the import name table at 0x20a0, three 64-bit entries
        put64(&mut v, data + 0xa0, 0x20e0);
        put64(&mut v, data + 0xa8, 0x20f0);
        put64(&mut v, data + 0xb0, 0);
        // export address table, name pointer table, ordinal table
        put32(&mut v, data + 0xc0, 0x1000);
        put32(&mut v, data + 0xc8, 0x2120);
        put16(&mut v, data + 0xcc, 0);
        // hint and name pairs for the two imported functions
        put16(&mut v, data + 0xe0, 0);
        put_str(&mut v, data + 0xe2, "GetStdHandle");
        put16(&mut v, data + 0xf0, 0);
        put_str(&mut v, data + 0xf2, "WriteFile");
        put_str(&mut v, data + 0x120, "Sample");
        v
    }

    #[test]
    fn a_sample_image_reads_back() {
        let pe = read(&sample()).expect("the sample is a PE file");
        assert!(pe.is_64);
        assert_eq!(pe.machine, 0x8664);
        assert_eq!(machine_name(pe.machine), "x86-64");
        assert_eq!(pe.subsystem, 3);
        assert_eq!(pe.entry_point, 0x1000);
        assert_eq!(pe.image_base, 0x1_4000_0000);
        assert_eq!(pe.number_of_sections, 2);
        assert_eq!(pe.sections.len(), 2);
        assert_eq!(pe.size_of_image, 0x3000);
        assert!(pe.stub_message);
    }

    #[test]
    fn sections_carry_their_own_permissions_and_sizes() {
        let raw = sample();
        let pe = read(&raw).expect("read");
        let text = pe.sections.first().expect("a first section");
        assert_eq!(text.name, ".text");
        assert_eq!(text.permissions(), "R-X");
        assert_eq!(text.raw_pointer, 0x400);
        assert_eq!(pe.file_offset(0x1000), Some(0x400));
        let data = pe.sections.get(1).expect("a second section");
        assert_eq!(data.name, ".data");
        assert_eq!(data.permissions(), "RW-");
        assert_eq!(pe.file_offset(0x2000), Some(0x600));
        assert_eq!(pe.file_offset(0x9000), None);
    }

    #[test]
    fn imports_are_named_per_library() {
        let pe = read(&sample()).expect("read");
        assert_eq!(pe.imports.len(), 1);
        let k = pe.imports.first().expect("one library");
        assert_eq!(k.library, "KERNEL32.dll");
        assert_eq!(k.functions, vec!["GetStdHandle".to_string(), "WriteFile".to_string()]);
        assert_eq!(pe.imported_functions(), 2);
    }

    #[test]
    fn exports_are_named_with_their_ordinal() {
        let pe = read(&sample()).expect("read");
        assert_eq!(pe.export_name.as_deref(), Some("sample.dll"));
        assert_eq!(pe.exports.len(), 1);
        let e = pe.exports.first().expect("one export");
        assert_eq!(e.name, "Sample");
        assert_eq!(e.ordinal, 1);
        assert_eq!(e.rva, 0x1000);
    }

    #[test]
    fn relocations_are_counted_by_kind() {
        let pe = read(&sample()).expect("read");
        assert_eq!(pe.relocations.len(), 1);
        assert_eq!(pe.relocation_entries(), 2);
        let report = pe.report("sample.exe", 0x1000);
        assert!(report.contains("dir64 1"), "{report}");
        assert!(report.contains("absolute 1"), "{report}");
    }

    #[test]
    fn something_that_is_not_a_pe_file_is_refused() {
        assert!(matches!(read(b"hello"), Err(PeError::NotPe(_))));
        assert!(matches!(read(&[0u8; 0x40]), Err(PeError::NotPe(_))));
        let mut v = sample();
        put32(&mut v, 0x80, 0);
        assert!(matches!(read(&v), Err(PeError::NotPe(_))));
    }

    #[test]
    fn a_file_that_stops_early_says_where() {
        let whole = sample();
        let cut = whole.get(..0x90).expect("a prefix");
        match read(cut) {
            Err(PeError::Truncated { at, .. }) => assert_eq!(at, 0x94, "the COFF header is where it stopped"),
            other => panic!("expected a truncation, got {other:?}"),
        }
    }

    #[test]
    fn an_image_with_no_export_directory_has_no_exports() {
        let mut v = sample();
        put32(&mut v, 0x84 + 20 + 112, 0);
        let pe = read(&v).expect("read");
        assert!(pe.exports.is_empty());
        assert_eq!(pe.export_name, None);
        assert!(pe.report("x.exe", v.len()).contains("exports: 0"));
    }

    #[test]
    fn the_report_states_the_numbers_it_read() {
        let pe = read(&sample()).expect("read");
        let r = pe.report("sample.exe", 0x1000);
        for line in [
            "machine: 0x8664 x86-64",
            "format: PE32+ (optional header magic 0x20b)",
            "subsystem: 3 console",
            "entry point: RVA 0x1000, file offset 0x400",
            "imports: 1 library, 2 functions",
            "exports: 1 from sample.dll",
        ] {
            assert!(r.contains(line), "missing {line:?} in\n{r}");
        }
    }
}
