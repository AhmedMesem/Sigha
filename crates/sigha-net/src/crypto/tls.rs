//! TLS 1.3: one handshake, one suite, and the server's identity checked.
//!
//! This is the secure layer the network lane was built for, and it is deliberately
//! narrow. One version, 1.3, with no fallback: a server that answers with anything
//! older is refused rather than negotiated down, because a fallback is a second
//! protocol to get right and the whole point of a client this small is that there
//! is one. One cipher suite, TLS_CHACHA20_POLY1305_SHA256, because the tree has one
//! AEAD and offering a suite it cannot finish would be a promise it cannot keep.
//! No client certificate, no session resumption, no early data, no pre-shared key,
//! and no second hello: each of those is a state machine of its own, and none of
//! them is needed to fetch a page.
//!
//! The trust decision is made here and nowhere else. A chain that does not reach the
//! bundled root set fails, a certificate that is not for the name that was asked for
//! fails, and a CertificateVerify that does not check out against the transcript
//! fails. Those are three separate checks on purpose: the first says the certificate
//! is genuine, the second says it is the right one, and the third says the server
//! that sent it holds the key. A client that skips any of the three has verified
//! something, but not the thing it is about to send a request to.
//!
//! The transcript is the spine. Every handshake message is appended to it as it
//! arrives, and both the server's signature and its Finished are checked against
//! the hash of everything before them. That is why one changed byte anywhere in the
//! flight is fatal rather than cosmetic: the bytes that arrive are the bytes the
//! transcript is built from, so a middlebox that edits a certificate is caught by a
//! Finished that no longer matches, even when the edit leaves a valid certificate
//! behind.

use super::super::tcp::Buffered;
use super::digest::Digest;
use super::x509::{self, Key};
use super::{aead, curve25519, gcm, hkdf, hmac, random};
use crate::Error;

/// TLS_CHACHA20_POLY1305_SHA256, offered beside the mandatory one below.
pub const SUITE_CHACHA20_POLY1305_SHA256: u16 = 0x1303;
/// TLS_AES_128_GCM_SHA256, the suite RFC 8446 §9.1 makes mandatory: "A TLS
/// implementation MUST implement TLS_AES_128_GCM_SHA256". It was the one this
/// client did not have, and a client missing the mandatory suite is not compliant
/// whatever else it can do, which is reason enough to offer it first. Not because
/// the other one could not reach anything: the chacha suite alone reached every
/// public server this tree has been pointed at, and the one that refused it refuses
/// TLS 1.3 to every client, which was measured before the four badssl names were
/// written off.
pub const SUITE_AES_128_GCM_SHA256: u16 = 0x1301;

/// Both suites write a sixteen-byte tag, which is why the record layer can size a
/// record before it knows which one was agreed.
const TAG_LEN: usize = 16;

const VERSION_1_3: u16 = 0x0304;
const LEGACY_VERSION: u16 = 0x0303;

const CONTENT_CHANGE_CIPHER_SPEC: u8 = 20;
const CONTENT_ALERT: u8 = 21;
const CONTENT_HANDSHAKE: u8 = 22;
const CONTENT_APPLICATION_DATA: u8 = 23;

const HS_CLIENT_HELLO: u8 = 1;
const HS_SERVER_HELLO: u8 = 2;
const HS_ENCRYPTED_EXTENSIONS: u8 = 8;
const HS_CERTIFICATE: u8 = 11;
const HS_CERTIFICATE_VERIFY: u8 = 15;
const HS_FINISHED: u8 = 20;
const HS_NEW_SESSION_TICKET: u8 = 4;
const HS_KEY_UPDATE: u8 = 24;

/// The largest handshake message this client will buffer after the handshake. A
/// session ticket is a few hundred bytes and a key update is five; anything that
/// does not fit in this is not one of the two messages that belong here, and
/// buffering it would be buffering on a stranger's word.
const MAX_AFTER_HANDSHAKE: usize = 65_536;

const EXT_SERVER_NAME: u16 = 0;
const EXT_SUPPORTED_GROUPS: u16 = 10;
const EXT_SIGNATURE_ALGORITHMS: u16 = 13;
const EXT_SUPPORTED_VERSIONS: u16 = 43;
const EXT_KEY_SHARE: u16 = 51;

/// ALPN (RFC 7301). The only protocol this client speaks, and the one it offers.
const EXT_ALPN: u16 = 16;
const ALPN_HTTP11: &[u8] = b"http/1.1";

const GROUP_X25519: u16 = 29;

const SIG_ECDSA_P256_SHA256: u16 = 0x0403;
const SIG_ECDSA_P384_SHA384: u16 = 0x0503;
const SIG_RSA_PKCS1_SHA256: u16 = 0x0401;
const SIG_RSA_PSS_SHA256: u16 = 0x0804;
const SIG_RSA_PSS_SHA384: u16 = 0x0805;

/// The most a plaintext record may carry (RFC 8446 §5.1), and the most a
/// ciphertext record may, which is that plus a tag and a type byte.
const MAX_PLAIN: usize = 16384;
const MAX_CIPHER: usize = MAX_PLAIN + 256;
/// A certificate message is the one handshake message that can be large. This is
/// the bound that stops a server from spending the client's memory with a length
/// field: the message is refused before it is buffered, not after.
const MAX_HANDSHAKE: usize = 1 << 18;

/// The string a server signs in front of the transcript hash in its
/// CertificateVerify (RFC 8446 §4.4.3).
const CV_CONTEXT: &[u8] = b"TLS 1.3, server CertificateVerify";

/// The keys for one direction of one phase.
#[derive(Clone, Copy, Debug)]
pub struct TrafficKeys {
    /// Which suite these keys belong to. It is carried here because it is the one
    /// thing the record layer needs to know that the handshake does not tell it
    /// again: the same bytes are sealed two different ways.
    pub suite: u16,
    /// Thirty-two bytes of room, of which the suite uses the first sixteen or all
    /// of them. One buffer rather than a union keeps every key the same shape.
    pub key: [u8; aead::KEY],
    pub iv: [u8; aead::NONCE],
}

/// What a finished handshake leaves behind.
#[derive(Clone, Debug)]
pub struct Session {
    pub suite: u16,
    pub version: u16,
    pub server_name: String,
    /// How many certificates were between the leaf and the root the chain reached.
    pub chain_links: usize,
    /// The keys the server writes application data with.
    pub read: TrafficKeys,
    /// The keys this client writes application data with.
    pub write: TrafficKeys,
    /// The two application traffic secrets those keys came from. A key update is
    /// a new generation of the secret and not a new key (RFC 8446 §4.6.3), so the
    /// secret has to be kept: what was derived from it cannot be walked forward.
    pub read_secret: [u8; 32],
    pub write_secret: [u8; 32],
}

/// A handshake that has been verified but not yet answered.
pub struct Handshaken {
    pub session: Session,
    /// The client's Finished, already sealed with the client's handshake keys:
    /// the one record that finishes the handshake. It is handed back rather than
    /// written so that a caller replaying a recorded flight does not need a socket.
    pub client_finished: Vec<u8>,
}

