//! The PEM framing: the block markers, and the certificates between them.
//!
//! The base64 underneath is `sigha_base::base64`, which is where an encoding
//! belongs and where the strict refusals live. This module knows only what PEM
//! adds to it: a body starts after `-----BEGIN CERTIFICATE-----` and ends at
//! `-----END CERTIFICATE-----`, the body is base64 with the line breaks a mail
//! client may have added, and what comes out is DER.
//!
//! A body with no certificate in it is refused rather than read as an empty list.
//! A file that was supposed to hold a trust set and holds nothing is a build that
//! trusts nothing, and it should say so where it is read instead of at the first
//! handshake.

use super::x509::{self, Certificate};
use crate::Error;

/// The DER of every certificate in a PEM body, in the order they appear.
pub fn certificates(text: &str) -> Result<Vec<Certificate>, Error> {
    let mut out = Vec::new();
    for block in text.split("-----BEGIN CERTIFICATE-----").skip(1) {
        let body = block.split("-----END CERTIFICATE-----").next().unwrap_or_default();
        let der = sigha_base::base64::decode(body)
            .map_err(|e| Error::Crypto { what: "pem certificate".into(), detail: e.to_string() })?;
        out.push(
            x509::parse(&der)
                .map_err(|e| Error::Crypto { what: "pem certificate".into(), detail: e.to_string() })?,
        );
    }
    if out.is_empty() {
        return Err(Error::Crypto { what: "pem certificate".into(), detail: "no certificate in the body".into() });
    }
    Ok(out)
}
