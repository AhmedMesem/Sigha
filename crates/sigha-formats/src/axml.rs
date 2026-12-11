//! Compiled Android XML: the binary form a package carries its manifest in.
//!
//! An application package does not hold a manifest a person can read. It holds
//! the same document as a flat sequence of chunks: a string pool that every
//! other chunk refers to by number, a table of the platform attribute numbers
//! those strings stand for, then the elements themselves as start and end
//! markers. The system reads it with a pull parser and never looks at text, so
//! the file has to be built in that shape rather than converted from a
//! document.
//!
//! Three things in here are easy to get wrong and expensive when wrong. The
//! string pool stores each string twice over: its length in characters, then
//! its length in bytes, then the bytes. An attribute is only recognised as a
//! platform attribute when its name string is in the resource table with the
//! platform's own number, so a wrong number is not a wrong label, it is an
//! attribute the system silently ignores. And every chunk's size includes its
//! own header, which is why the sizes are computed as they are written instead
//! of being filled in afterwards.

use std::collections::HashMap;

/// The one namespace a package manifest needs. An attribute in it is a
/// platform attribute; an attribute outside it is a plain one, and the system
/// reads it as text.
pub const ANDROID_NS: &str = "http://schemas.android.com/apk/res/android";

/// The platform attributes this build writes.
///
/// The numbers are the platform's public resource numbers, which are frozen:
/// they are how an installed package's manifest is understood by a system that
/// has no idea what wrote it. They are named here so no call site carries a
/// bare hex number that nobody can check.
pub mod attr {
    pub const THEME: u32 = 0x0101_0000;
    pub const LABEL: u32 = 0x0101_0001;
    pub const ICON: u32 = 0x0101_0002;
    pub const NAME: u32 = 0x0101_0003;
    pub const PERMISSION: u32 = 0x0101_0006;
    pub const HAS_CODE: u32 = 0x0101_000c;
    pub const ENABLED: u32 = 0x0101_000e;
    pub const DEBUGGABLE: u32 = 0x0101_000f;
    pub const EXPORTED: u32 = 0x0101_0010;
    pub const SCREEN_ORIENTATION: u32 = 0x0101_001e;
    pub const CONFIG_CHANGES: u32 = 0x0101_001f;
    pub const DESCRIPTION: u32 = 0x0101_0020;
    pub const VALUE: u32 = 0x0101_0024;
    pub const RESOURCE: u32 = 0x0101_0025;
    pub const MIN_SDK_VERSION: u32 = 0x0101_020c;
    pub const VERSION_CODE: u32 = 0x0101_021b;
    pub const VERSION_NAME: u32 = 0x0101_021c;
    pub const TARGET_SDK_VERSION: u32 = 0x0101_0270;
}

const TYPE_XML: u16 = 0x0003;
const TYPE_STRING_POOL: u16 = 0x0001;
const TYPE_RESOURCE_MAP: u16 = 0x0180;
const TYPE_START_NAMESPACE: u16 = 0x0100;
const TYPE_END_NAMESPACE: u16 = 0x0101;
const TYPE_START_ELEMENT: u16 = 0x0102;
const TYPE_END_ELEMENT: u16 = 0x0103;

/// Where a chunk has no comment, no namespace, or no raw text for a value.
const NONE: u32 = 0xffff_ffff;

/// The types a value can carry. The numbers are the platform's own, and they
/// are not a choice: the system switches on them.
const DATA_STRING: u8 = 0x03;
const DATA_INT_DEC: u8 = 0x10;
const DATA_INT_HEX: u8 = 0x11;
const DATA_INT_BOOLEAN: u8 = 0x12;

/// What an attribute carries.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Text, which is also kept as the raw value so a reader that only shows
    /// the file still shows what it said.
    Text(String),
    Bool(bool),
    Int(i32),
    /// A number written in hex, which is how a set of flags is read.
    Hex(u32),
}

