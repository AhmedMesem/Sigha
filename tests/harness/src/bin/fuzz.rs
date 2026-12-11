//! Development harness: every reader that takes a file from a person, fed files
//! that lie.
//!
//! A person's file reaches this program from somewhere else: a phone, a mail
//! attachment, a download. The readers driven below are the ones that take those
//! bytes, and the bug this exists for is the one reading found twice in one day:
//! a file that passes the sniff and then lies about one number.
//!
//! The shape, and why each piece is here:
//!
//!   Seeds are the tree's own fixtures, plus a few headers built here for the
//!   formats the tree has no fixture for. A corpus generated from the tree
//!   cannot drift from what the readers expect, and nothing binary is committed
//!   for the harness alone.
//!
//!   Every case is a pure function of (reader, case number). The bytes are
//!   reproduced from that pair on any machine, so a crash is a number, not a
//!   generator's hidden state, and a longer run is a superset of a shorter one.
//!
//!   The bulk runs in one child process per reader, and each case inside it
//!   under `catch_unwind` with a panic hook that records the site. The child is
//!   what makes an abort, a stack overflow, or a case that eats all the memory a
//!   named input instead of a dead run: the parent sees the child die and
//!   re-runs its cases one at a time until one kills a process the same way.
//!
//!   A crash is written out as the exact bytes under target/fuzz-crashes/ and
//!   printed with a repro line, because "the 412th mutation of the ninth seed"
//!   is not something a person can act on.
//!
//!   tests/fuzz/regressions/ holds every crash ever found, replayed on every
//!   run. A crash that was fixed stays fixed, and a regression that no longer
//!   replays fails the run.
//!
//! Usage:
//!   fuzz                       the gate run: fixed cases per reader, then the regressions
//!   fuzz --deep                ten times the cases, for a person with the time
//!   fuzz --only <reader>       one reader, for whoever is chasing its crash
//!   fuzz --replay <reader> <file>   one file through one reader, in this process
//!   fuzz --list                the readers and the cases each one runs
//!   fuzz --corpus              every seed once, unmutated, with the guard
//!                              instrument on: the largest value each numeric
//!                              guard was asked to decide, one line per guard
//!   fuzz --render [dpi]        every page of every pdf fixture drawn, with the
//!                              same instrument on: the guards on the drawing
//!                              path are asked nothing by --corpus, which reads
//!                              files and never draws a page
//!
//! Exit code: 0 when nothing crashed, 1 when something did. No arguments is the
//! gate's run, and it takes the same work on every machine.

use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The tree this harness belongs to, resolved at compile time so a run from any
/// working directory finds the fixtures and the regressions.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The seed every case is derived from. Changing it changes every case, which
/// is what a person does when the current set stops finding anything.
const RUN_SEED: u64 = 0x51_6A_2B_9F_1D_4C_7E_33;

/// A file larger than this is not mutated: a case has to be cheap enough that
/// thousands of them fit in a gate step.
const MAX_SEED_BYTES: usize = 1 << 20;

/// The biggest a case may grow to, after a duplicate or a splice.
const MAX_CASE_BYTES: usize = 4 << 20;

/// Where our own files live: the ones this program produced and handed to
/// somebody. One constant, and `--dogfood-dir` points the walk somewhere else.
const DOGFOOD_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fuzz/dogfood");

/// How long a child may go without printing a line before the parent calls the
/// case in its hands a hang. A finished case prints one line, so silence is the
/// signal and a slow case is not mistaken for a stopped one.
const STALL: Duration = Duration::from_secs(10);

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
}

/// FNV-1a, so a reader's name is part of its case sequence: two readers never
/// share a case even when they share a seed.
fn name_hash(name: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in name.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

fn case_rng(reader: &str, case: usize) -> Rng {
    Rng::new(RUN_SEED ^ name_hash(reader) ^ (case as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

/// One starting file: the bytes, and the extension the reader should see it
/// under, because a reader that opens a path is told the format by the name.
#[derive(Clone)]
struct Seed {
    name: String,
    ext: &'static str,
    bytes: Vec<u8>,
}

fn read_seed(path: &Path, ext: &'static str) -> Option<Seed> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() as usize > MAX_SEED_BYTES || meta.len() == 0 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    Some(Seed { name, ext, bytes })
}

/// Every file in `dir` whose extension is one of `exts`, in name order so the
/// case sequence does not depend on the order the filesystem hands them back.
fn seeds_in(dir: &str, exts: &[&'static str]) -> Vec<Seed> {
    let full = Path::new(ROOT).join(dir);
    let Ok(entries) = std::fs::read_dir(&full) else { return Vec::new() };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    let mut out = Vec::new();
    for path in paths {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else { continue };
        let ext_lower = ext.to_ascii_lowercase();
        if let Some(want) = exts.iter().find(|w| **w == ext_lower)
            && let Some(seed) = read_seed(&path, want) {
                out.push(seed);
            }
    }
    out
}

/// The bytes a case starts from: a seed's bytes, mutated. Seeds rotate by case
/// number so every seed in a family is reached by a short run.
fn bytes_for(reader: &Reader, case: usize) -> Vec<u8> {
    if matches!(reader.run, Run::Garbage) {
        return garbage(case_rng(reader.name, case));
    }
    let seeds = &reader.seeds;
    if seeds.is_empty() {
        return Vec::new();
    }
    let seed = &seeds[case % seeds.len()];
    mutate(&seed.bytes, case_rng(reader.name, case))
}

fn mutate(seed: &[u8], mut rng: Rng) -> Vec<u8> {
    let mut d = seed.to_vec();
    if d.is_empty() {
        return vec![0u8; 1 + rng.below(64)];
    }
    // One to three lies at a time: a file that is wrong in two places reaches
    // states that one wrong byte cannot, and three is where the cost per case
    // stops paying for itself.
    let ops = 1 + rng.below(3);
    for _ in 0..ops {
        lie(&mut d, &mut rng);
    }
    if d.len() > MAX_CASE_BYTES {
        d.truncate(MAX_CASE_BYTES);
    }
    d
}

fn lie(d: &mut Vec<u8>, rng: &mut Rng) {
    let n = d.len();
    if n == 0 {
        // A cut short to nothing is a case in itself, and the next lie has
        // nothing to land on: give it one byte rather than panicking in the
        // harness, which would be the one crash this file must never produce.
        d.push(rng.below(256) as u8);
        return;
    }
    match rng.below(8) {
        0 => {
            // Cut short: the commonest damaged file there is.
            let at = rng.below(n);
            d.truncate(at);
        }
        1 => {
            let at = rng.below(n);
            d[at] ^= 1 << rng.below(8);
        }
        2 => {
            let at = rng.below(n);
            d[at] = 0x00;
        }
        3 => {
            let at = rng.below(n);
            d[at] = 0xFF;
        }
        4 => {
            // A declared length made a lie: the number a reader uses to walk
            // off the end of what it actually has.
            let at = rng.below(n.saturating_sub(4).max(1));
            let value: u32 = match rng.below(4) {
                0 => 0xFFFF_FFFF,
                1 => u32::MAX / 2,
                2 => (n as u32).saturating_mul(2).max(1),
                _ => rng.below(1 << 16) as u32,
            };
            for (k, b) in value.to_be_bytes().iter().enumerate() {
                if at + k < d.len() {
                    d[at + k] = *b;
                }
            }
        }
        5 => {
            // A block copied over itself: repeated headers and nested boxes.
            let from = rng.below(n);
            let take = 1 + rng.below(64.min(n - from).max(1));
            let block: Vec<u8> = d[from..(from + take).min(n)].to_vec();
            let at = rng.below(n + 1);
            d.splice(at..at, block);
        }
        6 => {
            // A block removed: every offset after it is now wrong.
            let from = rng.below(n);
            let take = 1 + rng.below(64.min(n - from).max(1));
            d.drain(from..(from + take).min(n));
        }
        _ => {
            // A window moved somewhere else.
            let from = rng.below(n);
            let take = 1 + rng.below(32.min(n - from).max(1));
            let block: Vec<u8> = d.drain(from..(from + take).min(n)).collect();
            let at = rng.below(d.len() + 1);
            d.splice(at..at, block);
        }
    }
}

/// Headers a file can start with and still be nothing: the first thing a person
/// hands us is often a file that is not a file, and the sniff is the layer every
/// reader sits behind.
const HEADERS: [&[u8]; 20] = [
    b"%PDF-1.7\n",
    b"\x89PNG\r\n\x1a\n",
    b"\xFF\xD8\xFF\xE0",
    b"GIF89a",
    b"GIF87a",
    b"BM",
    b"II*\x00",
    b"MM\x00*",
    b"RIFF\x00\x00\x00\x00WEBP",
    b"RIFF\x00\x00\x00\x00AVI ",
    b"PK\x03\x04",
    b"{\\rtf1",
    b"OggS",
    b"ID3\x04",
    b"fLaC",
    b"\x1A\x45\xDF\xA3",
    b"<svg xmlns=\"http://www.w3.org/2000/svg\">",
    b"\x7FELF",
    b"MZ",
    b"\x00\x01\x00\x00\x00",
];

/// Random bytes, and half the time random bytes behind a header that claims a
/// format. The values are drawn from a small set on purpose: a reader walks
/// further on 0x00, 0x01 and 0xFF than on uniform noise.
fn garbage(mut rng: Rng) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    if rng.below(2) == 1 {
        let h = HEADERS[rng.below(HEADERS.len())];
        out.extend_from_slice(h);
    }
    let len = rng.below(2048);
    for _ in 0..len {
        let v = match rng.below(6) {
            0 => 0x00,
            1 => 0x01,
            2 => 0xFF,
            3 => rng.below(256) as u8,
            4 => (rng.below(16) as u8) << 4,
            _ => b'0' + rng.below(10) as u8,
        };
        out.push(v);
    }
    out
}

/// What a reader does with the bytes.
enum Run {
    /// A reader that takes the bytes and the extension they claim.
    Bytes(fn(&[u8], &str)),
    /// A reader that opens a path itself.
    File(fn(&Path)),
    /// The app's own dispatch: sniff the file, then convert it. This is the path
    /// a person's double click takes, and the one every reader sits behind.
    App,
    /// Bytes that were never a file.
    Garbage,
}

struct Reader {
    name: &'static str,
    family: &'static str,
    /// Fixed cases per run. Fixed, not timed: the gate must take the same work
    /// on every machine, and a slow runner must not quietly test less.
    cases: usize,
    run: Run,
    seeds: Vec<Seed>,
}

fn r_image(d: &[u8], ext: &str) {
    let _ = fileconv::imgconv::decode_bytes(ext, d);
}

fn r_svg(d: &[u8], _: &str) {
    let _ = fileconv::svg::parse(d);
}

fn r_font(d: &[u8], _: &str) {
    let _ = fileconv::text::font::Font::parse(d);
}

/// The CFF font program: the outlines a PDF embeds for an OpenType face, and the
/// part of a font that is nothing but offsets - INDEX counts, DICT operands,
/// charstring subroutines - read out of the file and followed. `font` fed the
/// sfnt wrapper around a font and never the program inside it.
fn r_cff(d: &[u8], _: &str) {
    use fileconv::text::cff::Program;
    use fileconv::text::font::OutlineSink;

    /// Counts the path a charstring draws, so the interpreter runs and the
    /// coordinates go nowhere.
    struct Count(usize);
    impl OutlineSink for Count {
        fn move_to(&mut self, _: f32, _: f32) {}
        fn line_to(&mut self, _: f32, _: f32) {
            self.0 += 1;
        }
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
            self.0 += 1;
        }
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
            self.0 += 1;
        }
        fn close(&mut self) {}
    }

    let Some(program) = Program::parse(d) else { return };
    let glyphs = program.glyph_count();
    let _ = (program.is_cid(), program.font_dict_count(), program.units_per_em());
    let _ = program.gid_for_standard_code(b'A', d);
    let _ = program.sid_name(0, d);
    // A glyph count comes out of an INDEX count, so it is a number the file
    // chose: the walk is bounded rather than trusted.
    for gid in 0..glyphs.min(64) {
        let _ = program.charstring(gid, d);
        let _ = program.advance(gid, d);
        let _ = program.outline(gid, d, &mut Count(0));
        let _ = program.private_of(gid);
    }
}

/// The two office containers nothing in the harness opened: a presentation and an
/// epub. Both arrive as a zip of XML a person was sent, and both are read through
/// the same dispatch a double click goes through, so the mutation reaches the
/// package layer, the relationship graph and the XML walk behind them.
fn r_office_containers(d: &[u8], _: &str) {
    let _ = fileconv::formats::read_doc(d);
}

/// Opus: the Ogg pages, the packet framing inside them, and the range decoder
/// every symbol of a CELT frame comes out of. `opus::decode` is a refusal - this
/// build has no CELT layer - so the framing is the whole of what it reads, and
/// nothing in the harness had fed it a byte.
fn r_opus(d: &[u8], _: &str) {
    use fileconv::codecs::media::audio::{opus_celt, opus_celt_energy, opus_ogg, opus_packet, opus_range};

    // The stream: the head, the tags behind it, and every audio packet.
    if let Ok(track) = opus_ogg::read(d) {
        let _ = (
            track.head.version,
            track.head.channels,
            track.head.pre_skip,
            track.head.input_rate,
            track.head.gain_q7,
            track.head.mapping_family,
        );
        let _ = track.samples_from_packets();
        let _ = track.samples_out();
        let _ = track.vendor.as_str();
        for packet in track.packets.iter().take(8) {
            let Ok(parsed) = opus_packet::parse(packet) else { continue };
            let _ = parsed.duration_micros();
            let _ = (parsed.toc.mode(), parsed.toc.bandwidth(), parsed.toc.frame_micros(), parsed.toc.channels());
            for frame in parsed.frames.iter().take(4) {
                let _ = opus_celt::frame_header(frame);
                let _ = opus_celt::frame_header_and_bits(frame);
                // The coarse energy of the frame, through the range decoder: the
                // frame size, the intra flag and the channel count are read out of
                // the frame's own first byte, and the band count is the format's.
                let first = frame.first().copied().unwrap_or(0);
                let mut symbols = opus_celt_energy::FrameSymbols::new(frame);
                let mut energy = [0i32; 42];
                opus_celt_energy::decode_coarse_energy(
                    &mut symbols,
                    usize::from(first) % 4,
                    first & 0x80 != 0,
                    1 + usize::from(first & 1),
                    21,
                    &mut energy,
                );
                let _ = symbols.tell();
            }
        }
    }
    // The head on its own: a stream whose pages are broken still starts with one.
    let _ = opus_ogg::parse_head(d);
    // The arithmetic decoder under all of it, walked on the raw bytes.
    let mut decoder = opus_range::RangeDecoder::new(d);
    let _ = (decoder.range(), decoder.tell(), decoder.tell_frac());
    for ft in [2u32, 3, 4, 16, 256] {
        // The protocol is a decode and then the update for the interval that
        // contains what it decoded: an interval picked here instead would be the
        // harness calling the decoder wrong and reading the panic as a defect.
        let symbol = decoder.decode(ft);
        decoder.update(symbol, symbol + 1, ft);
        let _ = decoder.decode_bin(1);
        let _ = decoder.bit_logp(1);
    }
    let _ = opus_range::ilog(u32::from(d.first().copied().unwrap_or(0)));
}

/// DEFLATE, fed a raw stream rather than a file. This is the decompressor under
/// PDF, PNG, TIFF and zip at once, and it had no reader of its own: a defect in
/// the window or in a Huffman table shows up in four formats and looks like four
/// defects. The input here is a stream - a block header, the trees and the
/// length/distance pairs - so a crash has one owner.
fn r_deflate(d: &[u8], _: &str) {
    use fileconv::base::deflate::{inflate, zlib};

    // The limits are the ones callers pass: nothing, a byte, a page, a megabyte,
    // and the unlimited call a format that trusts its own header makes.
    for limit in [0usize, 1, 4096, 1 << 20] {
        let _ = inflate::inflate(d, limit);
        let _ = inflate::inflate_limited(d, Some(limit));
        let _ = inflate::inflate_used(d, Some(limit));
        let _ = inflate::zlib_inflate(d, Some(limit));
        let _ = inflate::flate_decode(d, Some(limit));
    }
    let _ = inflate::inflate_used(d, None);
    let _ = inflate::zlib_inflate(d, None);
    let _ = inflate::flate_decode(d, None);
    let _ = inflate::adler32(d);
    // And the encoder, on the same bytes: it is what every archive this program
    // writes goes through, and a round trip is the only check it has.
    let _ = zlib::deflate_raw(d);
    let _ = zlib::compress(d);
}

/// LZW, fed a code stream: the decompressor under GIF, under a TIFF strip and
/// under a PDF's `LZWDecode` filter. The three callers disagree about the three
/// things that matter - the alphabet a file states, the end the bits are packed
/// from, and whether the width grows one code early - so the reader walks all
/// eight combinations, and the limit at nothing, zero and a megabyte.
#[expect(
    clippy::disallowed_methods,
    reason = "law lzw: the fuzz harness drives the decoder directly, which is what the harness is for; it is a consumer of the decoder, not a fourth container that reads LZW"
)]
fn r_lzw(d: &[u8], _: &str) {
    use fileconv::base::lzw::{lzw_decode, lzw_decode_with};

    for early in [false, true] {
        let _ = lzw_decode(d, early, None);
        let _ = lzw_decode(d, early, Some(0));
        let _ = lzw_decode(d, early, Some(1 << 20));
    }
    // The GIF path states its own alphabet, and its codes come from the low bit
    // of each byte up rather than the high bit down.
    for base in [2u16, 4, 16, 256] {
        for low_first in [false, true] {
            let _ = lzw_decode_with(d, base, low_first, true, Some(1 << 20));
        }
    }
}

