//! DER (X.690 §10): the encoding a certificate arrives in, and the bytes a
//! signature over one is computed on.
//!
//! The reader here is strict on purpose, and every strictness is a place where a
//! looser reader would accept two different byte strings for one object.
//!
//! A length is definite and minimal. Indefinite length is BER: it ends with an
//! end-of-contents marker instead of a count, so the same object has many
//! spellings, and a reader that takes it accepts a second object framed inside
//! the first, which is exactly where a signature that covers one span and a
//! parser that reports another come apart. A length in the long form that the
//! short form carries, and a length with a leading zero byte, are the same
//! problem in smaller pieces.
//!
//! Every element is bounded twice: by its own length, which must fit inside the
//! buffer it was given, and by the end of that buffer, which it must reach
//! exactly. So a length that claims more bytes than are there is refused where
//! it is read, and a length that claims fewer, leaving a second object behind
//! it, is refused by [`Reader::finish`] at the top and by the same call inside
//! every element whose content is meant to be one thing.
//!
//! And [`Tlv::raw`] is the header and content exactly as they were received,
//! never a re-encoding of what was parsed. The certificate reader verifies a
//! signature over that slice and not over its own output, because a signature
//! covers bytes, and a parser that hands back a canonical form has quietly
//! changed what is being verified.

use std::fmt;

/// Universal tag numbers this reader has a use for. A number not listed is
/// still parsed; it just has no name in a message.
pub mod universal {
    pub const BOOLEAN: u32 = 1;
    pub const INTEGER: u32 = 2;
    pub const BIT_STRING: u32 = 3;
    pub const OCTET_STRING: u32 = 4;
    pub const NULL: u32 = 5;
    pub const OBJECT_ID: u32 = 6;
    pub const ENUMERATED: u32 = 10;
    pub const UTF8_STRING: u32 = 12;
    pub const SEQUENCE: u32 = 16;
    pub const SET: u32 = 17;
    pub const NUMERIC_STRING: u32 = 18;
    pub const PRINTABLE_STRING: u32 = 19;
    pub const T61_STRING: u32 = 20;
    pub const IA5_STRING: u32 = 22;
    pub const UTC_TIME: u32 = 23;
    pub const GENERALIZED_TIME: u32 = 24;
    pub const VISIBLE_STRING: u32 = 26;
    pub const UNIVERSAL_STRING: u32 = 28;
    pub const BMP_STRING: u32 = 30;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Universal,
    Application,
    Context,
    Private,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tag {
    pub class: Class,
    pub constructed: bool,
    pub number: u32,
}

impl Tag {
    /// A primitive universal tag, such as INTEGER.
    pub const fn universal(number: u32) -> Tag {
        Tag { class: Class::Universal, constructed: false, number }
    }

    /// A constructed universal tag, such as SEQUENCE.
    pub const fn constructed(number: u32) -> Tag {
        Tag { class: Class::Universal, constructed: true, number }
    }

