//! The seam between this layer and the network.
//!
//! Two questions, and nothing else: how long is this resource, and give me
//! these bytes from this offset. Everything the fetch layer needs is one of
//! those, so the seam is one trait with two functions, and the day the network
//! layer can answer the first question properly, the change is one function
//! here rather than a rewrite of the download path.
//!
//! Today the network can answer the second and not the first. It fetches from
//! an offset and it does not report a length, so `length` returns `None` and
//! says so; the caller then cuts the download into chunks by asking for them
//! one after another until a request comes back short, which keeps the resume
//! granularity the journal exists for. When the length arrives, the caller
//! takes the other branch and asks for the chunks in parallel, and nothing
//! else in the layer moves.

use super::end::refuse;
use crate::base::refusal::Res;

/// What came back from the wire.
pub struct WireBytes {
    pub bytes: Vec<u8>,
    /// Where the bytes start, as the server said. Zero when it sent the whole
    /// resource although an offset was asked for.
    pub from: u64,
    /// The length the server declared for the whole resource, when it said.
    pub total: Option<u64>,
}

pub trait Wire: Sync {
    /// The length of the resource, when the wire can say before the bytes
    /// arrive.
    fn length(&self, uri: &str) -> Res<Option<u64>>;
    /// Up to `cap` bytes from `from`. Fewer than `cap` means the resource ends
    /// there.
    fn fetch(&self, uri: &str, from: u64, cap: u64) -> Res<WireBytes>;
}

/// The network layer this tree already has, behind the seam.
pub struct NetWire {
    opts: crate::net::Options,
}

impl NetWire {
    pub fn new(deadline: std::time::Duration, max_bytes: u64) -> NetWire {
        let mut opts = crate::net::Options::default();
        opts.deadline = deadline;
        opts.max_bytes = max_bytes;
        NetWire { opts }
    }

    pub fn from_options(opts: crate::net::Options) -> NetWire {
        NetWire { opts }
    }
}

impl Wire for NetWire {
    fn length(&self, _uri: &str) -> Res<Option<u64>> {
        // The client reports what it read, not how long the resource is, and
        // there is no head among its functions. Answering `None` is the honest
        // answer, and the caller has a branch for it.
        Ok(None)
    }

    fn fetch(&self, uri: &str, from: u64, cap: u64) -> Res<WireBytes> {
        let mut opts = self.opts.clone();
        opts.resume_from = from;
        opts.max_bytes = opts.max_bytes.max(cap);
        let got = crate::net::fetch(uri, &opts)
            .map_err(|e| refuse(format!("transport: {uri}: {e}")))?;
        if got.status >= 400 {
            return Err(refuse(format!(
                "transport: {uri}: the server answered {} {}",
                got.status, got.reason
            )));
        }
        let from = got.resumed_at.unwrap_or(0);
        Ok(WireBytes { bytes: got.bytes, from, total: None })
    }
}