fn r_container(d: &[u8], _: &str) {
    use fileconv::codecs::media::container::{avi, mkv, mpegts, mp4};
    let _ = mp4::boxes(d, 0, d.len());
    let _ = mkv::tracks(d);
    let _ = mkv::audio_tracks(d);
    let _ = avi::read(d);
    if let Some(size) = mpegts::detect(d) {
        let _ = size;
        if d.len() >= 188 {
            let _ = mpegts::header(&d[..188]);
        }
    }
}

/// What a container hands the rest of the app once it has been read: the track
/// table, the sample ranges pulled back out of the file, and the audio config
/// built from an esds entry. The AVI labels are read here too, because a fourcc
/// is four bytes of the file and every one of the 2^32 is a value this build
/// has an opinion about.
fn r_container_tracks(d: &[u8], _: &str) {
    use fileconv::codecs::media::container::{avi, mkv, mp4};
    let _ = mp4::is_mp4(d);
    let _ = mkv::is_mkv(d);
    let _ = mp4::esds(d, 0);
    if let Ok(tracks) = mp4::tracks(d) {
        for t in &tracks {
            let _ = mp4::extract(d, t);
            let _ = mp4::aac_config(&t.asc);
        }
    }
    let _ = mp4::audio_tracks(d);
    let _ = mp4::fragmented(d);
    if let Ok((tracks, _)) = mkv::tracks(d) {
        for t in &tracks {
            let _ = mkv::extract(d, t);
        }
    }
    if d.len() >= 8 {
        let four = [d[0], d[1], d[2], d[3]];
        let _ = avi::fourcc(four);
        let _ = avi::video_label(four);
        let _ = avi::audio_label(u16::from_le_bytes([d[4], d[5]]), u16::from_le_bytes([d[6], d[7]]));
    }
}

fn r_audio(d: &[u8], _: &str) {
    use fileconv::codecs::media::audio::{aac, flac, mp3, ogg, vorbis, wav};
    let _ = wav::decode(d);
    let _ = flac::decode(d);
    let _ = mp3::decode(d);
    let _ = vorbis::decode(d);
    let _ = ogg::logical(d);
    let _ = aac::adts_frames(d);
}

/// The arithmetic and the signature checks under TLS, which is the one surface a
/// stranger hands this program bytes on directly. `tls` fed the certificate
/// parser a certificate written by hand with no signature in it, so the modular
/// arithmetic, the two RSA schemes and the curve never ran on numbers a file
/// chose.
fn r_crypto(d: &[u8], _: &str) {
    use fileconv::net::crypto::{aead, bignum, digest::Digest, ecdsa, gcm, hkdf, hmac, poly1305, rsa, x509};

    // What a client does with a certificate it was handed: parse it, then check
    // the certificate's own signature under the key it carries.
    let d_input = d;
    if let Ok(cert) = x509::parse(d) {
        if let Ok(key) = cert.spki.key() {
            let _ = cert.verify_signed_by(&key);
        }
        let _ = cert.spki.rsa().map(|k| (k.bits(), k.k()));
        let _ = cert.names.first();
        let _ = cert.subject.text();
        let _ = (&cert.signature_algorithm.oid, &cert.tbs_algorithm.oid);
    }

    // Every length below is a byte range of the file: the modulus is the first
    // bytes, the numbers it is asked about are the next ones.
    let head = &d[..d.len().min(128)];
    let tail = &d[d.len().min(128)..d.len().min(192)];
    if let Ok(m) = bignum::Modulus::from_be(head) {
        let _ = (m.bytes(), m.bits(), m.holds(tail));
        let _ = m.mul(tail, tail);
        let _ = m.add(tail, tail);
        let _ = m.sub(tail, tail);
        let _ = m.inv(tail);
        let _ = m.reduce(&d[..d.len().min(256)]);
        // A two byte exponent: the arithmetic on a modulus the file chose is the
        // point of the call, not how long one case can be made to take.
        let _ = m.pow(tail, &d[..d.len().min(2)]);
    }
    if let Ok(key) = rsa::PublicKey::new(head, &d[..d.len().min(4)]) {
        let _ = key.recover(tail);
        let _ = key.verify_pkcs1_v1_5(Digest::Sha256, &d[..d.len().min(64)], tail);
        let _ = key.verify_pss(Digest::Sha256, &d[..d.len().min(64)], tail, 32);
    }
    for curve in [ecdsa::Curve::P256, ecdsa::Curve::P384] {
        if let Ok(key) = ecdsa::PublicKey::from_sec1(curve, d) {
            let _ = key.verify(&Digest::Sha256.hash(d), tail);
        }
    }
    if d.len() >= 48 {
        let mut gcm_key = [0u8; gcm::KEY];
        gcm_key.copy_from_slice(&d[..gcm::KEY]);
        let mut nonce = [0u8; gcm::NONCE];
        nonce.copy_from_slice(&d[gcm::KEY..gcm::KEY + gcm::NONCE]);
        let mut tag = [0u8; poly1305::TAG];
        tag.copy_from_slice(&d[..poly1305::TAG]);
        let aad = &d[..d.len().min(16)];
        let sealed = &d[..d.len().min(64)];
        let _ = gcm::open(&gcm_key, &nonce, aad, sealed);
        let _ = poly1305::tag(&d[..32].try_into().unwrap_or([0u8; 32]), d);
        let _ = poly1305::verify(&d[..32].try_into().unwrap_or([0u8; 32]), d, &tag);
        let _ = hmac::verify(&d[..d.len().min(32)], d, &tag);
        let mut out = [0u8; 32];
        let _ = hkdf::derive(&d[..d.len().min(16)], &d[..d.len().min(32)], &d[..d.len().min(8)], &mut out);
        let mut chacha_key = [0u8; aead::KEY];
        chacha_key.copy_from_slice(&d[..aead::KEY.min(d.len())]);
        let _ = aead::open(&chacha_key, &nonce, aad, sealed);
    }
    let _ = Digest::all().map(|d| d.digest_info(d_input));
}

/// The encrypted-PDF layer: the key schedule a password goes through, the two
/// block ciphers under it, and the object keys a stream is decrypted with. Every
/// field of the parameters is a byte range of the file, so a mutation moves the
/// revision, the key length, the two 32 byte values or the stream method rather
/// than a byte nobody reads.
fn r_pdf_crypt(d: &[u8], _: &str) {
    use fileconv::formats::pdf_crypt::{EncryptionParams, Method, aes, md5, rc4, sha2};

    fn sl(d: &[u8], at: usize, n: usize) -> &[u8] {
        let start = at.min(d.len());
        &d[start..(start + n).min(d.len())]
    }
    let method = |b: u8| match b % 4 {
        0 => Method::None,
        1 => Method::Rc4,
        2 => Method::Aes128,
        _ => Method::Aes256,
    };
    let params = EncryptionParams {
        revision: d.first().copied().unwrap_or(0),
        key_bits: usize::from(d.get(1).copied().unwrap_or(0)) * 8,
        p: i32::from_le_bytes(sl(d, 2, 4).try_into().unwrap_or([0u8; 4])),
        o: sl(d, 8, 32).to_vec(),
        u: sl(d, 40, 48).to_vec(),
        ue: sl(d, 88, 32).to_vec(),
        oe: sl(d, 120, 32).to_vec(),
        id0: sl(d, 152, 16).to_vec(),
        encrypt_metadata: d.get(170).is_some_and(|b| b & 1 == 1),
        stream_method: method(d.get(168).copied().unwrap_or(0)),
        string_method: method(d.get(169).copied().unwrap_or(0)),
    };
    // The owner-password fallback only exists before revision 5, and from 5 the
    // schedule is the expensive one: sixty-four rounds of hashing and an AES pass
    // over a buffer built sixty-four times, so it is asked once and not twice.
    let passwords: &[&[u8]] = if params.revision >= 5 { &[b""] } else { &[b"", sl(d, 0, 12)] };
    for password in passwords {
        if let Some(dec) = params.decryptor(password) {
            let _ = (dec.stream_method(), dec.encrypt_metadata());
            for m in [Method::Rc4, Method::Aes128, Method::Aes256] {
                let _ = dec.decrypt((7, 3), sl(d, 0, 64), m);
            }
            let _ = dec.decrypt_string((1, 1), sl(d, 0, 48));
            let _ = dec.decrypt_stream((2, 0), sl(d, 0, 48));
        }
    }
    // The primitives under the schedule, on keys and blocks the file chose: a key
    // length the cipher cannot take is a refusal, not a truncation.
    let _ = md5::md5(d);
    let _ = sha2::sha256(d);
    let _ = sha2::sha384(d);
    let _ = sha2::sha512(d);
    let _ = rc4::rc4(sl(d, 0, 16), d);
    if let Some(cipher) = aes::Aes::new(sl(d, 0, 32)) {
        let block: [u8; 16] = sl(d, 0, 16).try_into().unwrap_or([0u8; 16]);
        let _ = cipher.encrypt_block(&block);
        let _ = cipher.decrypt_block(&block);
    }
    let _ = aes::cbc_decrypt_padded(sl(d, 0, 16), sl(d, 0, 16), sl(d, 16, 64));
    let _ = aes::cbc_encrypt_nopad(sl(d, 0, 16), sl(d, 0, 16), sl(d, 16, 64));
}

fn r_tls(d: &[u8], _: &str) {
    use fileconv::net::crypto::{der, tls, x509};
    let _ = x509::parse(d);
    let _ = der::single(d);
    let mut r = der::Reader::new(d);
    for _ in 0..64 {
        match r.read() {
            Ok(tlv) => {
                let _ = tlv.content();
            }
            Err(_) => break,
        }
    }
    let _ = tls::check_alpn(d);
}

fn r_video(d: &[u8], _: &str) {
    use fileconv::codecs::media::video::{h264, hevc};
    let _ = h264::decode::decode_idr(d);
    let _ = h264::decode::decode_i_picture(d);
    let _ = h264::avcc::parse(d);
    let _ = hevc::probe(d);
}

/// The MPEG-4 Part 2 reader: a layer header that declares the picture size, a
/// VOP header, and the picture that follows. The container reader was covered
/// and this one was not, which is where a header of 94 bytes asking for a
/// 96 MiB picture went unnoticed: the only thing that came back for it was the
/// entropy decoder failing on the first macroblock, after the allocation.
fn r_mpeg4(d: &[u8], _: &str) {
    use fileconv::codecs::media::video::{mpeg4, mpeg4_decode};
    let Ok(vol) = mpeg4::parse_vol(d) else { return };
    let Ok(header) = mpeg4::parse_vop(d, &vol) else { return };
    // A picture that fits is allocated in full on every case, and the case count
    // is fixed so the gate takes the same work on every machine. The sizes worth
    // a case are the ones the seeds below declare, and the ceiling itself is
    // pinned by its own witness rather than by a count of cases here.
    let (pw, ph) = mpeg4_decode::plane_dims(vol.width, vol.height);
    if pw.saturating_mul(ph) * 3 / 2 > 1 << 20 {
        return;
    }
    match header.kind {
        mpeg4::VopType::I => {
            let _ = mpeg4_decode::decode_intra(d, &vol);
        }
        mpeg4::VopType::P => {
            let prev = mpeg4_decode::Frame {
                width: vol.width,
                height: vol.height,
                y: vec![0; pw * ph],
                u: vec![128; pw * ph / 4],
                v: vec![128; pw * ph / 4],
            };
            let _ = mpeg4_decode::decode_p(&prev, d, &vol);
        }
        _ => {}
    }
}