    /// A context tag as X.509 writes them: `[0]` around a field is constructed,
    /// `[1]` in place of a bit string is not. The caller says which.
    pub const fn context(number: u32, constructed: bool) -> Tag {
        Tag { class: Class::Context, constructed, number }
    }
}

/// The name of a universal tag number, or an empty string for one this reader
/// does not know.
fn universal_name(number: u32) -> &'static str {
    match number {
        universal::BOOLEAN => "BOOLEAN",
        universal::INTEGER => "INTEGER",
        universal::BIT_STRING => "BIT STRING",
        universal::OCTET_STRING => "OCTET STRING",
        universal::NULL => "NULL",
        universal::OBJECT_ID => "OBJECT IDENTIFIER",
        universal::ENUMERATED => "ENUMERATED",
        universal::UTF8_STRING => "UTF8String",
        universal::SEQUENCE => "SEQUENCE",
        universal::SET => "SET",
        universal::NUMERIC_STRING => "NumericString",
        universal::PRINTABLE_STRING => "PrintableString",
        universal::T61_STRING => "TeletexString",
        universal::IA5_STRING => "IA5String",
        universal::UTC_TIME => "UTCTime",
        universal::GENERALIZED_TIME => "GeneralizedTime",
        universal::VISIBLE_STRING => "VisibleString",
        universal::UNIVERSAL_STRING => "UniversalString",
        universal::BMP_STRING => "BMPString",
        _ => "",
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.class {
            Class::Universal => {
                let name = universal_name(self.number);
                if name.is_empty() {
                    write!(f, "universal {}", self.number)
                } else {
                    write!(f, "{}", name)
                }
            }
            Class::Application => write!(f, "application {}", self.number),
            Class::Context if self.constructed => write!(f, "[{}] constructed", self.number),
            Class::Context => write!(f, "[{}]", self.number),
            Class::Private => write!(f, "private {}", self.number),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The bytes end before what was asked for. `wanted` is how many bytes the
    /// encoding asked for at `at`, `left` how many are actually there.
    Truncated { at: usize, wanted: usize, left: usize },
    /// A length that DER does not allow, whatever the buffer holds.
    Length { at: usize, detail: String },
    /// A tag byte DER does not allow.
    Tag { at: usize, detail: String },
    /// The bytes are well formed DER but not the shape that was asked for.
    Structure { at: usize, detail: String },
    /// Well formed, and of a kind this reader does not handle.
    Unsupported { at: usize, detail: String },
}

impl Error {
    pub fn at(&self) -> usize {
        match self {
            Error::Truncated { at, .. }
            | Error::Length { at, .. }
            | Error::Tag { at, .. }
            | Error::Structure { at, .. }
            | Error::Unsupported { at, .. } => *at,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Truncated { at, wanted, left } => {
                write!(f, "at byte {}: {} bytes wanted, {} there", at, wanted, left)
            }
            Error::Length { at, detail } => write!(f, "at byte {}: {}", at, detail),
            Error::Tag { at, detail } => write!(f, "at byte {}: {}", at, detail),
            Error::Structure { at, detail } => write!(f, "at byte {}: {}", at, detail),
            Error::Unsupported { at, detail } => write!(f, "at byte {}: {}", at, detail),
        }
    }
}

impl std::error::Error for Error {}

impl From<Error> for crate::Error {
    fn from(e: Error) -> crate::Error {
        crate::Error::Crypto { what: "der".into(), detail: e.to_string() }
    }
}

/// One element: its tag, where it starts, and its content.
#[derive(Clone, Copy, Debug)]
pub struct Tlv<'a> {
    pub tag: Tag,
    /// Offset of the first header byte from the start of the buffer the reader
    /// was given, so a message can point at the bytes that were wrong.
    pub at: usize,
    /// Header bytes before the content.
    pub header: usize,
    pub body: &'a [u8],
    /// Header and content exactly as received. This is what a signature covers.
    pub raw: &'a [u8],
}

impl<'a> Tlv<'a> {
    /// A reader over this element's content, whose messages still count from the
    /// start of the whole buffer.
    pub fn content(&self) -> Reader<'a> {
        Reader { buf: self.body, pos: 0, base: self.at + self.header }
    }

    /// Refuse anything but this exact tag. A constructed SEQUENCE is not an
    /// acceptable INTEGER, and neither is a primitive one.
    pub fn expect(&self, want: Tag) -> Result<(), Error> {
        if self.tag == want {
            Ok(())
        } else {
            Err(Error::Structure { at: self.at, detail: format!("expected {}, found {}", want, self.tag) })
        }
    }

    /// The content must end where this element's length said it does.
    pub fn finish(&self) -> Result<(), Error> {
        self.content().finish()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
    base: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Reader<'a> {
        Reader { buf, pos: 0, base: 0 }
    }

    /// Offset of the next byte, counted from the start of the whole buffer.
    pub fn pos(&self) -> usize {
        self.base + self.pos
    }