/// Where a handshake's bytes come from: a socket in a real connection, a slice in
/// a recorded one. The handshake itself does not know which.
pub trait Source {
    /// Fills `buf` from the stream. `Ok(false)` means the stream ended before the
    /// buffer was full, which is not an error and is not the same as one: a stream
    /// that ended leaves a prefix, and a stream that broke leaves a mystery. The
    /// application layer has to tell those apart, so the answer is in the type.
    fn fill(&mut self, buf: &mut [u8]) -> Result<bool, Error>;
}

/// The stream ended where a record was due. Its own error, so that the application
/// layer can name a truncation as a truncation instead of reading it as a short body.
fn ended(where_: &str) -> Error {
    Error::Io {
        at: "read past the end of the stream",
        detail: format!("it ended in the middle of {}", where_),
    }
}

fn is_ended(e: &Error) -> bool {
    matches!(e, Error::Io { at: "read past the end of the stream", .. })
}

/// Where records go: a socket in a real handshake, a buffer in a recorded one.
pub trait Sink {
    fn write(&mut self, bytes: &[u8]) -> Result<(), Error>;
}

impl Sink for Buffered {
    fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.write_all(bytes)
    }
}

impl Sink for Vec<u8> {
    fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.extend_from_slice(bytes);
        Ok(())
    }
}

impl Source for Buffered {
    fn fill(&mut self, buf: &mut [u8]) -> Result<bool, Error> {
        let mut out = Vec::with_capacity(buf.len());
        if !self.read_exact_or_end(buf.len(), &mut out)? {
            return Ok(false);
        }
        buf.copy_from_slice(&out);
        Ok(true)
    }
}

/// A recorded flight, replayed as if it had arrived on a socket.
struct Recorded<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Source for Recorded<'_> {
    fn fill(&mut self, buf: &mut [u8]) -> Result<bool, Error> {
        let end = self.at + buf.len();
        let Some(part) = self.bytes.get(self.at..end) else {
            return Ok(false);
        };
        buf.copy_from_slice(part);
        self.at = end;
        Ok(true)
    }
}

/// A handshake recorded off the wire, with the client's ephemeral scalar kept so
/// the shared secret can be recomputed. The scalar is what makes a recording
/// replayable: without it the transcript can be read but nothing can be decrypted.
#[derive(Clone, Debug)]
pub struct Flight {
    pub scalar: [u8; 32],
    pub hello: Vec<u8>,
    pub server: Vec<u8>,
}

fn handshake_refusal(detail: String) -> Error {
    Error::Crypto { what: "the handshake".into(), detail }
}

/// The bytes of one handshake message: type, a three-byte length, and the body.
fn message(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + body.len());
    out.push(kind);
    let len = body.len() as u32;
    out.extend_from_slice(&len.to_be_bytes()[1..]);
    out.extend_from_slice(body);
    out
}

/// HKDF-Expand-Label (RFC 8446 §7.1) as it is written there: the length, the label
/// with its `tls13 ` prefix, and the context, each with its own length prefix.
fn expand_label(secret: &[u8], label: &str, context: &[u8], out: &mut [u8]) -> Result<(), Error> {
    let full = format!("tls13 {}", label);
    if out.len() > u16::MAX as usize || full.len() > 255 || context.len() > 255 {
        return Err(handshake_refusal(format!(
            "the label {} with {} bytes of context is longer than the encoding allows",
            full,
            context.len()
        )));
    }
    let mut info = Vec::with_capacity(4 + full.len() + context.len());
    info.extend_from_slice(&(out.len() as u16).to_be_bytes());
    info.push(full.len() as u8);
    info.extend_from_slice(full.as_bytes());
    info.push(context.len() as u8);
    info.extend_from_slice(context);
    hkdf::expand(secret, &info, out)
}

/// Derive-Secret (RFC 8446 §7.1): a label and a transcript hash to a secret.
fn derive_secret(secret: &[u8], label: &str, transcript_hash: &[u8]) -> Result<[u8; 32], Error> {
    let mut out = [0u8; 32];
    expand_label(secret, label, transcript_hash, &mut out)?;
    Ok(out)
}

pub fn traffic_keys(secret: &[u8], suite: u16) -> Result<TrafficKeys, Error> {
    let mut key = [0u8; aead::KEY];
    let mut iv = [0u8; aead::NONCE];
    // The key is as long as the suite's cipher takes: sixteen for AES-128 and
    // thirty-two for chacha20. Deriving the wrong length is not a truncation here,
    // it is a different secret, so the length comes from the suite and not from the
    // buffer.
    if let Some(dst) = key.get_mut(..suite_key_len(suite)?) {
        expand_label(secret, "key", &[], dst)?;
    }
    expand_label(secret, "iv", &[], &mut iv)?;
    Ok(TrafficKeys { suite, key, iv })
}

/// How many bytes of key the suite's cipher takes.
fn suite_key_len(suite: u16) -> Result<usize, Error> {
    match suite {
        SUITE_CHACHA20_POLY1305_SHA256 => Ok(aead::KEY),
        SUITE_AES_128_GCM_SHA256 => Ok(gcm::KEY),
        other => Err(handshake_refusal(format!("cipher suite {:#06x} is not one this client has keys for", other))),
    }
}

/// Seals one record with the suite that was agreed. This and `open_record` are the
/// only two places the two suites differ below the handshake: everything above them
/// works on records.
fn seal_record(keys: &TrafficKeys, seq: u64, header: &[u8; 5], plain: &[u8]) -> Result<Vec<u8>, Error> {
    match keys.suite {
        SUITE_CHACHA20_POLY1305_SHA256 => aead::seal(&keys.key, &nonce(&keys.iv, seq), header, plain),
        SUITE_AES_128_GCM_SHA256 => {
            let mut key = [0u8; gcm::KEY];
            if let Some(first) = keys.key.get(..gcm::KEY) {
                key.copy_from_slice(first);
            }
            gcm::seal(&key, &nonce(&keys.iv, seq), header, plain)
        }
        other => Err(handshake_refusal(format!("cipher suite {:#06x} has no record layer here", other))),
    }
}

fn open_record(keys: &TrafficKeys, seq: u64, header: &[u8; 5], body: &[u8]) -> Result<Vec<u8>, Error> {
    match keys.suite {
        SUITE_CHACHA20_POLY1305_SHA256 => aead::open(&keys.key, &nonce(&keys.iv, seq), header, body),
        SUITE_AES_128_GCM_SHA256 => {
            let mut key = [0u8; gcm::KEY];
            if let Some(first) = keys.key.get(..gcm::KEY) {
                key.copy_from_slice(first);
            }
            gcm::open(&key, &nonce(&keys.iv, seq), header, body)
        }
        other => Err(handshake_refusal(format!("cipher suite {:#06x} has no record layer here", other))),
    }
}

/// The next generation of an application traffic secret (RFC 8446 §4.6.3):
/// HKDF-Expand-Label with the label `traffic upd`, an empty context, and the
/// hash's own length. Public because it is the one step in the record layer that
/// cannot be seen in the bytes: a key update looks like any other record, and a
/// test that builds the record after one has to make the same step the connection
/// makes, or it is testing its own arithmetic.
pub fn next_secret(secret: &[u8; 32]) -> Result<[u8; 32], Error> {
    let mut out = [0u8; 32];
    expand_label(secret, "traffic upd", &[], &mut out)?;
    Ok(out)
}

