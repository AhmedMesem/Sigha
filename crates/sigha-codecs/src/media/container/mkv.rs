use crate::media::util::{err, MediaError, Result};

const ID_EBML_HEADER: u64 = 0x1A45DFA3;
const ID_DOC_TYPE: u64 = 0x4282;
const ID_SEGMENT: u64 = 0x18538067;
const ID_INFO: u64 = 0x1549A966;
const ID_TIMECODE_SCALE: u64 = 0x2AD7B1;
const ID_DURATION: u64 = 0x4489;
const ID_TRACKS: u64 = 0x1654AE6B;
const ID_TRACK_ENTRY: u64 = 0xAE;
const ID_TRACK_NUMBER: u64 = 0xD7;
const ID_TRACK_TYPE: u64 = 0x83;
const ID_CODEC_ID: u64 = 0x86;
const ID_CODEC_PRIVATE: u64 = 0x63A2;
const ID_DEFAULT_DURATION: u64 = 0x23E383;
const ID_AUDIO: u64 = 0xE1;
const ID_CODEC_DELAY: u64 = 0x56AA;
const ID_SAMPLING_FREQ: u64 = 0xB5;
const ID_CHANNELS: u64 = 0x9F;
const ID_BIT_DEPTH: u64 = 0x6264;
const ID_CLUSTER: u64 = 0x1F43B675;
const ID_CLUSTER_TIMECODE: u64 = 0xE7;
const ID_SIMPLE_BLOCK: u64 = 0xA3;
const ID_BLOCK_GROUP: u64 = 0xA0;
const ID_BLOCK: u64 = 0xA1;
const ID_DISCARD_PADDING: u64 = 0x75A2;

fn vint(d: &[u8], p: usize, keep_marker: bool) -> Result<(u64, usize)> {
    if p >= d.len() { return err("mkv: read past end"); }
    let b = d[p];
    if b == 0 { return err("mkv: bad vint length"); }
    let len = b.leading_zeros() as usize + 1;
    if p + len > d.len() { return err("mkv: truncated vint"); }
    let mut v: u64 = if keep_marker { b as u64 } else { (b as u64) & (0xFF >> len) };
    for i in 1..len { v = (v << 8) | d[p + i] as u64; }
    Ok((v, len))
}

#[derive(Clone, Copy, Debug)]
pub struct El { pub id: u64, pub body: usize, pub end: usize, pub unknown: bool, pub truncated: bool }

fn elements(d: &[u8], start: usize, end: usize) -> Result<Vec<El>> {
    let mut out = Vec::new();
    let mut p = start;
    while p < end {
        let (id, il) = vint(d, p, true)?;
        let (sz, sl) = vint(d, p + il, false)?;
        let body = p + il + sl;
        
        let unknown = sz == (1u64 << (7 * sl)) - 1;
        // A head of a file, which is what a sample cut is, declares the size of the
        // whole original file. Clamp to what is here instead of refusing the file:
        // the elements that are complete still decode, and the cut shows up where it
        // is, as a read past the end of the last block.
        let declared = if unknown { end } else { body.saturating_add(sz as usize) };
        if declared < body { return err(format!("mkv: element {id:#x} at {p} overruns its parent")); }
        let e = declared.min(end);
        out.push(El { id, body, end: e, unknown, truncated: declared > end });
        if unknown { break; }
        p = e;
    }
    Ok(out)
}

fn uint(d: &[u8], e: &El) -> u64 {
    let mut v = 0u64;
    for &b in &d[e.body..e.end] { v = (v << 8) | b as u64; }
    v
}
/// A signed integer element, sign-extended from its own length.
///
/// DiscardPadding is the one signed integer this reader takes: a positive value
/// is padding at the end of the block, a negative one at the start, and reading
/// it unsigned would turn a stated trim of -1 ns into a trim of 2^64-1.
fn sint(d: &[u8], e: &El) -> Result<i64> {
    let n = e.end - e.body;
    if n == 0 || n > 8 {
        return err(format!(
            "mkv: a signed integer at {} is {n} byte(s) long, and one to eight bytes hold a \
             signed 64-bit value",
            e.body));
    }
    let mut v = if d[e.body] & 0x80 != 0 { -1i64 } else { 0i64 };
    for &b in &d[e.body..e.end] { v = (v << 8) | b as i64; }
    Ok(v)
}

