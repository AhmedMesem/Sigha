//! A length the container's 32-bit size field can hold.
//!
//! The writers in this tree put a length into a four-byte field with
//! `x.len() as u32`. Past four gigabytes that cast wraps: the file is written,
//! its header lies about its own length, and a reader stops early and loses the
//! end of the file. A conversion that refuses is only worth having if the field
//! demands it, so the field takes this type and a cast at the call site stops
//! compiling instead of passing.

use std::fmt;

/// A length that fits the four-byte size field of a RIFF or similar container.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Size32(u32);

impl Size32 {
    /// The largest length the field holds.
    pub const MAX: Size32 = Size32(u32::MAX);

    pub const fn get(self) -> u32 {
        self.0
    }

    pub const fn to_le_bytes(self) -> [u8; 4] {
        self.0.to_le_bytes()
    }

    pub const fn to_be_bytes(self) -> [u8; 4] {
        self.0.to_be_bytes()
    }
}

/// A length past what the field holds, carrying the number that was refused so
/// the sentence can name it rather than only the ceiling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size32Error {
    pub value: usize,
}

impl fmt::Display for Size32Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a size of {} bytes does not fit a 32-bit size field ({} at most)",
            self.value,
            u32::MAX
        )
    }
}

impl std::error::Error for Size32Error {}

impl TryFrom<usize> for Size32 {
    type Error = Size32Error;

    fn try_from(value: usize) -> Result<Size32, Size32Error> {
        u32::try_from(value)
            .map(Size32)
            .map_err(|_| Size32Error { value })
    }
}

impl From<Size32> for u32 {
    fn from(size: Size32) -> u32 {
        size.0
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn the_ceiling_is_accepted_and_one_past_it_is_refused() {
        // The accepted side is the control: without it, a refusal that refuses
        // everything would pass the test below.
        assert_eq!(Size32::try_from(0).unwrap().get(), 0);
        assert_eq!(
            Size32::try_from(usize::try_from(u32::MAX).unwrap()).unwrap().get(),
            u32::MAX
        );

        // A 32-bit target cannot hold the value at all, so there is nothing
        // there to refuse.
        if let Ok(past) = usize::try_from(u64::from(u32::MAX) + 1) {
            let e = Size32::try_from(past).unwrap_err();
            assert_eq!(e.value, past, "the refusal carries the number it refused");
            assert!(
                e.to_string().contains("does not fit a 32-bit size field"),
                "{e}"
            );
        }
    }
}