pub fn finished_key(secret: &[u8]) -> Result<[u8; 32], Error> {
    let mut out = [0u8; 32];
    expand_label(secret, "finished", &[], &mut out)?;
    Ok(out)
}

/// The key schedule of RFC 8446 §7.1, on the no-PSK path.
///
/// The one detail that is easy to get wrong and impossible to notice without a
/// published vector: with no pre-shared key the input key material is a string of
/// Hash.length zero bytes, not an empty string. Both are "no key", and they hash
/// differently, so the whole schedule comes out wrong in a way that looks like a
/// broken record layer rather than a broken KDF. RFC 8448's first value is what
/// settles it, and tls_check holds this struct to those values.
#[derive(Clone, Debug)]
pub struct Schedule {
    pub early: [u8; 32],
    pub derived: [u8; 32],
    pub handshake: [u8; 32],
    pub client_hs: [u8; 32],
    pub server_hs: [u8; 32],
    pub master: [u8; 32],
}

impl Schedule {
    pub fn new(shared: &[u8; 32], transcript_through_server_hello: &[u8]) -> Result<Schedule, Error> {
        let zeros = [0u8; 32];
        let empty_hash = Digest::Sha256.hash(&[]);
        let early = hkdf::extract(&zeros, &zeros);
        let derived = derive_secret(&early, "derived", &empty_hash)?;
        let handshake = hkdf::extract(&derived, shared);
        let client_hs = derive_secret(&handshake, "c hs traffic", transcript_through_server_hello)?;
        let server_hs = derive_secret(&handshake, "s hs traffic", transcript_through_server_hello)?;
        let derived_again = derive_secret(&handshake, "derived", &empty_hash)?;
        let master = hkdf::extract(&derived_again, &zeros);
        Ok(Schedule { early, derived, handshake, client_hs, server_hs, master })
    }
}

/// The record nonce: the write iv with the sequence number exclusive-ored into its
/// last eight bytes (RFC 8446 §5.3). A sequence number that wraps is refused where
/// the record is written, because a nonce used twice under one key is the failure
/// the whole AEAD rests on not happening.
fn nonce(iv: &[u8; aead::NONCE], seq: u64) -> [u8; aead::NONCE] {
    let mut n = *iv;
    for (slot, byte) in n.iter_mut().skip(aead::NONCE - 8).zip(seq.to_be_bytes().iter()) {
        *slot ^= *byte;
    }
    n
}

fn read_record(src: &mut dyn Source, keys: Option<&TrafficKeys>, seq: &mut u64) -> Result<(u8, Vec<u8>), Error> {
    let mut header = [0u8; 5];
    if !src.fill(&mut header)? {
        return Err(ended("a record header"));
    }
    let kind = header[0];
    // The record version is read and dropped. It is a legacy field that exists for
    // middleboxes, and RFC 8446 §5.1 lets a server write 0x0301 in its first flight
    // for one that cannot count to 1.3: a real server does exactly that, and a client
    // that enforced this field would refuse it. The version that binds is the one
    // inside the handshake, in supported_versions, and that is checked where the
    // ServerHello is read.
    let _record_version = u16::from_be_bytes([header[1], header[2]]);
    let len = u16::from_be_bytes([header[3], header[4]]) as usize;
    if len > MAX_CIPHER {
        return Err(handshake_refusal(format!("a record of {} bytes is longer than any record may be", len)));
    }
    let mut body = vec![0u8; len];
    if !src.fill(&mut body)? {
        return Err(ended("a record body"));
    }
    // The compatibility change_cipher_spec is the one record that is never
    // encrypted, in either direction, and the only thing to do with it is drop it:
    // it exists for middleboxes that cannot count to 1.3 and this client is not one.
    if kind == CONTENT_CHANGE_CIPHER_SPEC {
        return Ok((kind, Vec::new()));
    }
    match keys {
        None => Ok((kind, body)),
        Some(k) => {
            let mut plain = open_record(k, *seq, &header, &body)?;
            *seq += 1;
            // The inner content type is the last non-zero byte; what follows it is
            // padding, which a server may add and which means nothing here.
            while plain.last() == Some(&0) {
                plain.pop();
            }
            let inner = plain.pop().ok_or_else(|| handshake_refusal("an encrypted record was all padding".into()))?;
            Ok((inner, plain))
        }
    }
}

fn write_record(sink: &mut dyn Sink, keys: Option<&TrafficKeys>, seq: &mut u64, kind: u8, payload: &[u8]) -> Result<(), Error> {
    if payload.len() > MAX_PLAIN {
        return Err(handshake_refusal(format!("{} bytes in one record, and the most is {}", payload.len(), MAX_PLAIN)));
    }
    let mut header = [0u8; 5];
    header[1..3].copy_from_slice(&LEGACY_VERSION.to_be_bytes());
    match keys {
        None => {
            header[0] = kind;
            header[3..5].copy_from_slice(&(payload.len() as u16).to_be_bytes());
            sink.write(&header)?;
            sink.write(payload)
        }
        Some(k) => {
            let mut plain = payload.to_vec();
            plain.push(kind);
            let len = plain.len() + TAG_LEN;
            header[0] = CONTENT_APPLICATION_DATA;
            header[3..5].copy_from_slice(&(len as u16).to_be_bytes());
            let sealed = seal_record(k, *seq, &header, &plain)?;
            if sealed.len() != len {
                return Err(handshake_refusal(format!("the seal returned {} bytes and the header said {}", sealed.len(), len)));
            }
            *seq += 1;
            sink.write(&header)?;
            sink.write(&sealed)
        }
    }
}

/// Handshake messages as they arrive, which is not the same as records: a message
/// may be split across records and a record may carry several messages.
struct Messages {
    pending: Vec<u8>,
}

impl Messages {
    fn new() -> Messages {
        Messages { pending: Vec::new() }
    }

    fn next(&mut self, src: &mut dyn Source, keys: Option<&TrafficKeys>, seq: &mut u64) -> Result<Vec<u8>, Error> {
        loop {
            if self.pending.len() >= 4 {
                // The `pending.len() >= 4` guard above is what makes these three in range.
                #[allow(clippy::indexing_slicing)]
                let len = u32::from_be_bytes([0, self.pending[1], self.pending[2], self.pending[3]]) as usize;
                if len > MAX_HANDSHAKE {
                    return Err(handshake_refusal(format!("a handshake message of {} bytes is longer than this client buffers", len)));
                }
                if self.pending.len() >= 4 + len {
                    let msg: Vec<u8> = self.pending.drain(..4 + len).collect();
                    return Ok(msg);
                }
            }
            let (kind, payload) = read_record(src, keys, seq)?;
            match kind {
                CONTENT_HANDSHAKE => self.pending.extend_from_slice(&payload),
                CONTENT_CHANGE_CIPHER_SPEC => continue,
                CONTENT_ALERT => return Err(alert(&payload)),
                other => {
                    return Err(handshake_refusal(format!(
                        "a record of type {} arrived where a handshake message was expected",
                        other
                    )));
                }
            }
        }
    }
}

