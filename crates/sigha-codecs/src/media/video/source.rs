use super::color;
use super::h264::avcc;
use super::h264::nal;
use super::h264::p_slice::{LoopFilter, Session};
use super::h264::sps;
use super::mpeg4_decode::Frame;
use super::sequence::VideoSource;
use crate::media::container::{avi, flv, mkv, mp4, mpegts};
use crate::media::util::{container_notes, MediaError, TrackNote};

pub use super::sequence::OpenError;

// There are two ceilings, because there are two numbers a file can make absurd:
// how large one picture is, and how much this build holds at once. A single
// ceiling on the decoded stream cannot tell them apart, and when it is the only
// one, a length the stream happens to have decides whether one picture is
// allowed to be enormous.
pub const MAX_DECODED_BYTES: usize = 512 << 20;

// One picture. 64 MiB holds 8K (7680x4320 is 49.7 MiB) and refuses the sizes
// only a header can mean: the largest width and height 13 bits carry, 8191 each,
// is 96 MiB a picture, and 94 bytes of header asked for it before this check
// existed.
pub const MAX_PICTURE_BYTES: usize = 64 << 20;

// yuv420p is one luma sample per pixel and one chroma sample per 2x2 cell, and
// an odd side still occupies a whole cell: a picture is
// w*h + 2*ceil(w/2)*ceil(h/2) bytes. The form this used, (3*w*h)/2 with integer
// division, equals that only when both sides are even. At 3x3 it says 13 bytes
// where the picture is 17, and at 641x481 it is 562 bytes a picture short, which
// admits 1160 pictures that are over the ceiling.
pub fn picture_bytes(width: usize, height: usize) -> usize {
    let luma = width.saturating_mul(height);
    let chroma = width
        .div_ceil(2)
        .saturating_mul(height.div_ceil(2))
        .saturating_mul(2);
    luma.saturating_add(chroma)
}

// The one-picture ceiling, asked from the two dimensions in the header and
// before the picture is allocated. Every decoder in this file builds a picture
// out of those two numbers, so this is the check that has to come first: a
// refusal written after the allocation cannot protect the allocation, and on a
// machine that cannot hold it the process dies before printing anything.
pub fn picture_guard(width: usize, height: usize) -> Result<(), String> {
    let needed = picture_bytes(width, height);
    if needed > MAX_PICTURE_BYTES {
        return Err(format!(
            "video: one picture of {width}x{height} needs {needed} bytes ({}), and the most this \
             build allocates for one picture is {MAX_PICTURE_BYTES} bytes ({})",
            mib(needed),
            mib(MAX_PICTURE_BYTES)
        ));
    }
    Ok(())
}

// The ceiling as arithmetic on a count and two dimensions, so it can be asked
// before anything is decoded: the count comes from the call site and the
// dimensions from the sequence parameter set. The count is the window, not the
// file's length - WINDOW_PICTURES pictures the consumer holds plus the decoder's
// references - because `H264Track::decode_one` drops the oldest picture once the
// window is full. This comment used to say the window was the whole stream
// "because that route decodes every picture at open and keeps it", which that
// function contradicts: 32 pictures of 1080p peak at what 8 cost, because three
// are held and the rest are handed over and dropped.
pub fn decoded_size_guard(pictures: usize, width: usize, height: usize) -> Result<(), String> {
    // The allocation, not the visible samples: a picture is held at whole
    // macroblocks, so 641x481 costs 488,064 bytes and not 463,043. Counting the
    // samples let 1,159 pictures through a ceiling that only holds 1,100, and the
    // 59 extra were 27.5 MB over the budget the ceiling promises.
    let needed = pictures.saturating_mul(super::h264::frame::allocation_bytes(width, height));
    if needed > MAX_DECODED_BYTES {
        return Err(format!(
            "h264: this build holds a whole decoded stream in memory, and {pictures} pictures of \
             {width}x{height} need {needed} bytes ({}); the limit is {MAX_DECODED_BYTES} bytes ({})",
            mib(needed),
            mib(MAX_DECODED_BYTES)
        ));
    }
    Ok(())
}

// A `Source` is opened once and moved to its reader, never held in a collection, so the size
// difference between the two variants is never paid; boxing the larger one would change the
// public type every match site names for no allocation it saves.
#[allow(clippy::large_enum_variant)]
pub enum Source {
    Mpeg4(VideoSource),
    H264(H264Track),
}

impl Source {
    
