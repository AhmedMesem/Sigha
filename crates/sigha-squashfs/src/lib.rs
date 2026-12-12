//! squashfs version 4, the read half.
//!
//! An AppImage's payload is a squashfs image, and this reads one: the superblock,
//! the metadata blocks, the inode and directory tables, and the fragment table,
//! which is everything needed to list a tree and get a file's bytes out of it.
//! Writing one is the other half, in `write.rs`.
//!
//! Only gzip is read, because it is the only compression the writer writes and
//! the only one an image built here will ever be. A superblock that names any
//! other compressor is refused by name rather than read as though it were gzip.
//!
//! The structures are the ones in the squashfs 4.0 layout, and the fixture in
//! `fixtures/squashfs/` is an image `mksquashfs` wrote, so the reading here is
//! checked against the reference implementation's own output rather than against
//! the writing beside it.

pub mod appimage;
mod write;

pub use write::{write, File};

use sigha_inflate::zlib_inflate;

/// "hsqs", little endian, the first four bytes of every image.
pub const MAGIC: [u8; 4] = *b"hsqs";

/// The most bytes one metadata block holds before it is compressed.
const METADATA_SIZE: usize = 8192;

/// A metadata block's header: the top bit says the block is stored as it is.
const UNCOMPRESSED_METADATA: u16 = 0x8000;

/// A data block's size field: the top bit says the block is stored as it is, and
/// the low 24 bits are its size. A size of zero is a sparse block, all zeros.
const UNCOMPRESSED_DATA: u32 = 1 << 24;

/// A file inode with this in its fragment field has no fragment: its last bytes
/// are in a block of its own.
const NO_FRAGMENT: u32 = 0xffff_ffff;

/// A table that is not there.
const NO_TABLE: u64 = u64::MAX;

/// How deep a tree may be walked. Nothing packaged here is deep, and the limit
/// means a directory that somehow lists itself ends the walk instead of it.
const MAX_DEPTH: u8 = 32;

pub const SUPERBLOCK_BYTES: usize = 96;

/// What the superblock says about the image.
#[derive(Clone, Copy, Debug)]
pub struct Superblock {
    pub inode_count: u32,
    pub block_size: u32,
    pub fragment_count: u32,
    pub compression: u16,
    pub flags: u16,
    pub id_count: u16,
    pub root_inode: u64,
    pub bytes_used: u64,
    pub inode_table_start: u64,
    pub directory_table_start: u64,
    pub fragment_table_start: u64,
}

/// One path in the tree, as the directory tables list it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub kind: Kind,
    pub size: u64,
    /// The mode the inode records. Only the executable bit is acted on by the
    /// launcher; it is here so that a file the image calls a program comes out
    /// of it executable.
    pub mode: u16,
}

/// What a path is. Only the three this writer makes are named; a device node or
/// a socket in an image is listed as `Other` rather than refused, because a
/// listing that stops at one is less useful than one that names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Dir,
    File,
    Other,
}

#[derive(Debug)]
pub struct Image<'a> {
    bytes: &'a [u8],
    pub superblock: Superblock,
}

