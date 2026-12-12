//! squashfs version 4, the write half.
//!
//! What an AppImage's payload needs and nothing else: gzip blocks of a fixed
//! size, every file's tail in a block of its own rather than in a shared
//! fragment, no xattrs, no export table, one owner, one timestamp. The image is
//! deterministic: the same tree gives the same bytes, whatever order the caller
//! listed it in, because names are sorted and nothing in the image depends on
//! the clock.
//!
//! Two details of the layout are the reference implementation's rather than
//! anything obvious from the specification, and both are here because a reader
//! built by the same hand as this writer would agree with either choice:
//!
//!   * the directory group header is a two byte count, then two bytes of
//!     padding, then the two four byte fields - the padding sits between the
//!     short and the first int, not at the end of the header;
//!   * a directory listing ends with three bytes of padding, and those three
//!     bytes are counted in the directory's size.
//!
//! Both were found by writing an image here and having `unsquashfs` extract it,
//! and the fixture in `fixtures/squashfs/` is `mksquashfs`'s own image of the
//! same tree, which the reader is checked against.

use std::collections::BTreeMap;

use sigha_base::deflate::enc::deflate;
use sigha_inflate::adler32;

const MAGIC: u32 = 0x7371_7368;
const METADATA_SIZE: usize = 8192;
const SUPERBLOCK_BYTES: usize = 96;
const NO_FRAGMENT: u32 = 0xffff_ffff;
const NO_TABLE: u64 = u64::MAX;
const UNCOMPRESSED_DATA: u32 = 1 << 24;
/// No fragments: every file's last block is its own, which is what keeps the
/// writer from having to hold every small file in memory until a fragment fills.
const FLAG_NO_FRAGMENTS: u16 = 0x0010;
/// No xattrs, which is the same as saying there is no xattr table.
const FLAG_NO_XATTRS: u16 = 0x0200;
/// Images are padded to this, the way mksquashfs pads them.
const PADDING: usize = 4096;
const MIN_BLOCK: u32 = 4096;
const MAX_BLOCK: u32 = 1 << 20;

/// One file to put in the image, with the path it takes inside it.
pub struct File<'a> {
    /// A path with forward slashes and no leading slash. The directories above
    /// it are made from it; a directory of its own is not written.
    pub path: &'a str,
    pub bytes: &'a [u8],
    /// The unix mode to record. Nothing in the image depends on it except what a
    /// person sees when they extract it, and the launcher, which needs the
    /// program to come out executable.
    pub mode: u16,
}