    pub fn open(path: &str) -> Result<Source, OpenError> {
        let data = std::fs::read(path).map_err(|e| OpenError::Broken(format!("{path}: {e}")))?;
        if mp4::is_mp4(&data)
            && let Some(fourcc) = avc_fourcc(&data)?
        {
            return Ok(Source::H264(H264Track::from_mp4(data, fourcc)?));
        }
        if mpegts::detect(&data).is_some() {
            return H264Track::from_ts(data).map(Source::H264);
        }
        if mkv::is_mkv(&data) {
            // A Matroska file can carry a track the Part 2 reader reads, and
            // routing every Matroska file to the H.264 reader refused those by
            // name while the other reader could read them. Only an H.264 track
            // comes here; anything else falls through to the Part 2 reader,
            // which names what it cannot read.
            if mkv_track_is_avc(&data)? {
                return H264Track::from_mkv(data).map(Source::H264);
            }
        }
        if is_avi(&data) {
            return Self::from_avi(data);
        }
        // An FLV keeps its H.264 as length-prefixed access units with the
        // parameter sets in a tag of their own, ahead of the first picture, so
        // nothing can be decoded until the tags are walked. The Part 2 reader
        // below reads MP4 and Matroska and answered every FLV with "not an MP4
        // or MKV container, so there is no video track to read", which named
        // the wrong thing: the file has a video track and this build had not
        // looked at it.
        if flv::detect(&data) {
            return Self::from_flv(data);
        }
        if is_annex_b(&data) {
            return H264Track::from_annex_b(data, Vec::new(), "h264".to_string(), 0.0, 0, 0, Vec::new())
                .map(Source::H264);
        }
        
        match VideoSource::open(path) {
            Ok(s) => Ok(Source::Mpeg4(s)),
            // That reader puts the path into its own messages and the caller
            // that shows them puts it in again, so a file that is neither an
            // MP4 nor an MKV was reported as "path: path: not an MP4 or MKV
            // container". The path is dropped here and added once, by the
            // caller, which is the only one that knows what to show.
            Err(OpenError::Broken(m)) => {
                let m = match m.strip_prefix(format!("{path}: ").as_str()) {
                    Some(rest) => rest.to_string(),
                    None => m,
                };
                Err(OpenError::Broken(m))
            }
            Err(e) => Err(e),
        }
    }

    fn from_avi(data: Vec<u8>) -> Result<Source, OpenError> {
        let label = {
            let demux = avi::read(&data).map_err(|e| OpenError::Broken(e.to_string()))?;
            demux
                .streams
                .iter()
                .find(|s| s.kind == avi::Kind::Video)
                .map(|s| s.label)
                .ok_or_else(|| OpenError::Broken("avi: this file carries no video stream".into()))?
        };
        match label {
            "h264" => {
                let demux = avi::read(&data).map_err(|e| OpenError::Broken(e.to_string()))?;
                let index = demux
                    .streams
                    .iter()
                    .position(|s| s.kind == avi::Kind::Video)
                    .expect("checked above");
                let packets: Vec<&avi::Packet> =
                    demux.packets.iter().filter(|p| p.stream == index).collect();
                if packets.is_empty() {
                    return Err(OpenError::Broken("avi: the video stream carries no frames".into()));
                }
                let fps = if demux.frame_micros > 0 { 1e6 / demux.frame_micros as f64 } else { 0.0 };
                let times: Vec<f64> = (0..packets.len())
                    .map(|i| if fps > 0.0 { i as f64 / fps } else { 0.0 })
                    .collect();
                let seconds = times.last().copied().unwrap_or(0.0);
                let mut bytes: Vec<u8> = Vec::new();
                for p in &packets {
                    append_h264_chunk(&mut bytes, &p.data);
                }
                H264Track::from_annex_b(
                    bytes,
                    times,
                    "h264".to_string(),
                    seconds,
                    packets.len(),
                    packets.len(),
                    container_notes(demux.skipped.len(), 0),
                )
                    .map(Source::H264)
            }
            "mpeg4" => VideoSource::from_avi(data).map(Source::Mpeg4),
            other => Err(OpenError::NotOurs(format!(
                "avi: the video stream here is {other}, and this build decodes H.264 and MPEG-4 \
                 Part 2 video from an AVI"
            ))),
        }
    }

    fn from_flv(data: Vec<u8>) -> Result<Source, OpenError> {
        let demux = flv::read(&data).map_err(|e| OpenError::Broken(e.to_string()))?;
        let Some(index) = demux.streams.iter().position(|s| s.kind == flv::Kind::Video) else {
            return Err(OpenError::Broken(
                "flv: this file carries no video stream, so there is no picture to read".into(),
            ));
        };
        let v = &demux.streams[index];
        if v.codec_id != 7 {
            return Err(OpenError::NotOurs(format!(
                "flv: the video here is {}, and this build decodes H.264 video from an FLV",
                v.label
            )));
        }
        if v.config.is_empty() {
            return Err(OpenError::Broken(
                "flv: the video carries no AVC sequence header, so its parameter sets are not in \
                 the file and nothing can be decoded from it"
                    .into(),
            ));
        }
        let cfg = avcc::parse(&v.config).map_err(|e| OpenError::Broken(e.to_string()))?;
        let mut stream: Vec<u8> = Vec::new();
        for set in &cfg.sps {
            stream.extend_from_slice(&[0, 0, 1]);
            stream.extend_from_slice(set);
        }
        for set in &cfg.pps {
            stream.extend_from_slice(&[0, 0, 1]);
            stream.extend_from_slice(set);
        }
        let mut times: Vec<f64> = Vec::new();
        for p in demux.packets.iter().filter(|p| p.stream == index) {
            let units = nal::split_avcc(&p.data, cfg.length_size)
                .map_err(|e| OpenError::Broken(e.to_string()))?;
            for n in units {
                stream.extend_from_slice(&[0, 0, 1, (n.nal_ref_idc << 5) | n.kind]);
                stream.extend_from_slice(n.payload);
            }
            // A tag states when its picture is decoded and, in a field of its
            // own, how far it is shown from that moment; the reader wants the
            // moment the picture is shown.
            times.push((f64::from(p.ms) + f64::from(p.composition_ms)) / 1000.0);
        }
        if times.is_empty() {
            return Err(OpenError::Broken("flv: the video stream carries no pictures".into()));
        }
        // The metadata tag states the duration when the file has one, and the
        // last picture's own time is what is left when it does not.
        let seconds = match demux.meta.duration {
            Some(d) if d > 0.0 => d,
            _ => times.last().copied().unwrap_or(0.0),
        };
        // No picture count is passed: a tag is a chunk and a chunk is not
        // always one whole access unit, the same reason the AVI reader above
        // passes none, so the decoder's own sequence error is what catches a
        // truncated stream.
        H264Track::from_annex_b(
            stream,
            times,
            "h264 (flv)".to_string(),
            seconds,
            0,
            0,
            container_notes(demux.skipped, demux.trailing),
        )
        .map(Source::H264)
    }