/// The transport stream's own readers: the packet grid, the tables that say what
/// is inside it, the PES header, and the two audio frame headers a packet hands
/// on. The container reader reached `detect` and one packet header, so every
/// function that reads a number out of a packet was uncovered.
fn r_mpegts(d: &[u8], _: &str) {
    use fileconv::codecs::media::container::mpegts;
    let _ = mpegts::read(d);
    let Some(layout) = mpegts::detect(d) else { return };
    let size = layout.bytes();
    let mut at = 0;
    let mut packets = 0;
    while at + size <= d.len() && packets < 64 {
        let p = &d[at..at + size];
        if let Ok(h) = mpegts::header(p) {
            if let Ok(a) = mpegts::adaptation(p, &h) {
                let _ = mpegts::parse_pat(a.payload);
                let _ = mpegts::parse_pmt(a.payload);
                let _ = mpegts::pes_header(a.payload);
                let _ = mpegts::nal_units(a.payload);
                let _ = mpegts::adts_frame(a.payload);
                let _ = mpegts::mpeg_audio_frame(a.payload);
            }
            let _ = mpegts::probe_private(d, layout, h.pid);
        }
        at += size;
        packets += 1;
    }
}

/// The FLV reader: the tags that carry an H.264 access unit and an AAC frame,
/// and the configuration a stream states for itself. No reader reached this
/// file, so no case had ever given it a tag whose length disagreed with the tag
/// behind it, which is the shape a download that stopped part way leaves.
fn r_flv(d: &[u8], _: &str) {
    use fileconv::codecs::media::container::flv;
    let _ = flv::detect(d);
    let Ok(demux) = flv::read(d) else { return };
    // The configuration each stream states, read again the way the audio reader
    // reads it: the rate and the channel count come out of those bytes, so a
    // tag that lies about them is the case worth having.
    for stream in &demux.streams {
        let _ = flv::asc_rate_channels(&stream.config);
    }
}

/// The sniffer: the one reader every file a person opens reaches first, and the
/// one that decides which reader runs next. `misc` called `sniff_bytes` and
/// nothing else, so the file-level entry, the head it reads, and the list of
/// formats this build knows it cannot read were uncovered.
fn r_sniff(path: &Path) {
    let p = path.to_string_lossy();
    let _ = fileconv::sniff::sniff_file(&p);
    if let Ok(b) = std::fs::read(path) {
        let _ = fileconv::sniff::sniff_bytes(&b);
        let _ = fileconv::sniff::unreadable_format(&b);
    }
}

/// The squashfs reader, which is the format an AppImage's payload is in: a
/// superblock, a table of metadata blocks, an inode table, a directory table,
/// block lists and a fragment table. Every one of those is an offset or a length
/// the file chooses, and the file arrives from outside.
fn r_squashfs(d: &[u8], _: &str) {
    use sigha_squashfs::{Image, Kind};
    let Ok(image) = Image::open(d) else { return };
    let _ = image.superblock.inode_count;
    let _ = image.superblock.fragment_count;
    if let Ok(entries) = image.entries() {
        for e in &entries {
            if e.kind == Kind::File {
                let _ = image.read(&e.path);
            }
        }
        // The same path asked for as a file when it is a directory, which is a
        // branch of its own.
        if let Some(dir) = entries.iter().find(|e| e.kind == Kind::Dir) {
            let _ = image.read(&dir.path);
        }
    }
    let _ = image.read("no/such/path");
}

/// The parsers behind `--get`: a URL, an international host name, and the two
/// playlist formats a stream is described by. All text a server chose.
fn r_net(d: &[u8], _: &str) {
    use fileconv::net::{punycode, url};
    if let Ok(text) = std::str::from_utf8(d) {
        let _ = url::Url::parse(text);
        let _ = punycode::to_ascii(text);
        let _ = punycode::to_unicode(text);
        let _ = fileconv::fetch::m3u8::parse(text);
    }
    let _ = fileconv::fetch::mpd::parse(d);
}

fn r_model(path: &Path) {
    let _ = fileconv::codecs::ocr::gguf::Gguf::open(&path.to_string_lossy());
}

fn r_mesh3d(d: &[u8], _: &str) {
    let _ = fileconv::scene::mesh::gltf::read(d);
    let _ = fileconv::scene::mesh::ply::read(d);
    let _ = fileconv::scene::mesh::stl::read(d);
}

fn r_misc(d: &[u8], _: &str) {
    use fileconv::formats::zip;
    let _ = fileconv::formats::elf::read(d);
    let _ = fileconv::formats::pe::read(d);
    let _ = zip::Archive::open(
        d,
        zip::Limits { max_entries: 4096, max_entry_bytes: 8 << 20, max_total_bytes: 32 << 20 },
    );
    let _ = fileconv::formats::threemf::read(d);
    let _ = fileconv::sniff::sniff_bytes(d);
    let _ = fileconv::csv_read::read(d, b',');
    if let Ok(text) = std::str::from_utf8(d) {
        let _ = fileconv::md_read::parse(text);
    }
}

/// The control: a reader that always panics.
///
/// A harness that cannot fail is not evidence that nothing failed. Every run
/// proves the detector still fires on this before it believes a clean result.
fn r_control(_d: &[u8], _: &str) {
    panic!("the control panics on purpose");
}

fn control_reader() -> Reader {
    Reader {
        name: "control",
        family: "control",
        cases: 4,
        run: Run::Bytes(r_control),
        seeds: vec![Seed { name: "control.bin".into(), ext: "bin", bytes: vec![0u8; 16] }],
    }
}

fn r_mesh(path: &Path) {
    let _ = fileconv::scene::mesh::read_path(path);
}

/// The smallest PDF that opens and carries a font dictionary. `simple_code_to_gid`
/// takes the program as its own slice, so the file only has to supply the
/// dictionary the reader is handed and the page tree `Pdf::open` insists on.
fn cff_pdf() -> Vec<u8> {
    let objs: [&str; 4] = [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Kids[3 0 R]/Count 1>>",
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 10 10]/Resources<</Font<</F1 4 0 R>>>>>>",
        "<</Type/Font/Subtype/Type1/BaseFont/X/Encoding<</Type/Encoding/Differences[65/A/B/C]>>>>",
    ];
    let mut out: Vec<u8> = b"%PDF-1.7\n".to_vec();
    let mut offs: Vec<usize> = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in &offs {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1)
            .as_bytes(),
    );
    out
}

/// A minimal CFF program, laid out by hand: header, Name INDEX, Top DICT INDEX,
/// String INDEX, Global Subr INDEX, then a charset, an encoding and a two-glyph
/// CharStrings INDEX. The one real program in the tree is 460,634 bytes and every
/// byte of it past the CharStrings INDEX is a charstring this reader never parses,
/// so a case built from it pays 143 ms to walk the same handful of INDEXes.
///
/// `stated` picks between the two halves of the format: a charset and an encoding
/// named by offset, or the zero that means the predefined ones.
fn min_cff(stated: bool) -> Vec<u8> {
    let mut prog: Vec<u8> = vec![1, 0, 4, 1];
    prog.extend_from_slice(&[0, 1, 1, 1, 5]);
    prog.extend_from_slice(b"Test");
    let top_len = 18usize;
    prog.extend_from_slice(&[0, 1, 1, 1, (top_len + 1) as u8]);
    let top_at = prog.len();
    prog.extend_from_slice(&[0; 18]);
    prog.extend_from_slice(&[0, 1, 1, 1, 3]);
    prog.extend_from_slice(b"AB");
    prog.extend_from_slice(&[0, 0]);
    let at_charset = prog.len() as u32;
    prog.extend_from_slice(&[0, 0, 1]);
    let at_encoding = prog.len() as u32;
    prog.extend_from_slice(&[0, 1, 0x41]);
    let at_charstrings = prog.len() as u32;
    prog.extend_from_slice(&[0, 2, 1, 1, 2, 3, 0x0e, 0x0e]);

    let op = |at: u32, o: u8| {
        let mut v = vec![0x1d];
        v.extend_from_slice(&at.to_be_bytes());
        v.push(o);
        v
    };
    let (charset, encoding) = if stated { (at_charset, at_encoding) } else { (0, 0) };
    let dict = [op(charset, 15), op(encoding, 16), op(at_charstrings, 17)].concat();
    prog[top_at..top_at + top_len].copy_from_slice(&dict);
    prog
}

fn pdf_cff_seeds() -> Vec<Seed> {
    vec![
        Seed { name: "stated-charset-encoding.cff".into(), ext: "cff", bytes: min_cff(true) },
        Seed { name: "predefined-charset-encoding.cff".into(), ext: "cff", bytes: min_cff(false) },
    ]
}

/// The Type1C reader, handed the one entry the PDF text layer calls: a bare CFF
/// program and a font dictionary. Both halves of the dictionary are walked - the
/// file's own `/Encoding /Differences`, which overrides the program's encoding,
/// and an empty dictionary, which leaves the program's own encoding table in
/// charge.
///
/// The CID branch of `parse` is not reachable from here: `simple_code_to_gid`
/// returns on `cid` before it reads anything, and the CID reader behind it
/// (`Codes::Listed`) is crate-private. A CID Type1C font would have to be found
/// by the `pdf_text` reader, and the tree has no fixture with one.
fn r_pdf_cff(d: &[u8], _: &str) {
    use sigha_formats::pdf::{Dict, Obj, Pdf};

    let bytes = cff_pdf();
    let Ok(pdf) = Pdf::open(&bytes) else { return };
    if let Ok(Obj::Dict(dict)) = pdf.resolve(&Obj::Ref(4, 0)) {
        let _ = sigha_formats::pdf_cff::simple_code_to_gid(&pdf, &dict, d);
    }
    let _ = sigha_formats::pdf_cff::simple_code_to_gid(&pdf, &Dict::default(), d);
}

/// The TIFF reader: the entry points `imgconv` calls, plus the ones it does not.
///
/// The LZW branch of this reader runs on users' LZW-compressed files and never
/// on a seed, because nothing in the tree writes one - the tree's own writer
/// compresses with deflate. A branch reachable from outside and uncovered from
/// inside is the worst of the two states, so the seeds below are LZW strips laid
/// out by hand.
/// The GIF reader. Its own module says the second fixture has to come from a
/// writer that is not ours, because a reader checked only against the writer in
/// the same tree is a mirror: it agrees with it by construction, including where
/// both are wrong. Two of the seeds below come from `gif_write`, two are laid out
/// by hand here.
fn r_gif(d: &[u8], _: &str) {
    let _ = fileconv::gif_read::is_gif(d);
    let _ = fileconv::gif_read::decode(d);
    // The path a double click takes: the sniff in imgconv, then the same reader.
    let _ = fileconv::imgconv::decode_bytes("gif", d);
}

fn r_tiff(d: &[u8], _: &str) {
    let _ = fileconv::tiff_read::sniff(d);
    let _ = fileconv::tiff_read::dimensions(d);
    let _ = fileconv::tiff_read::page_count(d);
    let _ = fileconv::tiff_read::decode(d);
    let _ = fileconv::tiff_read::decode_with_notes(d);
    // The path a double click takes: the sniff in imgconv, then the same reader.
    let _ = fileconv::imgconv::decode_bytes("tif", d);
}

fn r_pdf_text(path: &Path) {
    let p = path.to_string_lossy();
    let _ = fileconv::pdf_text::extract(&p);
    let _ = fileconv::pdf_text::pages(&p);
}

fn r_pdf_pages(path: &Path) {
    let p = path.to_string_lossy();
    let _ = fileconv::pdf_read::page_count(&p);
    let _ = fileconv::pdf_read::has_text_layer(&p);
    let _ = fileconv::pdf_read::extract_embedded_images(&p, &out_dir(), "png");
}

fn r_pdf_render(path: &Path) {
    let p = path.to_string_lossy();
    let _ = fileconv::pdf_read::render_pages(&p, &out_dir(), "page", "png", 72);
}

fn r_docx(path: &Path) {
    let p = path.to_string_lossy();
    let _ = fileconv::docx_edit::paragraph_count(&p);
    let _ = fileconv::docx_edit::open_model(&p);
    let _ = fileconv::docx_edit::package_warnings(&p);
}

fn r_xlsx(path: &Path) {
    let p = path.to_string_lossy();
    let _ = fileconv::xlsx_read::read(&p);
}