    pub fn left(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    pub fn done(&self) -> bool {
        self.pos >= self.buf.len()
    }

    /// The next element's tag, without consuming it.
    pub fn peek(&self) -> Result<Tag, Error> {
        self.header().map(|h| h.0)
    }

    /// The next element, header and content.
    pub fn read(&mut self) -> Result<Tlv<'a>, Error> {
        let (tag, header, len) = self.header()?;
        let at = self.pos;
        let content_at = at.checked_add(header).ok_or(Error::Length {
            at: self.base + at,
            detail: "header longer than the offset can hold".into(),
        })?;
        let end = content_at.checked_add(len).ok_or(Error::Length {
            at: self.base + at,
            detail: "length larger than the offset can hold".into(),
        })?;
        if end > self.buf.len() {
            return Err(Error::Truncated { at: self.base + content_at, wanted: len, left: self.left().saturating_sub(header) });
        }
        let raw = self.buf.get(at..end).ok_or(Error::Truncated {
            at: self.base + at,
            wanted: end - at,
            left: self.left(),
        })?;
        let body = raw.get(header..).ok_or(Error::Structure {
            at: self.base + at,
            detail: "header longer than the element".into(),
        })?;
        self.pos = end;
        Ok(Tlv { tag, at: self.base + at, header, body, raw })
    }

    /// The next element, which must carry this exact tag.
    pub fn read_tag(&mut self, want: Tag) -> Result<Tlv<'a>, Error> {
        let at = self.pos();
        let tlv = self.read()?;
        if tlv.tag == want {
            Ok(tlv)
        } else {
            Err(Error::Structure { at, detail: format!("expected {}, found {}", want, tlv.tag) })
        }
    }

    /// Step over the next element without looking inside it.
    pub fn skip(&mut self) -> Result<(), Error> {
        self.read().map(|_| ())
    }

    /// The buffer must end here. DER gives an object no room for a second one
    /// behind it: a length that claims fewer bytes than the encoding holds
    /// leaves the rest of the encoding visible, and this is where that stops.
    pub fn finish(&self) -> Result<(), Error> {
        if self.done() {
            Ok(())
        } else {
            Err(Error::Structure {
                at: self.pos(),
                detail: format!("{} bytes follow the end of the object", self.left()),
            })
        }
    }

    /// The tag, the header length and the content length of the next element.
    fn header(&self) -> Result<(Tag, usize, usize), Error> {
        let at = self.base + self.pos;
        let first = *self.buf.get(self.pos).ok_or(Error::Truncated { at, wanted: 1, left: 0 })?;
        let class = match first >> 6 {
            0 => Class::Universal,
            1 => Class::Application,
            2 => Class::Context,
            _ => Class::Private,
        };
        let constructed = first & 0x20 != 0;
        let mut i = self.pos + 1;
        let mut number = u32::from(first & 0x1f);
        if number == 0x1f {
            // X.690 §8.1.2.4: the number in base 128, big endian, most
            // significant first, and the first byte is not 0x80, which would be
            // the same number written in one byte more.
            number = 0;
            let mut used = 0;
            loop {
                let b = *self.buf.get(i).ok_or(Error::Truncated { at: self.base + i, wanted: 1, left: 0 })?;
                if used == 0 && b == 0x80 {
                    return Err(Error::Tag {
                        at: self.base + i,
                        detail: "tag number starting with a 0x80 byte, which writes the same number in more bytes".into(),
                    });
                }
                if used == 4 {
                    return Err(Error::Tag { at: self.base + i, detail: "tag number longer than four bytes".into() });
                }
                number = (number << 7) | u32::from(b & 0x7f);
                used += 1;
                i += 1;
                if b & 0x80 == 0 {
                    break;
                }
            }
            if used == 1 && number < 0x1f {
                return Err(Error::Tag {
                    at,
                    detail: format!("tag number {} in the long form, which only numbers from 31 take", number),
                });
            }
        }
        let len_at = self.base + i;
        let l0 = *self.buf.get(i).ok_or(Error::Truncated { at: len_at, wanted: 1, left: 0 })?;
        i += 1;
        let len = if l0 < 0x80 {
            usize::from(l0)
        } else if l0 == 0x80 {
            return Err(Error::Length {
                at: len_at,
                detail: "indefinite length, which is BER: it ends with a marker rather than a count, so one object has many spellings and a second can be framed inside the first".into(),
            });
        } else {
            let n = usize::from(l0 & 0x7f);
            if n > 4 {
                return Err(Error::Length {
                    at: len_at,
                    detail: format!("length written in {} bytes, more than the four this reader takes", n),
                });
            }
            let mut v = 0usize;
            for k in 0..n {
                let b = *self.buf.get(i).ok_or(Error::Truncated { at: self.base + i, wanted: 1, left: 0 })?;
                if k == 0 && b == 0 {
                    return Err(Error::Length { at: len_at, detail: "length with a leading zero byte".into() });
                }
                v = (v << 8) | usize::from(b);
                i += 1;
            }
            if v < 0x80 {
                return Err(Error::Length {
                    at: len_at,
                    detail: format!("length {} in the long form, which the short form carries", v),
                });
            }
            v
        };
        Ok((Tag { class, constructed, number }, i - self.pos, len))
    }
}