    pub fn width(&self) -> usize {
        match self {
            Source::Mpeg4(s) => s.width(),
            Source::H264(s) => s.width,
        }
    }

    pub fn height(&self) -> usize {
        match self {
            Source::Mpeg4(s) => s.height(),
            Source::H264(s) => s.height,
        }
    }

    /// What the container said that the route should pass on to the user.
    pub fn notes(&self) -> &[TrackNote] {
        match self {
            Source::Mpeg4(s) => s.notes(),
            Source::H264(s) => &s.notes,
        }
    }

    pub fn frame_count(&self) -> usize {
        match self {
            Source::Mpeg4(s) => s.frame_count(),
            Source::H264(s) => s.picture_count(),
        }
    }

    pub fn times(&self) -> Vec<f64> {
        match self {
            Source::Mpeg4(s) => s.times(),
            Source::H264(s) => s.times.clone(),
        }
    }

    pub fn seconds(&self) -> f64 {
        match self {
            Source::Mpeg4(s) => s.seconds,
            Source::H264(s) => s.seconds,
        }
    }

    pub fn codec(&self) -> &str {
        match self {
            Source::Mpeg4(s) => &s.codec,
            Source::H264(s) => &s.codec,
        }
    }

    pub fn next_frame(&mut self) -> Result<Option<(f64, &Frame)>, MediaError> {
        match self {
            Source::Mpeg4(s) => s.next_frame(),
            Source::H264(s) => {
                // Decode only what is being asked for. A file of any length costs
                // the window it is walked through, not its own length.
                while s.pos >= s.window_from + s.window.len() {
                    if !s.decode_one().map_err(MediaError)? {
                        return Ok(None);
                    }
                }
                let i = s.pos - s.window_from;
                s.pos += 1;
                let t = s.times.get(s.pos - 1).copied().unwrap_or(0.0);
                Ok(Some((t, &s.window[i])))
            }
        }
    }

    pub fn color_choice(&self) -> color::Choice {
        match self {
            Source::Mpeg4(_) => color::choose(None, None, self.height()),
            Source::H264(s) => color::choose(s.matrix, s.declared_range, s.height),
        }
    }
}

// Two decimals, and the byte count beside it, because a rounded figure cannot
// say which side of the ceiling it is on: 641x481 needs 512.00 MiB and the
// ceiling is 512.00 MiB, and a message that prints "need 512 MiB; the limit is
// 512 MiB" tells the reader nothing about why it was refused.
/// How many slice units the stream carries: an upper bound on its pictures,
/// since one picture can be split across several slices. Used only where the
/// container states no count, so a caller sizing a table by it is never short,
/// and replaced by the decoder's own count when the stream ends.
fn slice_count(stream: &[u8]) -> usize {
    nal::split_annex_b(stream)
        .iter()
        .filter(|n| matches!(n.kind, 1 | 5))
        .count()
}

fn mib(bytes: usize) -> String {
    format!("{:.2} MiB", bytes as f64 / (1024.0 * 1024.0))
}

fn avc_fourcc(data: &[u8]) -> Result<Option<String>, OpenError> {
    let tracks = mp4::tracks(data).map_err(|e| OpenError::Broken(e.to_string()))?;
    let track = match tracks.iter().find(|t| &t.handler == b"vide") {
        Some(t) => t,
        
        None => return Ok(None),
    };
    let fourcc = String::from_utf8_lossy(&track.codec).to_string();
    Ok(match &track.codec {
        b"avc1" | b"avc3" => Some(fourcc),
        _ => None,
    })
}

/// How many decoded pictures the consumer holds at once. `next_frame` only
/// moves forward and hands back a reference to the picture it just returned, so
/// the picture being shown and the one after it are the whole working set. The
/// pictures a later one predicts from are the decoder's own buffer, bounded by
/// the sequence parameter set and counted apart from this number.
const WINDOW_PICTURES: usize = 2;