/// Where a reader that writes may put what it writes. One directory, emptied
/// between cases, so a case cannot pass by reading the last one's output.
fn out_dir() -> String {
    let dir = std::env::temp_dir().join(format!("sigha-fuzz-out-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir.to_string_lossy().into_owned()
}

fn readers() -> Vec<Reader> {
    let mut images = seeds_in("assets/icons/hicolor/256x256/apps", &["png"]);
    images.extend(seeds_in("fixtures/ocr", &["png"]));
    images.extend(generated_images());

    let mut containers = seeds_in("fixtures/fetch", &["mp4"]);
    containers.extend(seeds_in("fixtures/fetch/hls", &["ts"]));
    containers.extend(seeds_in("fixtures/colour/small", &["mp4"]));
    // The Matroska and AVI readers sit in the same reader as the MP4 one, and
    // they only do anything on bytes that are actually theirs.
    containers.extend(seeds_in("fixtures/audio", &["mkv", "avi"]));
    containers.extend(seeds_in("fixtures/video", &["mkv"]));
    containers.extend(seeds_in("tests/fixtures/p2", &["avi", "mkv"]));
    containers.extend(header_only());

    let mut audio = seeds_in("fixtures/audio", &["mp3", "ogg", "flac"]);
    audio.extend(seeds_in("fixtures/fetch/hls", &["ts"]));

    let mut office = seeds_in("fixtures/docx", &["docx"]);
    office.extend(seeds_in("fixtures/xlsx", &["xlsx"]));
    office.extend(seeds_in("fixtures/odt", &["odt"]));
    office.extend(seeds_in("fixtures/fetch", &["html"]));

    let mut documents = seeds_in("fixtures/docx", &["docx"]);
    documents.extend(seeds_in("fixtures/xlsx", &["xlsx"]));
    documents.extend(seeds_in("fixtures/odt", &["odt"]));
    documents.extend(seeds_in("fixtures/fetch", &["html"]));
    documents.extend(text_seeds());

    let mut pdf = seeds_in("fixtures/pdf", &["pdf"]);
    pdf.extend(seeds_in("fixtures/pdf-tables", &["pdf"]));

    let mut tls = seeds_in("fixtures", &["der", "pem"]);
    tls.extend(cert_seeds());

    let mut misc = seeds_in("fixtures/mesh", &["obj"]);
    misc.extend(seeds_in("fixtures/draw", &["dxf"]));
    misc.extend(seeds_in("fixtures/docx", &["docx"]));
    misc.extend(binary_seeds());

    // The sniffer sees one of each family, because which family a file claims is
    // the decision it is there to make.
    let mut sniff = containers.clone();
    sniff.extend(images.clone());
    sniff.extend(audio.clone());
    sniff.extend(pdf.clone());
    sniff.extend(sniff_header_seeds());

    let mut font = seeds_in("assets/fonts", &["ttf"]);
    // The OpenType face in the tree is the one font here whose outlines are a CFF
    // program rather than glyf records, so it is the one that takes the other
    // branch of the font reader.
    font.extend(seeds_in("fixtures/font", &["otf"]));
    font.extend(seeds_in("assets/fonts", &["otf"]));

    vec![
        Reader { name: "image", family: "image", cases: 400, run: Run::Bytes(r_image), seeds: images },
        Reader { name: "tiff", family: "image", cases: 300, run: Run::Bytes(r_tiff), seeds: tiff_seeds() },
        Reader { name: "gif", family: "image", cases: 300, run: Run::Bytes(r_gif), seeds: gif_seeds() },
        Reader { name: "svg", family: "svg", cases: 150, run: Run::Bytes(r_svg), seeds: svg_seeds() },
        Reader { name: "font", family: "font", cases: 120, run: Run::Bytes(r_font), seeds: font },
        Reader { name: "cff", family: "font", cases: 150, run: Run::Bytes(r_cff), seeds: cff_seeds() },
        Reader { name: "office_containers", family: "documents", cases: 200, run: Run::Bytes(r_office_containers), seeds: office_container_seeds() },
        Reader { name: "pdf_text", family: "pdf", cases: 150, run: Run::File(r_pdf_text), seeds: pdf.clone() },
        Reader { name: "pdf_pages", family: "pdf", cases: 100, run: Run::File(r_pdf_pages), seeds: pdf.clone() },
        Reader { name: "pdf_render", family: "pdf", cases: 24, run: Run::File(r_pdf_render), seeds: pdf },
        Reader { name: "docx", family: "office", cases: 150, run: Run::File(r_docx), seeds: office },
        Reader { name: "xlsx", family: "office", cases: 120, run: Run::File(r_xlsx), seeds: seeds_in("fixtures/xlsx", &["xlsx"]) },
        Reader { name: "app", family: "documents", cases: 150, run: Run::App, seeds: documents },
        Reader { name: "container", family: "media", cases: 300, run: Run::Bytes(r_container), seeds: containers.clone() },
        Reader { name: "container_tracks", family: "media", cases: 300, run: Run::Bytes(r_container_tracks), seeds: containers.clone() },
        Reader { name: "audio", family: "media", cases: 120, run: Run::Bytes(r_audio), seeds: audio },
        Reader { name: "tls", family: "tls", cases: 200, run: Run::Bytes(r_tls), seeds: tls },
        Reader { name: "crypto", family: "tls", cases: 200, run: Run::Bytes(r_crypto), seeds: crypto_seeds() },
        Reader { name: "pdf_crypt", family: "pdf", cases: 200, run: Run::Bytes(r_pdf_crypt), seeds: pdf_crypt_seeds() },
        Reader { name: "pdf_cff", family: "pdf", cases: 300, run: Run::Bytes(r_pdf_cff), seeds: pdf_cff_seeds() },
        Reader { name: "opus", family: "media", cases: 150, run: Run::Bytes(r_opus), seeds: opus_seeds() },
        Reader { name: "deflate", family: "compress", cases: 200, run: Run::Bytes(r_deflate), seeds: deflate_seeds() },
        Reader { name: "lzw", family: "compress", cases: 200, run: Run::Bytes(r_lzw), seeds: lzw_seeds() },
        Reader { name: "misc", family: "misc", cases: 200, run: Run::Bytes(r_misc), seeds: misc },
        Reader { name: "mesh", family: "misc", cases: 60, run: Run::File(r_mesh), seeds: seeds_in("fixtures/mesh", &["obj"]) },
        Reader { name: "video", family: "video", cases: 150, run: Run::Bytes(r_video), seeds: video_seeds() },
        Reader { name: "mpeg4", family: "video", cases: 150, run: Run::Bytes(r_mpeg4), seeds: mpeg4_seeds() },
        Reader { name: "mpegts", family: "media", cases: 150, run: Run::Bytes(r_mpegts), seeds: mpegts_seeds() },
        Reader { name: "flv", family: "media", cases: 150, run: Run::Bytes(r_flv), seeds: flv_seeds() },
        Reader { name: "sniff", family: "misc", cases: 150, run: Run::File(r_sniff), seeds: sniff },
        Reader { name: "squashfs", family: "archive", cases: 200, run: Run::Bytes(r_squashfs), seeds: squashfs_seeds() },
        Reader { name: "net", family: "net", cases: 200, run: Run::Bytes(r_net), seeds: net_seeds() },
        Reader { name: "model", family: "ocr", cases: 120, run: Run::File(r_model), seeds: model_seeds() },
        Reader { name: "mesh3d", family: "mesh", cases: 150, run: Run::Bytes(r_mesh3d), seeds: mesh3d_seeds() },
        Reader { name: "garbage", family: "garbage", cases: 200, run: Run::Garbage, seeds: Vec::new() },
    ]
}

/// Pictures the tree's own encoders write, so the formats with no fixture in
/// the tree still have a seed that is a real file of that format.
fn generated_images() -> Vec<Seed> {
    use fileconv::pix::{Pix, Rgba8};
    let pix = Pix::Rgba8(Rgba8::from_fn(17, 9, |x, y| {
        [(x * 15) as u8, (y * 29) as u8, 128, if x % 3 == 0 { 255 } else { 40 }]
    }));
    let mut out = Vec::new();
    let mut add = |name: &str, ext: &'static str, bytes: Vec<u8>| {
        if !bytes.is_empty() {
            out.push(Seed { name: name.to_string(), ext, bytes });
        }
    };
    add("generated.png", "png", fileconv::png_write::encode(&pix));
    add("generated.bmp", "bmp", fileconv::bmp_write::encode(&pix).unwrap_or_default());
    add(
        "generated.jpg",
        "jpg",
        fileconv::jpeg_write::encode_image(&pix, &Default::default()).unwrap_or_default(),
    );
    add("generated.tif", "tif", fileconv::tiff_write::encode(&pix));
    add(
        "generated.webp",
        "webp",
        fileconv::webp::encode_lossless(17, 9, pix.to_rgba8().as_raw()).unwrap_or_default(),
    );
    out
}

/// The containers the tree has no fixture for: a header that gets the reader
/// past its own check, so the mutation starts inside the parser rather than
/// outside it.
fn header_only() -> Vec<Seed> {
    let mut mkv = vec![0x1A, 0x45, 0xDF, 0xA3];
    mkv.extend_from_slice(&[0x9F, 0x42, 0x86, 0x81, 0x01, 0x42, 0xF7, 0x81, 0x01]);
    mkv.resize(512, 0);
    let mut avi = b"RIFF".to_vec();
    avi.extend_from_slice(&500u32.to_le_bytes());
    avi.extend_from_slice(b"AVI ");
    avi.extend_from_slice(b"LIST");
    avi.extend_from_slice(&480u32.to_le_bytes());
    avi.extend_from_slice(b"hdrl");
    avi.resize(512, 0);
    vec![
        Seed { name: "header.mkv".into(), ext: "mkv", bytes: mkv },
        Seed { name: "header.avi".into(), ext: "avi", bytes: avi },
    ]
}

fn svg_seeds() -> Vec<Seed> {
    let one = br##"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="120" height="80" viewBox="0 0 120 80">
  <defs><linearGradient id="g"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient></defs>
  <rect x="4" y="4" width="60" height="40" fill="url(#g)" stroke="#000" stroke-width="2"/>
  <path d="M10 70 C 30 20, 60 90, 110 30 L 110 70 Z" fill="#0a0" opacity="0.6"/>
  <text x="8" y="30" font-size="12" transform="rotate(-8 8 30)">sigha</text>
</svg>"##;
    let two = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g transform="matrix(1 0 0 1 2 2)"><circle cx="10" cy="10" r="8" fill="#123456"/><use href="#a" x="1" y="1"/></g></svg>"##;
    vec![
        Seed { name: "shape.svg".into(), ext: "svg", bytes: one.to_vec() },
        Seed { name: "icon.svg".into(), ext: "svg", bytes: two.to_vec() },
    ]
}

fn text_seeds() -> Vec<Seed> {
    let mut out = vec![Seed {
        name: "table.csv".into(),
        ext: "csv",
        bytes: b"name,qty,price\n\"a, b\",2,3.50\nc,10,\"1,200\"\n\n".to_vec(),
    }];
    out.push(Seed {
        name: "page.md".into(),
        ext: "md",
        bytes: b"# title\n\n- one\n- two\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn x() {}\n```\n".to_vec(),
    });
    out.push(Seed {
        name: "page.html".into(),
        ext: "html",
        bytes: b"<!doctype html><html><head><title>t</title></head><body><h1>x</h1><p>a &amp; b</p><table><tr><td>1</td></tr></table></body></html>".to_vec(),
    });
    out.push(Seed {
        name: "note.rtf".into(),
        ext: "rtf",
        bytes: b"{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Times;}}\\f0\\fs24 hello \\b bold\\b0 \\par}".to_vec(),
    });
    out
}

/// A raw H.264 slice and a raw HEVC unit, plus the avcC record an mp4 carries
/// instead of Annex B: three ways the same picture arrives.
fn video_seeds() -> Vec<Seed> {
    let mut out = seeds_in("fixtures/cabac", &["264"]);
    let mut avcc = vec![1u8, 0x42, 0xC0, 0x1E, 0xFF, 0xE1, 0x00, 0x08];
    avcc.extend_from_slice(&[0x67, 0x42, 0xC0, 0x1E, 0xDA, 0x02, 0x80, 0xF6]);
    avcc.extend_from_slice(&[0x01, 0x00, 0x04, 0x68, 0xCE, 0x3C, 0x80]);
    out.push(Seed { name: "avcc.bin".into(), ext: "avcc", bytes: avcc });
    let mut hevc = vec![0u8, 0, 0, 1, 0x40, 0x01];
    hevc.resize(64, 0x5A);
    out.push(Seed { name: "hevc.nal".into(), ext: "hevc", bytes: hevc });
    out
}

struct Mpeg4Bits {
    out: Vec<u8>,
    bit: usize,
}

impl Mpeg4Bits {
    fn new() -> Mpeg4Bits {
        Mpeg4Bits { out: Vec::new(), bit: 0 }
    }
    fn u(&mut self, n: u32, v: u32) {
        for i in (0..n).rev() {
            let b = ((v >> i) & 1) as u8;
            if self.bit.is_multiple_of(8) {
                self.out.push(0);
            }
            let last = self.out.len() - 1;
            self.out[last] |= b << (7 - (self.bit % 8));
            self.bit += 1;
        }
    }
    fn marker(&mut self) {
        self.u(1, 1);
    }
}

/// A layer header that declares the size, and one VOP whose body is zeros: the
/// smallest stream the reader accepts, so a mutation of one field is a mutation
/// of that field and not of a body that was already wrong.
fn mpeg4_stream(width: u32, height: u32, predicted: bool) -> Vec<u8> {
    let mut v = vec![0x00, 0x00, 0x01, 0xB0, 0x01];
    v.extend_from_slice(&[0x00, 0x00, 0x01, 0x00]);
    let mut b = Mpeg4Bits::new();
    b.u(32, 0x120);
    b.u(1, 0);
    b.u(8, 1);
    b.u(1, 0);
    b.u(4, 1);
    b.u(1, 0);
    b.u(2, 0);
    b.marker();
    b.u(16, 30);
    b.marker();
    b.u(1, 0);
    b.marker();
    b.u(13, width);
    b.marker();
    b.u(13, height);
    b.marker();
    b.u(1, 0);
    b.u(1, 1);
    b.u(1, 0);
    b.u(1, 0);
    b.u(1, 0);
    b.u(1, 1);
    b.u(1, 1);
    b.u(1, 0);
    b.u(1, 0);
    v.extend_from_slice(&b.out);

    v.extend_from_slice(&[0x00, 0x00, 0x01, 0xB6]);
    let mut b = Mpeg4Bits::new();
    b.u(2, if predicted { 1 } else { 0 });
    b.u(1, 0);
    b.marker();
    b.u(5, 0);
    b.marker();
    b.u(1, 1);
    b.u(3, 0);
    b.u(5, 2);
    v.extend_from_slice(&b.out);
    v.extend_from_slice(&[0u8; 64]);
    v
}

fn mpeg4_seeds() -> Vec<Seed> {
    vec![
        Seed { name: "p2-64x64-i.m4v".into(), ext: "m4v", bytes: mpeg4_stream(64, 64, false) },
        Seed { name: "p2-64x64-p.m4v".into(), ext: "m4v", bytes: mpeg4_stream(64, 64, true) },
        Seed { name: "p2-16x16-i.m4v".into(), ext: "m4v", bytes: mpeg4_stream(16, 16, false) },
        // Odd sides, where the chroma arithmetic has to round up, and a size
        // that is not a whole number of macroblocks.
        Seed { name: "p2-odd-i.m4v".into(), ext: "m4v", bytes: mpeg4_stream(17, 33, false) },
        // The largest width and height 13 bits carry: 94 bytes that declare a
        // 96 MiB picture.
        Seed { name: "p2-max-i.m4v".into(), ext: "m4v", bytes: mpeg4_stream(8191, 8191, false) },
    ]
}

fn crc32_mpeg2(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= (b as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04C1_1DB7 } else { crc << 1 };
        }
    }
    crc
}

fn ts_packet(pid: u16, start: bool, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![
        0x47,
        if start { 0x40 } else { 0x00 } | ((pid >> 8) as u8 & 0x1F),
        (pid & 0xFF) as u8,
        0x10,
    ];
    p.extend_from_slice(payload);
    p.resize(188, 0xFF);
    p
}

/// A table section with the length it states and the CRC the reader checks, so
/// a mutation lands on the field being read rather than on a checksum that was
/// already wrong.
fn ts_section(table_id: u8, body: &[u8]) -> Vec<u8> {
    let len = body.len() + 4;
    let mut s = vec![table_id, 0xB0 | ((len >> 8) as u8 & 0x0F), (len & 0xFF) as u8];
    s.extend_from_slice(body);
    let crc = crc32_mpeg2(&s);
    s.extend_from_slice(&crc.to_be_bytes());
    s
}

