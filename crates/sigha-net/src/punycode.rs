//! Punycode (RFC 3492), and the label rule of IDNA that sits on it, so a name
//! written in Arabic is a name the resolver can ask about.
//!
//! This is the boundary. [`to_ascii`] is called once, from [`super::url::Url::parse`],
//! and everything downstream works with the ascii form: the resolver asks for
//! it, the request puts it in the Host header, the report prints the unicode
//! form beside it. A conversion in two places is how a name ends up encoded
//! twice and resolved never.
//!
//! What this is not: UTS #46 mapping and NFC normalisation are not here, so a
//! label is encoded from exactly the code points it was given. An Arabic name
//! typed as it comes off a keyboard is what a registry encoded too, because a
//! keyboard produces the composed form; a name carrying a different but
//! equivalent sequence of code points would not match the registry's A-label,
//! and nothing here can tell the two apart. A label that is already `xn--` is
//! passed through untouched, which is the other half of not encoding twice.
//!
//! The algorithm is the one in the RFC: basic code points are copied, a hyphen
//! separates them from the encoded tail when there is one, and the tail is a
//! sequence of variable-length integers, each with its own bias, so that names
//! written in one script stay short.

use super::Error;

const BASE: u32 = 36;
const TMIN: u32 = 1;
const TMAX: u32 = 26;
const SKEW: u32 = 38;
const DAMP: u32 = 700;
const INITIAL_BIAS: u32 = 72;
const INITIAL_N: u32 = 128;
const MAX_CODE_POINT: u32 = 0x10ffff;
const MAX_LABEL: usize = 63;
const MAX_HOST: usize = 253;

/// The ascii form of a host name: every label either already ascii or `xn--`
/// plus its punycode. Lower case, trailing dot dropped, nothing else changed.
pub fn to_ascii(host: &str) -> Result<String, Error> {
    let trimmed = host.trim_end_matches('.');
    if trimmed.is_empty() {
        return Err(host_err(host, "the name is empty"));
    }
    // Lower case first: an A-label is lower case by definition, and a registry
    // encoded the lowered name. Two names that differ only in case must not
    // become two different A-labels.
    let lowered = trimmed.to_lowercase();
    let host = lowered.as_str();
    let mut out = String::with_capacity(host.len() + 8);
    for label in host.split('.') {
        if label.is_empty() {
            return Err(host_err(host, "two dots in a row leave an empty label"));
        }
        let alabel = if label.is_ascii() {
            label.to_ascii_lowercase()
        } else {
            let body = encode(label)?;
            let mut a = String::with_capacity(body.len() + 4);
            a.push_str("xn--");
            a.push_str(&body);
            a
        };
        if alabel.len() > MAX_LABEL {
            return Err(host_err(
                host,
                format!("a label is {} bytes once encoded, and {} is the most a label may be", alabel.len(), MAX_LABEL),
            ));
        }
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(&alabel);
    }
    if out.len() > MAX_HOST {
        return Err(host_err(
            host,
            format!("the name is {} bytes once encoded, and {} is the most a name may be", out.len(), MAX_HOST),
        ));
    }
    Ok(out)
}

/// The unicode form of an ascii host, for a person to read. A label that is not
/// `xn--` is kept as it is, so this is safe to call on any host.
pub fn to_unicode(host: &str) -> Result<String, Error> {
    let host = host.trim_end_matches('.');
    let mut out = String::with_capacity(host.len());
    for label in host.split('.') {
        if !out.is_empty() {
            out.push('.');
        }
        let lower = label.to_ascii_lowercase();
        match lower.strip_prefix("xn--") {
            Some(body) => out.push_str(&decode(body)?),
            None => out.push_str(label),
        }
    }
    Ok(out)
}

fn host_err(what: &str, detail: impl Into<String>) -> Error {
    Error::Host { what: format!("{:?}", what), detail: detail.into() }
}