pub struct H264Track {
    /// The decoder, holding the stream and the state between pictures. Taken
    /// when the stream ends or a decode fails, so a failure is reported the same
    /// way twice instead of answering "no pictures" to a file that has them.
    session: Option<Session>,
    /// The decoded pictures the consumer has not finished with, oldest first.
    window: Vec<Frame>,
    /// The picture index the front of the window holds.
    window_from: usize,
    /// The next picture to hand out.
    pos: usize,
    /// How many pictures the decoder has produced.
    decoded: usize,
    /// Why the decode failed, kept so a second call to next_frame reports the
    /// same thing instead of answering "no pictures" to a file that has them.
    decode_failure: Option<String>,
    /// The count the caller stated and had enforced. Zero when it stated none.
    expected: usize,
    /// How many pictures the file has. A container states it in its sample
    /// table; a stream assembled from chunks does not, and then the slice count
    /// stands in until the decoder has walked the stream and replaced it with
    /// the number it actually produced.
    hint: usize,
    times: Vec<f64>,
    width: usize,
    height: usize,
    pub codec: String,
    pub seconds: f64,
    matrix: Option<color::Matrix>,
    declared_range: Option<color::Range>,
    pub notes: Vec<TrackNote>,
}

impl H264Track {
    fn from_mp4(data: Vec<u8>, fourcc: String) -> Result<H264Track, OpenError> {
        let tracks = mp4::tracks(&data).map_err(|e| OpenError::Broken(e.to_string()))?;
        let track = tracks
            .iter()
            .find(|t| &t.handler == b"vide")
            .ok_or_else(|| OpenError::Broken("mp4: no video track in this file".into()))?;

        let blob = avcc::find_avcc(&data).ok_or_else(|| {
            OpenError::Broken(format!(
                "mp4: the {fourcc} track has no avcC record, so its parameter sets are not in the \
                 file and nothing can be decoded from it"
            ))
        })?;
        let cfg = avcc::parse(blob).map_err(|e| OpenError::Broken(e.to_string()))?;

        let samples = track.samples();
        let timescale = if track.timescale == 0 { 1 } else { track.timescale };
        let times: Vec<f64> = samples.iter().map(|s| s.pts as f64 / timescale as f64).collect();

        let mut stream: Vec<u8> = Vec::new();
        for set in &cfg.sps {
            stream.extend_from_slice(&[0, 0, 1]);
            stream.extend_from_slice(set);
        }
        for set in &cfg.pps {
            stream.extend_from_slice(&[0, 0, 1]);
            stream.extend_from_slice(set);
        }
        for s in &samples {
            let start = s.offset as usize;
            let end = start + s.size as usize;
            if end > data.len() {
                return Err(OpenError::Broken(format!(
                    "mp4: a sample runs past the end of the file at byte {start}"
                )));
            }
            let units = nal::split_avcc(&data[start..end], cfg.length_size)
                .map_err(|e| OpenError::Broken(e.to_string()))?;
            for n in units {
                stream.extend_from_slice(&[0, 0, 1, (n.nal_ref_idc << 5) | n.kind]);
                stream.extend_from_slice(n.payload);
            }
        }

        // An MP4 sample is one access unit, so the sample table states the
        // picture count and it is handed over: the ceiling can then be checked
        // against the dimensions before anything is decoded, and the count is
        // what lets opening answer "how many pictures" without decoding them.
        // (AVI is the container where a chunk is not a picture - a chunk can
        // carry only the parameter sets or a tail fragment, so a file of twelve
        // pictures can hold thirteen chunks - and that reader still passes none.)
        Self::from_annex_b(stream, times, fourcc, track.seconds(), 0, samples.len(), Vec::new())
    }

    fn from_annex_b(
        stream: Vec<u8>,
        times: Vec<f64>,
        codec: String,
        seconds: f64,
        expected: usize,
        count_hint: usize,
        notes: Vec<TrackNote>,
    ) -> Result<H264Track, OpenError> {
        let nals = nal::split_annex_b(&stream);
        let sps_nal = nals.iter().find(|n| n.kind == 7).ok_or_else(|| {
            OpenError::Broken("h264: the stream carries no sequence parameter set".into())
        })?;
        let header = sps::parse(&sps_nal.rbsp()).map_err(|e| OpenError::NotOurs(e.to_string()))?;
        let (width, height) = (header.width(), header.height());
        // Two numbers, both known from the headers, both checked before anything
        // is allocated. One picture, so a header cannot ask for a picture this
        // build will not hold; then the window, which is the pictures the
        // consumer keeps plus the ones the decoder keeps to predict from. The
        // stream's length is deliberately not in this sum: when it was, the
        // ceiling meant to protect memory became a limit on how long a video may
        // be, and 4K was refused at 43 pictures.
        picture_guard(width, height).map_err(OpenError::NotOurs)?;
        let refs = header.max_num_ref_frames as usize;
        decoded_size_guard(WINDOW_PICTURES + refs, width, height).map_err(OpenError::NotOurs)?;
        // A container states the count in its sample table. A stream assembled
        // from chunks states nothing, because a chunk is not always a picture,
        // so the slice count stands in: it is an upper bound, which is the safe
        // side, since a caller sizes a table by it and the loop that fills the
        // table stops when the decoder runs out. The decoder replaces it with
        // the real number when it reaches the end.
        let hint = if count_hint > 0 { count_hint } else { slice_count(&stream) };
        let matrix = match header.matrix_coefficients {
            Some(1) => Some(color::Matrix::Bt709),
            Some(5) | Some(6) => Some(color::Matrix::Bt601),
            _ => None,
        };
        let mut times = times;
        if times.is_empty() {
            // A raw stream carries no times, so every picture is at 0.000s and
            // the reader picks by position; one entry per picture keeps the two
            // the same length.
            times = vec![0.0; hint];
        }
        let mut track = H264Track {
            session: None,
            window: Vec::new(),
            window_from: 0,
            pos: 0,
            decoded: 0,
            decode_failure: None,
            expected,
            hint,
            times,
            width,
            height,
            codec,
            seconds,
            matrix,
            declared_range: if header.has_video_signal_type {
                Some(if header.full_range { color::Range::Full } else { color::Range::Limited })
            } else {
                None
            },
            notes,
        };
        // Nothing is decoded here, whatever the container said. Opening answers
        // the size, the colour and the count from the headers, and the pictures
        // themselves are decoded as they are asked for: the state that used to be
        // a local in one function is the session, so stopping after a picture
        // costs nothing and the stream is never held decoded.
        track.session = Some(
            Session::new(&stream, LoopFilter::On).map_err(|e| OpenError::NotOurs(e.to_string()))?,
        );
        Ok(track)
    }