fn mpegts_seeds() -> Vec<Seed> {
    // One program: its map on PID 0, a PMT on 0x1000, an H.264 stream on 0x0101
    // and an AAC stream on 0x0102.
    let mut pat = vec![0x00];
    pat.extend_from_slice(&ts_section(0x00, &[0x00, 0x01, 0xC1, 0x00, 0x00, 0x00, 0x01, 0xE1, 0x00]));
    let mut pmt = vec![0x00];
    pmt.extend_from_slice(&ts_section(
        0x02,
        &[0x00, 0x01, 0xC1, 0x00, 0x00, 0xE1, 0x01, 0xF0, 0x00, 0x1B, 0xE1, 0x01, 0xF0, 0x00],
    ));
    let mut pes = vec![0x00, 0x00, 0x01, 0xE0, 0x00, 0x00, 0x80, 0x80, 0x05, 0x21, 0x00, 0x01, 0x00, 0x01];
    pes.extend_from_slice(&[0x00, 0x00, 0x01, 0x09, 0xF0]);
    let video = [ts_packet(0, true, &pat), ts_packet(0x1000, true, &pmt), ts_packet(0x101, true, &pes)]
        .concat();

    // An ADTS frame in a PES: the audio header the reader also has to survive.
    let mut adts = vec![0xFF, 0xF1, 0x50, 0x80, 0x01, 0x1F, 0xFC];
    adts.extend_from_slice(&[0u8; 32]);
    let mut apes = vec![0x00, 0x00, 0x01, 0xC0, 0x00, 0x00, 0x80, 0x80, 0x05, 0x21, 0x00, 0x01, 0x00, 0x01];
    apes.extend_from_slice(&adts);
    let audio = [ts_packet(0, true, &pat), ts_packet(0x1000, true, &pmt), ts_packet(0x102, true, &apes)]
        .concat();

    vec![
        Seed { name: "one-program.ts".into(), ext: "ts", bytes: video },
        Seed { name: "audio-adts.ts".into(), ext: "ts", bytes: audio },
    ]
}

/// One FLV tag: its type, the body, and the size of the tag before it, which is
/// the field a file that stopped part way through leaves half written.
fn flv_tag(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![kind];
    let n = body.len() as u32;
    v.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]);
    v.extend_from_slice(&[0, 0, 0, 0]);
    v.extend_from_slice(&[0, 0, 0]);
    v.extend_from_slice(body);
    v.extend_from_slice(&(11 + n).to_be_bytes());
    v
}

fn flv_seeds() -> Vec<Seed> {
    // An AVC configuration record, the same one the video seeds use.
    let mut avcc = vec![1u8, 0x42, 0xC0, 0x1E, 0xFF, 0xE1, 0x00, 0x08];
    avcc.extend_from_slice(&[0x67, 0x42, 0xC0, 0x1E, 0xDA, 0x02, 0x80, 0xF6]);
    avcc.extend_from_slice(&[0x01, 0x00, 0x04, 0x68, 0xCE, 0x3C, 0x80]);

    let mut header = vec![b'F', b'L', b'V', 1, 0x05];
    header.extend_from_slice(&9u32.to_be_bytes());
    header.extend_from_slice(&0u32.to_be_bytes());

    // A key frame that states the configuration, then one that carries an
    // access unit: 0x17 is frame type 1 (key) and codec 7 (AVC).
    let mut seq = vec![0x17, 0x00, 0x00, 0x00, 0x00];
    seq.extend_from_slice(&avcc);
    let mut nalu = vec![0x17, 0x01, 0x00, 0x00, 0x00];
    nalu.extend_from_slice(&[0x00, 0x00, 0x01, 0x09, 0xF0]);
    // 0xAF is sound format 10 (AAC) at 44 kHz, 16 bit, stereo.
    let audio_seq = vec![0xAF, 0x00, 0x12, 0x10];
    let mut audio_raw = vec![0xAF, 0x01];
    audio_raw.extend_from_slice(&[0xFF, 0xF1, 0x50, 0x80, 0x01, 0x1F, 0xFC, 0x00]);

    let mut full = header.clone();
    for (kind, body) in [(9u8, &seq), (9, &nalu), (8, &audio_seq), (8, &audio_raw)] {
        full.extend_from_slice(&flv_tag(kind, body));
    }

    vec![
        Seed { name: "avc-aac.flv".into(), ext: "flv", bytes: full },
        // The header and one tag: the shortest file the reader takes, so a
        // mutation of the header is not also a mutation of a tag grid.
        Seed { name: "one-tag.flv".into(), ext: "flv", bytes: [header, flv_tag(9, &seq)].concat() },
    ]
}

/// The three headers the sniffer branches on without a file behind them: an
/// ISO-BMFF box chain, an Annex-B NAL and an HEVC NAL. Each is the shape one of
/// its branches reads, so a mutation of one byte is a mutation of that branch.
/// A one-slide deck and a two-chapter book: the smallest packages each reader
/// accepts, which are the ones the readers' own tests build. They are written here
/// rather than committed as fixtures because they are eight short XML parts and a
/// fixture nobody can read in a diff is worse than the parts beside the seed.
fn office_container_seeds() -> Vec<Seed> {
    use fileconv::formats::zip_write::zip;

    const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
<Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
</Types>"#;
    const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
</Relationships>"#;
    const PRESENTATION: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
 xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
<p:sldIdLst><p:sldId id="256" r:id="rId2"/></p:sldIdLst>
</p:presentation>"#;
    const PRESENTATION_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
</Relationships>"#;
    const SLIDE1: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
 xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
<p:cSld><p:spTree>
<p:sp><p:txBody><a:p><a:r><a:t>first slide text</a:t></a:r></a:p></p:txBody></p:sp>
</p:spTree></p:cSld>
</p:sld>"#;
    const CONTAINER: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
<rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;
    const OPF: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>A book with two chapters</dc:title></metadata>
<manifest>
<item id="c1" href="chap1.xhtml" media-type="application/xhtml+xml"/>
<item id="c2" href="chap2.xhtml" media-type="application/xhtml+xml"/>
</manifest>
<spine><itemref idref="c1"/><itemref idref="c2"/></spine>
</package>"#;
    const CHAP1: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>one</title></head>
<body><h1>first chapter</h1><p>the first chapter body</p></body></html>"#;
    const CHAP2: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>two</title></head>
<body><h1>second chapter</h1><p>the second chapter body</p></body></html>"#;

    let mut out = Vec::new();
    if let Ok(bytes) = zip(&[
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", ROOT_RELS.as_bytes()),
        ("ppt/presentation.xml", PRESENTATION.as_bytes()),
        ("ppt/_rels/presentation.xml.rels", PRESENTATION_RELS.as_bytes()),
        ("ppt/slides/slide1.xml", SLIDE1.as_bytes()),
    ]) {
        out.push(Seed { name: "one-slide.pptx".into(), ext: "pptx", bytes });
    }
    // The chapters go in the archive in the opposite order to the spine, so a
    // reader that walked the archive instead of the spine reads the book backwards.
    if let Ok(bytes) = zip(&[
        ("mimetype", &b"application/epub+zip"[..]),
        ("META-INF/container.xml", CONTAINER.as_bytes()),
        ("OEBPS/content.opf", OPF.as_bytes()),
        ("OEBPS/chap2.xhtml", CHAP2.as_bytes()),
        ("OEBPS/chap1.xhtml", CHAP1.as_bytes()),
    ]) {
        out.push(Seed { name: "two-chapters.epub".into(), ext: "epub", bytes });
    }
    out
}

/// The CFF table an OpenType face carries, and the face around it. The table is
/// the seed that matters: `Program::parse` starts at the CFF header, so the whole
/// `.otf` reaches it as a file that does not begin with one, and the table cut out
/// of the face is what the parser walks.
fn cff_seeds() -> Vec<Seed> {
    use fileconv::text::font::Font;
    let mut out = Vec::new();
    let path = Path::new(ROOT).join("fixtures/font/LinLibertine_R.otf");
    let Ok(bytes) = std::fs::read(&path) else { return out };
    if let Ok(face) = Font::parse(&bytes)
        && let Some(table) = face.table(b"CFF ")
    {
        out.push(Seed { name: "LinLibertine-cff.bin".into(), ext: "cff", bytes: table.to_vec() });
    }
    out.push(Seed { name: "LinLibertine.otf".into(), ext: "otf", bytes });
    out
}

/// The one image mksquashfs wrote, and two the crate's own writer makes at the
/// two ends of the block size it accepts. A reader checked only against its own
/// writer agrees with itself about a format both got wrong, so the reference
/// image comes first; the writer's images are there because they lay the tables
/// out differently and one of them puts a file across three blocks.
fn squashfs_seeds() -> Vec<Seed> {
    use sigha_squashfs::File as SqFile;
    let mut out = seeds_in("fixtures/squashfs", &["sqfs"]);
    let long: Vec<u8> = (0..(4096 * 3 + 17)).map(|i| (i % 251) as u8).collect();
    let files = [
        SqFile { path: "NOTICE", bytes: b"hello\n", mode: 0o644 },
        SqFile { path: "EMPTY", bytes: b"", mode: 0o600 },
        SqFile { path: "assets/fonts/big.bin", bytes: &long, mode: 0o644 },
        SqFile { path: "usr/bin/sigha", bytes: b"#!/bin/sh\necho hi\n", mode: 0o755 },
    ];
    for (name, block) in [("writer-4k.sqfs", 4096u32), ("writer-1m.sqfs", 1 << 20)] {
        if let Ok(bytes) = sigha_squashfs::write(&files, block) {
            out.push(Seed { name: name.to_string(), ext: "sqfs", bytes });
        }
    }
    out
}

fn sniff_header_seeds() -> Vec<Seed> {
    let mut iso = vec![0u8, 0, 0, 0x20];
    iso.extend_from_slice(b"ftypisom");
    iso.extend_from_slice(&[0, 0, 2, 0]);
    iso.extend_from_slice(b"isomiso2mp41");
    iso.extend_from_slice(&[0, 0, 0, 8]);
    iso.extend_from_slice(b"free");
    let annex = vec![0u8, 0, 0, 1, 0x67, 0x42, 0xC0, 0x1E, 0, 0, 0, 1, 0x68, 0xCE, 0x3C, 0x80];
    let mut hevc = vec![0u8, 0, 0, 1, 0x40, 0x01, 0x0C, 0x01];
    hevc.resize(32, 0x5A);
    vec![
        Seed { name: "iso-bmff.bin".into(), ext: "bin", bytes: iso },
        Seed { name: "annex-b.264".into(), ext: "264", bytes: annex },
        Seed { name: "hevc.h265".into(), ext: "h265", bytes: hevc },
    ]
}

fn net_seeds() -> Vec<Seed> {
    let mut out = seeds_in("fixtures/fetch", &["m3u8"]);
    out.extend(seeds_in("fixtures/fetch/hls", &["m3u8"]));
    out.extend(seeds_in("fixtures/fetch/dash", &["mpd"]));
    out.push(Seed {
        name: "urls.txt".into(),
        ext: "txt",
        bytes: b"https://user:pw@example.com:8443/a/b?c=d&e=%41#frag\nhttp://[::1]:80/x\nhttps://xn--mgbh0fb.example/\nmailto:a@b\n//no-scheme/path\nhttps://EXAMPLE.com./A%2Fb\n".to_vec(),
    });
    out
}

/// A GGUF header, which is what the OCR model reader opens before anything
/// else: magic, version, and the key-value block that says which model it is.
fn model_seeds() -> Vec<Seed> {
    let mut g = b"GGUF".to_vec();
    g.extend_from_slice(&3u32.to_le_bytes());
    g.extend_from_slice(&0u64.to_le_bytes());
    g.extend_from_slice(&2u64.to_le_bytes());
    let key = b"general.architecture";
    g.extend_from_slice(&(key.len() as u64).to_le_bytes());
    g.extend_from_slice(key);
    g.extend_from_slice(&8u32.to_le_bytes());
    let val = b"vit";
    g.extend_from_slice(&(val.len() as u64).to_le_bytes());
    g.extend_from_slice(val);
    let key2 = b"vit.block_count";
    g.extend_from_slice(&(key2.len() as u64).to_le_bytes());
    g.extend_from_slice(key2);
    g.extend_from_slice(&4u32.to_le_bytes());
    g.extend_from_slice(&12u32.to_le_bytes());
    vec![Seed { name: "model.gguf".into(), ext: "gguf", bytes: g }]
}

/// Three model files, one per reader: glTF's JSON, PLY's text header, and the
/// binary STL's 80-byte comment followed by a triangle count.
fn mesh3d_seeds() -> Vec<Seed> {
    let gltf = br#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],"buffers":[{"byteLength":48,"uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAABAAIA"}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":12}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}]}"#;
    let ply = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n";
    let mut stl = vec![0u8; 80];
    stl[..5].copy_from_slice(b"sigha");
    stl.extend_from_slice(&1u32.to_le_bytes());
    for v in [0f32, 0., 1., 0., 0., 0., 0., 0., 0., 1., 0., 0.] {
        stl.extend_from_slice(&v.to_le_bytes());
    }
    stl.extend_from_slice(&0u16.to_le_bytes());
    vec![
        Seed { name: "mesh.gltf".into(), ext: "gltf", bytes: gltf.to_vec() },
        Seed { name: "mesh.ply".into(), ext: "ply", bytes: ply.to_vec() },
        Seed { name: "mesh.stl".into(), ext: "stl", bytes: stl },
    ]
}

/// A DER shape with the fields a certificate has, built here because the tree
/// has no certificate fixture and the reader's job is to refuse what is wrong
/// with it, not to accept what is right.
fn cert_seeds() -> Vec<Seed> {
    let mut d: Vec<u8> = vec![0x30, 0x82, 0x00, 0x8A];
    d.extend_from_slice(&[0x30, 0x82, 0x00, 0x6E]);
    d.extend_from_slice(&[0xA0, 0x03, 0x02, 0x01, 0x02]);
    d.extend_from_slice(&[0x02, 0x08, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01]);
    d.extend_from_slice(&[0x30, 0x0D, 0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x01, 0x0B, 0x05, 0x00]);
    d.extend_from_slice(&[0x30, 0x00]);
    d.extend_from_slice(&[0x30, 0x1E, 0x31, 0x1C, 0x30, 0x1A, 0x06, 0x03, 0x55, 0x04, 0x03, 0x0C, 0x13]);
    d.extend_from_slice(b"sigha fuzz issuer");
    d.extend_from_slice(&[0x30, 0x1E, 0x17, 0x0D]);
    d.extend_from_slice(b"260101000000Z");
    d.extend_from_slice(&[0x17, 0x0D]);
    d.extend_from_slice(b"270101000000Z");
    d.extend_from_slice(&[0x30, 0x00, 0x30, 0x00]);
    d.extend_from_slice(&[0x03, 0x05, 0x00, 0x30, 0x03, 0x01, 0x01]);
    vec![Seed { name: "cert.der".into(), ext: "der", bytes: d }]
}