/// One attribute of an element.
#[derive(Clone, Debug, PartialEq)]
pub struct Attr {
    /// In the platform's namespace. A plain attribute, such as the package
    /// name, is written with this false and no namespace at all.
    pub android: bool,
    pub name: String,
    pub value: Value,
    /// The platform's number for this attribute, or zero when it has none.
    pub id: u32,
}

/// One element and what is inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<Attr>,
    pub children: Vec<Node>,
}

impl Node {
    pub fn new(name: &str) -> Node {
        Node { name: name.to_string(), attrs: Vec::new(), children: Vec::new() }
    }

    pub fn attr(mut self, name: &str, id: u32, value: Value) -> Node {
        self.attrs.push(Attr { android: true, name: name.to_string(), value, id });
        self
    }

    /// An attribute outside the platform's namespace, which the system reads as
    /// text rather than as something it acts on.
    pub fn plain(mut self, name: &str, value: Value) -> Node {
        self.attrs.push(Attr { android: false, name: name.to_string(), value, id: 0 });
        self
    }

    pub fn child(mut self, node: Node) -> Node {
        self.children.push(node);
        self
    }
}

/// The strings a document uses, each stored once and referred to by number.
struct Pool {
    strings: Vec<String>,
    seen: HashMap<String, u32>,
}

impl Pool {
    fn new() -> Pool {
        Pool { strings: Vec::new(), seen: HashMap::new() }
    }

    fn intern(&mut self, text: &str) -> u32 {
        if let Some(at) = self.seen.get(text) {
            return *at;
        }
        let at = self.strings.len() as u32;
        self.strings.push(text.to_string());
        self.seen.insert(text.to_string(), at);
        at
    }

    fn index_of(&self, text: &str) -> Option<u32> {
        self.seen.get(text).copied()
    }

    fn len(&self) -> usize {
        self.strings.len()
    }

    /// The pool as the file holds it: a header, an offset per string, then the
    /// strings themselves, each with its length in characters and in bytes.
    fn bytes(&self) -> Vec<u8> {
        let header_size = 0x1c;
        let strings_start = header_size + 4 * self.strings.len();
        let mut data: Vec<u8> = Vec::new();
        let mut offsets: Vec<u32> = Vec::new();
        for text in &self.strings {
            offsets.push(data.len() as u32);
            let chars = text.chars().count();
            put_length(&mut data, chars);
            put_length(&mut data, text.len());
            data.extend_from_slice(text.as_bytes());
            data.push(0);
        }
        while !data.len().is_multiple_of(4) {
            data.push(0);
        }
        let total = strings_start + data.len();
        let mut out = Vec::with_capacity(total);
        put_u16(&mut out, TYPE_STRING_POOL);
        put_u16(&mut out, header_size as u16);
        put_u32(&mut out, total as u32);
        put_u32(&mut out, self.strings.len() as u32);
        put_u32(&mut out, 0);
        // The pool is not sorted, so nothing may binary-search it.
        put_u32(&mut out, 0x100);
        put_u32(&mut out, strings_start as u32);
        put_u32(&mut out, 0);
        for at in &offsets {
            put_u32(&mut out, *at);
        }
        out.extend_from_slice(&data);
        out
    }
}

/// A string's length, one byte while it fits and two when it does not, with the
/// top bit of the first byte saying which.
fn put_length(out: &mut Vec<u8>, len: usize) {
    if len > 0x7f {
        out.push(0x80 | ((len >> 8) as u8 & 0x7f));
        out.push((len & 0xff) as u8);
    } else {
        out.push(len as u8);
    }
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// Every element in the order they are written, so the strings can be gathered
/// before anything that refers to them is built.
fn walk<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    out.push(node);
    for child in &node.children {
        walk(child, out);
    }
}