/// Build an image from `files`, or say which file cannot go in it.
pub fn write(files: &[File<'_>], block_size: u32) -> Result<Vec<u8>, String> {
    if !block_size.is_power_of_two() || !(MIN_BLOCK..=MAX_BLOCK).contains(&block_size) {
        return Err(format!(
            "a block size of {block_size} is not a power of two between {MIN_BLOCK} and {MAX_BLOCK}"
        ));
    }
    if files.is_empty() {
        return Err("nothing to put in an image: no files".to_string());
    }
    let root = tree(files)?;
    let mut builder = Builder {
        block_size: block_size as usize,
        data: Vec::new(),
        inodes: Table::new(),
        dirs: Table::new(),
        next_number: 0,
    };
    let root_number = builder.number();
    let root_reference = builder.emit_dir(&root, root_number, root_number + 1)?;
    let Builder { data, inodes, dirs, next_number, .. } = builder;
    let inode_table = inodes.finish();
    let dir_table = dirs.finish();

    let mut out = Vec::with_capacity(SUPERBLOCK_BYTES + data.len() + inode_table.len() + dir_table.len() + 64);
    out.extend_from_slice(&[0u8; SUPERBLOCK_BYTES]);
    out.extend_from_slice(&data);
    let inode_table_start = out.len() as u64;
    out.extend_from_slice(&inode_table);
    let directory_table_start = out.len() as u64;
    out.extend_from_slice(&dir_table);

    // One id, zero, stored as a metadata block of its own, with the table
    // pointing at it. A metadata block with the top bit of its header set is
    // stored as it is, which for four bytes is smaller than any compressed form.
    let id_block_at = out.len() as u64;
    out.extend_from_slice(&(0x8000u16 | 4).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    let id_table_start = out.len() as u64;
    out.extend_from_slice(&id_block_at.to_le_bytes());

    let bytes_used = out.len() as u64;
    let superblock = superblock(
        next_number,
        block_size,
        root_reference,
        bytes_used,
        id_table_start,
        inode_table_start,
        directory_table_start,
    );
    out[..SUPERBLOCK_BYTES].copy_from_slice(&superblock);
    while out.len() % PADDING != 0 {
        out.push(0);
    }
    Ok(out)
}

/// The tree the paths describe, with every directory's children in name order.
#[derive(Default)]
struct Node<'a> {
    children: BTreeMap<String, Node<'a>>,
    file: Option<(&'a [u8], u16)>,
}

fn tree<'a>(files: &[File<'a>]) -> Result<Node<'a>, String> {
    let mut root = Node::default();
    for file in files {
        let path = file.path;
        if path.is_empty() || path.starts_with('/') || path.contains('\\') || path.contains("//") {
            return Err(format!("{path:?}: a path in an image has forward slashes, no leading slash and no empty part"));
        }
        let mut parts: Vec<&str> = path.split('/').collect();
        let name = parts.pop().ok_or_else(|| format!("{path:?}: no name"))?;
        if name.is_empty() {
            return Err(format!("{path:?}: a path that ends in a slash is a directory, not a file"));
        }
        let mut node = &mut root;
        for part in parts {
            if part.is_empty() {
                return Err(format!("{path:?}: an empty part in the middle of a path"));
            }
            node = node.children.entry(part.to_string()).or_default();
            if node.file.is_some() {
                return Err(format!("{path:?}: a file is already at one of the directories above it"));
            }
        }
        let slot = node.children.entry(name.to_string()).or_default();
        if slot.file.is_some() || !slot.children.is_empty() {
            return Err(format!("{path:?}: two entries with that path"));
        }
        slot.file = Some((file.bytes, file.mode));
    }
    Ok(root)
}

struct Builder {
    block_size: usize,
    data: Vec<u8>,
    inodes: Table,
    dirs: Table,
    next_number: u32,
}

impl Builder {
    fn number(&mut self) -> u32 {
        self.next_number += 1;
        self.next_number
    }

    fn emit_file(&mut self, bytes: &[u8], mode: u16, number: u32) -> Result<u64, String> {
        sigha_base::law!(limits, unclassified);
        if bytes.len() as u64 > u64::from(u32::MAX) {
            return Err(format!("a file of {} bytes needs an extended inode, which this does not write", bytes.len()));
        }
        let start = SUPERBLOCK_BYTES as u64 + self.data.len() as u64;
        sigha_base::law!(limits, unclassified);
        if start > u64::from(u32::MAX) {
            return Err("the image is past the size a basic inode can point into".to_string());
        }
        let mut sizes: Vec<u32> = Vec::new();
        for chunk in bytes.chunks(self.block_size) {
            let packed = deflate_zlib(chunk);
            if packed.len() < chunk.len() {
                self.data.extend_from_slice(&packed);
                sizes.push(packed.len() as u32);
            } else {
                self.data.extend_from_slice(chunk);
                sizes.push(chunk.len() as u32 | UNCOMPRESSED_DATA);
            }
        }
        let mut inode = Vec::with_capacity(32 + 4 * sizes.len());
        inode.extend_from_slice(&2u16.to_le_bytes()); // type: basic file
        inode.extend_from_slice(&mode.to_le_bytes());
        inode.extend_from_slice(&0u16.to_le_bytes()); // uid
        inode.extend_from_slice(&0u16.to_le_bytes()); // gid
        inode.extend_from_slice(&0u32.to_le_bytes()); // mtime
        inode.extend_from_slice(&number.to_le_bytes());
        inode.extend_from_slice(&(start as u32).to_le_bytes());
        inode.extend_from_slice(&NO_FRAGMENT.to_le_bytes());
        inode.extend_from_slice(&0u32.to_le_bytes()); // where in the fragment
        inode.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        for size in &sizes {
            inode.extend_from_slice(&size.to_le_bytes());
        }
        let (block, offset) = self.inodes.append(&inode);
        Ok((block << 16) | u64::from(offset))
    }

