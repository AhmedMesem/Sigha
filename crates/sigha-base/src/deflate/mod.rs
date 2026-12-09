// One exception for the whole module, stated here instead of in each file:
// a DEFLATE/zlib port, where the window and the Huffman tables are sized by the
// format and the readers check the stream before they index it. Every other
// module in this crate keeps the deny.
#![allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod crc;
pub mod enc;
pub mod inflate;
pub mod zlib;

pub use enc as deflate;

pub use enc::Scratch;