/// The document as the file holds it.
pub fn encode(root: &Node) -> Vec<u8> {
    let mut nodes: Vec<&Node> = Vec::new();
    walk(root, &mut nodes);

    let mut pool = Pool::new();
    let mut uri_at = NONE;
    let mut prefix_at = NONE;
    let uses_android = nodes.iter().any(|n| n.attrs.iter().any(|a| a.android));
    if uses_android {
        uri_at = pool.intern(ANDROID_NS);
        prefix_at = pool.intern("android");
    }

    // Attribute names first, so the table of platform numbers is a short run at
    // the front of the pool and does not carry a zero for every other string.
    let mut attr_ids: Vec<(u32, u32)> = Vec::new();
    for node in &nodes {
        for a in &node.attrs {
            let at = pool.intern(&a.name);
            if !attr_ids.iter().any(|(i, _)| *i == at) {
                attr_ids.push((at, a.id));
            }
        }
    }
    let names_end = pool.len();

    for node in &nodes {
        pool.intern(&node.name);
        for a in &node.attrs {
            if let Value::Text(t) = &a.value {
                pool.intern(t);
            }
        }
    }

    let mut out: Vec<u8> = Vec::new();
    put_u16(&mut out, TYPE_XML);
    put_u16(&mut out, 0x0008);
    put_u32(&mut out, 0);

    out.extend_from_slice(&pool.bytes());

    // The platform numbers, one for each string up to the last attribute name.
    // A reader looks a name's number up by the name's index, so the run has to
    // reach that index even where the entries in between are zero.
    let map_len = names_end;
    let mut table: Vec<u32> = vec![0; map_len];
    for (at, id) in &attr_ids {
        if let Some(slot) = table.get_mut(*at as usize) {
            *slot = *id;
        }
    }
    put_u16(&mut out, TYPE_RESOURCE_MAP);
    put_u16(&mut out, 0x0008);
    put_u32(&mut out, (8 + 4 * table.len()) as u32);
    for id in &table {
        put_u32(&mut out, *id);
    }

    let mut line = 1u32;
    if uses_android {
        put_u16(&mut out, TYPE_START_NAMESPACE);
        put_u16(&mut out, 0x0010);
        put_u32(&mut out, 0x0018);
        put_u32(&mut out, line);
        put_u32(&mut out, NONE);
        put_u32(&mut out, prefix_at);
        put_u32(&mut out, uri_at);
    }

    write_element(&mut out, root, &pool, &mut line);

    if uses_android {
        put_u16(&mut out, TYPE_END_NAMESPACE);
        put_u16(&mut out, 0x0010);
        put_u32(&mut out, 0x0018);
        put_u32(&mut out, line);
        put_u32(&mut out, NONE);
        put_u32(&mut out, prefix_at);
        put_u32(&mut out, uri_at);
    }

    let total = out.len() as u32;
    if let Some(field) = out.get_mut(4..8) {
        field.copy_from_slice(&total.to_le_bytes());
    }
    out
}

fn write_element(out: &mut Vec<u8>, node: &Node, pool: &Pool, line: &mut u32) {
    let here = *line;
    *line += 1;
    let size = 0x0010 + 0x0014 + 0x0014 * node.attrs.len();

    put_u16(out, TYPE_START_ELEMENT);
    put_u16(out, 0x0010);
    put_u32(out, size as u32);
    put_u32(out, here);
    put_u32(out, NONE);
    put_u32(out, NONE);
    put_u32(out, pool.index_of(&node.name).unwrap_or(NONE));
    put_u16(out, 0x0014);
    put_u16(out, 0x0014);
    put_u16(out, node.attrs.len() as u16);
    put_u16(out, 0);
    put_u16(out, 0);
    put_u16(out, 0);

    for a in &node.attrs {
        let ns = if a.android { pool.index_of(ANDROID_NS).unwrap_or(NONE) } else { NONE };
        let name = pool.index_of(&a.name).unwrap_or(NONE);
        let (raw, kind, data) = match &a.value {
            Value::Text(t) => {
                let at = pool.index_of(t).unwrap_or(NONE);
                (at, DATA_STRING, at)
            }
            Value::Bool(b) => (NONE, DATA_INT_BOOLEAN, if *b { NONE } else { 0 }),
            Value::Int(v) => (NONE, DATA_INT_DEC, *v as u32),
            Value::Hex(v) => (NONE, DATA_INT_HEX, *v),
        };
        put_u32(out, ns);
        put_u32(out, name);
        put_u32(out, raw);
        put_u16(out, 8);
        out.push(0);
        out.push(kind);
        put_u32(out, data);
    }

    for child in &node.children {
        write_element(out, child, pool, line);
    }

    put_u16(out, TYPE_END_ELEMENT);
    put_u16(out, 0x0010);
    put_u32(out, 0x0018);
    put_u32(out, *line);
    put_u32(out, NONE);
    put_u32(out, NONE);
    put_u32(out, pool.index_of(&node.name).unwrap_or(NONE));
}