    /// Decode one more picture into the window, and say whether there was one.
    ///
    /// This is where the stream is walked, one picture at a time. The picture
    /// the consumer is finished with is dropped here, so what a file costs is
    /// the window and the decoder's references, not the file's length.
    fn decode_one(&mut self) -> Result<bool, String> {
        if let Some(f) = &self.decode_failure {
            return Err(f.clone());
        }
        let Some(mut session) = self.session.take() else { return Ok(false) };
        match session.decode_next() {
            Ok(Some(picture)) => {
                self.session = Some(session);
                let (y, u, v) = picture.frame.planes();
                self.window.push(Frame { width: self.width, height: self.height, y, u, v });
                self.decoded += 1;
                while self.window.len() > WINDOW_PICTURES {
                    self.window.remove(0);
                    self.window_from += 1;
                }
                Ok(true)
            }
            Ok(None) => {
                // The count the file really has, now that the stream has been
                // walked. Until here the answer was the container's count, or
                // the slice count when the container stated none.
                self.hint = self.decoded;
                self.session = None;
                if self.expected > 0 && self.decoded != self.expected {
                    let e = format!(
                        "h264: the decoder returned {} pictures for {} coded pictures, so this \
                         stream is not decoded as one sequence",
                        self.decoded, self.expected
                    );
                    self.decode_failure = Some(e.clone());
                    return Err(e);
                }
                Ok(false)
            }
            Err(e) => {
                let e = e.to_string();
                self.decode_failure = Some(e.clone());
                self.session = None;
                Err(e)
            }
        }
    }

    /// How many pictures the file has: the container's count, or the number the
    /// decoder has produced so far.
    fn picture_count(&self) -> usize {
        if self.hint > 0 { self.hint } else { self.decoded }
    }

    /// Matroska keeps H.264 the way MP4 does, as length-prefixed access units
    /// with the parameter sets in the track's CodecPrivate, so the reader hands
    /// back the same thing to from_annex_b once the frames are concatenated.
    fn from_mkv(data: Vec<u8>) -> Result<H264Track, OpenError> {
        let (tracks, seconds) = mkv::tracks(&data).map_err(|e| OpenError::Broken(e.to_string()))?;
        let track = tracks
            .iter()
            .find(|t| t.track_type == 1)
            .ok_or_else(|| OpenError::Broken("mkv: no video track in this file".into()))?;
        if track.codec_id != "V_MPEG4/ISO/AVC" {
            return Err(OpenError::NotOurs(format!(
                "mkv: the video track here is {}, and this build decodes H.264 from Matroska",
                track.codec_id
            )));
        }
        if track.codec_private.is_empty() {
            return Err(OpenError::Broken(
                "mkv: the video track carries no CodecPrivate, so its parameter sets are not in \
                 the file and nothing can be decoded from it"
                .into(),
            ));
        }
        let cfg = avcc::parse(&track.codec_private).map_err(|e| OpenError::Broken(e.to_string()))?;
        let times: Vec<f64> = track
            .frame_times()
            .map_err(|e| OpenError::NotOurs(e.to_string()))?
            .into_iter()
            .map(|(ns, _)| ns as f64 / 1e9)
            .collect();

        let mut stream: Vec<u8> = Vec::new();
        for set in &cfg.sps {
            stream.extend_from_slice(&[0, 0, 1]);
            stream.extend_from_slice(set);
        }
        for set in &cfg.pps {
            stream.extend_from_slice(&[0, 0, 1]);
            stream.extend_from_slice(set);
        }
        let all = mkv::extract(&data, track).map_err(|e| OpenError::Broken(e.to_string()))?;
        let mut at = 0usize;
        for &(_, size) in &track.packets {
            let end = at + size as usize;
            if end > all.len() {
                return Err(OpenError::Broken(format!(
                    "mkv: a frame runs past the end of the extracted track at byte {at}"
                )));
            }
            let units = nal::split_avcc(&all[at..end], cfg.length_size)
                .map_err(|e| OpenError::Broken(e.to_string()))?;
            for n in units {
                stream.extend_from_slice(&[0, 0, 1, (n.nal_ref_idc << 5) | n.kind]);
                stream.extend_from_slice(n.payload);
            }
            at = end;
        }

        Self::from_annex_b(
            stream,
            times,
            "h264 (matroska)".to_string(),
            seconds,
            track.packets.len(),
            track.packets.len(),
            Vec::new(),
        )
    }

