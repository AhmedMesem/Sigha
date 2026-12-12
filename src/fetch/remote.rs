//! Where the bytes come from when the address is a url.
//!
//! This is an adapter, not a client. Every byte is fetched by the network
//! layer through the seam in `wire`, so there is one place that speaks HTTP in
//! this tree, and this file only answers the two questions the download path
//! asks of any source.

use super::end::refuse;
use super::transport::Transport;
use super::wire::Wire;
use crate::base::refusal::Res;

pub struct Remote {
    wire: Box<dyn Wire>,
    /// The most bytes one request may ask for.
    cap: u64,
    /// What the source did that the report has to carry.
    notes: std::sync::Mutex<Vec<String>>,
}

impl Remote {
    pub fn new(wire: Box<dyn Wire>, cap: u64) -> Remote {
        Remote { wire, cap, notes: std::sync::Mutex::new(Vec::new()) }
    }

    fn note(&self, what: String) {
        if let Ok(mut n) = self.notes.lock() {
            n.push(what);
        }
    }

    /// Whether an address is one this transport can reach.
    pub fn handles(uri: &str) -> bool {
        let low = uri.to_ascii_lowercase();
        low.starts_with("http://") || low.starts_with("https://")
    }
}

impl Transport for Remote {
    fn kind(&self) -> &'static str {
        "http"
    }

    fn notes(&self) -> Vec<String> {
        self.notes.lock().map(|n| n.clone()).unwrap_or_default()
    }

    fn size(&self, uri: &str) -> Res<Option<u64>> {
        self.wire.length(uri)
    }

    fn get(&self, uri: &str, range: Option<(u64, u64)>) -> Res<Vec<u8>> {
        let (len, off) = match range {
            None => (self.cap, 0),
            Some((len, off)) => (len.min(self.cap), off),
        };
        let got = self.wire.fetch(uri, off, len)?;
        // The server may have sent the whole resource although an offset was
        // asked for. `from` is where the bytes really start, so the slice is
        // taken from there and never assumed.
        let start = off.saturating_sub(got.from) as usize;
        if start > got.bytes.len() {
            return Err(refuse(format!(
                "transport: {uri}: asked for bytes from {off}, but the server sent {} bytes from {}",
                got.bytes.len(),
                got.from
            )));
        }
        let end = start.saturating_add(len as usize).min(got.bytes.len());
        // A server that starts where it was asked and still sends more than it
        // was asked for has contradicted the length it declared. The excess is
        // not read, and it is not swallowed either: the pieces were cut to what
        // it said, so the report has to carry this.
        if got.from == off && got.bytes.len() as u64 > len {
            self.note(format!(
                "the source sent {} bytes when {len} were asked for at {off}, so the length it declared is not the length it has",
                got.bytes.len()
            ));
        }
        Ok(got.bytes[start..end].to_vec())
    }
}
