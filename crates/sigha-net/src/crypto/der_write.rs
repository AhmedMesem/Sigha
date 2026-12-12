//! DER, written: the other half of the reader next door.
//!
//! DER is a canonical form, which means one value has exactly one encoding, and
//! the reader here is strict about that because a signature verifies over bytes:
//! two encodings of one certificate would be two different sets of bytes to
//! verify over. Writing has the same rule from the other side, so everything
//! this writer produces is the shortest form the value allows. A length uses one
//! byte while it fits in seven bits and the long form after that, with no
//! leading zeros. An integer drops leading zeros and gains one only when the
//! high bit of the first byte would otherwise read as a negative number.
//!
//! The tags and the universal numbers come from the reader, so a tag written
//! here is a tag the reader recognises rather than a byte someone typed.

use super::der::{universal, Class, Tag};

/// One value's tag and length and body, on its own.
pub fn tlv(tag: Tag, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 6);
    put_tag(&mut out, tag);
    put_length(&mut out, body.len());
    out.extend_from_slice(body);
    out
}

fn put_tag(out: &mut Vec<u8>, tag: Tag) {
    let class = match tag.class {
        Class::Universal => 0x00,
        Class::Application => 0x40,
        Class::Context => 0x80,
        Class::Private => 0xc0,
    };
    let constructed = if tag.constructed { 0x20 } else { 0x00 };
    if tag.number < 31 {
        out.push(class | constructed | tag.number as u8);
        return;
    }
    out.push(class | constructed | 0x1f);
    let mut digits: Vec<u8> = Vec::new();
    let mut left = tag.number;
    loop {
        digits.push((left & 0x7f) as u8);
        left >>= 7;
        if left == 0 {
            break;
        }
    }
    digits.reverse();
    let last = digits.len().saturating_sub(1);
    for (i, d) in digits.iter().enumerate() {
        out.push(if i == last { *d } else { *d | 0x80 });
    }
}

fn put_length(out: &mut Vec<u8>, len: usize) {
    if len < 0x80 {
        out.push(len as u8);
        return;
    }
    let mut bytes: Vec<u8> = Vec::new();
    let mut left = len;
    while left > 0 {
        bytes.push((left & 0xff) as u8);
        left >>= 8;
    }
    bytes.reverse();
    out.push(0x80 | bytes.len() as u8);
    out.extend_from_slice(&bytes);
}

/// Builds one value at a time, appending to what came before.
#[derive(Default)]
pub struct Writer {
    out: Vec<u8>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer { out: Vec::new() }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.out
    }

    pub fn len(&self) -> usize {
        self.out.len()
    }

    pub fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    /// Bytes already encoded, such as a body built by another writer.
    pub fn raw(&mut self, bytes: &[u8]) -> &mut Writer {
        self.out.extend_from_slice(bytes);
        self
    }

    /// A value with a tag the caller chose, which is what a context field and
    /// anything outside the universal numbers needs.
    pub fn tagged(&mut self, tag: Tag, body: &[u8]) -> &mut Writer {
        put_tag(&mut self.out, tag);
        put_length(&mut self.out, body.len());
        self.out.extend_from_slice(body);
        self
    }

    pub fn sequence(&mut self, body: &[u8]) -> &mut Writer {
        self.tagged(Tag::constructed(universal::SEQUENCE), body)
    }

    pub fn set(&mut self, body: &[u8]) -> &mut Writer {
        self.tagged(Tag::constructed(universal::SET), body)
    }

    /// A context field, which X.509 uses for the fields it made optional.
    pub fn context(&mut self, number: u32, constructed: bool, body: &[u8]) -> &mut Writer {
        self.tagged(Tag::context(number, constructed), body)
    }

    pub fn boolean(&mut self, value: bool) -> &mut Writer {
        self.tagged(Tag::universal(universal::BOOLEAN), &[if value { 0xff } else { 0x00 }])
    }

    pub fn null(&mut self) -> &mut Writer {
        self.tagged(Tag::universal(universal::NULL), &[])
    }

    /// A whole number given as the bytes of its magnitude, which is how a
    /// modulus and an exponent arrive from a key file.
    pub fn integer_bytes(&mut self, magnitude: &[u8]) -> &mut Writer {
        let body = integer_body(magnitude);
        self.tagged(Tag::universal(universal::INTEGER), &body)
    }

    pub fn integer_u64(&mut self, value: u64) -> &mut Writer {
        let body = integer_body(&value.to_be_bytes());
        self.tagged(Tag::universal(universal::INTEGER), &body)
    }

    pub fn octet_string(&mut self, bytes: &[u8]) -> &mut Writer {
        self.tagged(Tag::universal(universal::OCTET_STRING), bytes)
    }

    /// A bit string carries how many bits of its last byte are unused, which is
    /// zero for every string of whole bytes and seven for a single key bit.
    pub fn bit_string(&mut self, unused_bits: u8, bytes: &[u8]) -> &mut Writer {
        let mut body = Vec::with_capacity(bytes.len() + 1);
        body.push(unused_bits & 0x07);
        body.extend_from_slice(bytes);
        self.tagged(Tag::universal(universal::BIT_STRING), &body)
    }

    pub fn utf8_string(&mut self, text: &str) -> &mut Writer {
        self.tagged(Tag::universal(universal::UTF8_STRING), text.as_bytes())
    }

    pub fn printable_string(&mut self, text: &str) -> &mut Writer {
        self.tagged(Tag::universal(universal::PRINTABLE_STRING), text.as_bytes())
    }

    pub fn ia5_string(&mut self, text: &str) -> &mut Writer {
        self.tagged(Tag::universal(universal::IA5_STRING), text.as_bytes())
    }

    /// An object identifier from its parts. The first byte packs the first two
    /// parts into one number, and every part after that is base 128 with the top
    /// bit saying another byte follows.
    pub fn object_id(&mut self, parts: &[u64]) -> &mut Writer {
        let mut body: Vec<u8> = Vec::new();
        let mut rest = parts;
        if let Some((first, tail)) = parts.split_first() {
            let second = tail.first().copied().unwrap_or(0);
            let head = first.saturating_mul(40).saturating_add(second);
            put_base128(&mut body, head);
            rest = tail.get(1..).unwrap_or(tail);
        }
        for part in rest {
            put_base128(&mut body, *part);
        }
        self.tagged(Tag::universal(universal::OBJECT_ID), &body)
    }
}

fn put_base128(out: &mut Vec<u8>, value: u64) {
    let mut digits: Vec<u8> = Vec::new();
    let mut left = value;
    loop {
        digits.push((left & 0x7f) as u8);
        left >>= 7;
        if left == 0 {
            break;
        }
    }
    digits.reverse();
    let last = digits.len().saturating_sub(1);
    for (i, d) in digits.iter().enumerate() {
        out.push(if i == last { *d } else { *d | 0x80 });
    }
}

/// The shortest body an integer can have: no leading zeros, and one zero in
/// front only when the first byte would otherwise be read as a negative number.
fn integer_body(magnitude: &[u8]) -> Vec<u8> {
    let mut at = 0usize;
    while at + 1 < magnitude.len() && magnitude.get(at) == Some(&0) {
        at += 1;
    }
    let trimmed = magnitude.get(at..).unwrap_or(&[]);
    let mut body = Vec::with_capacity(trimmed.len() + 1);
    match trimmed.first() {
        Some(first) if first & 0x80 != 0 => {
            body.push(0);
            body.extend_from_slice(trimmed);
        }
        Some(_) => body.extend_from_slice(trimmed),
        None => body.push(0),
    }
    body
}