/// A float element, refused rather than defaulted when it is not a float.
///
/// Three numbers in a Matroska file arrive this way - the segment duration and a
/// track's sampling frequency - and every one of them decides how much sound or
/// picture a file is said to hold. Returning 0.0 for a length this reader does
/// not recognise turned a malformed element into a quiet wrong answer, and an
/// element whose declared end sits behind its own body underflowed the length
/// outright and panicked. Both are refusals: the element is named, and so is the
/// offset, because a file that says its duration ends before it starts is not a
/// file to be read approximately.
fn f64_of(d: &[u8], e: &El) -> Result<f64> {
    if e.end < e.body {
        return err(format!(
            "mkv: the float element {:#x} at {} declares its end at {} which is behind its body at {}; \
             its value cannot be read and this file is not readable",
            e.id, e.body, e.end, e.body));
    }
    match e.end - e.body {
        4 => { let mut b = [0u8; 4]; b.copy_from_slice(&d[e.body..e.end]); Ok(f32::from_be_bytes(b) as f64) }
        8 => { let mut b = [0u8; 8]; b.copy_from_slice(&d[e.body..e.end]); Ok(f64::from_be_bytes(b)) }
        n => err(format!(
            "mkv: the float element {:#x} at {} is {n} bytes, and a float element is 4 or 8; \
             this reader will not guess a value for it",
            e.id, e.body)),
    }
}

#[derive(Clone, Debug)]
pub struct Track {
    pub number: u64,
    pub track_type: u64,
    pub codec_id: String,
    pub sample_rate: f64,
    pub channels: u16,
    pub bits: u16,
    pub default_duration_ns: u64,
    
    pub codec_private: Vec<u8>,
    
    pub packets: Vec<(u64, u32)>,
    
    pub codec_delay_ns: u64,
    
    pub block_times_ns: Vec<i64>,
    
    pub block_key: Vec<Option<bool>>,
    
    pub block_laced: Vec<bool>,

    /// Per block, the DiscardPadding the file states for it, in nanoseconds,
    /// signed the way the element is: positive means the end of that block is
    /// padding to be dropped, negative means the start. Zero when the block
    /// states none, which is every block but the last in a normal file.
    pub discard_pad_ns: Vec<i64>,
}

impl Track {
    pub fn is_audio(&self) -> bool { self.track_type == 2 }

    pub fn key_mark(&self, i: usize) -> &'static str {
        match self.block_key.get(i) {
            Some(Some(true)) => "1",
            Some(Some(false)) => "0",
            _ => "?",
        }
    }

    pub fn frame_times(&self) -> Result<Vec<(i64, Option<bool>)>> {
        if let Some(i) = self.block_laced.iter().position(|l| *l) {
            return err(format!(
                "mkv: frame {} is inside a laced block, which stores one time for several frames; \
                 this reader does not split lacing yet, so the frame times would be invented",
                i + 1));
        }
        Ok(self.block_times_ns.iter().copied().zip(self.block_key.iter().copied()).collect())
    }
}