    fn from_ts(data: Vec<u8>) -> Result<H264Track, OpenError> {
        let demux = mpegts::read(&data).map_err(|e| OpenError::Broken(e.to_string()))?;
        let (index, stream) = demux
            .streams
            .iter()
            .enumerate()
            .find(|(_, s)| s.kind == mpegts::Kind::Video)
            .ok_or_else(|| {
                OpenError::Broken("mpegts: this file carries no video stream the map names".into())
            })?;
        if stream.stream_type != 0x1b {
            return Err(OpenError::NotOurs(format!(
                "mpegts: the video stream here is {}, and this build decodes H.264 video from a \
                 transport stream",
                mpegts::codec_label(stream.stream_type)
            )));
        }
        let mut bytes: Vec<u8> = Vec::new();
        let mut times: Vec<f64> = Vec::new();
        for p in demux.packets.iter().filter(|p| p.stream == index) {
            bytes.extend_from_slice(&p.data);
            times.push(p.pts.map(|t| t as f64 / 90000.0).unwrap_or(0.0));
        }
        if bytes.is_empty() {
            return Err(OpenError::Broken("mpegts: the video stream carries no packets".into()));
        }
        let seconds = times.last().copied().unwrap_or(0.0);
        Self::from_annex_b(
            bytes,
            times,
            "h264".to_string(),
            seconds,
            0,
            0,
            container_notes(demux.skipped.len(), demux.trailing_bytes),
        )
    }
}

// The codec identifier of the video track a Matroska file carries, which is
// what decides whether the H.264 reader or the Part 2 reader is handed the
// file.
fn mkv_track_is_avc(data: &[u8]) -> Result<bool, OpenError> {
    let (tracks, _) = mkv::tracks(data).map_err(|e| OpenError::Broken(e.to_string()))?;
    Ok(tracks
        .iter()
        .find(|t| t.track_type == 1)
        .map(|t| t.codec_id == "V_MPEG4/ISO/AVC")
        .unwrap_or(false))
}

fn is_avi(d: &[u8]) -> bool {
    d.len() > 12 && &d[0..4] == b"RIFF" && &d[8..12] == b"AVI "
}

fn is_annex_b(data: &[u8]) -> bool {
    let body = if data.starts_with(&[0, 0, 0, 1]) {
        &data[4..]
    } else if data.starts_with(&[0, 0, 1]) {
        &data[3..]
    } else {
        return false;
    };
    let (b0, b1) = match body.split_first() {
        Some((&a, rest)) => (a, rest.first().copied().unwrap_or(0)),
        None => return false,
    };
    if !matches!(b0 & 0x1f, 1..=9) {
        return false;
    }
    // An HEVC unit header is two bytes: (type << 1) | layer_hi, then
    // (layer_lo << 5) | temporal_id_plus1. Read as an H.264 header the layer-0
    // parameter sets land on 0x40, 0x42 and 0x44 with a second byte of 0x01,
    // which is inside the H.264 range above, so they are refused here. This
    // only catches those three prefixes: an HEVC slice unit still passes, which
    // is why the raw HEVC reader belongs above this check in Source::open. The
    // dispatch order is the answer; this guard is the backstop. 0x46 is left
    // alone because it is H.264 SEI with a nonzero nal_ref_idc, and a stream cut
    // at an SEI boundary starts exactly 0x46 0x01.
    if matches!(b0, 0x40 | 0x42 | 0x44) && b1 & 0x07 == 1 {
        return false;
    }
    true
}

fn append_h264_chunk(out: &mut Vec<u8>, chunk: &[u8]) {
    if chunk.starts_with(&[0, 0, 1]) || chunk.starts_with(&[0, 0, 0, 1]) {
        out.extend_from_slice(chunk);
        return;
    }
    let mut at = 0usize;
    while at + 4 <= chunk.len() {
        let len = u32::from_be_bytes([chunk[at], chunk[at + 1], chunk[at + 2], chunk[at + 3]]) as usize;
        at += 4;
        if len == 0 || at + len > chunk.len() {
            return;
        }
        out.extend_from_slice(&[0, 0, 1]);
        out.extend_from_slice(&chunk[at..at + len]);
        at += len;
    }
}

