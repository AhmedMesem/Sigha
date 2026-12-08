//! The fetch layer: a link goes in and a file comes out.
//!
//! It sits in front of the converter, not inside it. Its output is a file on
//! disk indistinguishable from one the user already had, so every existing
//! conversion path works on it unchanged.
//!
//! The rule the whole layer is built around is in `end`: a download that says
//! it succeeded while the file is incomplete is worse than one that fails.

pub mod assemble;
pub mod cli;
pub mod end;
pub mod m3u8;
pub mod mpd;
pub mod page;
pub mod plan;
pub mod probe;
pub mod remote;
pub mod state;
pub mod transfer;
pub mod transport;
pub mod verify;
pub mod wire;