/// One element that must be the whole buffer.
pub fn single(buf: &[u8]) -> Result<Tlv<'_>, Error> {
    let mut r = Reader::new(buf);
    let tlv = r.read()?;
    r.finish()?;
    Ok(tlv)
}

/// The content of an INTEGER, checked for the minimal encoding DER requires.
pub fn integer<'a>(tlv: &Tlv<'a>) -> Result<&'a [u8], Error> {
    tlv.expect(Tag::universal(universal::INTEGER))?;
    let first = match tlv.body.first() {
        Some(b) => *b,
        None => return Err(Error::Structure { at: tlv.at, detail: "an integer with no bytes".into() }),
    };
    if tlv.body.len() > 1 {
        let second = tlv.body.get(1).copied().unwrap_or(0);
        if first == 0x00 && second < 0x80 {
            return Err(Error::Structure {
                at: tlv.at,
                detail: "integer with a leading 0x00 byte the sign does not need".into(),
            });
        }
        if first == 0xff && second >= 0x80 {
            return Err(Error::Structure {
                at: tlv.at,
                detail: "integer with a leading 0xff byte the sign does not need".into(),
            });
        }
    }
    Ok(tlv.body)
}

/// An integer as a number, for the fields that are small: a version, a curve
/// parameter, an exponent. A negative one or one that will not fit is refused
/// rather than wrapped.
pub fn integer_u64(tlv: &Tlv<'_>) -> Result<u64, Error> {
    let body = integer(tlv)?;
    if body.first().copied().unwrap_or(0) & 0x80 != 0 {
        return Err(Error::Structure { at: tlv.at, detail: "a negative number where a positive one belongs".into() });
    }
    let mut start = 0;
    while body.get(start).copied() == Some(0) {
        start += 1;
    }
    let digits = body.get(start..).unwrap_or_default();
    if digits.len() > 8 {
        return Err(Error::Unsupported {
            at: tlv.at,
            detail: format!("a {} byte number where one that fits in eight belongs", digits.len()),
        });
    }
    let mut v = 0u64;
    for b in digits {
        v = (v << 8) | u64::from(*b);
    }
    Ok(v)
}

pub fn boolean(tlv: &Tlv<'_>) -> Result<bool, Error> {
    tlv.expect(Tag::universal(universal::BOOLEAN))?;
    let b = match tlv.body {
        [b] => *b,
        _ => {
            return Err(Error::Structure {
                at: tlv.at,
                detail: format!("a boolean of {} bytes", tlv.body.len()),
            });
        }
    };
    match b {
        0x00 => Ok(false),
        0xff => Ok(true),
        _ => Err(Error::Structure {
            at: tlv.at,
            detail: format!("a boolean of 0x{:02x}: DER says true is 0xff and false is 0x00", b),
        }),
    }
}

pub fn null(tlv: &Tlv<'_>) -> Result<(), Error> {
    tlv.expect(Tag::universal(universal::NULL))?;
    if tlv.body.is_empty() {
        Ok(())
    } else {
        Err(Error::Structure { at: tlv.at, detail: format!("a NULL with {} bytes of content", tlv.body.len()) })
    }
}