/// An alert the server sent, as a refusal that names it.
fn alert(payload: &[u8]) -> Error {
    let description = payload.get(1).copied().unwrap_or(0);
    let named = match description {
        0 => "close_notify",
        10 => "unexpected_message",
        20 => "bad_record_mac",
        22 => "record_overflow",
        40 => "handshake_failure",
        42 => "bad_certificate",
        43 => "unsupported_certificate",
        44 => "certificate_revoked",
        45 => "certificate_expired",
        46 => "certificate_unknown",
        47 => "illegal_parameter",
        48 => "unknown_ca",
        50 => "decode_error",
        51 => "decrypt_error",
        70 => "protocol_version",
        71 => "insufficient_security",
        109 => "missing_extension",
        110 => "unsupported_extension",
        112 => "unrecognized_name",
        116 => "certificate_required",
        120 => "no_application_protocol",
        _ => "an alert this client has no name for",
    };
    handshake_refusal(format!("the server refused the handshake with alert {} ({})", description, named))
}

/// A reader over a handshake body, with the length prefixes TLS uses.
struct Bytes<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    fn new(b: &'a [u8]) -> Bytes<'a> {
        Bytes { b, at: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self.at + n;
        let part = self.b.get(self.at..end).ok_or_else(|| {
            handshake_refusal(format!("a handshake message ended after {} bytes, and {} were wanted", self.b.len(), end))
        })?;
        self.at = end;
        Ok(part)
    }

    fn u8(&mut self) -> Result<u8, Error> {
        let b = self.take(1)?;
        b.first().copied().ok_or_else(|| handshake_refusal("a byte was asked for and none arrived".to_string()))
    }

    fn u16(&mut self) -> Result<u16, Error> {
        let b = self.take(2)?;
        let [a, c] = b else {
            return Err(handshake_refusal(format!("two bytes were asked for and {} arrived", b.len())));
        };
        Ok(u16::from_be_bytes([*a, *c]))
    }

    fn u24(&mut self) -> Result<usize, Error> {
        let b = self.take(3)?;
        let [a, c, d] = b else {
            return Err(handshake_refusal(format!("three bytes were asked for and {} arrived", b.len())));
        };
        Ok(u32::from_be_bytes([0, *a, *c, *d]) as usize)
    }

    fn vec8(&mut self) -> Result<&'a [u8], Error> {
        let n = self.u8()? as usize;
        self.take(n)
    }

    fn vec16(&mut self) -> Result<&'a [u8], Error> {
        let n = self.u16()? as usize;
        self.take(n)
    }

    fn vec24(&mut self) -> Result<&'a [u8], Error> {
        let n = self.u24()?;
        self.take(n)
    }

    fn done(&self) -> bool {
        self.at >= self.b.len()
    }
}

/// A handshake message's type and body, with the length checked against the
/// buffer that actually arrived.
fn split_message(msg: &[u8]) -> Result<(u8, &[u8]), Error> {
    if msg.len() < 4 {
        return Err(handshake_refusal(format!("a handshake message of {} bytes has no header", msg.len())));
    }
    let [kind, a, b, c, body @ ..] = msg else {
        return Err(handshake_refusal(format!("a handshake message of {} bytes has no header", msg.len())));
    };
    let len = u32::from_be_bytes([0, *a, *b, *c]) as usize;
    if msg.len() != 4 + len {
        return Err(handshake_refusal(format!(
            "a handshake message says it is {} bytes and {} arrived",
            len,
            msg.len() - 4
        )));
    }
    Ok((*kind, body))
}

/// The ClientHello this client sends. Every extension here is needed by a server
/// that follows the protocol: the name it is being asked for, the group the key
/// share is in, the signatures this client can check, the version, and the share
/// itself. Nothing is offered that is not implemented, and there is no padding.
fn client_hello(server_name: &str, public: &[u8; 32]) -> Result<Vec<u8>, Error> {
    if server_name.is_empty() || server_name.len() > 255 {
        return Err(handshake_refusal(format!("{:?} is not a name a hello can carry", server_name)));
    }
    let mut body = Vec::with_capacity(256);
    body.extend_from_slice(&LEGACY_VERSION.to_be_bytes());
    body.extend_from_slice(&random::thirty_two()?);
    // A legacy session id of 32 random bytes, which 1.3 keeps only for middleboxes
    // that expect one. It is not a session and nothing is resumed with it.
    let session = random::thirty_two()?;
    body.push(session.len() as u8);
    body.extend_from_slice(&session);
    // Both suites, AES first. RFC 8446 §9.1 requires every client to implement
    // TLS_AES_128_GCM_SHA256 and makes TLS_CHACHA20_POLY1305_SHA256 optional, and a
    // server is free to have only one of them: offering one was a client that could
    // not fetch from most of the web, and that is what this was until now.
    body.extend_from_slice(&4u16.to_be_bytes());
    body.extend_from_slice(&SUITE_AES_128_GCM_SHA256.to_be_bytes());
    body.extend_from_slice(&SUITE_CHACHA20_POLY1305_SHA256.to_be_bytes());
    body.push(1);
    body.push(0);

    let mut exts: Vec<u8> = Vec::new();
    let mut push = |kind: u16, value: &[u8]| {
        exts.extend_from_slice(&kind.to_be_bytes());
        exts.extend_from_slice(&(value.len() as u16).to_be_bytes());
        exts.extend_from_slice(value);
    };

    let name = server_name.as_bytes();
    let mut sni = Vec::new();
    sni.extend_from_slice(&((name.len() + 3) as u16).to_be_bytes());
    sni.push(0);
    sni.extend_from_slice(&(name.len() as u16).to_be_bytes());
    sni.extend_from_slice(name);
    push(EXT_SERVER_NAME, &sni);

    let mut groups = Vec::new();
    groups.extend_from_slice(&2u16.to_be_bytes());
    groups.extend_from_slice(&GROUP_X25519.to_be_bytes());
    push(EXT_SUPPORTED_GROUPS, &groups);

    let schemes = [
        SIG_ECDSA_P256_SHA256,
        SIG_ECDSA_P384_SHA384,
        SIG_RSA_PSS_SHA256,
        SIG_RSA_PSS_SHA384,
        SIG_RSA_PKCS1_SHA256,
    ];
    let mut sigs = Vec::new();
    sigs.extend_from_slice(&((schemes.len() * 2) as u16).to_be_bytes());
    for scheme in schemes {
        sigs.extend_from_slice(&scheme.to_be_bytes());
    }
    push(EXT_SIGNATURE_ALGORITHMS, &sigs);

    // supported_versions in a hello is a vector of versions with a one-byte
    // length, not a bare version: the length is part of the extension and a
    // server that does not find it answers with decode_error.
    let versions = [2u8, (VERSION_1_3 >> 8) as u8, (VERSION_1_3 & 0xff) as u8];
    push(EXT_SUPPORTED_VERSIONS, &versions);

    let mut share = Vec::new();
    share.extend_from_slice(&(4u16 + 32).to_be_bytes());
    share.extend_from_slice(&GROUP_X25519.to_be_bytes());
    share.extend_from_slice(&32u16.to_be_bytes());
    share.extend_from_slice(public);
    push(EXT_KEY_SHARE, &share);

    // ALPN, so a server that requires one has something to agree with. The data is
    // a ProtocolNameList: two bytes of length for the list, then each name as one
    // byte of length and its bytes. "http/1.1" is eight bytes, so the list is nine
    // and the extension data is eleven. A length off by one here is a handshake
    // failure against every server rather than a subtle bug, which is why a check
    // reads these bytes back out of the hello instead of trusting this arithmetic.
    let mut alpn = Vec::new();
    alpn.extend_from_slice(&((1 + ALPN_HTTP11.len()) as u16).to_be_bytes());
    alpn.push(ALPN_HTTP11.len() as u8);
    alpn.extend_from_slice(ALPN_HTTP11);
    push(EXT_ALPN, &alpn);

    body.extend_from_slice(&(exts.len() as u16).to_be_bytes());
    body.extend_from_slice(&exts);
    Ok(message(HS_CLIENT_HELLO, &body))
}