/// What a package manifest has to say for a program that draws with no toolkit
/// under it to be started by the system.
pub struct Manifest<'a> {
    /// The package name, which is the identity the system installs under.
    pub package: &'a str,
    /// What the launcher shows.
    pub label: &'a str,
    /// The name of the library inside the package, without its prefix.
    pub lib: &'a str,
    pub version_code: u32,
    pub version_name: &'a str,
    pub min_sdk: u32,
    pub target_sdk: u32,
}

/// The manifest as a compiled document.
///
/// The activity is the system's own native one: it loads the library named in
/// the metadata and calls into it, so a package needs no class of its own and
/// no compiler to produce one.
pub fn manifest(m: &Manifest<'_>) -> Vec<u8> {
    let activity = Node::new("activity")
        .attr("name", attr::NAME, Value::Text("android.app.NativeActivity".to_string()))
        .attr("exported", attr::EXPORTED, Value::Bool(true))
        .attr(
            "configChanges",
            attr::CONFIG_CHANGES,
            Value::Hex(0x0000_04b0),
        )
        .child(
            Node::new("meta-data")
                .attr("name", attr::NAME, Value::Text("android.app.lib_name".to_string()))
                .attr("value", attr::VALUE, Value::Text(m.lib.to_string())),
        )
        .child(
            Node::new("intent-filter")
                .child(
                    Node::new("action")
                        .attr("name", attr::NAME, Value::Text("android.intent.action.MAIN".to_string())),
                )
                .child(
                    Node::new("category").attr(
                        "name",
                        attr::NAME,
                        Value::Text("android.intent.category.LAUNCHER".to_string()),
                    ),
                ),
        );

    let application = Node::new("application")
        .attr("label", attr::LABEL, Value::Text(m.label.to_string()))
        .attr("hasCode", attr::HAS_CODE, Value::Bool(false))
        .child(activity);

    let root = Node::new("manifest")
        .plain("package", Value::Text(m.package.to_string()))
        .attr("versionCode", attr::VERSION_CODE, Value::Int(m.version_code as i32))
        .attr("versionName", attr::VERSION_NAME, Value::Text(m.version_name.to_string()))
        .child(
            Node::new("uses-sdk")
                .attr("minSdkVersion", attr::MIN_SDK_VERSION, Value::Int(m.min_sdk as i32))
                .attr("targetSdkVersion", attr::TARGET_SDK_VERSION, Value::Int(m.target_sdk as i32)),
        )
        .child(application);

    encode(&root)
}

#[cfg(test)]
mod tests {
    // No exemption here. The crate denies `unwrap_used`, `expect_used`, `panic`
    // and `indexing_slicing` for the whole crate, tests included, and a test
    // module that opts out of that turns the crate's own statement into a
    // sentence about the code it happens to ship rather than a rule it keeps.

    use super::*;

    // A read past the end of the buffer is a zero here rather than a panic, and
    // the assertion that follows says what the value was supposed to be. The
    // crate denies `indexing_slicing` in tests too, so the helpers ask for the
    // bytes instead of taking them.
    fn u16_at(b: &[u8], at: usize) -> u16 {
        let mut v = [0u8; 2];
        if let Some(s) = b.get(at..at.saturating_add(2)) {
            v.copy_from_slice(s);
        }
        u16::from_le_bytes(v)
    }