fn laced(d: &[u8], p: usize, end: usize, flags: u8, truncated: bool) -> Result<Vec<(usize, usize)>> {
    let lacing = (flags >> 1) & 0x03;
    if lacing == 0 { return Ok(vec![(p, end - p)]); }
    
    if p >= end { return err("mkv: empty laced block"); }
    let n = d[p] as usize + 1;
    let mut q = p + 1;
    let mut sizes: Vec<usize> = Vec::with_capacity(n);
    match lacing {
        1 => { 
            for _ in 0..n - 1 {
                let mut s = 0usize;
                loop {
                    if q >= end { return err("mkv: truncated xiph lacing"); }
                    let b = d[q]; q += 1; s += b as usize;
                    if b != 255 { break; }
                }
                sizes.push(s);
            }
        }
        2 => { 
            let rest = end - q;
            if !rest.is_multiple_of(n) { return err("mkv: fixed lacing does not divide evenly"); }
            sizes.resize(n - 1, rest / n);
        }
        _ => { 
            let (first, fl) = vint(d, q, false)?;
            q += fl;
            sizes.push(first as usize);
            for _i in 1..n - 1 {
                let (raw, l) = vint(d, q, false)?;
                q += l;
                let bias = (1u64 << (7 * l - 1)) - 1;
                let delta = raw as i64 - bias as i64;
                let prev = *sizes.last().unwrap() as i64;
                let s = prev + delta;
                if s < 0 { return err("mkv: negative ebml lacing size"); }
                sizes.push(s as usize);
            }
        }
    }
    let used: usize = sizes.iter().sum();
    if q + used > end {
        if !truncated { return err("mkv: laced frames overrun the block"); }
        // The block runs past the end of a file that was cut short. Keep the frames
        // that are wholly here and drop the rest, so the cut costs the tail and not
        // the file.
        let room = end.saturating_sub(q);
        let mut kept = Vec::new();
        let mut acc = 0usize;
        for s in &sizes {
            if acc + s > room { break; }
            kept.push(*s);
            acc += s;
        }
        sizes = kept;
    }
    let mut out = Vec::with_capacity(n);
    let mut o = q;
    for s in sizes { out.push((o, s)); o += s; }
    out.push((o, end - o)); 
    Ok(out)
}