/// An object identifier as its components. The first two share a byte, so a
/// reader that took the bytes one at a time would report them as one number.
pub fn object_id(tlv: &Tlv<'_>) -> Result<Vec<u64>, Error> {
    tlv.expect(Tag::universal(universal::OBJECT_ID))?;
    if tlv.body.is_empty() {
        return Err(Error::Structure { at: tlv.at, detail: "an object identifier with no bytes".into() });
    }
    let mut parts = Vec::new();
    let mut v: u64 = 0;
    let mut used = 0;
    let mut first = true;
    for b in tlv.body {
        if used == 0 && *b == 0x80 {
            return Err(Error::Structure {
                at: tlv.at,
                detail: "an object identifier component starting with a 0x80 byte".into(),
            });
        }
        if used == 9 {
            return Err(Error::Unsupported {
                at: tlv.at,
                detail: "an object identifier component longer than nine bytes".into(),
            });
        }
        v = (v << 7) | u64::from(b & 0x7f);
        used += 1;
        if b & 0x80 == 0 {
            if first {
                // X.690 §8.19.4: the first byte is 40 * arc1 + arc2.
                let (a, b2) = if v < 40 {
                    (0, v)
                } else if v < 80 {
                    (1, v - 40)
                } else {
                    (2, v - 80)
                };
                parts.push(a);
                parts.push(b2);
                first = false;
            } else {
                parts.push(v);
            }
            v = 0;
            used = 0;
        }
    }
    if used != 0 {
        return Err(Error::Structure { at: tlv.at, detail: "an object identifier ending inside a component".into() });
    }
    Ok(parts)
}

/// An object identifier written the way a person reads it, for a message.
pub fn object_id_text(parts: &[u64]) -> String {
    let mut s = String::new();
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            s.push('.');
        }
        s.push_str(&p.to_string());
    }
    s
}

/// The bits of a bit string and how many of the last byte are not used. DER
/// wants those unused bits to be zero, and an unused count above seven is not a
/// count.
pub fn bit_string<'a>(tlv: &Tlv<'a>) -> Result<(&'a [u8], u8), Error> {
    tlv.expect(Tag::universal(universal::BIT_STRING))?;
    let unused = match tlv.body.first() {
        Some(b) => *b,
        None => {
            return Err(Error::Structure {
                at: tlv.at,
                detail: "a bit string with no content, not even the count of unused bits".into(),
            });
        }
    };
    if unused > 7 {
        return Err(Error::Structure { at: tlv.at, detail: format!("a bit string with {} unused bits", unused) });
    }
    let bits = tlv.body.get(1..).unwrap_or_default();
    if bits.is_empty() && unused != 0 {
        return Err(Error::Structure { at: tlv.at, detail: "a bit string with no bytes and unused bits".into() });
    }
    if let Some(last) = bits.last() {
        if unused != 0 && last & ((1u8 << unused) - 1) != 0 {
            return Err(Error::Structure { at: tlv.at, detail: "a bit string whose unused bits are not zero".into() });
        }
    }
    Ok((bits, unused))
}

pub fn octet_string<'a>(tlv: &Tlv<'a>) -> Result<&'a [u8], Error> {
    tlv.expect(Tag::universal(universal::OCTET_STRING))?;
    Ok(tlv.body)
}

/// A character string's bytes. The type is checked so that a reader of names
/// never has to guess at what the bytes mean; how two strings compare is the
/// name comparison's problem, not this one's.
pub fn text<'a>(tlv: &Tlv<'a>) -> Result<&'a [u8], Error> {
    let n = tlv.tag.number;
    let is_string = tlv.tag.class == Class::Universal
        && !tlv.tag.constructed
        && matches!(
            n,
            universal::UTF8_STRING
                | universal::PRINTABLE_STRING
                | universal::IA5_STRING
                | universal::T61_STRING
                | universal::VISIBLE_STRING
                | universal::BMP_STRING
                | universal::NUMERIC_STRING
                | universal::UNIVERSAL_STRING
        );
    if !is_string {
        return Err(Error::Structure { at: tlv.at, detail: format!("{} where a character string belongs", tlv.tag) });
    }
    Ok(tlv.body)
}

fn digits(b: &[u8]) -> Option<i64> {
    if b.is_empty() {
        return None;
    }
    let mut v = 0i64;
    for c in b {
        if !c.is_ascii_digit() {
            return None;
        }
        v = v * 10 + i64::from(c - b'0');
    }
    Some(v)
}

