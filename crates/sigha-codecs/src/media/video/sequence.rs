use super::mpeg4::{self, Vol, VopType};
use super::mpeg4_decode::{self, Frame};
use crate::media::container::{avi, mkv, mp4};
use crate::media::util::{container_notes, err, MediaError, TrackNote};

#[derive(Debug)]
pub enum OpenError {
    
    NotOurs(String),
    
    Broken(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::NotOurs(m) | OpenError::Broken(m) => f.write_str(m),
        }
    }
}

pub struct VideoSource {
    data: Vec<u8>,
    
    samples: Vec<(u64, u32, f64)>,
    vol: Vol,
    
    pos: usize,
    
    prev: Option<Frame>,
    
    out: Option<Frame>,
    
    pub codec: String,
    
    pub seconds: f64,

    pub notes: Vec<TrackNote>,
}

impl VideoSource {
    pub fn width(&self) -> usize { self.vol.width }
    pub fn height(&self) -> usize { self.vol.height }
    pub fn frame_count(&self) -> usize { self.samples.len() }

    /// What the container said that the route should pass on to the user.
    pub fn notes(&self) -> &[TrackNote] { &self.notes }

    pub fn times(&self) -> Vec<f64> { self.samples.iter().map(|s| s.2).collect() }

    pub fn open(path: &str) -> Result<VideoSource, OpenError> {
        let data = std::fs::read(path)
            .map_err(|e| OpenError::Broken(format!("{path}: {e}")))?;
        let src = if mp4::is_mp4(&data) {
            Self::from_mp4(data)
        } else if mkv::is_mkv(&data) {
            Self::from_mkv(data)
        } else {
            // A file this build has no reader for is not a damaged file. The
            // word decides whether the caller falls back to the external tool
            // or reports the file as broken, and an FLV of H.264 is not broken.
            return Err(OpenError::NotOurs(format!(
                "{path}: not an MP4 or MKV container, so there is no video track to read")));
        }?;
        
        src.scan_vop_types()?;
        Ok(src)
    }

    fn from_mp4(data: Vec<u8>) -> Result<VideoSource, OpenError> {
        let tracks = mp4::tracks(&data).map_err(|e| OpenError::Broken(e.to_string()))?;
        let t = tracks.iter().find(|t| &t.handler == b"vide")
            .ok_or_else(|| OpenError::Broken("mp4: no video track in this file".into()))?;
        let fourcc = t.codec_name();
        if &t.codec != b"mp4v" {
            return Err(OpenError::NotOurs(format!(
                "this build decodes H.264 and MPEG-4 Part 2 video; the video track here is {}",
                mp4_codec_name(&fourcc))));
        }
        if t.asc.is_empty() {
            return Err(OpenError::Broken(format!(
                "mp4: the {fourcc} track has no decoder configuration (esds), so its frame size \
                 and quantiser are unknown")));
        }
        let vol = mpeg4::parse_vol(&t.asc).map_err(|e| vol_error(&e.to_string()))?;
        check_vol(&vol)?;
        let ts = if t.timescale == 0 { 1 } else { t.timescale };
        let samples: Vec<(u64, u32, f64)> = t.samples().iter()
            .map(|s| (s.offset, s.size, s.pts as f64 / ts as f64))
            .collect();
        let seconds = t.seconds();
        Ok(VideoSource {
            data,
            samples,
            vol,
            pos: 0,
            prev: None,
            out: None,
            codec: fourcc,
            seconds,
            notes: Vec::new(),
        })
    }