/// An ELF header and a PE header, built here: the two readers a person reaches
/// by dropping an executable on the window, and no fixture for either.
/// Real certificates out of the trust set in the tree: one under an RSA key and
/// one on a curve, so both verification paths are handed numbers a certificate
/// authority chose rather than the shape of a hand-built one. `cert_seeds` builds
/// a certificate by hand, which is what a parser is checked against and not what
/// a verifier is.
/// The parameters of an encrypted PDF, laid out the way the reader above reads
/// them: revision, key length, the permission word, the two 32 byte values, the
/// two AES-256 values, the file identifier and the two methods.
///
/// The revision 2 seed is built so that the empty password really does unlock it -
/// the key schedule is one MD5 and the user value is one RC4, both called here -
/// because that is the only seed that reaches a decryptor and the stream
/// decryption under it. The revision 4 one is the fifty-iteration schedule, whose
/// values are not computed here: a mutated one has to fail the comparison anyway,
/// and the schedule itself is the thing being run.
///
/// There is no revision 6 seed. That schedule is sixty-four rounds of hashing and
/// an AES pass over a buffer built sixty-four times, which is a quarter of a
/// second for one call - it is a password hash and that cost is the point. A seed
/// of it made this reader twenty-four seconds against the two it takes without
/// one, so the schedule is reached the way a file reaches it: by mutating the
/// revision byte.
fn pdf_crypt_seeds() -> Vec<Seed> {
    use fileconv::formats::pdf_crypt::{md5, rc4};

    /// The padding every password is extended with before revision 5.
    const PAD: [u8; 32] = [
        0x28, 0xbf, 0x4e, 0x5e, 0x4e, 0x75, 0x8a, 0x41, 0x64, 0x00, 0x4e, 0x56, 0xff, 0xfa, 0x01,
        0x08, 0x2e, 0x2e, 0x00, 0xb6, 0xd0, 0x68, 0x3e, 0x80, 0x2f, 0x0c, 0xa9, 0xfe, 0x64, 0x53,
        0x69, 0x7a,
    ];

    let o = [0x11u8; 32];
    let id0 = [0x22u8; 16];
    let mut input = Vec::new();
    input.extend_from_slice(&PAD);
    input.extend_from_slice(&o);
    input.extend_from_slice(&(-4i32).to_le_bytes());
    input.extend_from_slice(&id0);
    let key = &md5::md5(&input)[..5];
    let u = rc4::rc4(key, &PAD);

    let mut r2 = vec![0u8; 176];
    r2[0] = 2;
    r2[1] = 5;
    r2[2..6].copy_from_slice(&(-4i32).to_le_bytes());
    r2[8..40].copy_from_slice(&o);
    r2[40..72].copy_from_slice(&u);
    r2[152..168].copy_from_slice(&id0);
    r2[168] = 1;
    r2[169] = 1;
    r2[170] = 1;

    let mut r4 = r2.clone();
    r4[0] = 4;
    r4[1] = 16;
    r4[168] = 2;
    r4[169] = 2;

    vec![
        Seed { name: "enc-r2-rc4.bin".into(), ext: "pdf", bytes: r2 },
        Seed { name: "enc-r4-aes128.bin".into(), ext: "pdf", bytes: r4 },
    ]
}

fn crypto_seeds() -> Vec<Seed> {
    use fileconv::net::crypto::x509::{self, Key};
    let mut out = cert_seeds();
    let path = Path::new(ROOT).join("crates/sigha-net/src/crypto/roots/mozilla-2026-12-03.pem");
    let Ok(text) = std::fs::read_to_string(&path) else { return out };
    let (mut rsa, mut ec): (Option<Vec<u8>>, Option<Vec<u8>>) = (None, None);
    for block in text.split("-----BEGIN CERTIFICATE-----").skip(1) {
        let body = block.split("-----END CERTIFICATE-----").next().unwrap_or_default();
        let Ok(der) = fileconv::base::base64::decode(body) else { continue };
        let Ok(cert) = x509::parse(&der) else { continue };
        match cert.spki.key() {
            Ok(Key::Ecdsa(_)) if ec.is_none() => ec = Some(der),
            Ok(Key::Rsa(_)) if rsa.is_none() => rsa = Some(der),
            _ => {}
        }
        if rsa.is_some() && ec.is_some() {
            break;
        }
    }
    for (name, der) in [("ca-rsa.der", rsa), ("ca-ec.der", ec)] {
        if let Some(bytes) = der {
            out.push(Seed { name: name.to_string(), ext: "der", bytes });
        }
    }
    out
}

/// The Ogg Opus fixture in the tree, and the head of it on its own: the first
/// nineteen bytes of a stream are the `OpusHead` packet, and a reader that only
/// ever saw whole pages would reach that parse through one path.
fn opus_seeds() -> Vec<Seed> {
    let mut out = seeds_in("fixtures/audio", &["opus"]);
    if let Some(whole) = out.first() {
        let head: Vec<u8> = whole.bytes.iter().copied().take(19).collect();
        out.push(Seed { name: "opus-head.bin".into(), ext: "opus", bytes: head });
    }
    out
}

/// One stream per block type, because the stored path, the fixed tables and a
/// dynamic tree are three different pieces of code: a stored block written out by
/// hand, the fixed-Huffman example from the format's own appendix, a dynamic tree
/// from this tree's encoder over a long run of one line, and the same run behind a
/// zlib header so the wrapper and the checksum are read too.
fn deflate_seeds() -> Vec<Seed> {
    use fileconv::base::deflate::zlib;
    let mut stored = vec![0x01, 0x05, 0x00, 0xfa, 0xff];
    stored.extend_from_slice(b"hello");
    let line: Vec<u8> = b"0123456789abcdef".repeat(64).repeat(40);
    vec![
        Seed { name: "stored.deflate".into(), ext: "deflate", bytes: stored },
        Seed {
            name: "fixed.deflate".into(),
            ext: "deflate",
            bytes: vec![0x4b, 0x4c, 0x4a, 0x4e, 0x49, 0x4d, 0x4b, 0x44, 0x45],
        },
        Seed { name: "dynamic.deflate".into(), ext: "deflate", bytes: zlib::deflate_raw(&line) },
        Seed { name: "wrapped.zlib".into(), ext: "zlib", bytes: zlib::compress(&line) },
    ]
}

/// Packs LZW codes the way a stream packs them: `width` bits each, from the low
/// bit of each byte up when `low_first` is set and from the high bit down when it
/// is not. This is the format's framing, written out here because the decoder is
/// the only implementation in the tree and a seed has to come from outside it.
fn lzw_pack(codes: &[(u16, u32)], low_first: bool) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut pos = 0usize;
    for &(code, width) in codes {
        for i in 0..width {
            let bit = if low_first { (code >> i) & 1 } else { (code >> (width - 1 - i)) & 1 } as u8;
            if pos.is_multiple_of(8) {
                out.push(0);
            }
            let shift = if low_first { pos % 8 } else { 7 - pos % 8 };
            if let Some(last) = out.last_mut() {
                *last |= bit << shift;
            }
            pos += 1;
        }
    }
    out
}

/// Three streams: a short one in each bit order, and a long one that walks the
/// dictionary past the width it started at, because the width growth is where a
/// decoder and a file disagree quietly.
fn lzw_seeds() -> Vec<Seed> {
    let short: Vec<(u16, u32)> =
        vec![(256, 9), (0, 9), (1, 9), (2, 9), (3, 9), (3, 9), (257, 9)];

    // The same rule the format uses: the width grows when the next free entry
    // reaches it, so the widths are worked out as the codes are emitted.
    let mut long: Vec<(u16, u32)> = vec![(256, 9)];
    let mut width = 9u32;
    let mut next = 258u16;
    for i in 0..600u16 {
        long.push((i % 4, width));
        next = next.wrapping_add(1);
        if u32::from(next) >= (1 << width) && width < 12 {
            width += 1;
        }
    }
    long.push((257, width));

    vec![
        Seed { name: "gif-low-first.lzw".into(), ext: "lzw", bytes: lzw_pack(&short, true) },
        Seed { name: "tiff-high-first.lzw".into(), ext: "lzw", bytes: lzw_pack(&short, false) },
        Seed { name: "growth.lzw".into(), ext: "lzw", bytes: lzw_pack(&long, false) },
    ]
}

/// A TIFF laid out by hand, with LZW-compressed strips.
///
/// `samples` and `photometric` choose between a grey picture and an RGB one,
/// `rows_per_strip` splits it into strips, and `offset_past_end` moves the last
/// strip offset off the end of the file, which is the state the reader's own
/// arithmetic has to refuse rather than follow.
///
/// TIFF packs LZW codes high bit first and never the other way, so both bit
/// orders is the `lzw` reader's business and not this one's.
fn min_tiff(samples: u16, photometric: u16, rows_per_strip: u16, offset_past_end: bool) -> Vec<u8> {
    let (w, h) = (8u32, 8u32);
    let rows = rows_per_strip.clamp(1, h as u16);
    let strip_count = h.div_ceil(u32::from(rows)) as usize;

    // The strips: a clear code, the literals and an end code, nine bits each.
    // Every strip here is short enough that the code width never grows, so the
    // packing stays at one width.
    let mut strips: Vec<Vec<u8>> = Vec::new();
    for s in 0..strip_count {
        let mut raw: Vec<u8> = Vec::new();
        for y in 0..u32::from(rows) {
            for x in 0..w {
                for c in 0..u32::from(samples) {
                    raw.push(((x * 13 + y * 7 + c * 31 + s as u32 * 3) & 0xFF) as u8);
                }
            }
        }
        let mut codes: Vec<(u16, u32)> = vec![(256, 9)];
        for b in &raw {
            codes.push((u16::from(*b), 9));
        }
        codes.push((257, 9));
        strips.push(lzw_pack(&codes, false));
    }

    let n_entries = 10usize;
    let ifd_at = 8usize;
    let extra_at = ifd_at + 2 + n_entries * 12 + 4;
    let bits_at = extra_at;
    let mut extras: Vec<u8> = Vec::new();
    if samples > 1 {
        for _ in 0..samples {
            extras.extend_from_slice(&8u16.to_le_bytes());
        }
    }
    let offsets_at = extra_at + extras.len();
    let counts_at = offsets_at + 4 * strip_count;
    let data_at = counts_at + 4 * strip_count;
    let mut data: Vec<u8> = Vec::new();
    let mut offs: Vec<u32> = Vec::new();
    for s in &strips {
        offs.push((data_at + data.len()) as u32);
        data.extend_from_slice(s);
    }
    if offset_past_end && let Some(last) = offs.last_mut() {
        *last = (data_at + data.len() + 4096) as u32;
    }
    for o in &offs {
        extras.extend_from_slice(&o.to_le_bytes());
    }
    for s in &strips {
        extras.extend_from_slice(&(s.len() as u32).to_le_bytes());
    }

    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&(ifd_at as u32).to_le_bytes());
    out.extend_from_slice(&(n_entries as u16).to_le_bytes());
    let ent = |out: &mut Vec<u8>, tag: u16, ty: u16, count: u32, value: u32| {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    };
    const SHORT: u16 = 3;
    const LONG: u16 = 4;
    ent(&mut out, 256, LONG, 1, w);
    ent(&mut out, 257, LONG, 1, h);
    ent(&mut out, 258, SHORT, u32::from(samples), if samples > 1 { bits_at as u32 } else { 8 });
    ent(&mut out, 259, SHORT, 1, 5);
    ent(&mut out, 262, SHORT, 1, u32::from(photometric));
    ent(&mut out, 273, LONG, strip_count as u32, if strip_count > 1 { offsets_at as u32 } else { offs[0] });
    ent(&mut out, 277, SHORT, 1, u32::from(samples));
    ent(&mut out, 278, LONG, 1, u32::from(rows));
    ent(&mut out, 279, LONG, strip_count as u32, if strip_count > 1 { counts_at as u32 } else { strips[0].len() as u32 });
    ent(&mut out, 284, SHORT, 1, 1);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&extras);
    out.extend_from_slice(&data);
    out
}

/// Packs a GIF code stream: the codes low bit of each byte up, the width growing
/// one entry at a time as the dictionary fills, which is the rule the reader's
/// `early_change = false` asks for.
fn gif_pack(indices: &[u8], min_code_size: u8) -> Vec<u8> {
    let base = 1u16 << min_code_size;
    let clear = base;
    let eod = base + 1;
    let mut width = u32::from(min_code_size) + 1;
    let mut next = eod + 1;
    let mut codes: Vec<(u16, u32)> = vec![(clear, width)];
    for (k, i) in indices.iter().enumerate() {
        codes.push((u16::from(*i), width));
        // The decoder adds one entry for every code after the first, so the first
        // data code leaves the next free entry where it started.
        if k > 0 {
            next += 1;
            if u32::from(next) >= (1 << width) && width < 12 {
                width += 1;
            }
        }
    }
    codes.push((eod, width));
    lzw_pack(&codes, true)
}

/// A GIF from no writer in this tree: a header, a two-colour table, one image
/// descriptor, a code stream and a trailer. `indices` are the pixel values, and
/// the picture is as wide as they are long and one row tall, so the stream stays
/// short enough to check by hand.
fn foreign_gif(indices: &[u8], interlaced: bool) -> Vec<u8> {
    let w = indices.len() as u16;
    let mut out: Vec<u8> = b"GIF89a".to_vec();
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.push(0x80); // a global colour table, two entries
    out.push(0); // background
    out.push(0); // aspect
    out.extend_from_slice(&[0, 0, 0, 255, 255, 255]);
    out.push(0x2C); // an image descriptor
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.push(if interlaced { 0x40 } else { 0 });
    let stream = gif_pack(indices, 2);
    out.push(2); // the minimum code size
    for chunk in stream.chunks(255) {
        out.push(chunk.len() as u8);
        out.extend_from_slice(chunk);
    }
    out.push(0);
    out.push(0x3B);
    out
}

/// The same file with the interlace bit of its image descriptor set, which the
/// tree's writer never sets and the reader has a whole branch for.
fn interlaced(mut d: Vec<u8>) -> Vec<u8> {
    let gct = match d.get(10) {
        Some(p) if p & 0x80 != 0 => 3usize << (usize::from(p & 7) + 1),
        _ => 0,
    };
    let at = 13 + gct;
    if d.get(at) == Some(&0x2C)
        && let Some(p) = d.get_mut(at + 9)
    {
        *p |= 0x40;
    }
    d
}

fn gif_seeds() -> Vec<Seed> {
    use fileconv::pix::{Pix, Rgba8};
    let pix = Pix::Rgba8(Rgba8::from_fn(9, 7, |x, y| {
        [(x * 21) as u8, (y * 33) as u8, 90, if x % 2 == 0 { 255 } else { 20 }]
    }));
    let mut out: Vec<Seed> = Vec::new();
    if let Ok(one) = fileconv::gif_write::encode(&pix) {
        out.push(Seed { name: "writer-single.gif".into(), ext: "gif", bytes: interlaced(one.clone()) });
        out.push(Seed { name: "writer-single-plain.gif".into(), ext: "gif", bytes: one });
    }
    out.push(Seed { name: "foreign-row.gif".into(), ext: "gif", bytes: foreign_gif(&[0, 1, 1, 0, 1, 0], false) });
    out.push(Seed {
        name: "foreign-row-interlaced.gif".into(),
        ext: "gif",
        bytes: foreign_gif(&[0, 1, 1, 0, 1, 0], true),
    });
    out
}