fn leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Days from 1970-01-01 to a date in the proleptic Gregorian calendar, from the
/// civil year and month, so a validity window needs no table of months.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// UTCTime or GeneralizedTime as seconds since 1970, in the Z form with seconds
/// present, which is what RFC 5280 §4.1.2.5 requires of a certificate. An
/// offset is refused rather than honoured: a validity window read as two hours
/// wider than the issuer wrote it is a window nobody signed for.
pub fn time(tlv: &Tlv<'_>) -> Result<i64, Error> {
    let bad = |detail: String| Error::Structure { at: tlv.at, detail };
    let body = tlv.body;
    let (year, month, day, hour, minute, second) = match tlv.tag {
        Tag { class: Class::Universal, constructed: false, number: universal::UTC_TIME } => {
            if body.len() != 13 || body.get(12).copied() != Some(b'Z') {
                return Err(bad(format!("a UTCTime of {} bytes: RFC 5280 wants YYMMDDHHMMSSZ", body.len())));
            }
            let yy = digits(body.get(0..2).unwrap_or_default()).ok_or_else(|| bad("a UTCTime whose year is not digits".into()))?;
            let mo = digits(body.get(2..4).unwrap_or_default()).ok_or_else(|| bad("a UTCTime whose month is not digits".into()))?;
            let da = digits(body.get(4..6).unwrap_or_default()).ok_or_else(|| bad("a UTCTime whose day is not digits".into()))?;
            let ho = digits(body.get(6..8).unwrap_or_default()).ok_or_else(|| bad("a UTCTime whose hour is not digits".into()))?;
            let mi = digits(body.get(8..10).unwrap_or_default()).ok_or_else(|| bad("a UTCTime whose minute is not digits".into()))?;
            let se = digits(body.get(10..12).unwrap_or_default()).ok_or_else(|| bad("a UTCTime whose second is not digits".into()))?;
            // RFC 5280 §4.1.2.5.1: 00 through 49 are 20xx, 50 through 99 are
            // 19xx, which is a rule about the encoding and not about the year.
            let y = if yy < 50 { 2000 + yy } else { 1900 + yy };
            (y, mo, da, ho, mi, se)
        }
        Tag { class: Class::Universal, constructed: false, number: universal::GENERALIZED_TIME } => {
            if body.len() != 15 || body.get(14).copied() != Some(b'Z') {
                return Err(bad(format!("a GeneralizedTime of {} bytes: RFC 5280 wants YYYYMMDDHHMMSSZ", body.len())));
            }
            let y = digits(body.get(0..4).unwrap_or_default()).ok_or_else(|| bad("a GeneralizedTime whose year is not digits".into()))?;
            let mo = digits(body.get(4..6).unwrap_or_default()).ok_or_else(|| bad("a GeneralizedTime whose month is not digits".into()))?;
            let da = digits(body.get(6..8).unwrap_or_default()).ok_or_else(|| bad("a GeneralizedTime whose day is not digits".into()))?;
            let ho = digits(body.get(8..10).unwrap_or_default()).ok_or_else(|| bad("a GeneralizedTime whose hour is not digits".into()))?;
            let mi = digits(body.get(10..12).unwrap_or_default()).ok_or_else(|| bad("a GeneralizedTime whose minute is not digits".into()))?;
            let se = digits(body.get(12..14).unwrap_or_default()).ok_or_else(|| bad("a GeneralizedTime whose second is not digits".into()))?;
            (y, mo, da, ho, mi, se)
        }
        _ => return Err(Error::Structure { at: tlv.at, detail: format!("{} where a time belongs", tlv.tag) }),
    };
    if !(1..=12).contains(&month) {
        return Err(bad(format!("month {}", month)));
    }
    if day < 1 || day > days_in_month(year, month) {
        return Err(bad(format!("day {} of month {} in {}", day, month, year)));
    }
    if hour > 23 || minute > 59 || second > 60 {
        return Err(bad(format!("{}:{}:{}", hour, minute, second)));
    }
    Ok(days_from_civil(year, month, day) * 86400 + hour * 3600 + minute * 60 + second)
}

/// Lowercase hex, for a message that has to show bytes.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(char::from(*DIGITS.get(usize::from(b >> 4)).unwrap_or(&b'0')));
        s.push(char::from(*DIGITS.get(usize::from(b & 0x0f)).unwrap_or(&b'0')));
    }
    s
}