impl<'a> Image<'a> {
    /// Read the superblock and check what can be checked without walking.
    pub fn open(bytes: &'a [u8]) -> Result<Image<'a>, String> {
        // The magic is checked first, and only once there are four bytes to
        // read: a file that opens with something other than hsqs is not a
        // squashfs image whatever its length, and calling a short text file
        // "too short" sends the reader looking for the wrong thing.
        if bytes.len() >= MAGIC.len() && bytes.get(0..4) != Some(MAGIC.as_slice()) {
            return Err("not a squashfs image: it does not open with the four bytes hsqs".to_string());
        }
        if bytes.len() < SUPERBLOCK_BYTES {
            return Err(format!("{} bytes is too short to be a squashfs image: the superblock alone is {SUPERBLOCK_BYTES}", bytes.len()));
        }
        let major = u16_at(bytes, 28).ok_or("the superblock is cut short")?;
        let minor = u16_at(bytes, 30).ok_or("the superblock is cut short")?;
        if major != 4 || minor != 0 {
            return Err(format!("squashfs {major}.{minor}, and this reads 4.0"));
        }
        let superblock = Superblock {
            inode_count: u32_at(bytes, 4).ok_or("the superblock is cut short")?,
            block_size: u32_at(bytes, 12).ok_or("the superblock is cut short")?,
            fragment_count: u32_at(bytes, 16).ok_or("the superblock is cut short")?,
            compression: u16_at(bytes, 20).ok_or("the superblock is cut short")?,
            flags: u16_at(bytes, 24).ok_or("the superblock is cut short")?,
            id_count: u16_at(bytes, 26).ok_or("the superblock is cut short")?,
            root_inode: u64_at(bytes, 32).ok_or("the superblock is cut short")?,
            bytes_used: u64_at(bytes, 40).ok_or("the superblock is cut short")?,
            inode_table_start: u64_at(bytes, 64).ok_or("the superblock is cut short")?,
            directory_table_start: u64_at(bytes, 72).ok_or("the superblock is cut short")?,
            fragment_table_start: u64_at(bytes, 80).ok_or("the superblock is cut short")?,
        };
        // 1 is gzip. The writer writes nothing else, and reading another
        // compressor's blocks as gzip would fail somewhere further in with a
        // message about deflate that says nothing about the image.
        if superblock.compression != 1 {
            return Err(format!(
                "the image is compressed with compressor {}, and this reads 1, which is gzip",
                superblock.compression
            ));
        }
        if superblock.block_size == 0 || !superblock.block_size.is_power_of_two() {
            return Err(format!("a block size of {} is not a power of two", superblock.block_size));
        }
        if superblock.bytes_used > bytes.len() as u64 {
            return Err(format!(
                "the superblock says {} bytes are used and the image is {} bytes, so it is cut short",
                superblock.bytes_used,
                bytes.len()
            ));
        }
        Ok(Image { bytes, superblock })
    }

    /// Every path under the root, depth first, directories before what is in them.
    pub fn entries(&self) -> Result<Vec<Entry>, String> {
        let mut out = Vec::new();
        let root = self.inode(self.superblock.root_inode)?;
        match root.data {
            Data::Dir(dir) => self.walk(&dir, String::new(), &mut out, 0)?,
            _ => return Err("the root inode is not a directory".to_string()),
        }
        Ok(out)
    }

    /// The bytes of the file at `path`, which is the path `entries` gave.
    pub fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        let mut at = self.superblock.root_inode;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            let inode = self.inode(at)?;
            let Data::Dir(dir) = inode.data else {
                return Err(format!("{part} is under something that is not a directory"));
            };
            let children = self.children(&dir)?;
            let found = children.iter().find(|(name, _, _)| name == part);
            match found {
                Some((_, reference, _)) => at = *reference,
                None => return Err(format!("no {part} in the directory above it")),
            }
        }
        let inode = self.inode(at)?;
        match inode.data {
            Data::File(file) => self.file_bytes(&file),
            Data::Dir(_) => Err(format!("{path} is a directory, not a file")),
            Data::Other => Err(format!("{path} is not a file this reads")),
        }
    }

    fn walk(&self, dir: &DirData, prefix: String, out: &mut Vec<Entry>, depth: u8) -> Result<(), String> {
        sigha_base::law!(limits, witness, "a comparison on parsed values; the witness must name the input that crosses it and one that does not");
        if depth > MAX_DEPTH {
            return Err(format!("{prefix}: deeper than {MAX_DEPTH} directories"));
        }
        for (name, reference, _kind) in self.children(dir)? {
            let path = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            let inode = self.inode(reference)?;
            let mode = inode.mode;
            match inode.data {
                Data::Dir(inner) => {
                    out.push(Entry { path: path.clone(), kind: Kind::Dir, size: 0, mode });
                    self.walk(&inner, path, out, depth + 1)?;
                }
                Data::File(file) => {
                    out.push(Entry { path, kind: Kind::File, size: file.file_size, mode });
                }
                Data::Other => out.push(Entry { path, kind: Kind::Other, size: 0, mode }),
            }
        }
        Ok(())
    }

    /// The entries of one directory, as its listing in the directory table.
    fn children(&self, dir: &DirData) -> Result<Vec<(String, u64, u16)>, String> {
        let mut meta = self.meta_at(
            self.superblock.directory_table_start,
            u64::from(dir.start_block),
            dir.offset,
        )?;
        let mut left = usize::try_from(dir.file_size).map_err(|_| "a directory size that does not fit".to_string())?;
        let mut out = Vec::new();
        // A listing is a run of groups: a header of twelve bytes and then that
        // many entries. The last up to three bytes are padding to a four byte
        // boundary and are counted in the size, so a remainder under the size of
        // a header is the end of the listing rather than a group.
        while left >= 12 {
            let count = usize::try_from(meta.u32()?).map_err(|_| "a directory group with more entries than fit".to_string())? + 1;
            let start_block = meta.u32()?;
            let _inode_number = meta.u32()?;
            left -= 12;
            for _ in 0..count {
                let offset = meta.u16()?;
                let _inode_offset = meta.u16()?;
                let kind = meta.u16()?;
                let name_len = usize::from(meta.u16()?) + 1;
                let name = meta.read(name_len)?;
                left = left.saturating_sub(8 + name_len);
                let reference = (u64::from(start_block) << 16) | u64::from(offset);
                out.push((String::from_utf8_lossy(&name).into_owned(), reference, kind));
            }
        }
        Ok(out)
    }

    fn inode(&self, reference: u64) -> Result<Inode, String> {
        let mut meta = self.meta_at(
            self.superblock.inode_table_start,
            reference >> 16,
            (reference & 0xffff) as u16,
        )?;
        let kind = meta.u16()?;
        let mode = meta.u16()?;
        let _uid = meta.u16()?;
        let _gid = meta.u16()?;
        let mtime = meta.u32()?;
        let number = meta.u32()?;
        let data = match kind {
            1 => {
                let start_block = meta.u32()?;
                let _nlink = meta.u32()?;
                let file_size = u32::from(meta.u16()?);
                let offset = meta.u16()?;
                let parent = meta.u32()?;
                Data::Dir(DirData { start_block, offset, file_size, parent })
            }
            8 => {
                let _nlink = meta.u32()?;
                let file_size = meta.u32()?;
                let start_block = meta.u32()?;
                let parent = meta.u32()?;
                let _index_count = meta.u16()?;
                let offset = meta.u16()?;
                let _xattr = meta.u32()?;
                Data::Dir(DirData { start_block, offset, file_size, parent })
            }
            2 => {
                let start_block = u64::from(meta.u32()?);
                let fragment = meta.u32()?;
                let offset = meta.u32()?;
                let file_size = u64::from(meta.u32()?);
                let blocks = self.block_list(&mut meta, file_size, fragment)?;
                Data::File(FileData { start_block, file_size, fragment, offset, blocks, sparse: 0 })
            }
            9 => {
                let start_block = meta.u64()?;
                let file_size = meta.u64()?;
                let sparse = meta.u64()?;
                let _nlink = meta.u32()?;
                let fragment = meta.u32()?;
                let offset = meta.u32()?;
                let _xattr = meta.u32()?;
                let blocks = self.block_list(&mut meta, file_size, fragment)?;
                Data::File(FileData { start_block, file_size, fragment, offset, blocks, sparse })
            }
            _ => Data::Other,
        };
        Ok(Inode { kind, mode, mtime, number, data })
    }

    /// How many blocks a file has in its own block list.
    ///
    /// A file whose tail is in a fragment has a block for each whole block and
    /// none for the tail; a file with no fragment has a block for the tail too,
    /// even when that tail is shorter than a block.
    fn block_list(&self, meta: &mut Meta<'a>, file_size: u64, fragment: u32) -> Result<Vec<u32>, String> {
        let block = u64::from(self.superblock.block_size);
        let count = if fragment == NO_FRAGMENT {
            file_size.div_ceil(block)
        } else {
            file_size / block
        };
        if count > 1 << 24 {
            return Err(format!("a file of {file_size} bytes is more blocks than this reads"));
        }
        let mut out = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
        for _ in 0..count {
            out.push(meta.u32()?);
        }
        Ok(out)
    }

    fn file_bytes(&self, file: &FileData) -> Result<Vec<u8>, String> {
        let block = usize::try_from(self.superblock.block_size).unwrap_or(0);
        let want = usize::try_from(file.file_size).map_err(|_| "a file size that does not fit".to_string())?;
        let mut out = Vec::with_capacity(want.min(1 << 24));
        let mut at = file.start_block;
        for &size in &file.blocks {
            if size == 0 {
                // A sparse block is a hole in the file: its bytes are zeros and it
                // takes no room in the image.
                out.resize(out.len() + block, 0);
                continue;
            }
            let on_disk = usize::try_from(size & 0x00ff_ffff).unwrap_or(0);
            let from = usize::try_from(at).map_err(|_| "a block offset that does not fit".to_string())?;
            let body = self
                .bytes
                .get(from..from + on_disk)
                .ok_or_else(|| format!("a data block at {at} runs past the end of the image"))?;
            if size & UNCOMPRESSED_DATA != 0 {
                out.extend_from_slice(body);
            } else {
                let plain = zlib_inflate(body, block).map_err(|e| format!("a data block at {at} does not decompress: {e:?}"))?;
                out.extend_from_slice(&plain);
            }
            at += u64::from(on_disk as u32);
        }
        if file.fragment != NO_FRAGMENT {
            let tail = want.saturating_sub(out.len());
            if tail > 0 {
                let fragment = self.fragment(file.fragment)?;
                let from = usize::try_from(file.offset).unwrap_or(0);
                sigha_base::law!(limits, witness, "the operands come from the file; the witness must be an input that makes it return None");
                let end = from.checked_add(tail).ok_or("a fragment offset that does not fit")?;
                let body = fragment
                    .get(from..end)
                    .ok_or_else(|| format!("the fragment at {} is {} bytes and the file needs {tail} bytes at {from}", file.fragment, fragment.len()))?;
                out.extend_from_slice(body);
            }
        }
        out.truncate(want);
        if out.len() != want {
            return Err(format!("{} bytes came out of a file of {want}", out.len()));
        }
        Ok(out)
    }

    /// One fragment block, decompressed. Read on demand: a listing needs none of
    /// them, and an image can carry thousands.
    fn fragment(&self, index: u32) -> Result<Vec<u8>, String> {
        if self.superblock.fragment_table_start == NO_TABLE || index >= self.superblock.fragment_count {
            return Err(format!("the image has no fragment {index}"));
        }
        // The fragment table is an index of pointers to metadata blocks, each of
        // which holds 512 entries of sixteen bytes.
        let per_block = (METADATA_SIZE / 16) as u64;
        let block = u64::from(index) / per_block;
        let slot = usize::try_from(u64::from(index) % per_block).unwrap_or(0);
        let pointer_at = self.superblock.fragment_table_start + block * 8;
        let at = usize::try_from(pointer_at).map_err(|_| "a fragment table offset that does not fit".to_string())?;
        let pointer = u64_at(self.bytes, at).ok_or("the fragment table runs past the end of the image")?;
        let mut meta = Meta::new(self.bytes, pointer)?;
        meta.skip(slot * 16)?;
        let start = meta.u64()?;
        let size = meta.u32()?;
        let _unused = meta.u32()?;
        let on_disk = usize::try_from(size & 0x00ff_ffff).unwrap_or(0);
        let from = usize::try_from(start).map_err(|_| "a fragment offset that does not fit".to_string())?;
        let body = self
            .bytes
            .get(from..from + on_disk)
            .ok_or_else(|| format!("the fragment block at {start} runs past the end of the image"))?;
        if size & UNCOMPRESSED_DATA != 0 {
            Ok(body.to_vec())
        } else {
            zlib_inflate(body, usize::try_from(self.superblock.block_size).unwrap_or(0))
                .map_err(|e| format!("the fragment block at {start} does not decompress: {e:?}"))
        }
    }

    /// A metadata reader positioned inside one block of a table.
    ///
    /// An inode reference names a block by its offset from the start of the
    /// table and a position inside that block once it is decompressed, so the
    /// two are applied here rather than by the callers.
    fn meta_at(&self, table: u64, block: u64, offset: u16) -> Result<Meta<'a>, String> {
        sigha_base::law!(limits, witness, "the operands come from the file; the witness must be an input that makes it return None");
        let at = table.checked_add(block).ok_or("a table offset that does not fit")?;
        let mut meta = Meta::new(self.bytes, at)?;
        meta.skip(usize::from(offset))?;
        Ok(meta)
    }
}