    /// Write everything under `node`, then its listing, then its inode, and
    /// answer the reference to that inode. Children first: a listing names its
    /// children's inodes, so they have to be written before it.
    fn emit_dir<'b>(&mut self, node: &Node<'b>, number: u32, parent: u32) -> Result<u64, String> {
        let mut children: Vec<(String, u64, u16, u32)> = Vec::with_capacity(node.children.len());
        for (name, child) in &node.children {
            let child_number = self.number();
            let (reference, kind) = match child.file {
                Some((bytes, mode)) => (self.emit_file(bytes, mode, child_number)?, 2u16),
                None => (self.emit_dir(child, child_number, number)?, 1u16),
            };
            children.push((name.clone(), reference, kind, child_number));
        }

        let mut listing: Vec<u8> = Vec::new();
        let mut at = 0;
        while at < children.len() {
            let base = children[at].3;
            let block = children[at].1 >> 16;
            let mut count = 1;
            sigha_base::law!(limits, unclassified);
            while at + count < children.len() && count < 256 {
                let next = &children[at + count];
                let delta = i64::from(next.3) - i64::from(base);
                if (next.1 >> 16) != block || !(-32_768..=32_767).contains(&delta) {
                    break;
                }
                count += 1;
            }
            listing.extend_from_slice(&((count - 1) as u16).to_le_bytes());
            listing.extend_from_slice(&[0, 0]);
            listing.extend_from_slice(&(block as u32).to_le_bytes());
            listing.extend_from_slice(&base.to_le_bytes());
            for (name, reference, kind, child_number) in &children[at..at + count] {
                let delta = i64::from(*child_number) - i64::from(base);
                sigha_base::law!(limits, unclassified);
                if name.len() > 65_536 {
                    return Err(format!("a name of {} bytes is longer than a directory entry can say", name.len()));
                }
                listing.extend_from_slice(&((reference & 0xffff) as u16).to_le_bytes());
                listing.extend_from_slice(&(delta as i16).to_le_bytes());
                listing.extend_from_slice(&kind.to_le_bytes());
                listing.extend_from_slice(&((name.len() - 1) as u16).to_le_bytes());
                listing.extend_from_slice(name.as_bytes());
            }
            at += count;
        }
        // The three bytes mksquashfs pads a listing with, counted in its size.
        listing.extend_from_slice(&[0, 0, 0]);
        sigha_base::law!(limits, unclassified);
        if listing.len() > usize::from(u16::MAX) {
            return Err(format!(
                "a directory listing of {} bytes needs an extended directory inode, which this does not write",
                listing.len()
            ));
        }
        let (start_block, offset) = self.dirs.append(&listing);
        sigha_base::law!(limits, unclassified);
        if start_block > u64::from(u32::MAX) {
            return Err("the directory table is past the size a basic inode can point into".to_string());
        }
        let subdirectories = node.children.values().filter(|child| child.file.is_none()).count() as u32;

        let mut inode = Vec::with_capacity(32);
        inode.extend_from_slice(&1u16.to_le_bytes()); // type: basic directory
        inode.extend_from_slice(&0o755u16.to_le_bytes());
        inode.extend_from_slice(&0u16.to_le_bytes()); // uid
        inode.extend_from_slice(&0u16.to_le_bytes()); // gid
        inode.extend_from_slice(&0u32.to_le_bytes()); // mtime
        inode.extend_from_slice(&number.to_le_bytes());
        inode.extend_from_slice(&(start_block as u32).to_le_bytes());
        // A directory links to itself, to its parent, and to each subdirectory.
        inode.extend_from_slice(&(2 + subdirectories).to_le_bytes());
        inode.extend_from_slice(&(listing.len() as u16).to_le_bytes());
        inode.extend_from_slice(&offset.to_le_bytes());
        inode.extend_from_slice(&parent.to_le_bytes());
        let (block, offset) = self.inodes.append(&inode);
        Ok((block << 16) | u64::from(offset))
    }
}

