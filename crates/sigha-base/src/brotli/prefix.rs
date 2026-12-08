//! Prefix codes, written from RFC 7932 sections 3.2 to 3.5.
//!
//! Two shapes share one reader. A simple code names up to four symbols and the
//! format supplies their lengths; a complex code first describes a prefix code
//! over the eighteen code-length symbols, then uses that code to write the
//! lengths of the real alphabet. The second one is where a decoder goes wrong
//! quietly: every field in it is a variable width, and a wrong width still
//! produces lengths that build a code, just not the code the encoder wrote.
//!
//! Nothing here is called yet. The command loop that reads with these codes is
//! the next piece, and this module is proved against the reference decoder when
//! that loop can decode a real stream, not by agreeing with itself.

#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(dead_code)]

use super::BrotliError;
use super::bits::Bits;

/// A canonical prefix code over one alphabet.
pub(crate) struct PrefixCode {
    /// How many codes there are of each length, index 0 being length 1.
    counts: [u16; 15],
    /// Symbols in canonical order: by code length, then by symbol value.
    symbols: Vec<u16>,
    /// A code of a single symbol, which is written with no bits at all.
    single: Option<u16>,
}

/// The smallest number of bits that can name every symbol of an alphabet.
pub(crate) fn alphabet_bits(alphabet_size: usize) -> u32 {
    let mut n = 0;
    while (1usize << n) < alphabet_size {
        n += 1;
    }
    n as u32
}

/// The order the code lengths of the code-length alphabet appear in, RFC 7932
/// section 3.5.
const CL_ORDER: [usize; 18] = [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15];

impl PrefixCode {
    pub(crate) fn single(symbol: u16) -> PrefixCode {
        PrefixCode { counts: [0; 15], symbols: vec![symbol], single: Some(symbol) }
    }

    /// Build the canonical code for a set of lengths.
    ///
    /// The lengths must be complete: the codes of a prefix code fill the space
    /// exactly, so `sum(1 << (15 - len))` has to come to 32768. A set that does
    /// not is a set the encoder could not have written, and building a code
    /// from it anyway gives every later symbol the wrong bits.
    pub(crate) fn canonical(lengths: &[u8]) -> Result<PrefixCode, BrotliError> {
        let mut counts = [0u16; 15];
        let mut used = 0usize;
        let mut only = 0u16;
        for (sym, &len) in lengths.iter().enumerate() {
            if len == 0 {
                continue;
            }
            if len as usize > 15 {
                return Err(BrotliError::BadCode);
            }
            counts[len as usize - 1] += 1;
            used += 1;
            only = sym as u16;
        }
        if used == 1 {
            return Ok(PrefixCode::single(only));
        }
        if used == 0 {
            return Err(BrotliError::BadCode);
        }
        // Canonical order: by length, then by symbol value.
        let mut symbols = Vec::with_capacity(used);
        for len in 1..=15usize {
            for (sym, &l) in lengths.iter().enumerate() {
                if l as usize == len {
                    symbols.push(sym as u16);
                }
            }
        }
        let space: u32 = (1..=15usize).map(|l| (counts[l - 1] as u32) << (15 - l)).sum();
        if space != 32768 {
            return Err(BrotliError::BadCode);
        }
        Ok(PrefixCode { counts, symbols, single: None })
    }

    /// Read one prefix code of `alphabet_size` symbols.
    pub(crate) fn read(b: &mut Bits<'_>, alphabet_size: usize) -> Result<PrefixCode, BrotliError> {
        let hskip = b.read(2)? as usize;
        if hskip == 1 {
            return read_simple(b, alphabet_size);
        }
        read_complex(b, alphabet_size, hskip)
    }

    /// The next symbol. A single-symbol code reads nothing, which is the whole
    /// point of the zero-length form.
    pub(crate) fn decode(&self, b: &mut Bits<'_>) -> Result<u16, BrotliError> {
        if let Some(s) = self.single {
            return Ok(s);
        }
        let mut code = 0u32;
        let mut first = 0u32;
        let mut index = 0u32;
        for len in 1..=15usize {
            code = (code << 1) | b.read(1)?;
            let count = self.counts[len - 1] as u32;
            if code < first + count {
                let at = (index + (code - first)) as usize;
                return self.symbols.get(at).copied().ok_or(BrotliError::BadCode);
            }
            index += count;
            first = (first + count) << 1;
        }
        Err(BrotliError::BadCode)
    }
}

fn read_simple(b: &mut Bits<'_>, alphabet_size: usize) -> Result<PrefixCode, BrotliError> {
    let width = alphabet_bits(alphabet_size);
    let nsym = b.read(2)? as usize + 1;
    let mut syms: Vec<u16> = Vec::with_capacity(nsym);
    for _ in 0..nsym {
        let s = b.read(width)? as u16;
        if s as usize >= alphabet_size || syms.contains(&s) {
            return Err(BrotliError::BadCode);
        }
        syms.push(s);
    }
    let tree = if nsym == 4 { b.read(1)? } else { 0 };
    if nsym == 1 {
        return Ok(PrefixCode::single(syms[0]));
    }
    let lens: &[u8] = match (nsym, tree) {
        (2, _) => &[1, 1],
        (3, _) => &[1, 2, 2],
        (4, 0) => &[2, 2, 2, 2],
        _ => &[1, 2, 3, 3],
    };
    let mut lengths = vec![0u8; alphabet_size];
    for (i, &s) in syms.iter().enumerate() {
        lengths[s as usize] = lens[i];
    }
    PrefixCode::canonical(&lengths)
}