    fn u32_at(b: &[u8], at: usize) -> u32 {
        let mut v = [0u8; 4];
        if let Some(s) = b.get(at..at.saturating_add(4)) {
            v.copy_from_slice(s);
        }
        u32::from_le_bytes(v)
    }

    /// Where a string sits in the pool, with the miss asserted rather than
    /// unwrapped, because `expect` is one of the lints this crate denies.
    fn at_of(strings: &[String], want: &str) -> usize {
        let at = strings.iter().position(|s| s == want);
        assert!(at.is_some(), "the pool has no {want}");
        at.unwrap_or_default()
    }

    /// The chunk types in order, which is the shape the file has to have.
    fn chunk_types(b: &[u8]) -> Vec<u16> {
        // The document's own header covers the whole file, so the walk starts
        // at the first chunk inside it.
        let mut types = vec![u16_at(b, 0)];
        let mut at = 8usize;
        while at + 8 <= b.len() {
            let kind = u16_at(b, at);
            let size = u32_at(b, at + 4) as usize;
            types.push(kind);
            if size < 8 {
                break;
            }
            at += size;
        }
        types
    }

    /// Reads the strings back the way the system does, to prove the two lengths
    /// and the offsets agree with the bytes.
    fn pool_strings(b: &[u8]) -> Vec<String> {
        let count = u32_at(b, 8 + 8) as usize;
        let start = u32_at(b, 8 + 20) as usize;
        let mut out = Vec::new();
        for i in 0..count {
            let mut at = 8 + 28 + 4 * i;
            let off = u32_at(b, at) as usize;
            at = 8 + start + off;
            let read_length = |at: &mut usize| -> usize {
                let first = b.get(*at).copied().unwrap_or(0);
                if first & 0x80 != 0 {
                    let next = b.get(*at + 1).copied().unwrap_or(0);
                    let len = (((first & 0x7f) as usize) << 8) | next as usize;
                    *at += 2;
                    len
                } else {
                    *at += 1;
                    first as usize
                }
            };
            let chars = read_length(&mut at);
            let bytes = read_length(&mut at);
            let raw = b.get(at..at.saturating_add(bytes));
            assert!(raw.is_some(), "the string at {at} runs past the buffer");
            let text = String::from_utf8(raw.unwrap_or_default().to_vec()).unwrap_or_default();
            assert_eq!(text.chars().count(), chars, "the character count has to match the bytes");
            assert_eq!(b.get(at + bytes).copied(), Some(0), "every string ends with a zero");
            out.push(text);
        }
        out
    }

    #[test]
    fn the_header_counts_the_whole_document() {
        let doc = encode(&Node::new("manifest"));
        assert_eq!(u16_at(&doc, 0), TYPE_XML);
        assert_eq!(u16_at(&doc, 2), 8);
        assert_eq!(u32_at(&doc, 4) as usize, doc.len(), "the size has to be the file's size");
    }

    #[test]
    fn the_strings_come_back_out_of_the_pool() {
        let doc = manifest(&Manifest {
            package: "com.example.sigha",
            label: "Sigha",
            lib: "sigha",
            version_code: 1,
            version_name: "1.0",
            min_sdk: 21,
            target_sdk: 34,
        });
        let strings = pool_strings(&doc);
        assert!(strings.iter().any(|s| s == ANDROID_NS), "the namespace has to be in the pool");
        assert!(strings.iter().any(|s| s == "android"), "and its prefix");
        assert!(strings.iter().any(|s| s == "android.app.NativeActivity"));
        assert!(strings.iter().any(|s| s == "com.example.sigha"));
        assert!(strings.iter().any(|s| s == "android.app.lib_name"));
        assert!(strings.iter().any(|s| s == "sigha"));
    }