fn tiff_seeds() -> Vec<Seed> {
    vec![
        Seed { name: "lzw-rgb-one-strip.tif".into(), ext: "tif", bytes: min_tiff(3, 2, 8, false) },
        Seed { name: "lzw-rgb-two-strips.tif".into(), ext: "tif", bytes: min_tiff(3, 2, 4, false) },
        Seed { name: "lzw-grey-one-strip.tif".into(), ext: "tif", bytes: min_tiff(1, 1, 8, false) },
        Seed { name: "lzw-strip-past-the-end.tif".into(), ext: "tif", bytes: min_tiff(3, 2, 8, true) },
    ]
}

fn binary_seeds() -> Vec<Seed> {
    let mut elf = vec![0x7F, b'E', b'L', b'F', 2, 1, 1, 0];
    elf.resize(16, 0);
    elf.extend_from_slice(&2u16.to_le_bytes()); // ET_EXEC
    elf.extend_from_slice(&62u16.to_le_bytes()); // x86-64
    elf.extend_from_slice(&1u32.to_le_bytes());
    elf.extend_from_slice(&0x40_1000u64.to_le_bytes());
    elf.extend_from_slice(&64u64.to_le_bytes()); // phoff
    elf.extend_from_slice(&0x200u64.to_le_bytes()); // shoff
    elf.extend_from_slice(&0u32.to_le_bytes());
    elf.extend_from_slice(&64u16.to_le_bytes());
    elf.extend_from_slice(&56u16.to_le_bytes());
    elf.extend_from_slice(&1u16.to_le_bytes());
    elf.extend_from_slice(&64u16.to_le_bytes());
    elf.extend_from_slice(&2u16.to_le_bytes());
    elf.extend_from_slice(&1u16.to_le_bytes());
    elf.resize(1024, 0);

    let mut pe = b"MZ".to_vec();
    pe.resize(0x3C, 0);
    pe.extend_from_slice(&0x40u32.to_le_bytes());
    pe.resize(0x40, 0);
    pe.extend_from_slice(b"PE\x00\x00");
    pe.extend_from_slice(&0x8664u16.to_le_bytes()); // machine
    pe.extend_from_slice(&2u16.to_le_bytes()); // sections
    pe.extend_from_slice(&0u32.to_le_bytes());
    pe.extend_from_slice(&0u32.to_le_bytes());
    pe.extend_from_slice(&0u32.to_le_bytes());
    pe.extend_from_slice(&0xF0u16.to_le_bytes()); // optional header size
    pe.extend_from_slice(&0x22u16.to_le_bytes()); // characteristics
    pe.resize(0x40 + 24 + 0xF0 + 0x200, 0);

    vec![
        Seed { name: "header.elf".into(), ext: "elf", bytes: elf },
        Seed { name: "header.exe".into(), ext: "exe", bytes: pe },
    ]
}

/// The app's own dispatch: the sniff decides, then the conversion reads. This
/// is the path a person's double click takes, and every reader sits behind it.
fn run_app(path: &Path) {
    let input = path.to_string_lossy().into_owned();
    let target_ext = match fileconv::sniff::identify(&input) {
        Ok(id) => match id.sniff.as_ref().map(|s| s.kind) {
            Some("image") => "png",
            Some("audio") => "wav",
            Some("video") => "gif",
            Some("mesh") => "obj",
            Some("svg") => "png",
            _ => "txt",
        },
        Err(_) => return,
    };
    let out = format!("{}/app-out.{target_ext}", out_dir());
    let args = fileconv::Args {
        input,
        target: out.clone(),
        // An external tool that a damaged file sends us to is still bounded: a
        // case may not sit in a tool call for longer than this.
        tool_timeout: Some(Duration::from_secs(2)),
        ..Default::default()
    };
    let _ = fileconv::convert(&args);
    let _ = std::fs::remove_file(&out);
}

fn scratch_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-fuzz-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn clear_out() {
    let dir = PathBuf::from(out_dir());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
}

fn crashes_dir() -> PathBuf {
    let dir = match std::env::var("SIGHA_FUZZ_CRASHES") {
        Ok(v) => PathBuf::from(v),
        Err(_) => match std::env::var("CARGO_TARGET_DIR") {
            Ok(dir) => PathBuf::from(dir).join("fuzz-crashes"),
            Err(_) => Path::new(ROOT).join("target/fuzz-crashes"),
        },
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// The extension a case is presented under. A file reader is told the format by
/// the name, so the seed's own extension is the one the case keeps.
fn ext_for_case(reader: &Reader, case: usize) -> &'static str {
    if matches!(reader.run, Run::Garbage) || reader.seeds.is_empty() {
        return "bin";
    }
    reader.seeds[case % reader.seeds.len()].ext
}

fn run_bytes(reader: &Reader, bytes: &[u8], ext: &str, scratch: &Path) {
    clear_out();
    match reader.run {
        Run::Bytes(f) => f(bytes, ext),
        Run::File(f) => {
            let path = scratch.join(format!("in.{ext}"));
            if std::fs::write(&path, bytes).is_ok() {
                f(&path);
            }
        }
        Run::App | Run::Garbage => {
            let path = scratch.join(format!("in.{ext}"));
            if std::fs::write(&path, bytes).is_ok() {
                run_app(&path);
            }
        }
    }
}

fn run_one(reader: &Reader, case: usize, scratch: &Path) {
    let bytes = bytes_for(reader, case);
    run_bytes(reader, &bytes, ext_for_case(reader, case), scratch);
}

/// Records where a panic happened, and its message, without printing the
/// default block: the case number is the useful part, and a thousand of those
/// blocks would bury the report.
fn panic_sites() -> Arc<Mutex<Vec<String>>> {
    let sites: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let record = sites.clone();
    panic::set_hook(Box::new(move |info| {
        let at = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "an unknown place".to_string());
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        record.lock().unwrap().push(format!("{at} {what}"));
    }));
    sites
}

/// The exact bytes of a case, on disk, so a crash is a file somebody can open
/// rather than a case number in a log that a later change to the mutator makes
/// meaningless.
fn save_case(reader: &Reader, case: usize) -> PathBuf {
    let path = crashes_dir().join(format!("{}--{case}.bin", reader.name));
    let _ = std::fs::write(&path, bytes_for(reader, case));
    path
}

fn batch(reader: &Reader, deep: bool) -> i32 {
    let sites = panic_sites();
    let scratch = scratch_dir();
    let cases = if deep { reader.cases * 10 } else { reader.cases };
    for case in 0..cases {
        sites.lock().unwrap().clear();
        let caught = panic::catch_unwind(AssertUnwindSafe(|| run_one(reader, case, &scratch)));
        if caught.is_err() {
            let site = sites.lock().unwrap().join(" | ");
            let path = save_case(reader, case);
            println!("case {case} panic {site} saved {}", path.display());
        } else {
            // One line per finished case: when this process dies, the parent
            // reads the last one and knows which case was in its hands.
            println!("ok {case}");
        }
        let _ = std::io::stdout().flush();
    }
    let _ = std::fs::remove_dir_all(&scratch);
    // Always zero. What this process found is in its lines, and its exit code is
    // read as "did the process survive": a batch that exits non-zero because it
    // found crashes is a batch the parent cannot tell from one that died, and
    // the first version of this file reported a phantom crash for exactly that.
    0
}

fn one_case(reader: &Reader, case: usize) -> i32 {
    let sites = panic_sites();
    let scratch = scratch_dir();
    let caught = panic::catch_unwind(AssertUnwindSafe(|| run_one(reader, case, &scratch)));
    let _ = std::fs::remove_dir_all(&scratch);
    match caught {
        Ok(()) => 0,
        Err(_) => {
            let site = sites.lock().unwrap().join(" | ");
            println!("case {case} panic {site}");
            101
        }
    }
}

/// Every seed the readers carry, unmutated, once each, with the guard
/// instrument on.
///
/// This is the measurement the limits list is read against: a limit is a
/// number, and the number is only right if it sits near the largest value the
/// corpus puts in front of it. The seeds are the tree's own fixtures plus the
/// headers built in this file, so the answer is about the corpus this harness
/// already keeps in step with the readers.
fn corpus() -> i32 {
    sigha_guardmax::enable(true);
    let scratch = scratch_dir();
    let all = readers();
    let mut seeds = 0usize;
    for reader in &all {
        for seed in &reader.seeds {
            run_bytes(reader, &seed.bytes, seed.ext, &scratch);
            seeds += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    print!("{}", sigha_guardmax::report_text());
    eprintln!("fuzz: {seeds} seed(s) through {} reader(s), unmutated", all.len());
    0
}

/// The pages of the tree's PDF fixtures that one run draws.
const MAX_RENDER_PAGES: usize = 50;

/// Every page of every PDF fixture, drawn, with the guard instrument on.
///
/// `--corpus` reads files and never draws a page, so the two limits that sit
/// inside the drawing read zero there, and a zero is not a measurement. This
/// mode asks them something: every page goes through `pdf_raster::Doc::render`,
/// the way the viewer draws it, and through `pdf_read::page_to_image`, the way
/// the read path composes a page before it looks for text.
///
/// `dpi` is the read path's own default, 300: the canvas a page is composed on
/// grows with the square of it, so the number the guard sees is a statement
/// about this dpi and not about the format.
fn render_corpus(dpi: u32) -> i32 {
    sigha_guardmax::enable(true);
    let scratch = scratch_dir();
    let scratch_str = scratch.to_string_lossy().to_string();
    let mut paths: Vec<PathBuf> = Vec::new();
    for dir in ["fixtures/pdf", "fixtures/pdf-tables"] {
        let full = Path::new(ROOT).join(dir);
        let Ok(entries) = std::fs::read_dir(&full) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            let is_pdf = p
                .extension()
                .and_then(|x| x.to_str())
                .map(|x| x.eq_ignore_ascii_case("pdf"))
                .unwrap_or(false);
            if is_pdf {
                paths.push(p);
            }
        }
    }
    paths.sort();
    let (mut files, mut pages, mut drawn, mut refused) = (0usize, 0usize, 0usize, 0usize);
    for path in &paths {
        let Ok(bytes) = std::fs::read(path) else { continue };
        files += 1;
        let name = path.to_string_lossy().to_string();
        let Ok(doc) = fileconv::pdf_raster::Doc::open(&name, &bytes) else {
            refused += 1;
            continue;
        };
        for page in 1..=doc.page_count().min(MAX_RENDER_PAGES) {
            pages += 1;
            let raster = doc.render(page, dpi, Some(1)).is_ok();
            let composed = fileconv::pdf_read::page_to_image(&doc, page, dpi, &scratch_str).is_ok();
            if raster || composed {
                drawn += 1;
            } else {
                refused += 1;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    print!("{}", sigha_guardmax::report_text());
    eprintln!(
        "fuzz: {pages} page(s) of {files} pdf file(s) drawn at {dpi} dpi, {drawn} drawn, {refused} refused"
    );
    0
}

fn replay(reader: &Reader, file: &Path) -> i32 {
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("fuzz: {}: {e}", file.display());
            return 2;
        }
    };
    let scratch = scratch_dir();
    run_bytes(reader, &bytes, ext_for_case(reader, 0), &scratch);
    let _ = std::fs::remove_dir_all(&scratch);
    0
}

fn find(name: &str) -> Option<Reader> {
    if name == "control" {
        return Some(control_reader());
    }
    readers().into_iter().find(|r| r.name == name)
}

/// Proves the machinery fires before a clean run is believed: a batch that
/// reports every one of the control's panics, and a single case that dies on its
/// own. Cheap enough to run every time, which is the point.
fn selftest() -> bool {
    let batch = run_child(
        &["--batch".to_string(), "control".to_string()],
        STALL,
        Duration::from_secs(30),
    );
    let reported = match &batch {
        Some(run) => run.ok && run.lines.iter().filter(|l| l.starts_with("case ")).count() == 4,
        None => false,
    };
    let single = match run_child(
        &["--case".to_string(), "control".to_string(), "0".to_string()],
        STALL,
        Duration::from_secs(30),
    ) {
        Some(run) => !run.ok,
        None => true,
    };
    // The control's bytes are not a finding: they are a test of the test.
    if let Ok(entries) = std::fs::read_dir(crashes_dir()) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("control--") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    reported && single
}

struct ChildRun {
    ok: bool,
    timed_out: bool,
    lines: Vec<String>,
}

/// One child run, with two ceilings: a stall, because a case that has produced
/// no line for this long is not coming back, and a total, so a slow but live
/// child cannot run forever. The lines are collected while it runs, so a child
/// that is killed still leaves behind everything it had printed.
fn run_child(args: &[String], stall: Duration, ceiling: Duration) -> Option<ChildRun> {
    let exe = std::env::current_exe().ok()?;
    let mut child = Command::new(exe)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let beat: Arc<Mutex<Instant>> = Arc::new(Mutex::new(Instant::now()));
    let (sink, pulse) = (lines.clone(), beat.clone());
    let reader = std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::BufReader::new(stdout).lines().map_while(|l| l.ok()) {
            *pulse.lock().unwrap() = Instant::now();
            sink.lock().unwrap().push(line);
        }
    });
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                let idle = beat.lock().unwrap().elapsed();
                if idle > stall || started.elapsed() > ceiling {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break None;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => {
                let _ = child.kill();
                break None;
            }
        }
    };
    let _ = reader.join();
    let lines = lines.lock().unwrap().clone();
    Some(ChildRun { ok: status.map(|s| s.success()).unwrap_or(false), timed_out, lines })
}