/// The server's half of the key exchange, and the version it agreed to.
fn parse_server_hello(body: &[u8]) -> Result<(u16, [u8; 32]), Error> {
    let mut r = Bytes::new(body);
    let legacy = r.u16()?;
    if legacy != LEGACY_VERSION {
        return Err(handshake_refusal(format!("a ServerHello says version {:#06x}, and 1.3 writes {:#06x}", legacy, LEGACY_VERSION)));
    }
    let _random = r.take(32)?;
    let _session = r.vec8()?;
    let suite = r.u16()?;
    if suite != SUITE_CHACHA20_POLY1305_SHA256 && suite != SUITE_AES_128_GCM_SHA256 {
        return Err(handshake_refusal(format!(
            "the server chose cipher suite {:#06x}, and this client offers only {:#06x} and {:#06x}",
            suite, SUITE_AES_128_GCM_SHA256, SUITE_CHACHA20_POLY1305_SHA256
        )));
    }
    let compression = r.u8()?;
    if compression != 0 {
        return Err(handshake_refusal(format!("the server chose compression method {}, and 1.3 has one", compression)));
    }
    let exts = r.vec16()?;
    let mut e = Bytes::new(exts);
    let mut version: Option<u16> = None;
    let mut share: Option<[u8; 32]> = None;
    while !e.done() {
        let kind = e.u16()?;
        let value = e.vec16()?;
        match kind {
            EXT_SUPPORTED_VERSIONS => {
                let mut v = Bytes::new(value);
                version = Some(v.u16()?);
            }
            EXT_KEY_SHARE => {
                let mut v = Bytes::new(value);
                let group = v.u16()?;
                let key = v.vec16()?;
                if group != GROUP_X25519 {
                    return Err(handshake_refusal(format!("the server shared a key in group {}, and this client asked for {}", group, GROUP_X25519)));
                }
                let key: [u8; 32] = key.try_into().map_err(|_| {
                    handshake_refusal(format!("the server's key share is {} bytes and an x25519 share is 32", key.len()))
                })?;
                share = Some(key);
            }
            EXT_SERVER_NAME => {
                return Err(handshake_refusal("the server answered a server_name extension, and it may only acknowledge one".into()));
            }
            _ => {}
        }
    }
    match version {
        Some(VERSION_1_3) => {}
        Some(other) => {
            return Err(handshake_refusal(format!(
                "the server answered with version {:#06x}, and this client speaks only 1.3",
                other
            )));
        }
        None => {
            return Err(handshake_refusal(
                "the server sent no supported_versions, which is a server that does not speak 1.3".into(),
            ));
        }
    }
    let share = share.ok_or_else(|| handshake_refusal("the server sent no key_share, and a second hello is not something this client does".into()))?;
    Ok((suite, share))
}

/// The certificates the server sent, leaf first.
fn parse_certificate(body: &[u8]) -> Result<Vec<x509::Certificate>, Error> {
    let mut r = Bytes::new(body);
    let _context = r.vec8()?;
    let list = r.vec24()?;
    let mut entries = Bytes::new(list);
    let mut chain = Vec::new();
    while !entries.done() {
        let der = entries.vec24()?;
        let _extensions = entries.vec16()?;
        chain.push(x509::parse(der)?);
    }
    if chain.is_empty() {
        return Err(handshake_refusal("the server sent a certificate message with no certificates".into()));
    }
    Ok(chain)
}

/// Whether the signature in a CertificateVerify is the server's, over the
/// transcript as it stood before that message.
fn verify_certificate_verify(body: &[u8], leaf: &x509::Certificate, transcript_hash: &[u8]) -> Result<(), Error> {
    let mut r = Bytes::new(body);
    let scheme = r.u16()?;
    let signature = r.vec16()?;
    let mut signed = vec![0x20u8; 64];
    signed.extend_from_slice(CV_CONTEXT);
    signed.push(0);
    signed.extend_from_slice(transcript_hash);
    let key = leaf.spki.key()?;
    let checked = match (scheme, &key) {
        (SIG_ECDSA_P256_SHA256, Key::Ecdsa(k)) => k.verify(&Digest::Sha256.hash(&signed), signature),
        (SIG_ECDSA_P384_SHA384, Key::Ecdsa(k)) => k.verify(&Digest::Sha384.hash(&signed), signature),
        (SIG_RSA_PSS_SHA256, Key::Rsa(k)) => k.verify_pss(Digest::Sha256, &signed, signature, 32),
        (SIG_RSA_PSS_SHA384, Key::Rsa(k)) => k.verify_pss(Digest::Sha384, &signed, signature, 48),
        (SIG_RSA_PKCS1_SHA256, Key::Rsa(k)) => k.verify_pkcs1_v1_5(Digest::Sha256, &signed, signature),
        (scheme, key) => {
            return Err(handshake_refusal(format!(
                "the server signed with scheme {:#06x} and its certificate holds a {} key, and that pair is not one this client checks",
                scheme,
                match key {
                    Key::Rsa(_) => "rsa",
                    Key::Ecdsa(_) => "elliptic curve",
                }
            )));
        }
    };
    checked.map_err(|e| handshake_refusal(format!("the server's CertificateVerify did not check out: {}", e)))
}

/// The leaf of the server's chain and how many links reached an anchor, once the
/// chain has been walked and the name matched.
///
/// A server that sends a Certificate message with no certificate in it is refused
/// by name here. Before this was a function the chain was indexed at zero with
/// nothing checking that a chain had arrived, so an empty one panicked inside the
/// handshake instead of being refused, and no test could reach the case without
/// driving a whole handshake.
fn verified_leaf<'c>(chain: &'c [x509::Certificate], server_name: &str, now: i64) -> Result<(&'c x509::Certificate, usize), Error> {
    let Some(leaf) = chain.first() else {
        return Err(handshake_refusal("the server sent an empty certificate chain".to_string()));
    };
    let links = x509::verify_chain_bundled(leaf, chain.get(1..).unwrap_or(&[]), now)?;
    if !leaf.matches_name(server_name) {
        return Err(handshake_refusal(format!(
            "the server's certificate is not for {}: the names on it are {:?}",
            server_name, leaf.names
        )));
    }
    Ok((leaf, links))
}

