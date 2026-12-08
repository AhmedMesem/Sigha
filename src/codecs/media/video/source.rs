






















use super::color;
use super::h264::avcc;
use super::h264::nal;
use super::h264::p_slice::{decode_stream, LoopFilter};
use super::h264::pps;
use super::h264::sps;
use super::mpeg4_decode::Frame;
use super::sequence::VideoSource;
use crate::codecs::media::container::mp4;
use crate::codecs::media::util::MediaError;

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
        
        
        Ok(Source::Mpeg4(VideoSource::open(path)?))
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

        
        
        
        
        
        
        let _pps = picture_parameter_sets(&cfg)?[0].clone();
        let sps_rbsp = nal::unescape(&cfg.sps[0][1..]);
        let header = sps::parse(&sps_rbsp).map_err(|e| OpenError::NotOurs(e.to_string()))?;
        let (width, height) = (header.width(), header.height());

        
        
        let decoded = decode_stream(&stream, LoopFilter::On)
            .map_err(|e| OpenError::NotOurs(e.to_string()))?;
        if decoded.len() != samples.len() {
            return Err(OpenError::NotOurs(format!(
                "h264: the decoder returned {} pictures for {} samples, so this stream is not \
                 decoded as one sequence",
                decoded.len(),
                samples.len()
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
            codec: fourcc,
            seconds: track.seconds(),
            matrix,
            full_range: header.has_vui_colour && header.full_range,
        })
    }
}