/// The gate run, and the only mode with no arguments: fixed cases per reader,
/// then every crash ever found replayed. A reader whose process dies is asked
/// about the one case it had in its hands, not walked case by case: the case
/// after the last `ok` line is the one that killed it.
fn gate(only: Option<&str>, deep: bool, dogfood_dir: Option<&str>) -> i32 {
    let mut total_cases = 0usize;
    let mut found = 0usize;
    let mut readers_run = 0usize;
    println!("fuzz: root {ROOT}");
    if !selftest() {
        println!("fuzz: FAILED: the detector did not fire on its own control, so a clean result would mean nothing");
        return 1;
    }
    println!("fuzz: control fired: the detector works");

    for reader in readers() {
        if let Some(name) = only
            && name != reader.name
        {
            continue;
        }
        readers_run += 1;
        let cases = if deep { reader.cases * 10 } else { reader.cases };
        total_cases += cases;
        let started = Instant::now();
        let mut args = vec!["--batch".to_string(), reader.name.to_string()];
        if deep {
            args.push("--deep".to_string());
        }
        let ceiling = Duration::from_secs(30 + cases as u64 / 2);
        let run = match run_child(&args, STALL, ceiling) {
            Some(run) => run,
            None => {
                println!("fuzz: {}: its process could not start", reader.name);
                found += 1;
                continue;
            }
        };
        let mut crashes = 0usize;
        let mut last_ok: Option<usize> = None;
        for line in &run.lines {
            if let Some(rest) = line.strip_prefix("ok ") {
                last_ok = rest.parse().ok();
            } else if line.starts_with("case ") {
                println!("fuzz: {} {}", reader.name, line);
                crashes += 1;
            }
        }
        if !run.ok || run.timed_out {
            // The process stopped where the last finished case ends.
            let culprit = match last_ok {
                Some(n) => n + 1,
                None => 0,
            };
            let mut args = vec!["--case".to_string(), reader.name.to_string(), culprit.to_string()];
            if culprit >= cases {
                args = vec!["--case".to_string(), reader.name.to_string(), (cases - 1).to_string()];
            }
            let confirm = run_child(&args, STALL, Duration::from_secs(60));
            let died = match &confirm {
                Some(c) => !c.ok,
                None => true,
            };
            let at = if culprit < cases { culprit } else { cases - 1 };
            let path = save_case(&reader, at);
            crashes += 1;
            if died {
                println!(
                    "fuzz: {} case {at} {} saved {}",
                    reader.name,
                    if run.timed_out { "did not finish" } else { "died" },
                    path.display()
                );
            } else {
                println!(
                    "fuzz: {} process died after case {:?} and case {at} alone survives; the bytes are saved at {}",
                    reader.name,
                    last_ok,
                    path.display()
                );
            }
        }
        found += crashes;
        println!(
            "fuzz: {:<10} {:>5} cases, {} crash(es), {} ms",
            reader.name,
            cases,
            crashes,
            started.elapsed().as_millis()
        );
    }

    found += replay_regressions();
    // Counted apart from the crashes: a file of ours that will not open is a
    // different failure from a reader that dies, and the line that reports it
    // has to say which one happened.
    let dogfood_failed = dogfood(dogfood_dir);
    if found > 0 {
        println!("fuzz: FAILED: {found} crash(es) in {total_cases} cases over {readers_run} readers");
        println!("fuzz: the bytes are under {}", crashes_dir().display());
    }
    if dogfood_failed > 0 {
        println!("fuzz: FAILED: {dogfood_failed} of our own file(s) refused or read back differently");
    }
    if found > 0 || dogfood_failed > 0 {
        return 1;
    }
    println!(
        "fuzz: {total_cases} cases over {readers_run} readers, no crash, {} regression(s) replayed",
        regression_count()
    );
    0
}

/// Our own files, opened the way a person's file is opened.
///
/// Every file in the directory goes through the app's own dispatch, the same
/// `identify` and `convert` a person's file goes through. The report says, per
/// file, whether it opened, what it converted to, and whether the result reads
/// back as what went in: the same pixels for a picture, sound that decodes for
/// an audio file, and for a document the text it produces, converted a second
/// time and compared with itself.
///
/// A refusal here is a bug, not a corpus problem: a file in this directory is
/// one this program produced and said was fine.
fn dogfood(dir: Option<&str>) -> usize {
    let root = match dir {
        Some(d) => PathBuf::from(d),
        None => PathBuf::from(DOGFOOD_DIR),
    };
    let mut files: Vec<PathBuf> = match std::fs::read_dir(&root) {
        Ok(entries) => entries.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect(),
        Err(e) => {
            println!("fuzz: dogfood: {} cannot be read: {e}", root.display());
            return 1;
        }
    };
    files.sort();
    if files.is_empty() {
        println!(
            "fuzz: dogfood: {} is empty: no file was opened, so this step says nothing about our own files",
            root.display()
        );
        return 0;
    }
    let scratch = scratch_dir();
    let out = scratch.join("dogfood");
    if let Err(e) = std::fs::create_dir_all(&out) {
        println!("fuzz: dogfood: no scratch folder {}: {e}", out.display());
        return 1;
    }
    let mut failures = 0usize;
    let mut opened = 0usize;
    for (n, file) in files.iter().enumerate() {
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let input = file.to_string_lossy().into_owned();
        let ext = file
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let id = match fileconv::sniff::identify(&input) {
            Ok(id) => id,
            Err(e) => {
                println!("fuzz: dogfood: {name}: REFUSED before a reader saw it: {e}");
                failures += 1;
                continue;
            }
        };
        let kind = id.sniff.as_ref().map(|s| s.kind).unwrap_or("text");
        let target_ext = match kind {
            "image" => "png",
            "audio" => "wav",
            "mesh" => "obj",
            _ => "txt",
        };
        let target = out.join(format!("{n}-{name}.{target_ext}")).to_string_lossy().into_owned();
        let _ = std::fs::remove_file(&target);
        let args = fileconv::Args {
            input: input.clone(),
            target: target.clone(),
            tool_timeout: Some(Duration::from_secs(30)),
            ..Default::default()
        };
        match fileconv::convert(&args) {
            Err(refused) if refused.starts_with("not implemented") => {
                opened += 1;
                println!("fuzz: dogfood: {name}: opened as {kind}, and there is no .{target_ext} form of it to read back");
            }
            Err(refused) => {
                println!("fuzz: dogfood: {name}: REFUSED as {kind}: {refused}");
                failures += 1;
            }
            Ok(_) => {
                opened += 1;
                // Where it actually landed: the program numbers a name that is
                // already taken, so the claim is the only answer that is right.
                let wrote = fileconv::util::hold_last_claim().unwrap_or_else(|| target.clone());
                match rereads(&input, &wrote, kind, &ext, &out, n) {
                    Ok(how) => {
                        println!("fuzz: dogfood: {name}: opened as {kind}, converted to .{target_ext}, {how}")
                    }
                    Err(why) => {
                        println!("fuzz: dogfood: {name}: opened as {kind}, converted to .{target_ext}, but {why}");
                        failures += 1;
                    }
                }
                fileconv::util::release_name(&wrote);
                let _ = std::fs::remove_file(&wrote);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    println!(
        "fuzz: dogfood: {opened} of {} file(s) opened, {failures} refused or mismatched",
        files.len()
    );
    failures
}

/// Whether what we produced reads back as what went in.
fn rereads(input: &str, wrote: &str, kind: &str, ext: &str, out: &Path, n: usize) -> Result<String, String> {
    match kind {
        "image" if ext == "svg" => {
            // An svg carries no pixels of its own to compare against; that it
            // comes back as a picture with a size is what can be checked.
            let bytes = std::fs::read(wrote).map_err(|e| format!("the picture we wrote cannot be read: {e}"))?;
            let after = fileconv::imgconv::decode_bytes("png", &bytes)
                .map_err(|e| format!("the picture we wrote does not decode: {e}"))?;
            let (w, h) = after.dimensions();
            if w == 0 || h == 0 {
                return Err(format!("the picture we wrote is {w}x{h}"));
            }
            Ok(format!("re-read as a {w}x{h} picture (an svg has no pixels of its own to compare)"))
        }
        "image" => {
            let before = fileconv::imgconv::decode_bytes(ext, &std::fs::read(input).map_err(|e| e.to_string())?)
                .map_err(|e| format!("the source picture does not decode: {e}"))?;
            let after = fileconv::imgconv::decode_bytes("png", &std::fs::read(wrote).map_err(|e| e.to_string())?)
                .map_err(|e| format!("the picture we wrote does not decode: {e}"))?;
            if before.dimensions() != after.dimensions() {
                return Err(format!(
                    "the picture we wrote is {:?}, not {:?}",
                    after.dimensions(),
                    before.dimensions()
                ));
            }
            if before.to_rgba8().as_raw() != after.to_rgba8().as_raw() {
                return Err("the picture we wrote has different pixels".to_string());
            }
            Ok(format!("re-read as the same {}x{} pixels", before.dimensions().0, before.dimensions().1))
        }
        "audio" => {
            let bytes = std::fs::read(wrote).map_err(|e| format!("the sound we wrote cannot be read: {e}"))?;
            let sound = fileconv::codecs::media::audio::wav::decode(&bytes)
                .map_err(|e| format!("the sound we wrote does not decode: {e}"))?;
            let frames = sound.samples.len();
            if frames == 0 {
                return Err("the sound we wrote has no samples".to_string());
            }
            Ok(format!("re-read as {frames} sample(s) of sound"))
        }
        "mesh" => {
            let again = fileconv::sniff::identify(wrote).map_err(|e| format!("the mesh we wrote is not recognised: {e}"))?;
            let kind_again = again.sniff.as_ref().map(|s| s.kind).unwrap_or("text");
            if kind_again != "mesh" {
                return Err(format!("the mesh we wrote reads back as {kind_again}"));
            }
            Ok("re-read as a mesh".to_string())
        }
        _ => {
            let first = std::fs::read(wrote).map_err(|e| format!("the text we wrote cannot be read: {e}"))?;
            if first.is_empty() {
                return Err("the conversion wrote nothing".to_string());
            }
            // The second pass is the check: the text we produced goes through
            // the readers again, and what comes out has to be the same text.
            let second = out.join(format!("again-{n}.txt")).to_string_lossy().into_owned();
            let _ = std::fs::remove_file(&second);
            let args = fileconv::Args {
                input: wrote.to_string(),
                target: second.clone(),
                tool_timeout: Some(Duration::from_secs(30)),
                ..Default::default()
            };
            fileconv::convert(&args).map_err(|r| format!("the text we wrote is refused: {r}"))?;
            let wrote_again = fileconv::util::hold_last_claim().unwrap_or(second);
            let again = std::fs::read(&wrote_again).map_err(|e| format!("the text we wrote cannot be read back: {e}"))?;
            fileconv::util::release_name(&wrote_again);
            let _ = std::fs::remove_file(&wrote_again);
            if again != first {
                return Err(format!(
                    "the text we wrote changes when it is read again ({} bytes, then {})",
                    first.len(),
                    again.len()
                ));
            }
            Ok(format!("re-read as the same {} byte(s) of text", first.len()))
        }
    }
}

fn regression_dir() -> PathBuf {
    Path::new(ROOT).join("tests/fuzz/regressions")
}

fn regression_files() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(regression_dir()) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("bin"))
        .collect();
    files.sort();
    files
}

fn regression_count() -> usize {
    regression_files().len()
}

/// Every crash ever found, replayed. A regression that no longer replays is a
/// gate failure: the fix that closed it has been undone, and this is the only
/// thing that would say so.
fn replay_regressions() -> usize {
    let files = regression_files();
    if files.is_empty() {
        return 0;
    }
    let mut failed = 0usize;
    for file in files {
        let name = file.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        let reader = name.split("--").next().unwrap_or_default().to_string();
        if find(&reader).is_none() {
            println!("fuzz: regression {name}: no reader called {reader}");
            failed += 1;
            continue;
        }
        let args = vec!["--replay".to_string(), reader.clone(), file.to_string_lossy().into_owned()];
        match run_child(&args, STALL, Duration::from_secs(60)) {
            Some(run) if run.ok => {}
            Some(_) => {
                println!("fuzz: regression {name}: still crashes");
                failed += 1;
            }
            None => {
                println!("fuzz: regression {name}: did not finish");
                failed += 1;
            }
        }
    }
    println!("fuzz: replayed {} regression(s), {failed} failed", regression_count());
    failed
}

fn list() {
    for reader in readers() {
        println!(
            "{:<10} {:<10} {:>4} cases  {:>2} seed(s)  first: {}",
            reader.name,
            reader.family,
            reader.cases,
            reader.seeds.len(),
            reader.seeds.first().map(|s| s.name.as_str()).unwrap_or("-")
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The flags that change a sweep are read wherever they appear, so
    // `--deep --only pdf_text` and `--only pdf_text --deep` are the same run.
    let deep = args.iter().any(|a| a == "--deep");
    let dogfood_at = args.iter().position(|a| a == "--dogfood-dir");
    let dogfood_dir = match dogfood_at {
        Some(at) => match args.get(at + 1) {
            Some(dir) => Some(dir.clone()),
            None => {
                eprintln!("fuzz: --dogfood-dir needs a directory");
                std::process::exit(2);
            }
        },
        None => None,
    };
    // The mode word comes after those flags, wherever they were put.
    let rest: Vec<String> = args
        .iter()
        .enumerate()
        .filter(|(at, _)| Some(*at) != dogfood_at && Some(*at) != dogfood_at.map(|a| a + 1))
        .map(|(_, a)| a.clone())
        .collect();
    let only = rest
        .iter()
        .position(|a| a == "--only")
        .map(|at| rest.get(at + 1).cloned());
    let code = match rest.first().map(|s| s.as_str()) {
        None => gate(None, deep, dogfood_dir.as_deref()),
        Some("--deep") | Some("--only") => match only {
            None if deep => gate(None, deep, dogfood_dir.as_deref()),
            Some(Some(name)) if find(&name).is_some() => gate(Some(&name), deep, dogfood_dir.as_deref()),
            Some(Some(name)) => {
                eprintln!("fuzz: no reader called {name}; --list names them");
                2
            }
            _ => {
                eprintln!("fuzz: --only needs a reader name; --list names them");
                2
            }
        },
        Some("--dogfood") => dogfood(dogfood_dir.as_deref()) as i32,
        Some("--list") => {
            list();
            0
        }
        Some("--corpus") => corpus(),
        Some("--render") => {
            let dpi = rest.get(1).and_then(|d| d.parse().ok()).unwrap_or(300u32);
            render_corpus(dpi)
        }
        Some("--batch") => match rest.get(1).and_then(|n| find(n)) {
            Some(reader) => batch(&reader, deep),
            None => {
                eprintln!("fuzz: --batch needs a reader name");
                2
            }
        },
        Some("--case") => {
            let reader = rest.get(1).and_then(|n| find(n));
            let case = rest.get(2).and_then(|c| c.parse::<usize>().ok());
            match (reader, case) {
                (Some(reader), Some(case)) => one_case(&reader, case),
                _ => {
                    eprintln!("fuzz: --case needs a reader name and a case number");
                    2
                }
            }
        }
        Some("--replay") => {
            let reader = rest.get(1).and_then(|n| find(n));
            let file = rest.get(2).map(PathBuf::from);
            match (reader, file) {
                (Some(reader), Some(file)) => replay(&reader, &file),
                _ => {
                    eprintln!("fuzz: --replay needs a reader name and a file");
                    2
                }
            }
        }
        Some(other) => {
            eprintln!("fuzz: unknown argument {other}");
            eprintln!("fuzz: no arguments runs the gate; --deep, --only <reader>, --dogfood, --dogfood-dir <dir>, --list, --replay <reader> <file>");
            2
        }
    };
    std::process::exit(code);
}