fn encode(label: &str) -> Result<String, Error> {
    let points: Vec<u32> = label.chars().map(|c| c as u32).collect();
    let mut out = String::with_capacity(label.len() + 8);
    let mut basic = 0u64;
    for &c in &points {
        if c < INITIAL_N {
            out.push(char::from_u32(c).unwrap_or('\u{fffd}'));
            basic += 1;
        }
    }
    if basic > 0 {
        out.push('-');
    }
    let total = points.len() as u64;
    let mut n = INITIAL_N;
    let mut delta: u64 = 0;
    let mut bias = INITIAL_BIAS;
    let mut done = basic;
    while done < total {
        let Some(m) = points.iter().copied().filter(|&c| c >= n).min() else {
            return Err(host_err(label, "no code point left to encode, which cannot happen"));
        };
        delta += (m - n) as u64 * (done + 1);
        n = m;
        for &c in &points {
            if c < n {
                delta = delta.saturating_add(1);
            } else if c == n {
                let mut q = delta;
                let mut k = BASE;
                loop {
                    let t = threshold(k, bias);
                    if q < t as u64 {
                        break;
                    }
                    let digit = t as u64 + (q - t as u64) % (BASE - t) as u64;
                    out.push(digit_char(digit as u32));
                    q = (q - t as u64) / (BASE - t) as u64;
                    k += BASE;
                }
                out.push(digit_char(q as u32));
                bias = adapt(delta, done + 1, done == basic);
                delta = 0;
                done += 1;
            }
        }
        delta = delta.saturating_add(1);
        n += 1;
    }
    Ok(out)
}

fn decode(body: &str) -> Result<String, Error> {
    let (basic, tail) = match body.rfind('-') {
        Some(i) => (body.get(..i).unwrap_or(""), body.get(i + 1..).unwrap_or("")),
        None => ("", body),
    };
    let mut out: Vec<u32> = Vec::with_capacity(basic.len() + tail.len());
    for c in basic.chars() {
        if !c.is_ascii() {
            return Err(host_err(body, "the part before the hyphen is not ascii"));
        }
        out.push(c as u32);
    }
    let digits: Vec<char> = tail.chars().collect();
    let mut n = INITIAL_N;
    let mut i: u64 = 0;
    let mut bias = INITIAL_BIAS;
    let mut at = 0usize;
    while at < digits.len() {
        let was = i;
        let mut w: u64 = 1;
        let mut k = BASE;
        loop {
            let Some(&c) = digits.get(at) else {
                return Err(host_err(body, "the label ends in the middle of a number"));
            };
            at += 1;
            let Some(digit) = digit_value(c) else {
                return Err(host_err(body, "a character in the label is not a punycode digit"));
            };
            i = digit
                .checked_mul(w)
                .and_then(|v| i.checked_add(v))
                .ok_or_else(|| host_err(body, "the label's numbers overflow"))?;
            let t = threshold(k, bias);
            if digit < t as u64 {
                break;
            }
            w = w.checked_mul((BASE - t) as u64).ok_or_else(|| host_err(body, "the label's numbers overflow"))?;
            k += BASE;
        }
        let len = out.len() as u64 + 1;
        bias = adapt(i - was, len, was == 0);
        let up = i / len;
        n = u32::try_from(up)
            .ok()
            .and_then(|v| n.checked_add(v))
            .ok_or_else(|| host_err(body, "the label decodes past the last code point"))?;
        i %= len;
        if n > MAX_CODE_POINT || (0xd800..=0xdfff).contains(&n) {
            return Err(host_err(body, "the label decodes to something that is not a character"));
        }
        let at_index = usize::try_from(i).unwrap_or(usize::MAX);
        if at_index > out.len() {
            return Err(host_err(body, "the label points past its own end"));
        }
        out.insert(at_index, n);
        i += 1;
    }
    let mut text = String::with_capacity(out.len());
    for c in out {
        let Some(ch) = char::from_u32(c) else {
            return Err(host_err(body, "the label decodes to something that is not a character"));
        };
        text.push(ch);
    }
    Ok(text)
}

fn threshold(k: u32, bias: u32) -> u32 {
    if k <= bias {
        TMIN
    } else if k >= bias + TMAX {
        TMAX
    } else {
        k - bias
    }
}

fn adapt(delta: u64, points: u64, first: bool) -> u32 {
    let mut delta = if first { delta / DAMP as u64 } else { delta / 2 };
    delta += delta / points.max(1);
    let mut k = 0u32;
    while delta > ((BASE - TMIN) * TMAX / 2) as u64 {
        delta /= (BASE - TMIN) as u64;
        k += BASE;
    }
    k + ((BASE - TMIN + 1) as u64 * delta / (delta + SKEW as u64)) as u32
}

fn digit_char(d: u32) -> char {
    if d < 26 {
        char::from(b'a' + d as u8)
    } else {
        char::from(b'0' + (d - 26) as u8)
    }
}

fn digit_value(c: char) -> Option<u64> {
    match c {
        'a'..='z' => Some(u64::from(c as u32 - 'a' as u32)),
        'A'..='Z' => Some(u64::from(c as u32 - 'A' as u32)),
        '0'..='9' => Some(u64::from(c as u32 - '0' as u32) + 26),
        _ => None,
    }
}
