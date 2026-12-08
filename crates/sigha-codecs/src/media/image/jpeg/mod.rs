//! JPEG: the file's structure and its coefficients.
//!
//! `coeff` is the half that a byte-exact rebuild needs and that a decoder
//! normally discards: tables, scan layout, marker order, and the quantised
//! coefficients themselves. Pixels are the other half and they live on the
//! product's own path, not here.

pub mod coeff;