#[cfg(test)]
mod flv_source_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;

    fn tag(kind: u8, body: &[u8]) -> Vec<u8> {
        let mut v = vec![kind];
        let n = body.len() as u32;
        v.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]);
        v.extend_from_slice(&[0, 0, 0, 0]);
        v.extend_from_slice(&[0, 0, 0]);
        v.extend_from_slice(body);
        v.extend_from_slice(&(11 + n).to_be_bytes());
        v
    }

    fn header() -> Vec<u8> {
        let mut v = vec![b'F', b'L', b'V', 1, 0x05];
        v.extend_from_slice(&9u32.to_be_bytes());
        v.extend_from_slice(&0u32.to_be_bytes());
        v
    }

    fn opened(d: &[u8]) -> Result<Source, OpenError> {
        // One name per call, not per fixture length. Two tests in this module
        // build 32-byte files and the harness runs them on threads of one
        // process, so a name keyed by the length alone is written by one test
        // and read by the other, and the answer depends on the write order.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir()
            .join(format!("sigha-flv-source-{}-{seq}.flv", std::process::id()));
        std::fs::write(&path, d).unwrap();
        let r = Source::open(&path.to_string_lossy());
        let _ = std::fs::remove_file(&path);
        r
    }

    /// An FLV whose picture is a codec this build does not decode is refused by
    /// the name of that codec, not as a file that is not an MP4.
    #[test]
    fn an_flv_whose_video_is_not_h264_is_refused_by_its_codec() {
        let mut d = header();
        // Frame type 1, codec 2: a Sorenson H.263 picture.
        d.extend_from_slice(&tag(9, &[0x12, 0x00, 0x01, 0x02]));
        match opened(&d) {
            Err(OpenError::NotOurs(m)) => {
                assert!(m.contains("Sorenson H.263"), "{m}");
                assert!(m.contains("decodes H.264 video from an FLV"), "{m}");
            }
            other => panic!("a file whose video is H.263 must be refused by name: {:?}", other.map(|_| ())),
        }
    }

    /// An FLV with no video tag has no picture to read, and that is said as
    /// itself.
    #[test]
    fn an_flv_with_no_video_stream_says_so() {
        let mut d = header();
        d.extend_from_slice(&tag(8, &[0xaf, 0, 0x12, 0x08]));
        match opened(&d) {
            Err(OpenError::Broken(m)) => assert!(m.contains("carries no video stream"), "{m}"),
            other => panic!("an flv with no video stream must say so: {:?}", other.map(|_| ())),
        }
    }

    /// An FLV that carries H.264 pictures but no sequence header has its
    /// parameter sets nowhere in the file, so nothing can be decoded from it and
    /// the file says why.
    #[test]
    fn an_flv_with_no_sequence_header_says_what_is_missing() {
        let mut d = header();
        d.extend_from_slice(&tag(9, &[0x17, 1, 0, 0, 0, 0, 0, 0, 2, 0x09, 0xf0]));
        match opened(&d) {
            Err(OpenError::Broken(m)) => {
                assert!(m.contains("no AVC sequence header"), "{m}");
                assert!(m.contains("parameter sets"), "{m}");
            }
            other => panic!("an flv with no sequence header must say so: {:?}", other.map(|_| ())),
        }
    }
}