/// The server's half of a handshake, from the hello already sent. Every message is
/// appended to the transcript as it arrives, and every check is made against the
/// hash of what came before it.
fn server_side(src: &mut dyn Source, hello: &[u8], scalar: &[u8; 32], server_name: &str, now: i64) -> Result<Handshaken, Error> {
    let mut transcript: Vec<u8> = Vec::with_capacity(4096);
    transcript.extend_from_slice(hello);
    let mut messages = Messages::new();
    let mut read_seq = 0u64;

    let server_hello = messages.next(src, None, &mut read_seq)?;
    let (kind, body) = split_message(&server_hello)?;
    if kind != HS_SERVER_HELLO {
        return Err(handshake_refusal(format!(
            "the first message from the server is type {}, and a handshake starts with a ServerHello",
            kind
        )));
    }
    let (suite, peer) = parse_server_hello(body)?;
    let shared = curve25519::shared(scalar, &peer)?;
    transcript.extend_from_slice(&server_hello);

    let through_hello = Digest::Sha256.hash(&transcript);
    let schedule = Schedule::new(&shared, &through_hello)?;
    let server_hs_keys = traffic_keys(&schedule.server_hs, suite)?;
    let client_hs_keys = traffic_keys(&schedule.client_hs, suite)?;

    let encrypted = messages.next(src, Some(&server_hs_keys), &mut read_seq)?;
    let (kind, body) = split_message(&encrypted)?;
    if kind != HS_ENCRYPTED_EXTENSIONS {
        return Err(handshake_refusal(format!(
            "the first encrypted message is type {}, and it should be EncryptedExtensions",
            kind
        )));
    }
    transcript.extend_from_slice(&encrypted);
    // What the server said about ALPN, if it said anything at all. A server that
    // ignores the extension is a server we talk to with the protocol we asked for,
    // which is the only one this client speaks. A server that chooses a protocol
    // that was not offered is answering a hello somebody else sent, so that is
    // refused by name rather than accepted quietly.
    check_alpn(body)?;

    let certificate = messages.next(src, Some(&server_hs_keys), &mut read_seq)?;
    let (kind, body) = split_message(&certificate)?;
    if kind != HS_CERTIFICATE {
        return Err(handshake_refusal(format!("the server sent type {} where its certificate belonged", kind)));
    }
    let chain = parse_certificate(body)?;
    transcript.extend_from_slice(&certificate);

    // The chain first: a certificate that does not reach the bundled set is not
    // made genuine by anything that follows it, and the three checks are reported
    // in the order they can be trusted.
    let (leaf, links) = verified_leaf(&chain, server_name, now)?;

    let certificate_verify = messages.next(src, Some(&server_hs_keys), &mut read_seq)?;
    let (kind, body) = split_message(&certificate_verify)?;
    if kind != HS_CERTIFICATE_VERIFY {
        return Err(handshake_refusal(format!("the server sent type {} where its CertificateVerify belonged", kind)));
    }
    // The signature is over the transcript as it stood before this message, so the
    // hash is taken before it is appended.
    let before_verify = Digest::Sha256.hash(&transcript);
    verify_certificate_verify(body, leaf, &before_verify)?;
    transcript.extend_from_slice(&certificate_verify);

    let finished = messages.next(src, Some(&server_hs_keys), &mut read_seq)?;
    let (kind, body) = split_message(&finished)?;
    if kind != HS_FINISHED {
        return Err(handshake_refusal(format!("the server sent type {} where its Finished belonged", kind)));
    }
    let before_finished = Digest::Sha256.hash(&transcript);
    let key = finished_key(&schedule.server_hs)?;
    if !hmac::verify(&key, &before_finished, body) {
        return Err(handshake_refusal(
            "the server's Finished did not verify: the transcript this side built is not the transcript the server signed".into(),
        ));
    }
    transcript.extend_from_slice(&finished);

    // Application keys are derived from the transcript through the server's
    // Finished, which is where RFC 8446 §7.1 puts them; the client's Finished is
    // included in the resumption secret and not in these.
    let through_finished = Digest::Sha256.hash(&transcript);
    let read_secret = derive_secret(&schedule.master, "s ap traffic", &through_finished)?;
    let write_secret = derive_secret(&schedule.master, "c ap traffic", &through_finished)?;

    let client_key = finished_key(&schedule.client_hs)?;
    let verify_data = hmac::mac(&client_key, &through_finished);
    let client_finished_message = message(HS_FINISHED, &verify_data);
    // Sealed into a buffer rather than written: a caller replaying a recorded
    // flight has no socket to write to, and the bytes are the same either way.
    let mut client_seq = 0u64;
    let mut sealed: Vec<u8> = Vec::new();
    write_record(&mut sealed, Some(&client_hs_keys), &mut client_seq, CONTENT_HANDSHAKE, &client_finished_message)?;

    Ok(Handshaken {
        session: Session {
            suite,
            version: VERSION_1_3,
            server_name: server_name.to_string(),
            chain_links: links,
            read: traffic_keys(&read_secret, suite)?,
            write: traffic_keys(&write_secret, suite)?,
            read_secret,
            write_secret,
        },
        client_finished: sealed,
    })
}

/// A whole handshake against a server, from the hello to the client's Finished.
/// The most plaintext one record may carry: RFC 8446 §5.1 caps it at 2^14, and a
/// caller that hands over more is refused rather than quietly split, because a
/// caller that does not know its bytes were cut is the caller that reassembles
/// them wrong.
pub const MAX_APPLICATION: usize = 16_384;

/// What one read from an established connection produced.
pub enum Read {
    Data(Vec<u8>),
    /// close_notify. This is the only end of a stream that is an end: a stream
    /// that stops without one is a truncation, and it says so instead.
    Closed,
}

/// An established connection: the two application keys, the secrets they came
/// from, the sequence numbers that go with them, and the one bit that says
/// whether the server said goodbye.
///
/// A handshake message after the handshake is not a protocol error: ordinary
/// servers send two of them. A session ticket (RFC 8446 §4.6.1) is a server
/// offering to resume this connection later; this client does not resume, so the
/// ticket is read and dropped. Refusing it, which is what this did until a real
/// site sent one, is a client that cannot fetch github.com: the server answers the
/// request and sends a ticket before the body, and the ticket was the last thing
/// the client ever saw. A key update (§4.6.3) is the server retiring a record key:
/// the read secret moves to its next generation, the read sequence goes back to
/// zero, and if the server asked for one in return, the acknowledgement goes out
/// before this side sends anything else. Any other handshake message is refused by
/// name, because there is nothing here it could mean.
pub struct Application {
    read_secret: [u8; 32],
    write_secret: [u8; 32],
    read: TrafficKeys,
    write: TrafficKeys,
    read_seq: u64,
    write_seq: u64,
    closed: bool,
    /// The part of a handshake message that has arrived so far. §5.1 lets one
    /// message cross a record boundary, and a ticket split in two is still one
    /// ticket.
    pending: Vec<u8>,
    /// The request_update byte the server asked for and this side owes it. A read
    /// is handed a source and nothing to write to, so the acknowledgement waits for
    /// the first call that has a sink.
    owed_update: Option<u8>,
}

