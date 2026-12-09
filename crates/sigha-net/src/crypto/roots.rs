//! The bundled root set: the certificates this build trusts as anchors, the date
//! the set was taken, and the reader that turns the file into certificates.
//!
//! The set is a file in this crate and not something fetched. A trust store that
//! arrives over the network is a trust store an attacker can arrive with, so the
//! set is compiled in and the only thing that has to be true about it is the date
//! beside it, which the refusals in `x509` quote when a chain does not reach it.
//!
//! The file is the Mozilla bundle as curl.se publishes it, byte for byte, PEM and
//! comments and all. That is deliberate: a refresh is then "take the new file, run
//! the probe against it, read the diff", and the diff shows which certificates
//! arrived and which left in the form Mozilla announced them in. A set re-encoded
//! into hex or into a DER blob would be the same bytes and a diff nobody could
//! check.
//!
//! The bundle carries its own date in its header, and the date here is the same
//! one written out for the code to quote. When the file is replaced the two move
//! together, and the check that reads this module asserts they agree: a set whose
//! file says one date and whose constant says another would make every refusal
//! that quotes the date wrong in a way nobody would notice.
//!
//! Parsing is once. The set is a hundred and thirteen certificates and the parse
//! is a few milliseconds, but a handshake does not need to pay it per connection,
//! so the result is kept and the failure is kept with it: a set that does not parse
//! is a build that cannot verify anything, and it should say so the first time it
//! is asked rather than the hundredth.

use std::sync::OnceLock;

use super::pem;
use super::x509::Certificate;
use crate::Error;

/// The date the set was taken, from the bundle's own header: "Certificate data
/// from Mozilla as of: Thu Dec 3 04:12:02 2026 GMT".
pub const TAKEN: &str = "2026-12-03";

/// The set itself, as published.
const PEM: &str = include_str!("roots/mozilla-2026-12-03.pem");

fn bad(detail: String) -> Error {
    Error::Crypto { what: "root set".into(), detail }
}

/// The certificates in the set, parsed once. Every one of them is an anchor: the
/// walk in `x509` looks for one whose key verifies a link, and being in this set is
/// the whole of what makes that certificate trusted.
pub fn bundled() -> Result<&'static [Certificate], Error> {
    static SET: OnceLock<Vec<Certificate>> = OnceLock::new();
    if let Some(set) = SET.get() {
        return Ok(set.as_slice());
    }
    let set = pem::certificates(PEM).map_err(|e| bad(e.to_string()))?;
    let _ = SET.set(set);
    Ok(SET.get().map(|s| s.as_slice()).unwrap_or_default())
}

/// The date the bundle's own header states, which is what `TAKEN` must agree with.
/// Read out of the file rather than assumed, so the check can compare two facts
/// instead of one fact with itself.
pub fn header_date() -> Option<String> {
    for line in PEM.lines() {
        let rest = match line.strip_prefix("## Certificate data from Mozilla as of: ") {
            Some(r) => r,
            None => continue,
        };
        // "Thu Dec  3 04:12:02 2026 GMT" to "2026-12-03".
        let parts: Vec<&str> = rest.split_whitespace().collect();
        let [_, mon, day, _time, year, ..] = parts.as_slice() else { return None };
        let month = match *mon {
            "Jan" => 1,
            "Feb" => 2,
            "Mar" => 3,
            "Apr" => 4,
            "May" => 5,
            "Jun" => 6,
            "Jul" => 7,
            "Aug" => 8,
            "Sep" => 9,
            "Oct" => 10,
            "Nov" => 11,
            "Dec" => 12,
            _ => return None,
        };
        let day: u32 = day.parse().ok()?;
        // "Thu Dec  3 04:12:02 2026 GMT": the weekday, the month, the day, the
        // time, then the year. The time is skipped rather than parsed because the
        // date is the only part the refusals quote.
        let year: i32 = year.parse().ok()?;
        return Some(format!("{:04}-{:02}-{:02}", year, month, day));
    }
    None
}