#[cfg(test)]
mod window_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
    use super::*;
    use crate::media::video::h264::frame;
    use crate::media::video::h264::frame::Frame;

    /// A stream in the tree, kept for the three flat pictures it holds. Its
    /// parameter sets are the ones a real encoder wrote, and the picture
    /// parameter set is reused below because nothing in it depends on the size.
    const FIXTURE: &[u8] = include_bytes!("../../../../../fixtures/video/three_flat_frames.264");

    fn escape(rbsp: &[u8]) -> Vec<u8> {
        // The two bytes of a start code inside a payload are what an encoder
        // escapes, and a payload this test builds by hand has to do the same or
        // the splitter sees a start code that is not one.
        let mut out = Vec::new();
        let mut zeros = 0;
        for &b in rbsp {
            if zeros >= 2 && b <= 3 {
                out.push(3);
                zeros = 0;
            }
            out.push(b);
            zeros = if b == 0 { zeros + 1 } else { 0 };
        }
        out
    }

    struct Bits {
        out: Vec<u8>,
        bit: usize,
    }

    impl Bits {
        fn new() -> Bits {
            Bits { out: Vec::new(), bit: 0 }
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
        fn ue(&mut self, v: u32) {
            let n = 32 - (v + 1).leading_zeros();
            self.u(n - 1, 0);
            self.u(n, v + 1);
        }
        fn stop(&mut self) {
            self.u(1, 1);
            while !self.bit.is_multiple_of(8) {
                self.u(1, 0);
            }
        }
    }

    /// A baseline sequence parameter set that declares the size asked for and
    /// one reference frame. Baseline is the shortest set of fields this build
    /// reads, so the size is the only thing that varies between the two numbers
    /// this test is about.
    fn sps_of(width: usize, height: usize) -> Vec<u8> {
        let mut b = Bits::new();
        b.u(8, 66);
        b.u(8, 0);
        b.u(8, 51);
        b.ue(0); // seq_parameter_set_id
        b.ue(0); // log2_max_frame_num_minus4
        b.ue(0); // pic_order_cnt_type
        b.ue(0); // log2_max_pic_order_cnt_lsb_minus4
        b.ue(1); // max_num_ref_frames
        b.u(1, 0); // gaps_in_frame_num_value_allowed
        b.ue(width as u32 / 16 - 1);
        b.ue(height as u32 / 16 - 1);
        b.u(1, 1); // frame_mbs_only
        b.u(1, 1); // direct_8x8_inference
        b.u(1, 0); // frame_cropping
        b.u(1, 0); // vui_parameters_present
        b.stop();
        b.out
    }

    fn picture_parameter_set() -> Vec<u8> {
        nal::split_annex_b(FIXTURE)
            .into_iter()
            .find(|n| n.kind == 8)
            .expect("the fixture carries a picture parameter set")
            .payload
            .to_vec()
    }

    /// A stream of `pictures` pictures that each declare `width` by `height`.
    /// The slices carry a header and no body, which is all this test needs: the
    /// question is what opening a stream costs, not what one picture looks like.
    fn stream_of(pictures: usize, width: usize, height: usize) -> Vec<u8> {
        let mut s = Vec::new();
        s.extend_from_slice(&[0, 0, 1, 0x67]);
        s.extend_from_slice(&escape(&sps_of(width, height)));
        s.extend_from_slice(&[0, 0, 1, 0x68]);
        s.extend_from_slice(&escape(&picture_parameter_set()));
        for _ in 0..pictures {
            s.extend_from_slice(&[0, 0, 1, 0x65]);
            s.extend_from_slice(&[0x88, 0x80, 0x00, 0x2f, 0xff, 0xff, 0xff, 0xff]);
        }
        s
    }

    /// A picture is held at whole macroblocks, so the memory a stream of them
    /// costs is the count times what `Frame::new` allocates - not the count times
    /// the visible samples. Counting samples let 1,159 pictures of 641x481 through
    /// a ceiling that holds 1,100: 59 pictures, 27.5 MB, over the budget the
    /// ceiling promises. The guard has to refuse the 1,101st picture.
    #[test]
    fn a_641_by_481_stream_holds_the_pictures_the_ceiling_pays_for_and_not_fifty_nine_more() {
        let (width, height) = (641, 481);
        let per_picture = frame::allocation_bytes(width, height);
        assert_eq!(
            per_picture, 488_064,
            "a 641x481 picture is 41 by 31 macroblocks, 384 bytes each, so it costs 488,064 bytes"
        );

        let mut allowed = 0usize;
        while decoded_size_guard(allowed + 1, width, height).is_ok() {
            allowed += 1;
            assert!(allowed < 100_000, "the guard must refuse something");
        }
        assert_eq!(
            allowed, 1_100,
            "the ceiling is 536,870,400 bytes and a picture costs 488,064, so 1,100 pictures fit              and the 1,101st does not; the guard allowed {allowed}"
        );
        assert!(
            allowed * per_picture <= MAX_DECODED_BYTES,
            "the pictures the guard allows must fit in the ceiling: {allowed} x {per_picture} = {}              against {MAX_DECODED_BYTES}",
            allowed * per_picture
        );
        assert!(
            (allowed + 1) * per_picture > MAX_DECODED_BYTES,
            "and the guard must not refuse a picture that still fits"
        );

        // The size this guard used to count: the visible samples. It is what let
        // the 59 extra pictures through, so the numbers in the defect are the
        // numbers here.
        let samples = picture_bytes(width, height);
        assert_eq!(samples, 463_043);
        assert_eq!(
            MAX_DECODED_BYTES / samples,
            1_159,
            "the samples-only count is the 1,159 this guard used to allow"
        );
        assert!(
            1_159 * per_picture > MAX_DECODED_BYTES,
            "and those 1,159 pictures are {} bytes of allocation, over the ceiling",
            1_159 * per_picture
        );
    }

    /// The number the guard counts is the number the allocation makes: asked of
    /// the picture the decoder builds, not of a formula beside it.
    #[test]
    fn the_ceiling_counts_what_the_decoder_allocates() {
        for (width, height) in
            [(1, 1), (3, 3), (16, 16), (17, 17), (641, 481), (642, 482), (1280, 720), (3840, 2160)]
        {
            let frame = Frame::new(width, height);
            let allocated = frame.y.len() + frame.u.len() + frame.v.len();
            assert_eq!(
                allocated,
                frame::allocation_bytes(width, height),
                "a {width}x{height} picture allocates {allocated} bytes, and the ceiling counts                  {}",
                frame::allocation_bytes(width, height)
            );
        }
    }

    /// The ceiling used to be on the whole decoded stream, so how long a video
    /// was decided what a file was allowed to contain: 44 pictures of 3840x2160
    /// is 547 MiB decoded, which is 1.5 seconds of video, and that was refused
    /// as if it were a memory problem. The ceiling is the window now - the
    /// pictures the consumer keeps plus the decoder's references - so the same
    /// file opens, and one picture's own size is the only thing that still
    /// decides what a picture may cost.
    #[test]
    fn a_stream_longer_than_the_ceiling_opens_and_its_pictures_wait_to_be_asked_for() {
        let header = sps_of(3840, 2160);
        let parsed = sps::parse(&header).expect("the header this test builds is a header");
        assert_eq!(
            (parsed.width(), parsed.height()),
            (3840, 2160),
            "the header must read back as the size it declares, or this test is about a size it \
             never asked for"
        );

        let stream = stream_of(44, 3840, 2160);
        let mut track = match H264Track::from_annex_b(
            stream,
            vec![0.0; 44],
            "h264".to_string(),
            0.0,
            44,
            44,
            Vec::new(),
        ) {
            Ok(t) => t,
            Err(e) => panic!(
                "44 pictures of 3840x2160 is 547 MiB decoded, which is a length and not a memory \
                 problem, so opening must not refuse it: {e}"
            ),
        };
        assert_eq!(
            track.picture_count(),
            44,
            "the count the sample table states is the answer without decoding anything"
        );

        // The pictures are still the decoder's answer, and these slices carry no
        // body: the failure belongs to the picture that is asked for, not to the
        // open that no longer decodes it.
        match track.decode_one() {
            Err(_) => {}
            Ok(_) => panic!("a slice with no body must not decode"),
        }
    }
}