/// One code length of the code-length alphabet: a value 0..5 written in 2 to 4
/// bits, with the bits arriving lowest first.
fn read_cl_length(b: &mut Bits<'_>) -> Result<u8, BrotliError> {
    if b.read(1)? == 0 {
        return Ok(if b.read(1)? == 0 { 0 } else { 3 });
    }
    if b.read(1)? == 0 {
        return Ok(4);
    }
    if b.read(1)? == 0 {
        return Ok(2);
    }
    Ok(if b.read(1)? == 0 { 1 } else { 5 })
}

fn read_complex(b: &mut Bits<'_>, alphabet_size: usize, hskip: usize) -> Result<PrefixCode, BrotliError> {
    eprintln!("DBG enter complex alpha={alphabet_size} hskip={hskip}");
    // The code-length code's own lengths are read until they fill the space
    // exactly: trailing zeros are left out of the stream entirely, so a reader
    // that always takes eighteen of them reads the next field as a length and
    // still gets a plausible looking code, one that is over-full rather than
    // complete. RFC 7932 section 3.5.
    let mut cl = [0u8; 18];
    let mut space = 32i64;
    let mut used = 0usize;
    let mut only = 0u16;
    for i in hskip..18 {
        let len = read_cl_length(b)?;
        cl[CL_ORDER[i]] = len;
        if len == 0 {
            continue;
        }
        used += 1;
        only = CL_ORDER[i] as u16;
        space -= 32 >> len;
        if space < 0 {
            eprintln!("DBG space<0 at i={i} space={space} alpha={alphabet_size}");
            return Err(BrotliError::BadCode);
        }
        if space == 0 {
            break;
        }
    }
    let cl_code = match used {
        0 => return Err(BrotliError::BadCode),
        1 => PrefixCode::single(only),
        _ => {
            if space != 0 {
                return Err(BrotliError::BadCode);
            }
            PrefixCode::canonical(&cl)?
        }
    };

    let mut lengths = vec![0u8; alphabet_size];
    let mut space = 32768i64;
    let mut i = 0usize;
    // The previous non-zero code length, and the run of repeats in progress:
    // its symbol (16 or 17), where it started, how long it is, and the length it
    // writes. A repeat that follows a repeat of the same kind replaces the run
    // instead of extending it, which is the one rule in this section that a
    // straightforward implementation gets wrong.
    let mut prev = 8u8;
    let mut run: Option<(u16, usize, usize, u8)> = None;

    while i < alphabet_size && space > 0 {
        let sym = cl_code.decode(b)?;
        if sym < 16 {
            run = None;
            lengths[i] = sym as u8;
            i += 1;
            if sym != 0 {
                prev = sym as u8;
                space -= 32768 >> sym;
            }
        } else {
            let (extra, base, mult) = if sym == 16 { (2, 3usize, 4usize) } else { (3, 3usize, 8usize) };
            let add = b.read(extra)? as usize + base;
            let value = if sym == 16 { prev } else { 0 };
            let (start, total, replaced) = match run {
                Some((rsym, start, prev_total, prev_value)) if rsym == sym => {
                    (start, mult * (prev_total - 2) + add, Some((prev_total, prev_value)))
                }
                _ => (i, add, None),
            };
            if start + total > alphabet_size {
                eprintln!("DBG repeat overflow start={start} total={total} alpha={alphabet_size}");
                return Err(BrotliError::BadCode);
            }
            // A repeat that replaces an earlier run of the same kind undoes what
            // that run took out of the space, at the length it actually wrote.
            if let Some((prev_total, prev_value)) = replaced {
                if prev_value != 0 {
                    space += (prev_total as i64) * (32768 >> prev_value);
                }
            }
            for k in start..start + total {
                lengths[k] = value;
            }
            if value != 0 {
                space -= (total as i64) * (32768 >> value);
            }
            i = start + total;
            run = Some((sym, start, total, value));
        }
        if space < 0 {
            eprintln!("DBG space<0 at i={i} space={space} alpha={alphabet_size}");
            return Err(BrotliError::BadCode);
        }
    }
    if space != 0 {
        // A code that fills only part of the space is a code with a single
        // symbol: the format writes one length and leaves the rest of the
        // alphabet at zero, and that symbol costs no bits at all.
        let mut only = None;
        let mut nz = 0usize;
        for (sym, &len) in lengths.iter().enumerate() {
            if len != 0 {
                nz += 1;
                only = Some(sym as u16);
            }
        }
        if nz != 1 {
            eprintln!("DBG incomplete space={space} nz={nz} i={i} alpha={alphabet_size}");
            return Err(BrotliError::BadCode);
        }
        return Ok(PrefixCode::single(only.unwrap_or(0)));
    }
    PrefixCode::canonical(&lengths)
}
