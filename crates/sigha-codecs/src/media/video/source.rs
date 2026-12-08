






















use super::color;
use super::h264::avcc;
use super::h264::nal;
use super::h264::p_slice::{decode_stream, LoopFilter};
use super::h264::pps;
use super::h264::sps;
use super::mpeg4_decode::Frame;
use super::sequence::VideoSource;
use crate::media::container::{avi, mp4, mpegts};
use crate::media::util::MediaError;

pub use super::sequence::OpenError;



pub const MAX_DECODED_BYTES: usize = 512 << 20;


pub enum Source {
    Mpeg4(VideoSource),
    H264(H264Track),
}

impl Source {
    
    
    
    pub fn open(path: &str) -> Result<Source, OpenError> {
        let data = std::fs::read(path).map_err(|e| OpenError::Broken(format!("{path}: {e}")))?;
        if mp4::is_mp4(&data) {
            if let Some(fourcc) = avc_fourcc(&data)? {
                return Ok(Source::H264(H264Track::from_mp4(data, fourcc)?));
            }
        }
        if mpegts::detect(&data).is_some() {
            return H264Track::from_ts(data).map(Source::H264);
        }
        if is_avi(&data) {
            return Self::from_avi(data);
        }
        
        
        Ok(Source::Mpeg4(VideoSource::open(path)?))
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
                H264Track::from_annex_b(bytes, times, "h264".to_string(), seconds, packets.len())
                    .map(Source::H264)
            }
            "mpeg4" => VideoSource::from_avi(data).map(Source::Mpeg4),
            other => Err(OpenError::NotOurs(format!(
                "avi: the video stream here is {other}, and this build decodes H.264 and MPEG-4 \
                 Part 2 video from an AVI"
            ))),
        }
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

    pub fn frame_count(&self) -> usize {
        match self {
            Source::Mpeg4(s) => s.frame_count(),
            Source::H264(s) => s.frames.len(),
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
                if s.pos >= s.frames.len() {
                    return Ok(None);
                }
                let i = s.pos;
                s.pos += 1;
                Ok(Some((s.times[i], &s.frames[i])))
            }
        }
    }

    
    
    
    pub fn color_choice(&self) -> color::Choice {
        match self {
            Source::Mpeg4(_) => color::choose(None, false, self.height()),
            Source::H264(s) => color::choose(s.matrix, s.full_range, s.height),
        }
    }
}

fn mib(bytes: usize) -> String {
    format!("{:.0} MiB", bytes as f64 / (1024.0 * 1024.0))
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


pub struct H264Track {
    frames: Vec<Frame>,
    times: Vec<f64>,
    pos: usize,
    width: usize,
    height: usize,
    pub codec: String,
    pub seconds: f64,
    matrix: Option<color::Matrix>,
    full_range: bool,
}











fn picture_parameter_sets(cfg: &avcc::Avcc) -> Result<Vec<pps::Pps>, OpenError> {
    let mut out = Vec::with_capacity(cfg.pps.len());
    for (i, set) in cfg.pps.iter().enumerate() {
        if set.is_empty() {
            return Err(OpenError::Broken(format!(
                "mp4: picture parameter set {i} in the avcC record is empty"
            )));
        }
        let rbsp = nal::unescape(&set[1..]);
        let parsed = pps::parse(&rbsp).map_err(|e| OpenError::NotOurs(e.to_string()))?;
        
        pps::check_supported(&parsed)
            .map_err(|e| OpenError::NotOurs(format!("{e} (picture parameter set {i})")))?;
        out.push(parsed);
    }
    if out.is_empty() {
        return Err(OpenError::Broken(
            "mp4: the avcC record carries no picture parameter set".to_string(),
        ));
    }
    Ok(out)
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

        
        
        
        
        
        
        Self::from_annex_b(stream, times, fourcc, track.seconds(), samples.len())
    }

    
    
    
    
    
    
    
    
    
    
    fn from_annex_b(
        stream: Vec<u8>,
        times: Vec<f64>,
        codec: String,
        seconds: f64,
        expected: usize,
    ) -> Result<H264Track, OpenError> {
        let nals = nal::split_annex_b(&stream);
        let sps_nal = nals.iter().find(|n| n.kind == 7).ok_or_else(|| {
            OpenError::Broken("h264: the stream carries no sequence parameter set".into())
        })?;
        let header = sps::parse(&sps_nal.rbsp()).map_err(|e| OpenError::NotOurs(e.to_string()))?;
        let (width, height) = (header.width(), header.height());
        let decoded = decode_stream(&stream, LoopFilter::On)
            .map_err(|e| OpenError::NotOurs(e.to_string()))?;
        if expected > 0 && decoded.len() != expected {
            return Err(OpenError::NotOurs(format!(
                "h264: the decoder returned {} pictures for {} coded pictures, so this stream is \
                 not decoded as one sequence",
                decoded.len(),
                expected
            )));
        }
        let needed = decoded.len().saturating_mul(width).saturating_mul(height).saturating_mul(3) / 2;
        if needed > MAX_DECODED_BYTES {
            return Err(OpenError::NotOurs(format!(
                "h264: this build holds a whole decoded stream in memory, and {} pictures of \
                 {}x{} need {}; the limit is {}",
                decoded.len(),
                width,
                height,
                mib(needed),
                mib(MAX_DECODED_BYTES)
            )));
        }
        let frames: Vec<Frame> = decoded
            .into_iter()
            .map(|f| {
                let (y, u, v) = f.planes();
                Frame { width, height, y, u, v }
            })
            .collect();
        let matrix = match header.matrix_coefficients {
            Some(1) => Some(color::Matrix::Bt709),
            Some(5) | Some(6) => Some(color::Matrix::Bt601),
            _ => None,
        };
        Ok(H264Track {
            frames,
            times,
            pos: 0,
            width,
            height,
            codec,
            seconds,
            matrix,
            full_range: header.has_vui_colour && header.full_range,
        })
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
        Self::from_annex_b(bytes, times, "h264".to_string(), seconds, 0)
    }
}


fn is_avi(d: &[u8]) -> bool {
    d.len() > 12 && &d[0..4] == b"RIFF" && &d[8..12] == b"AVI "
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