    fn from_mkv(data: Vec<u8>) -> Result<VideoSource, OpenError> {
        let (tracks, seconds) = mkv::tracks(&data).map_err(|e| OpenError::Broken(e.to_string()))?;
        let t = tracks.iter().find(|t| t.track_type == 1)
            .ok_or_else(|| OpenError::Broken("mkv: no video track in this file".into()))?;
        
        if t.codec_id != "V_MPEG4/ISO/ASP" {
            return Err(OpenError::NotOurs(format!(
                "this build decodes H.264 and MPEG-4 Part 2 video; the video track here is {}",
                mkv_codec_name(&t.codec_id))));
        }
        // A muxer writes an empty codec private when the source it copied had no
        // configuration, and the layer header is then at the start of the first
        // block. The AVI reader builds this same five-byte header for the same
        // reason, because an AVI carries no configuration either. The codec
        // private is still read first, so a file that carries a real one never
        // reaches the fallback.
        let vol = if t.codec_private.len() >= 6 && t.codec_private[..4] == [0, 0, 1, 0xB0] {
            mpeg4::parse_vol(&t.codec_private).map_err(|e| vol_error(&e.to_string()))?
        } else {
            let first = t.packets.first().ok_or_else(|| {
                OpenError::Broken("mkv: the video track carries no frames".into())
            })?;
            let start = first.0 as usize;
            let end = start + first.1 as usize;
            if end > data.len() {
                return Err(OpenError::Broken(format!(
                    "mkv: the first packet runs past the end of the file at byte {start}"
                )));
            }
            let mut asc = vec![0u8, 0, 1, 0xB0, 0x01];
            asc.extend_from_slice(&data[start..end]);
            match mpeg4::parse_vol(&asc) {
                Ok(vol) => vol,
                Err(e) => {
                    return Err(vol_error(&format!(
                        "{e}; the codec private holds no configuration and the first block does \
                         not open with one either"
                    )))
                }
            }
        };
        check_vol(&vol)?;
        
        let times = t.frame_times().map_err(|e| OpenError::Broken(e.to_string()))?;
        let samples: Vec<(u64, u32, f64)> = t.packets.iter().enumerate()
            .map(|(i, &(o, s))| {
                let ns = times.get(i).map(|x| x.0).unwrap_or(0);
                (o, s, ns as f64 / 1e9)
            })
            .collect();
        Ok(VideoSource {
            data,
            samples,
            vol,
            pos: 0,
            prev: None,
            out: None,
            codec: t.codec_id.clone(),
            seconds,
            notes: Vec::new(),
        })
    }

    pub fn from_avi(data: Vec<u8>) -> Result<VideoSource, OpenError> {
        let demux = avi::read(&data).map_err(|e| OpenError::Broken(e.to_string()))?;
        let (index, stream) = demux
            .streams
            .iter()
            .enumerate()
            .find(|(_, s)| s.kind == avi::Kind::Video)
            .ok_or_else(|| OpenError::Broken("avi: this file carries no video stream".into()))?;
        if stream.label != "mpeg4" {
            return Err(OpenError::NotOurs(format!(
                "avi: the video stream here is {}, and this build decodes H.264 and MPEG-4 Part 2 \
                 video from an AVI",
                stream.label
            )));
        }
        let packets: Vec<&avi::Packet> =
            demux.packets.iter().filter(|p| p.stream == index).collect();
        if packets.is_empty() {
            return Err(OpenError::Broken("avi: the video stream carries no frames".into()));
        }
        
        let mut asc = vec![0u8, 0, 1, 0xB0, 0x01];
        asc.extend_from_slice(&packets[0].data);
        let vol = mpeg4::parse_vol(&asc).map_err(|e| vol_error(&e.to_string()))?;
        check_vol(&vol)?;
        let fps = if demux.frame_micros > 0 { 1e6 / demux.frame_micros as f64 } else { 0.0 };
        let mut bytes: Vec<u8> = Vec::new();
        let mut samples: Vec<(u64, u32, f64)> = Vec::with_capacity(packets.len());
        for (i, p) in packets.iter().enumerate() {
            let off = bytes.len() as u64;
            bytes.extend_from_slice(&p.data);
            let t = if fps > 0.0 { i as f64 / fps } else { 0.0 };
            samples.push((off, p.data.len() as u32, t));
        }
        let seconds = samples.last().map(|s| s.2).unwrap_or(0.0);
        Ok(VideoSource {
            data: bytes,
            samples,
            vol,
            pos: 0,
            prev: None,
            out: None,
            codec: "mpeg4".to_string(),
            seconds,
            notes: container_notes(demux.skipped.len(), 0),
        })
    }