struct Inode {
    #[allow(dead_code)]
    kind: u16,
    #[allow(dead_code)]
    mode: u16,
    #[allow(dead_code)]
    mtime: u32,
    #[allow(dead_code)]
    number: u32,
    data: Data,
}

enum Data {
    Dir(DirData),
    File(FileData),
    Other,
}

struct DirData {
    start_block: u32,
    offset: u16,
    file_size: u32,
    #[allow(dead_code)]
    parent: u32,
}

struct FileData {
    start_block: u64,
    file_size: u64,
    fragment: u32,
    offset: u32,
    blocks: Vec<u32>,
    #[allow(dead_code)]
    sparse: u64,
}

/// Reads across metadata block boundaries, which a table entry is allowed to.
struct Meta<'a> {
    bytes: &'a [u8],
    at: usize,
    block: Vec<u8>,
    pos: usize,
}

impl<'a> Meta<'a> {
    fn new(bytes: &'a [u8], at: u64) -> Result<Meta<'a>, String> {
        let at = usize::try_from(at).map_err(|_| "a metadata block offset that does not fit".to_string())?;
        let mut meta = Meta { bytes, at, block: Vec::new(), pos: 0 };
        meta.next_block()?;
        Ok(meta)
    }

    fn next_block(&mut self) -> Result<(), String> {
        let header = u16_at(self.bytes, self.at)
            .ok_or_else(|| format!("a metadata block header at {} runs past the end of the image", self.at))?;
        let size = usize::from(header & 0x7fff);
        let raw = header & UNCOMPRESSED_METADATA != 0;
        let body = self
            .bytes
            .get(self.at + 2..self.at + 2 + size)
            .ok_or_else(|| format!("the metadata block at {} runs past the end of the image", self.at))?;
        self.block = if raw {
            body.to_vec()
        } else {
            zlib_inflate(body, METADATA_SIZE)
                .map_err(|e| format!("the metadata block at {} does not decompress: {e:?}", self.at))?
        };
        if self.block.len() > METADATA_SIZE {
            return Err(format!("a metadata block of {} bytes is larger than {METADATA_SIZE}", self.block.len()));
        }
        self.at += 2 + size;
        self.pos = 0;
        Ok(())
    }

    fn skip(&mut self, n: usize) -> Result<(), String> {
        if self.pos + n > self.block.len() {
            return Err(format!("a position {n} bytes into a block of {} bytes", self.block.len()));
        }
        self.pos += n;
        Ok(())
    }

    fn read(&mut self, n: usize) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            if self.pos >= self.block.len() {
                self.next_block()?;
                continue;
            }
            let want = (n - out.len()).min(self.block.len() - self.pos);
            out.extend_from_slice(&self.block[self.pos..self.pos + want]);
            self.pos += want;
        }
        Ok(out)
    }

    fn u16(&mut self) -> Result<u16, String> {
        let bytes = self.read(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes = self.read(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let bytes = self.read(8)?;
        let mut eight = [0u8; 8];
        eight.copy_from_slice(&bytes);
        Ok(u64::from_le_bytes(eight))
    }
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let slice = bytes.get(at..at + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let slice = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    let slice = bytes.get(at..at + 8)?;
    let mut eight = [0u8; 8];
    eight.copy_from_slice(slice);
    Some(u64::from_le_bytes(eight))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image `mksquashfs` wrote: gzip blocks of 128 KiB, fragments on, no
    /// xattrs, every file owned by root, and one fixed timestamp, so the bytes are
    /// the same on every machine. `fixtures/squashfs/make.sh` is the command.
    const FIXTURE: &[u8] = include_bytes!("../../../fixtures/squashfs/v4-gzip-128k.sqfs");

    /// The pattern `make.sh` writes into big.bin, two blocks of it.
    fn big() -> Vec<u8> {
        let line: Vec<u8> = b"0123456789abcdef".repeat(64);
        line.repeat(140)
    }

    #[test]
    fn the_superblock_says_what_the_image_is() {
        let image = Image::open(FIXTURE).unwrap();
        assert_eq!(image.superblock.block_size, 131_072);
        assert_eq!(image.superblock.compression, 1);
        assert_eq!(image.superblock.fragment_count, 1);
        assert_eq!(image.superblock.inode_count, 11);
    }

    #[test]
    fn every_path_in_the_image_is_listed_once() {
        let image = Image::open(FIXTURE).unwrap();
        let entries = image.entries().unwrap();
        let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "EMPTY",
                "NOTICE",
                "assets",
                "assets/fonts",
                "assets/fonts/big.bin",
                "assets/fonts/small.bin",
                "assets/fonts/عربي.txt",
                "usr",
                "usr/bin",
                "usr/bin/sigha",
            ]
        );
        let big = entries.iter().find(|e| e.path == "assets/fonts/big.bin").unwrap();
        assert_eq!(big.kind, Kind::File);
        assert_eq!(big.size, 143_360);
    }

    #[test]
    fn every_file_reads_back_byte_for_byte() {
        let image = Image::open(FIXTURE).unwrap();
        // In a block of its own, more than one block long.
        assert_eq!(image.read("assets/fonts/big.bin").unwrap(), big());
        // In a fragment: one that shares a fragment block with three others, and
        // one that is empty.
        assert_eq!(image.read("NOTICE").unwrap(), b"hello\n");
        assert_eq!(image.read("EMPTY").unwrap(), b"");
        assert_eq!(image.read("assets/fonts/small.bin").unwrap(), (0u8..100).collect::<Vec<u8>>());
        // A name that is not ASCII, which is what the app's own files look like.
        assert_eq!(image.read("assets/fonts/عربي.txt").unwrap(), "ملف عربي\n".as_bytes());
        assert_eq!(image.read("usr/bin/sigha").unwrap(), b"#!/bin/sh\necho hi\n");
    }

    #[test]
    fn a_directory_is_not_a_file_and_a_missing_path_says_which_part_is_missing() {
        let image = Image::open(FIXTURE).unwrap();
        assert!(image.read("assets").unwrap_err().contains("is a directory"));
        assert!(image.read("assets/nope").unwrap_err().contains("no nope"));
    }

    #[test]
    fn something_that_is_not_an_image_is_refused_by_name() {
        assert!(Image::open(b"").unwrap_err().contains("too short"));
        assert!(Image::open(b"not a squashfs image at all, no").unwrap_err().contains("hsqs"));
        // The same image with the version bytes changed says which version it read.
        let mut other = FIXTURE.to_vec();
        other[28] = 3;
        assert!(Image::open(&other).unwrap_err().contains("squashfs 3.0"));
        // And one cut into the bytes it uses is cut short rather than read past
        // its end. The fixture is 4096 bytes of which 957 are used - mksquashfs
        // pads the file to a four kilobyte boundary - so dropping the last byte
        // of the file drops padding and the image is still whole. The slice has
        // to go below bytes_used to be the case this line names.
        let used = usize::try_from(Image::open(FIXTURE).unwrap().superblock.bytes_used).unwrap();
        let short = &FIXTURE[..used - 1];
        assert!(Image::open(short).unwrap_err().contains("cut short"));
    }
}