fn parse_track_entry(d: &[u8], e: &El) -> Result<Track> {
    let (mut number, mut track_type, mut codec_id) = (0u64, 0u64, String::new());
    let (mut sr, mut ch, mut bits, mut ddur) = (0f64, 0u16, 0u16, 0u64);
    let mut cp: Vec<u8> = Vec::new();
    let mut delay = 0u64;
    for c in elements(d, e.body, e.end)? {
        match c.id {
            ID_TRACK_NUMBER => number = uint(d, &c),
            ID_TRACK_TYPE => track_type = uint(d, &c),
            ID_CODEC_ID => codec_id = String::from_utf8_lossy(&d[c.body..c.end]).trim_end_matches('\0').to_string(),
            ID_DEFAULT_DURATION => ddur = uint(d, &c),
            ID_CODEC_PRIVATE => cp = d[c.body..c.end].to_vec(),
            ID_CODEC_DELAY => delay = uint(d, &c),
            ID_AUDIO => {
                for a in elements(d, c.body, c.end)? {
                    match a.id {
                        ID_SAMPLING_FREQ => sr = f64_of(d, &a)?,
                        ID_CHANNELS => ch = uint(d, &a) as u16,
                        ID_BIT_DEPTH => bits = uint(d, &a) as u16,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    Ok(Track { number, track_type, codec_id, sample_rate: sr, channels: ch, bits, default_duration_ns: ddur, codec_private: cp, packets: Vec::new(), codec_delay_ns: delay, block_times_ns: Vec::new(), block_key: Vec::new(), block_laced: Vec::new(), discard_pad_ns: Vec::new() })
}

pub fn tracks(d: &[u8]) -> Result<(Vec<Track>, f64)> {
    let top = elements(d, 0, d.len())?;
    
    if let Some(h) = top.iter().find(|e| e.id == ID_EBML_HEADER) {
        let doctype = elements(d, h.body, h.end)?
            .into_iter()
            .find(|c| c.id == ID_DOC_TYPE)
            .map(|c| String::from_utf8_lossy(&d[c.body..c.end]).trim_end_matches('\0').to_string());
        if let Some(dt) = doctype
            && dt != "matroska" && dt != "webm" {
                return err(format!(
                    "mkv: this EBML file declares DocType \"{dt}\", which is neither matroska \
                     nor webm, so the elements inside it are not the ones this reader knows"));
            }
    }
    let seg = top.iter().find(|e| e.id == ID_SEGMENT).ok_or_else(|| MediaError("mkv: no Segment".into()))?;
    let kids = elements(d, seg.body, seg.end)?;
    let mut out: Vec<Track> = Vec::new();
    let mut scale = 1_000_000u64;
    let mut duration = 0f64;
    for e in &kids {
        if e.id == ID_INFO {
            for c in elements(d, e.body, e.end)? {
                if c.id == ID_TIMECODE_SCALE { scale = uint(d, &c).max(1); }
                if c.id == ID_DURATION { duration = f64_of(d, &c)?; }
            }
        } else if e.id == ID_TRACKS {
            for c in elements(d, e.body, e.end)? {
                if c.id == ID_TRACK_ENTRY { out.push(parse_track_entry(d, &c)?); }
            }
        }
    }
    
    let mut queue: std::collections::VecDeque<El> =
        kids.iter().filter(|e| e.id == ID_CLUSTER).copied().collect();
    while let Some(cl) = queue.pop_front() {
        let all = elements(d, cl.body, cl.end)?;
        let stop = all.iter().position(|c| c.id == ID_CLUSTER).unwrap_or(all.len());
        if let Some(next) = all.get(stop).copied() { queue.push_front(next); }
        let kids2 = &all[..stop];
        
        let mut cluster_tc: i64 = 0;
        for c in kids2 {
            if c.id == ID_CLUSTER_TIMECODE {
                let v = uint(d, c);
                cluster_tc = i64::try_from(v).map_err(|_| {
                    MediaError(format!(
                        "mkv: the cluster at {} states timestamp {v}, which does not fit in a \
                         signed nanosecond count; this file's times cannot be placed",
                        cl.body))
                })?;
            }
        }
        for c in kids2 {
            let block = match c.id {
                ID_SIMPLE_BLOCK => Some((*c, true)),
                ID_BLOCK_GROUP => None,
                _ => continue,
            };
            let mut pad_ns: i64 = 0;
            let (blk, simple) = match block {
                Some(x) => x,
                None => {
                    let g = elements(d, c.body, c.end)?;
                    // A BlockGroup carries the end of the sound: DiscardPadding
                    // says how many nanoseconds of this block are padding, so a
                    // reader that decodes every block can still end where the
                    // sound ends instead of carrying the encoder's tail.
                    if let Some(dp) = g.iter().find(|x| x.id == ID_DISCARD_PADDING) {
                        pad_ns = sint(d, dp)?;
                    }
                    match g.into_iter().find(|x| x.id == ID_BLOCK) { Some(b) => (b, false), None => continue }
                }
            };
            let (tn, tl) = vint(d, blk.body, false)?;
            let p = blk.body + tl;
            
            if p + 3 > blk.end {
                return err(format!(
                    "mkv: the block at {} is {} byte(s) long, too short for a track number, a \
                     timecode and flags ({} needed), so its frame cannot be placed",
                    blk.body, blk.end - blk.body, tl + 3));
            }
            let rel = i16::from_be_bytes([d[p], d[p + 1]]);
            let flags = d[p + 2];
            let key = if simple { Some((flags & 0x80) != 0) } else { None };
            // Both numbers here are declared by the file: the cluster's timestamp
            // and the scale from Info. A product that overflows a nanosecond count
            // is refused, not saturated - a saturated timestamp would place the
            // block at a plausible wrong time and nothing downstream could tell.
            let tc = cluster_tc.checked_add(rel as i64).ok_or_else(|| {
                MediaError(format!(
                    "mkv: the block at {} sits {} ms after a cluster timestamp of {cluster_tc}, \
                     and the sum overflows a nanosecond count",
                    blk.body, rel))
            })?;
            let time_ns = tc.checked_mul(scale as i64).ok_or_else(|| {
                MediaError(format!(
                    "mkv: the timestamp {tc} times the timecode scale {scale} overflows a \
                     nanosecond count (block at {}, cluster at {})",
                    blk.body, cl.body))
            })?;
            let frames = laced(d, p + 3, blk.end, flags, blk.truncated)?;
            let laced_block = frames.len() > 1;
            
            let Some(t) = out.iter_mut().find(|t| t.number == tn) else {
                return err(format!(
                    "mkv: a block at {} names track {tn}, which this file's Tracks element does \
                     not declare; its frames would be dropped without a word",
                    blk.body));
            };
            for (o, s) in frames {
                t.packets.push((o as u64, s as u32));
                t.block_times_ns.push(time_ns);
                t.block_key.push(key);
                t.discard_pad_ns.push(pad_ns);
                t.block_laced.push(laced_block);
            }
        }
    }
    
    let seconds = duration * scale as f64 / 1e9;
    Ok((out, seconds))
}

pub fn audio_tracks(d: &[u8]) -> Result<Vec<Track>> {
    let (ts, _) = tracks(d)?;
    Ok(ts.into_iter().filter(|t| t.is_audio()).collect())
}

pub fn extract(d: &[u8], t: &Track) -> Result<Vec<u8>> {
    // The frames are slices of this file, so their sizes cannot add up to more
    // than it holds. The sum sizes the Vec, so it is said here rather than
    // discovered by the loop that fills it.
    let total: u64 = t.packets.iter().map(|p| u64::from(p.1)).sum();
    if total > d.len() as u64 {
        return err(format!(
            "mkv: the block table asks for {total} bytes of frames, more than the file's {}",
            d.len()
        ));
    }
    let mut out = Vec::with_capacity(total as usize);
    for &(off, sz) in &t.packets {
        let a = off as usize;
        let b = a + sz as usize;
        if b > d.len() { return err(format!("mkv: frame at {a}+{sz} runs past the end of the file")); }
        out.extend_from_slice(&d[a..b]);
    }
    Ok(out)
}

pub fn is_mkv(d: &[u8]) -> bool {
    d.len() >= 4 && d[0] == 0x1A && d[1] == 0x45 && d[2] == 0xDF && d[3] == 0xA3
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regression(name: &str) -> Vec<u8> {
        let p = format!("{}/../../tests/fuzz/regressions/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(&p).unwrap_or_else(|e| panic!("the regression file {name} is in the tree: {e}"))
    }

    fn refusal(d: &[u8]) -> String {
        match tracks(d) {
            Ok((ts, secs)) => panic!("this file is read as {} track(s) and {secs} s; it has to be refused", ts.len()),
            Err(e) => e.0,
        }
    }

    /// A Duration element whose declared end sits behind its own body. This used
    /// to panic on the subtraction; a crash on a file a person has is a defect,
    /// and the refusal has to say which element and where.
    #[test]
    fn refuses_a_float_element_that_ends_behind_its_body() {
        let m = refusal(&regression("container--923.bin"));
        assert!(m.contains("float element 0x4489 at 285"), "{m}");
        assert!(m.contains("declares its end at 283"), "{m}");
        assert!(m.contains("behind its body at 285"), "{m}");
    }

    /// A cluster timestamp times the timecode scale that overflows a nanosecond
    /// count. Two of the three crashing inputs land here, so both are checked:
    /// one is enough to prove the fix, and two are enough to notice if a later
    /// change makes the refusal path reachable from only one shape.
    #[test]
    fn refuses_a_timestamp_that_overflows_a_nanosecond_count() {
        for name in ["container--1679.bin", "container--2915.bin"] {
            let m = refusal(&regression(name));
            assert!(m.contains("overflows a nanosecond count"), "{name}: {m}");
            assert!(m.contains("timecode scale"), "{name}: {m}");
            assert!(m.contains("cluster at"), "{name}: {m}");
        }
    }

    /// The quiet half of the same defect: a float element of a length this
    /// reader does not know used to answer 0.0, so a Duration of five bytes
    /// became a file of zero seconds rather than an error. Nothing downstream
    /// could see it. Five bytes is refused by name now.
    #[test]
    fn refuses_a_float_element_of_a_length_it_does_not_know() {
        let d = [0u8; 16];
        let e = El { id: ID_DURATION, body: 0, end: 5, unknown: false, truncated: false };
        let m = match f64_of(&d, &e) {
            Ok(v) => panic!("a five-byte Duration was read as {v}; it has to be refused"),
            Err(e) => e.0,
        };
        assert!(m.contains("is 5 bytes"), "{m}");
        assert!(m.contains("a float element is 4 or 8"), "{m}");
    }

    /// And the other direction, which a refusal test cannot give: a real file
    /// with a four-byte Duration still reads its value, so the new length check
    /// has not started refusing files that are fine.
    #[test]
    fn reads_a_four_byte_duration_on_a_real_file() {
        let p = format!("{}/../../fixtures/audio/mkv_mp2.mkv", env!("CARGO_MANIFEST_DIR"));
        let d = std::fs::read(&p).expect("the fixture is in the tree");
        let (ts, secs) = tracks(&d).expect("a well-formed mkv still reads");
        assert_eq!(ts.len(), 2, "a video track and a sound track");
        assert!((secs - 2.021).abs() < 0.001, "the file states 2.021 s, read {secs}");
        let audio = ts.iter().find(|t| t.is_audio()).expect("the fixture has sound");
        assert_eq!(audio.sample_rate, 44_100.0, "and a four-byte float sampling frequency reads");
    }

    /// DiscardPadding is stated on the last block of a Matroska file and it is
    /// the only place the end of the sound is written down. This reader skipped
    /// the element entirely, so a decode carried the encoder's tail. The fixture
    /// states 12,879,819 ns, which is 568 samples at 44.1 kHz.
    #[test]
    fn reads_the_discard_padding_a_file_states() {
        let p = format!("{}/../../fixtures/audio/chirp_vorbis.mkv", env!("CARGO_MANIFEST_DIR"));
        let d = std::fs::read(&p).expect("the fixture is in the tree");
        let audio = audio_tracks(&d).expect("the fixture reads")
            .into_iter().next().expect("it has a sound track");
        assert_eq!(audio.discard_pad_ns.len(), audio.packets.len(),
            "every block carries its own padding, stated or zero");
        let stated: i64 = audio.discard_pad_ns.iter().filter(|n| **n > 0).sum();
        assert_eq!(stated, 12_879_819, "the padding the last block states, in nanoseconds");
        assert_eq!(audio.discard_pad_ns.iter().filter(|n| **n > 0).count(), 1,
            "one block states padding; a second would mean the reader is reading the wrong element");
        assert_eq!((stated as f64 * 44_100.0 / 1e9).round() as u64, 568,
            "which is 568 samples of the encoder's tail at this rate");
    }

    /// Padding stated on more than one block, which is what a joined stream
    /// produces: the reader has to keep every stated value, because a route that
    /// took only the last block's would end the sound late by the others.
    #[test]
    fn reads_padding_stated_on_more_than_one_block() {
        let p = format!("{}/../../fixtures/audio/chirp_vorbis_concat.mkv", env!("CARGO_MANIFEST_DIR"));
        let d = std::fs::read(&p).expect("the fixture is in the tree");
        let audio = audio_tracks(&d).expect("the fixture reads")
            .into_iter().next().expect("it has a sound track");
        let stated: Vec<i64> = audio.discard_pad_ns.iter().copied().filter(|n| *n > 0).collect();
        assert_eq!(stated, vec![1_904_762, 22_585_034], "both stated trims, in block order");
        assert_eq!(stated.iter().sum::<i64>(), 24_489_796, "and their sum, which is what a decode drops");
        assert_eq!((stated.iter().sum::<i64>() as f64 * 44_100.0 / 1e9).round() as u64, 1_080,
            "84 samples on the first, 996 on the second, 1,080 together");
    }

    /// The element is a signed integer: a negative value means padding at the
    /// start of the block, and reading it unsigned would turn -1 ns into a trim
    /// of about 584 years.
    #[test]
    fn a_signed_element_keeps_its_sign() {
        let d = [0x00, 0xFF, 0x80, 0x00, 0x00, 0x00];
        let one = El { id: ID_DISCARD_PADDING, body: 1, end: 2, unknown: false, truncated: false };
        assert_eq!(sint(&d, &one).unwrap(), -1, "one byte of 0xFF is -1");
        let four = El { id: ID_DISCARD_PADDING, body: 2, end: 6, unknown: false, truncated: false };
        assert_eq!(sint(&d, &four).unwrap(), i32::MIN as i64, "four bytes of 0x80000000 is i32::MIN");
        let zero = El { id: ID_DISCARD_PADDING, body: 0, end: 0, unknown: false, truncated: false };
        assert!(sint(&d, &zero).is_err(), "an empty signed integer is refused, not read as zero");
    }
}