    fn scan_vop_types(&self) -> Result<(), OpenError> {
        for (i, &(off, size, _)) in self.samples.iter().enumerate() {
            let end = off as usize + size as usize;
            if end > self.data.len() {
                return Err(OpenError::Broken(format!(
                    "frame {} runs past the end of the file ({}..{} of {})",
                    i + 1, off, end, self.data.len())));
            }
            let sample = &self.data[off as usize..end];
            let h = mpeg4::parse_vop(sample, &self.vol)
                .map_err(|e| OpenError::Broken(format!("frame {}: {e}", i + 1)))?;
            match h.kind {
                VopType::I => {}
                VopType::P if i > 0 => {}
                VopType::P => {
                    return Err(OpenError::NotOurs(format!(
                        "frame 1 is a P VOP and there is no picture before it to predict from, so \
                         this stream does not start at a key frame")))
                }
                VopType::B => {
                    return Err(OpenError::NotOurs(format!(
                        "frame {} is a B VOP; this decoder does not reorder pictures, so it would \
                         have to invent the frame order", i + 1)))
                }
                VopType::S => {
                    return Err(OpenError::NotOurs(format!(
                        "frame {} is an S VOP (sprite); sprite coding is not decoded here", i + 1)))
                }
            }
        }
        if self.samples.is_empty() {
            return Err(OpenError::Broken("the video track holds no frames".into()));
        }
        Ok(())
    }

    pub fn next_frame(&mut self) -> Result<Option<(f64, &Frame)>, MediaError> {
        if self.pos >= self.samples.len() {
            return Ok(None);
        }
        let i = self.pos;
        let (off, size, pts) = self.samples[i];
        let sample = &self.data[off as usize..off as usize + size as usize];
        let h = mpeg4::parse_vop(sample, &self.vol)
            .map_err(|e| MediaError(format!("frame {}: {e}", i + 1)))?;
        let f = match h.kind {
            VopType::I => mpeg4_decode::decode_intra(sample, &self.vol),
            VopType::P => match self.prev.as_ref() {
                Some(prev) => mpeg4_decode::decode_p(prev, sample, &self.vol),
                None => err(format!(
                    "mpeg4: frame {} is a P VOP with no picture before it", i + 1)),
            },
            other => err(format!(
                "mpeg4: frame {} is a {} VOP, which this decoder does not decode",
                i + 1, other.name())),
        }
        .map_err(|e| MediaError(format!("frame {}: {e}", i + 1)))?;
        self.pos += 1;
        self.prev = Some(f);
        
        let crop = {
            let g = self.prev.as_ref().expect("just stored");
            if g.y.len() == g.width * g.height { None } else { Some(g.visible()) }
        };
        self.out = crop;
        let frame = self.out.as_ref().or(self.prev.as_ref()).expect("just stored");
        Ok(Some((pts, frame)))
    }
}

fn check_vol(vol: &Vol) -> Result<(), OpenError> {
    // Refused at open, from the header, so a file that declares a picture this
    // build will not hold is never decoded at all: the caller falls back to the
    // external tool instead of watching the first frame allocate 96 MiB.
    if let Err(m) = super::source::picture_guard(vol.width, vol.height) {
        return Err(OpenError::NotOurs(m));
    }
    if vol.interlaced {
        return Err(OpenError::NotOurs(
            "the stream is interlaced, and this decoder does not select the coefficient scan per \
             VOP".into()));
    }
    Ok(())
}

fn vol_error(m: &str) -> OpenError {
    if m.contains("not decoded here") || m.contains("not parsed here") {
        OpenError::NotOurs(m.to_string())
    } else {
        OpenError::Broken(m.to_string())
    }
}

fn mp4_codec_name(fourcc: &str) -> String {
    let name = match fourcc {
        "avc1" | "avc3" => "H.264",
        "hvc1" | "hev1" => "HEVC (H.265)",
        "vp09" => "VP9",
        "av01" => "AV1",
        "vp08" => "VP8",
        "ap4h" | "apch" | "apcn" => "Apple ProRes",
        "jpeg" | "mjpa" | "mjpb" => "Motion JPEG",
        "svq3" => "Sorenson 3",
        "rpza" => "Apple Video",
        "cvid" => "Cinepak",
        _ => "",
    };
    if name.is_empty() { format!("({fourcc})") } else { format!("{name} ({fourcc})") }
}

fn mkv_codec_name(id: &str) -> String {
    let name = match id {
        "V_MPEG4/ISO/AVC" => "H.264",
        "V_MPEGH/ISO/HEVC" => "HEVC (H.265)",
        "V_VP9" => "VP9",
        "V_VP8" => "VP8",
        "V_AV1" => "AV1",
        "V_THEORA" => "Theora",
        "V_MS/VFW/FOURCC" => "a VfW video stream",
        _ => "",
    };
    if name.is_empty() { format!("({id})") } else { format!("{name} ({id})") }
}