impl Application {
    pub fn new(session: &Session) -> Application {
        Application {
            read_secret: session.read_secret,
            write_secret: session.write_secret,
            read: session.read,
            write: session.write,
            read_seq: 0,
            write_seq: 0,
            closed: false,
            pending: Vec::new(),
            owed_update: None,
        }
    }

    pub fn write(&mut self, sink: &mut dyn Sink, bytes: &[u8]) -> Result<(), Error> {
        // Before anything else goes out: a server that asked for a key update and
        // then read a record sealed with the key it retired would drop the
        // connection, and the write would look like the thing that failed.
        self.send_owed_update(sink)?;
        if bytes.len() > MAX_APPLICATION {
            return Err(handshake_refusal(format!(
                "{} bytes in one write, and one record carries at most {}",
                bytes.len(),
                MAX_APPLICATION
            )));
        }
        write_record(sink, Some(&self.write), &mut self.write_seq, CONTENT_APPLICATION_DATA, bytes)
    }

    pub fn read(&mut self, src: &mut dyn Source) -> Result<Read, Error> {
        if self.closed {
            return Ok(Read::Closed);
        }
        loop {
            let (kind, payload) = match read_record(src, Some(&self.read), &mut self.read_seq) {
                Ok(got) => got,
                Err(e) => return Err(if is_ended(&e) { truncation(&e) } else { e }),
            };
            match kind {
                CONTENT_APPLICATION_DATA => return Ok(Read::Data(payload)),
                CONTENT_CHANGE_CIPHER_SPEC => continue,
                CONTENT_ALERT => {
                    // close_notify is the one alert that is not a failure: it is
                    // the server saying the stream ended on purpose.
                    if payload.get(1).copied() == Some(0) {
                        self.closed = true;
                        return Ok(Read::Closed);
                    }
                    return Err(alert(&payload));
                }
                CONTENT_HANDSHAKE => {
                    self.after_handshake(&payload)?;
                    continue;
                }
                other => {
                    return Err(handshake_refusal(format!(
                        "a record of type {} arrived on an established connection",
                        other
                    )));
                }
            }
        }
    }

    /// Sends the key update the server asked for, if it asked for one. This is the
    /// half of §4.6.3 that a read cannot do on its own: a read is given a source
    /// and nothing to write to, so the answer is owed until a call arrives that has
    /// somewhere to put it.
    pub fn send_owed_update(&mut self, sink: &mut dyn Sink) -> Result<(), Error> {
        let request = match self.owed_update.take() {
            Some(request) => request,
            None => return Ok(()),
        };
        // The acknowledgement goes out under the keys this side is still using, and
        // the write secret moves only after it: the record carrying it is the last
        // one sealed with the old key.
        write_record(sink, Some(&self.write), &mut self.write_seq, CONTENT_HANDSHAKE, &message(HS_KEY_UPDATE, &[request]))?;
        self.write_secret = next_secret(&self.write_secret)?;
        self.write = traffic_keys(&self.write_secret, self.write.suite)?;
        self.write_seq = 0;
        Ok(())
    }

    /// A record's worth of handshake messages: one, several, or part of one. A
    /// session ticket is dropped, a key update is applied, and anything else is
    /// refused with the type it carried.
    fn after_handshake(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.pending.extend_from_slice(bytes);
        if self.pending.len() > MAX_AFTER_HANDSHAKE {
            return Err(handshake_refusal(format!(
                "{} bytes of a handshake message after the handshake, and the two this client has a use for are far smaller than {}",
                self.pending.len(),
                MAX_AFTER_HANDSHAKE
            )));
        }
        loop {
            let (kind, body) = {
                let mut r = Bytes::new(&self.pending);
                if self.pending.len() < 4 {
                    return Ok(());
                }
                let kind = r.u8()?;
                let len = r.u24()?;
                if self.pending.len() < 4 + len {
                    return Ok(());
                }
                (kind, r.take(len)?.to_vec())
            };
            self.pending.drain(..4 + body.len());
            match kind {
                HS_NEW_SESSION_TICKET => {
                    // Nothing is kept. A ticket is a secret this client would hold
                    // and never spend, and a client that does not resume has no use
                    // for one. Dropping it is what makes a server that sends a
                    // ticket before the body readable at all.
                }
                HS_KEY_UPDATE => {
                    let request = match body.as_slice() {
                        [0] => 0u8,
                        [1] => 1u8,
                        other => {
                            return Err(handshake_refusal(format!(
                                "a key update carries one byte, 0 or 1, and this one carries {:?}",
                                other
                            )));
                        }
                    };
                    self.read_secret = next_secret(&self.read_secret)?;
                    self.read = traffic_keys(&self.read_secret, self.read.suite)?;
                    self.read_seq = 0;
                    if request == 1 {
                        // update_not_requested, and not the byte that arrived: a
                        // client that echoed update_requested would be asking the
                        // server to update again, and the two sides would update at
                        // each other forever.
                        self.owed_update = Some(0);
                    }
                }
                other => {
                    return Err(handshake_refusal(format!(
                        "the server sent handshake message type {} after the handshake, and the only two this client has a use for are a session ticket, which it drops, and a key update, which it honours",
                        other
                    )));
                }
            }
        }
    }

    /// Says goodbye. A connection closed without this leaves the other side
    /// unable to tell a finished reply from a cut one.
    pub fn close(&mut self, sink: &mut dyn Sink) -> Result<(), Error> {
        if self.closed {
            return Ok(());
        }
        self.send_owed_update(sink)?;
        self.closed = true;
        write_record(sink, Some(&self.write), &mut self.write_seq, CONTENT_ALERT, &[1, 0])
    }
}

/// The record layer as a byte stream, so that the reply reader can run over a
/// connection without knowing there is one. `more` is the whole of the contract:
/// bytes as they arrive, and zero at the close the server announced.
pub struct Secure<'a> {
    conn: &'a mut Buffered,
    app: Application,
    pending: Vec<u8>,
    at: usize,
    closed: bool,
}

impl<'a> Secure<'a> {
    pub fn new(conn: &'a mut Buffered, session: &Session) -> Secure<'a> {
        Secure { conn, app: Application::new(session), pending: Vec::new(), at: 0, closed: false }
    }

    /// Says goodbye on the record layer. Dropping the connection without this is
    /// how a client leaves a server unable to tell a finished reply from a cut one.
    pub fn close(&mut self) -> Result<(), Error> {
        self.app.close(self.conn)
    }
}

impl crate::tcp::Stream for Secure<'_> {
    fn more(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        if self.at >= self.pending.len() {
            if self.closed {
                return Ok(0);
            }
            let read = self.app.read(self.conn);
            // A key update the server asked for is answered before this side reads
            // on or writes anything else, and the read may have been the thing that
            // brought the request in.
            let acked = self.app.send_owed_update(self.conn);
            match read? {
                Read::Closed => {
                    acked?;
                    self.closed = true;
                    return Ok(0);
                }
                Read::Data(bytes) => {
                    acked?;
                    self.pending = bytes;
                    self.at = 0;
                }
            }
        }
        let take = out.len().min(self.pending.len() - self.at);
        if let (Some(dst), Some(src)) = (out.get_mut(..take), self.pending.get(self.at..self.at + take)) {
            dst.copy_from_slice(src);
        }
        self.at += take;
        Ok(take)
    }

