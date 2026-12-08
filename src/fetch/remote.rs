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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetch::wire::WireBytes;

    /// A server that ignores the offset and sends the whole resource, which is
    /// what the field `range_ignored` in the network layer exists for.
    struct Whole(Vec<u8>);

    impl Wire for Whole {
        fn length(&self, _uri: &str) -> Res<Option<u64>> {
            Ok(Some(self.0.len() as u64))
        }

        fn fetch(&self, _uri: &str, _from: u64, _cap: u64) -> Res<WireBytes> {
            Ok(WireBytes { bytes: self.0.clone(), from: 0, total: Some(self.0.len() as u64) })
        }
    }

    #[test]
    fn a_server_that_ignores_the_offset_still_yields_the_bytes_that_were_asked_for() {
        let r = Remote::new(Box::new(Whole(b"0123456789".to_vec())), 1 << 20);
        assert_eq!(r.get("x", Some((3, 4))).unwrap(), b"456".to_vec());
        assert_eq!(r.get("x", None).unwrap().len(), 10);
        assert_eq!(r.size("x").unwrap(), Some(10));
        assert!(r.notes().is_empty(), "a source that keeps its word says nothing extra");
    }

    /// A server that declares one length and sends more than it was asked for.
    struct Loud {
        seen: std::sync::Arc<std::sync::Mutex<Vec<(u64, u64)>>>,
    }

    impl Wire for Loud {
        fn length(&self, _uri: &str) -> Res<Option<u64>> {
            Ok(Some(500))
        }

        fn fetch(&self, _uri: &str, from: u64, cap: u64) -> Res<WireBytes> {
            self.seen.lock().unwrap_or_else(|e| e.into_inner()).push((from, cap));
            Ok(WireBytes { bytes: vec![7u8; 1000], from, total: Some(500) })
        }
    }

    #[test]
    fn a_source_that_sends_more_than_it_stated_is_not_read_and_is_named() {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let r = Remote::new(Box::new(Loud { seen: seen.clone() }), 1 << 20);
        let bytes = r.get("x", Some((500, 0))).unwrap();
        assert_eq!(bytes.len(), 500, "the excess is not carried into the file");
        let notes = r.notes();
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(
            notes[0].contains("sent 1000 bytes when 500 were asked for at 0"),
            "{}",
            notes[0]
        );
        assert_eq!(
            seen.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            vec![(0, 500)],
            "one request, at the offset and length the stated size cut"
        );
    }

    #[test]
    fn an_address_is_a_url_only_when_its_scheme_says_so() {
        assert!(Remote::handles("http://example.invalid/a.ts"));
        assert!(Remote::handles("HTTPS://example.invalid/a.ts"));
        assert!(!Remote::handles("data/fetch/hls/index.m3u8"));
        assert!(!Remote::handles("http-ish.ts"));
    }
}