/// One table of metadata blocks, written as it grows.
///
/// A reference into a table is the byte offset of the block it starts in and the
/// position inside that block once it is decompressed. Blocks that are full are
/// compressed at once, so the offset of the block being written is the size of
/// everything written before it, and that is known at the moment an entry is
/// appended.
struct Table {
    done: Vec<u8>,
    current: Vec<u8>,
}

impl Table {
    fn new() -> Table {
        Table { done: Vec::new(), current: Vec::new() }
    }

    fn append(&mut self, bytes: &[u8]) -> (u64, u16) {
        let block = self.done.len() as u64;
        let offset = self.current.len() as u16;
        self.current.extend_from_slice(bytes);
        while self.current.len() >= METADATA_SIZE {
            self.flush(METADATA_SIZE);
        }
        (block, offset)
    }

    fn flush(&mut self, n: usize) {
        let body: Vec<u8> = self.current.drain(..n).collect();
        let packed = deflate_zlib(&body);
        if packed.len() >= body.len() {
            self.done.extend_from_slice(&(0x8000u16 | body.len() as u16).to_le_bytes());
            self.done.extend_from_slice(&body);
        } else {
            self.done.extend_from_slice(&(packed.len() as u16).to_le_bytes());
            self.done.extend_from_slice(&packed);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if !self.current.is_empty() {
            let n = self.current.len();
            self.flush(n);
        }
        self.done
    }
}

/// A zlib stream, which is what a squashfs block is: the two byte header, the
/// deflate body, and the checksum of what went in.
fn deflate_zlib(data: &[u8]) -> Vec<u8> {
    let body = deflate(data);
    let mut out = Vec::with_capacity(body.len() + 6);
    // 0x78 0x9c: deflate, a 32 KiB window, default compression. The pair is
    // chosen so that it divides by 31, which is the check zlib readers make.
    out.push(0x78);
    out.push(0x9c);
    out.extend_from_slice(&body);
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn superblock(
    inodes: u32,
    block_size: u32,
    root_inode: u64,
    bytes_used: u64,
    id_table_start: u64,
    inode_table_start: u64,
    directory_table_start: u64,
) -> [u8; SUPERBLOCK_BYTES] {
    let mut out = [0u8; SUPERBLOCK_BYTES];
    put32(&mut out, 0, MAGIC);
    put32(&mut out, 4, inodes);
    put32(&mut out, 8, 0); // mkfs_time: zero, so two builds of one tree agree
    put32(&mut out, 12, block_size);
    put32(&mut out, 16, 0); // fragments
    put16(&mut out, 20, 1); // gzip
    put16(&mut out, 22, block_size.trailing_zeros() as u16);
    put16(&mut out, 24, FLAG_NO_FRAGMENTS | FLAG_NO_XATTRS);
    put16(&mut out, 26, 1); // one id
    put16(&mut out, 28, 4); // version major
    put16(&mut out, 30, 0); // version minor
    put64(&mut out, 32, root_inode);
    put64(&mut out, 40, bytes_used);
    put64(&mut out, 48, id_table_start);
    put64(&mut out, 56, NO_TABLE); // xattr table
    put64(&mut out, 64, inode_table_start);
    put64(&mut out, 72, directory_table_start);
    put64(&mut out, 80, NO_TABLE); // fragment table
    put64(&mut out, 88, NO_TABLE); // export table
    out
}

fn put16(out: &mut [u8], at: usize, value: u16) {
    out[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put32(out: &mut [u8], at: usize, value: u32) {
    out[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put64(out: &mut [u8], at: usize, value: u64) {
    out[at..at + 8].copy_from_slice(&value.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Image, Kind};

    fn tree() -> Vec<(String, Vec<u8>, u16)> {
        vec![
            ("NOTICE".to_string(), b"hello\n".to_vec(), 0o644),
            ("EMPTY".to_string(), Vec::new(), 0o644),
            ("assets/fonts/big.bin".to_string(), b"0123456789abcdef".repeat(64 * 140), 0o644),
            ("assets/fonts/small.bin".to_string(), (0u8..100).collect(), 0o644),
            ("assets/fonts/عربي.txt".to_string(), "ملف عربي\n".as_bytes().to_vec(), 0o644),
            ("usr/bin/sigha".to_string(), b"#!/bin/sh\necho hi\n".to_vec(), 0o755),
        ]
    }

    fn files<'a>(tree: &'a [(String, Vec<u8>, u16)]) -> Vec<File<'a>> {
        tree.iter()
            .map(|(path, bytes, mode)| File { path, bytes, mode: *mode })
            .collect()
    }

    #[test]
    fn an_image_reads_back_as_the_tree_it_was_built_from() {
        let tree = tree();
        let image = write(&files(&tree), 131_072).unwrap();
        let read = Image::open(&image).unwrap();
        let mut paths: Vec<(String, Kind, u64)> = read
            .entries()
            .unwrap()
            .into_iter()
            .map(|e| (e.path, e.kind, e.size))
            .collect();
        paths.sort();
        let mut want: Vec<(String, Kind, u64)> = tree
            .iter()
            .map(|(path, bytes, _)| (path.clone(), Kind::File, bytes.len() as u64))
            .collect();
        want.push(("assets".to_string(), Kind::Dir, 0));
        want.push(("assets/fonts".to_string(), Kind::Dir, 0));
        want.push(("usr".to_string(), Kind::Dir, 0));
        want.push(("usr/bin".to_string(), Kind::Dir, 0));
        want.sort();
        assert_eq!(paths, want);
        for (path, bytes, _) in &tree {
            assert_eq!(&read.read(path).unwrap(), bytes, "{path}");
        }
    }

    #[test]
    fn the_same_tree_twice_is_the_same_bytes() {
        let tree = tree();
        let one = write(&files(&tree), 131_072).unwrap();
        let two = write(&files(&tree), 131_072).unwrap();
        assert_eq!(one, two);
        assert_eq!(one.len() % PADDING, 0);
        // And the order the caller listed them in does not matter.
        let mut reversed = tree.clone();
        reversed.reverse();
        assert_eq!(write(&files(&reversed), 131_072).unwrap(), one);
    }

    #[test]
    fn a_tree_of_one_empty_file_is_still_an_image() {
        let one = vec![("a".to_string(), Vec::new(), 0o644)];
        let image = write(&files(&one), 4096).unwrap();
        let read = Image::open(&image).unwrap();
        assert_eq!(read.read("a").unwrap(), b"");
    }

    #[test]
    fn a_path_that_cannot_be_a_name_is_refused_by_name() {
        let bad = vec![("/etc/passwd".to_string(), b"x".to_vec(), 0o644)];
        assert!(write(&files(&bad), 131_072).unwrap_err().contains("no leading slash"));
        let bad = vec![("a//b".to_string(), b"x".to_vec(), 0o644)];
        assert!(write(&files(&bad), 131_072).unwrap_err().contains("no empty part"));
        let bad = vec![("a/".to_string(), b"x".to_vec(), 0o644)];
        assert!(write(&files(&bad), 131_072).unwrap_err().contains("ends in a slash"));
        let twice = vec![
            ("a".to_string(), b"x".to_vec(), 0o644),
            ("a".to_string(), b"y".to_vec(), 0o644),
        ];
        assert!(write(&files(&twice), 131_072).unwrap_err().contains("two entries"));
        let both = vec![
            ("a".to_string(), b"x".to_vec(), 0o644),
            ("a/b".to_string(), b"y".to_vec(), 0o644),
        ];
        assert!(write(&files(&both), 131_072).unwrap_err().contains("a file is already"));
    }

    #[test]
    fn a_block_size_that_is_not_a_power_of_two_is_refused() {
        let tree = tree();
        assert!(write(&files(&tree), 100_000).unwrap_err().contains("not a power of two"));
        assert!(write(&files(&tree), 512).unwrap_err().contains("not a power of two"));
    }
}