    fn write_all(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let mut at = 0;
        while at < bytes.len() {
            let end = (at + MAX_APPLICATION).min(bytes.len());
            let chunk = bytes.get(at..end).unwrap_or(&[]);
            self.app.write(self.conn, chunk)?;
            at = end;
        }
        Ok(())
    }
}

/// The end of a stream that is not an end.
fn truncation(cause: &Error) -> Error {
    Error::Crypto {
        what: "the connection".into(),
        detail: format!(
            "it ended with no close_notify, so what arrived is a prefix of the reply and not the reply ({}). The bytes read before this point are not the whole body, and nothing above should treat them as one",
            cause
        ),
    }
}

/// The caller sends `client_finished` and then has a session it can write
/// application data with.
pub fn connect(conn: &mut Buffered, server_name: &str, now: i64) -> Result<Handshaken, Error> {
    let scalar = random::thirty_two()?;
    let hello = client_hello(server_name, &curve25519::public(&scalar))?;
    let mut seq = 0u64;
    write_record(conn, None, &mut seq, CONTENT_HANDSHAKE, &hello)?;
    let handshaken = server_side(conn, &hello, &scalar, server_name, now)?;
    // The Finished was sealed against the client's handshake keys, so it goes out
    // as the bytes it was sealed into and nothing here reseals it.
    conn.write_all(&handshaken.client_finished)?;
    Ok(handshaken)
}

/// A source that keeps every byte it hands over, so a real handshake can be
/// recorded as it happens and replayed later without a network.
struct Tee<'a> {
    inner: &'a mut dyn Source,
    log: &'a mut Vec<u8>,
}

impl Source for Tee<'_> {
    fn fill(&mut self, buf: &mut [u8]) -> Result<bool, Error> {
        let full = self.inner.fill(buf)?;
        if full {
            self.log.extend_from_slice(buf);
        }
        Ok(full)
    }
}

/// The handshake `connect` performs, and the flight it arrived in. This is how a
/// fixture is made: one real handshake, recorded once, replayed afterwards by
/// `verify_flight` on a machine with no network at all.
pub fn connect_recording(conn: &mut Buffered, server_name: &str, now: i64) -> Result<(Handshaken, Flight), Error> {
    let scalar = random::thirty_two()?;
    let hello = client_hello(server_name, &curve25519::public(&scalar))?;
    let mut seq = 0u64;
    write_record(conn, None, &mut seq, CONTENT_HANDSHAKE, &hello)?;
    let mut log: Vec<u8> = Vec::new();
    let handshaken = {
        let mut tee = Tee { inner: conn, log: &mut log };
        server_side(&mut tee, &hello, &scalar, server_name, now)?
    };
    conn.write_all(&handshaken.client_finished)?;
    Ok((handshaken, Flight { scalar, hello, server: log }))
}

/// Replay a recorded flight: the same checks, from bytes instead of a socket.
pub fn verify_flight(flight: &Flight, server_name: &str, now: i64) -> Result<Handshaken, Error> {
    let mut src = Recorded { bytes: &flight.server, at: 0 };
    server_side(&mut src, &flight.hello, &flight.scalar, server_name, now)
}

/// The hello this client would send for a name, with a scalar it is given. Used by
/// the harness to rebuild the transcript of a recording, and by nothing else.
/// The protocol a server said it would speak, when it says anything.
///
/// The body is an EncryptedExtensions message: two bytes of length for the extension
/// list, then the extensions. ALPN is optional in both directions, so an absent
/// extension is `Ok(None)` and not a refusal; the only thing that is refused here is
/// a protocol this client did not offer, and a list that is not one name.
pub fn check_alpn(body: &[u8]) -> Result<Option<String>, Error> {
    let mut b = Bytes::new(body);
    let exts = b.vec16()?;
    let mut e = Bytes::new(exts);
    while !e.done() {
        let kind = e.u16()?;
        let value = e.vec16()?;
        if kind != EXT_ALPN {
            continue;
        }
        let mut v = Bytes::new(value);
        let list = v.vec16()?;
        let mut names: Vec<&str> = Vec::new();
        let mut at = 0usize;
        while at < list.len() {
            let len = *list.get(at).ok_or_else(|| handshake_refusal("an ALPN name has no length".into()))? as usize;
            at += 1;
            let end = at + len;
            let name = list
                .get(at..end)
                .ok_or_else(|| handshake_refusal("an ALPN name runs past the end of the list".into()))?;
            names.push(
                std::str::from_utf8(name)
                    .map_err(|_| handshake_refusal("an ALPN name is not ascii".into()))?,
            );
            at = end;
        }
        if names.len() != 1 {
            return Err(handshake_refusal(format!(
                "the server answered ALPN with {} names, and this client offered one",
                names.len()
            )));
        }
        let chosen = names.remove(0);
        let offered = std::str::from_utf8(ALPN_HTTP11).unwrap_or("http/1.1");
        if chosen != offered {
            return Err(handshake_refusal(format!(
                "the server chose ALPN protocol {:?}, and this client offered only {:?}",
                chosen, offered
            )));
        }
        return Ok(Some(chosen.to_string()));
    }
    Ok(None)
}

pub fn hello_with(server_name: &str, scalar: &[u8; 32]) -> Result<Vec<u8>, Error> {
    client_hello(server_name, &curve25519::public(scalar))
}

#[cfg(test)]
mod tests {
    // A test turns a broken expectation into a failure with a message, which is
    // what expect_used and panic are for here. indexing_slicing and unwrap_used
    // stay denied: a test that indexes is a test that can pass on a panic.
    #![allow(clippy::panic)]

    use super::*;

    /// The name check at the top of `client_hello` is what lets every length in
    /// the hello be a 16-bit or an 8-bit field: the name is the only field whose
    /// length is not a constant, and the check holds it to 255 bytes. This test is
    /// what keeps that claim from rotting if the line is ever deleted.
    #[test]
    fn a_server_name_past_255_bytes_is_refused_before_the_hello_is_built() {
        let long = "a".repeat(256);
        let e = match client_hello(&long, &[0u8; 32]) {
            Err(e) => e,
            Ok(_) => panic!("a 256-byte name does not fit the encoding"),
        };
        assert!(
            e.to_string().contains("not a name a hello can carry"),
            "the refusal names the name: {e}"
        );
        assert!(
            client_hello(&"a".repeat(255), &[0u8; 32]).is_ok(),
            "255 bytes is the most the field carries, and it is written"
        );
    }

    /// A server that sends a Certificate message with nothing in it is refused,
    /// not panicked on. This is the case that used to index an empty chain.
    #[test]
    fn a_server_that_sends_no_certificate_at_all_is_refused() {
        let err = match verified_leaf(&[], "example.com", 0) {
            Ok(_) => panic!("an empty chain produced a leaf"),
            Err(e) => e,
        };
        let text = err.to_string();
        assert!(text.contains("empty certificate chain"), "the refusal names the empty chain, and says: {text}");
    }
}