    #[test]
    fn the_chunks_are_in_the_order_the_parser_expects() {
        let doc = encode(
            &Node::new("manifest")
                .plain("package", Value::Text("a.b".to_string()))
                .child(Node::new("application").attr("label", attr::LABEL, Value::Text("x".to_string()))),
        );
        let types = chunk_types(&doc);
        assert_eq!(types.first(), Some(&TYPE_XML), "the document starts with its own header");
        assert_eq!(types.get(1), Some(&TYPE_STRING_POOL), "then the pool everything refers to");
        assert_eq!(types.get(2), Some(&TYPE_RESOURCE_MAP), "then the platform numbers");
        assert_eq!(types.get(3), Some(&TYPE_START_NAMESPACE));
        assert_eq!(types.last(), Some(&TYPE_END_NAMESPACE), "the namespace closes the document");
        assert!(
            types.iter().filter(|t| **t == TYPE_START_ELEMENT).count() == 2,
            "one start per element: {types:?}"
        );
        assert_eq!(
            types.iter().filter(|t| **t == TYPE_END_ELEMENT).count(),
            types.iter().filter(|t| **t == TYPE_START_ELEMENT).count(),
            "every element that starts has to end"
        );
    }

    #[test]
    fn a_platform_attribute_carries_its_number_in_the_table() {
        let doc = encode(
            &Node::new("manifest").child(
                Node::new("application").attr("label", attr::LABEL, Value::Text("x".to_string())),
            ),
        );
        let strings = pool_strings(&doc);
        let at = at_of(&strings, "label");
        let map_at = 8 + (u32_at(&doc, 8 + 4) as usize);
        assert_eq!(u16_at(&doc, map_at), TYPE_RESOURCE_MAP);
        assert_eq!(
            u32_at(&doc, map_at + 8 + 4 * at),
            attr::LABEL,
            "the number has to sit at the name's own index"
        );
    }

    #[test]
    fn a_manifest_says_what_the_system_needs_to_start_it() {
        let doc = manifest(&Manifest {
            package: "com.example.sigha",
            label: "Sigha",
            lib: "sigha",
            version_code: 7,
            version_name: "0.1",
            min_sdk: 21,
            target_sdk: 34,
        });
        let strings = pool_strings(&doc);
        for wanted in [
            "manifest",
            "package",
            "uses-sdk",
            "application",
            "activity",
            "meta-data",
            "intent-filter",
            "action",
            "category",
            "android.app.NativeActivity",
            "android.intent.action.MAIN",
            "android.intent.category.LAUNCHER",
            "android.app.lib_name",
        ] {
            assert!(strings.iter().any(|s| s == wanted), "{wanted} is missing from the pool");
        }
        assert_eq!(chunk_types(&doc).first(), Some(&TYPE_XML));
        assert_eq!(u32_at(&doc, 4) as usize, doc.len());
    }

    #[test]
    fn a_value_is_written_twice_so_a_reader_that_only_shows_the_file_still_reads_it() {
        let doc = encode(
            &Node::new("manifest").attr("label", attr::LABEL, Value::Text("Sigha".to_string())),
        );
        let strings = pool_strings(&doc);
        let label_at = at_of(&strings, "label");
        let text_at = at_of(&strings, "Sigha");

        // Walk to the first start element and read its one attribute.
        let types = chunk_types(&doc);
        let mut at = 8usize;
        let mut seen = 0usize;
        while at + 8 <= doc.len() {
            let kind = u16_at(&doc, at);
            let size = u32_at(&doc, at + 4) as usize;
            if kind == TYPE_START_ELEMENT {
                seen += 1;
                // ns and name sit at 16 and 20, the attribute count at 28,
                // and the attributes themselves start 20 bytes into that block.
                let attrs = u16_at(&doc, at + 28) as usize;
                assert_eq!(attrs, 1);
                let first = at + 36;
                assert_eq!(u32_at(&doc, first + 4) as usize, label_at, "the name is the pool index");
                assert_eq!(u32_at(&doc, first + 8) as usize, text_at, "the raw text is too");
                assert_eq!(doc.get(first + 15).copied(), Some(DATA_STRING), "and the type says it is text");
                assert_eq!(u32_at(&doc, first + 16) as usize, text_at);
                break;
            }
            if size < 8 {
                break;
            }
            at += size;
        }
        assert_eq!(seen, 1, "one start element: {types:?}");
    }
}
