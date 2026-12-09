use crate::util::{ensure_parent, Res};
use sigha_formats::warn::Warning;

pub const READ_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff"];

pub const CARRIES_ICC: &[&str] = &["png", "jpg", "jpeg", "webp"];

pub const CARRIES_EXIF: &[&str] = &["jpg", "jpeg", "webp"];

/// The formats whose writer here keeps an alpha channel. Measured, not assumed:
/// a see-through picture converted to each of these reads back with its alpha
/// intact.
pub const CARRIES_ALPHA: &[&str] = &["png", "webp", "tif", "tiff", "bmp"];

pub fn reads_ext(ext: &str) -> bool {
    READ_EXTS.contains(&ext)
}

pub fn decode_bytes(name: &str, data: &[u8]) -> Res<crate::pix::Pix> {
    decode_bytes_notes(name, data, &mut Vec::new())
}

/// Read a picture and collect the notes the reader raised about it. Callers
/// that can show a note use this; callers that only need pixels use
/// `decode_bytes`, which drops them.
pub fn decode_bytes_notes(name: &str, data: &[u8], notes: &mut Vec<Warning>) -> Res<crate::pix::Pix> {
    if crate::tiff_read::sniff(data) {
        let (pix, raised) = crate::tiff_read::decode_with_notes(data)
            .map_err(|e| format!("{}: {}", name, e))?;
        notes.extend(raised);
        return Ok(pix);
    }
    if crate::jpeg_read::sniff(data) {
        return crate::jpeg_read::decode(data).map_err(|e| format!("{}: {}", name, e));
    }
    
    if crate::png_read::is_png(data) {
        if let Some((w, h)) = crate::png_read::dimensions(data) {
            crate::util::check_pixels(name, w, h)?;
        }
        return crate::png_read::decode(data).map_err(|e| format!("{}: {}", name, e));
    }
    if crate::bmp_read::is_bmp(data) {
        if let Some((w, h)) = crate::bmp_read::dimensions(data) {
            crate::util::check_pixels(name, w, h)?;
        }
        return crate::bmp_read::decode(data).map_err(|e| format!("{}: {}", name, e));
    }
    if crate::webp::is_webp(data) {
        if let Some((w, h)) = crate::webp::dimensions(data) {
            crate::util::check_pixels(name, w, h)?;
        }
        return webp_pixels(name, data);
    }
    Err(not_a_picture(name, data))
}

fn webp_pixels(name: &str, data: &[u8]) -> Res<crate::pix::Pix> {
    crate::webp::pixels(data)
        .map(|picture| picture.to_pix())
        .map_err(|e| format!("{}: {}", name, e))
}

fn not_a_picture(name: &str, data: &[u8]) -> String {
    
    if data.is_empty() {
        return format!("{}: the file is empty", name);
    }
    match crate::sniff::sniff_bytes(data) {
        Some(s) => format!("{}: {} is not a picture format this tool reads", name, s.format),
        None => {
            let head: Vec<String> = data.iter().take(8).map(|b| format!("{:02X}", b)).collect();
            format!(
                "{}: the first bytes are {}, which is not a picture format this tool reads",
                name,
                head.join(" ")
            )
        }
    }
}

/// What an image conversion wrote, with its facts still separate.
///
/// The sentence a conversion used to print is still available through `line`,
/// while the typed outcome series lands; the window renders the facts instead.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub w: u32,
    pub h: u32,
    /// The extension that was written, which decides what could be kept.
    pub out_ext: String,
    /// Pages the file had that the target format cannot hold.
    pub pages_dropped: Option<usize>,
    /// Metadata the target format has nowhere to put.
    pub dropped: Vec<Dropped>,
}

/// One thing the target format could not keep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dropped {
    Icc,
    Exif,
    ExifTooLarge,
    /// The target format has no alpha channel, so the see-through areas were
    /// composited onto white. Carries how many pixels that touched.
    Transparency { pixels: usize },
}

impl Dropped {
    /// The clause this fact used to appear as, in English.
    pub fn text(self, out_ext: &str) -> String {
        match self {
            Dropped::Icc => {
                format!("the ICC profile was dropped: .{out_ext} has nowhere to put one")
            }
            Dropped::Exif => {
                format!("the EXIF block was dropped: .{out_ext} has nowhere to put one")
            }
            Dropped::ExifTooLarge => {
                "the EXIF block was dropped: it is too large for one JPEG segment".to_string()
            }
            Dropped::Transparency { pixels } => format!(
                "transparent areas became white: {pixels} pixel(s) were not opaque, and .{out_ext} has no transparency"
            ),
        }
    }
}

impl Written {
    /// The sentence this conversion used to print.
    pub fn line(&self) -> String {
        let mut s = format!("{}x{}", self.w, self.h);
        if let Some(n) = self.pages_dropped {
            s.push_str(&format!("; first page only, the other {n} not converted"));
        }
        for d in &self.dropped {
            s.push_str("; ");
            s.push_str(&d.text(&self.out_ext));
        }
        s
    }
}

/// One image in, one image out, so there is nothing between the two ends to
/// report: the bar moves to where a conversion starts and then to one when it
/// finishes. A series here would be invented, and a bar that pretends to creep
/// is worse than a bar that jumps once.
pub fn convert(input: &str, output: &str, quality: u8, max_dim: Option<u32>) -> Res<String> {
    convert_read(input, output, quality, max_dim).map(|(d, _)| d.line())
}

pub fn convert_read(
    input: &str,
    output: &str,
    quality: u8,
    max_dim: Option<u32>,
) -> Res<(Written, Vec<Warning>)> {
    let data = std::fs::read(input).map_err(|e| format!("{}: {}", input, e))?;
    let mut notes: Vec<Warning> = Vec::new();
    if crate::jpeg_read::sniff(&data) && !crate::jpeg_read::is_complete(&data) {
        notes.push(Warning::ImageIncomplete);
    }
    let written = convert_data(input, &data, output, quality, max_dim, &mut notes)?;
    Ok((written, notes))
}

fn convert_data(
    input: &str,
    data: &[u8],
    output: &str,
    quality: u8,
    max_dim: Option<u32>,
    notes: &mut Vec<Warning>,
) -> Res<Written> {
    let data = data;
    let img = decode_bytes_notes(input, data, notes)?;
    let ext = crate::util::ext_of(output);
    let mut meta = crate::meta::read(data);

    let mut img = img;
    if let Some(o) = exif_orientation(data) {
        img = img.orient(o);
        if o != 1 {
            meta.exif = meta.exif.as_deref().and_then(|b| crate::meta::with_orientation(b, 1));
        }
    }
    if let Some(m) = max_dim {
        let (w, h) = (img.width(), img.height());
        if w > m || h > m {
            let k = m as f32 / w.max(h) as f32;
            img = crate::resample::pix(
                &img,
                ((w as f32 * k) as u32).max(1) as usize,
                ((h as f32 * k) as u32).max(1) as usize,
                crate::resample::Kernel::Lanczos3,
            );
        }
    }

    write_pix_meta(&img, output, quality, &meta, crate::util::Stop::NONE)?;
    let dropped = what_was_lost(&img, &ext, &meta);
    let pages = if crate::tiff_read::sniff(data) { crate::tiff_read::page_count(data) } else { 1 };
    Ok(Written {
        w: img.width(),
        h: img.height(),
        out_ext: ext,
        pages_dropped: if pages > 1 { Some(pages - 1) } else { None },
        dropped,
    })
}

/// What the target format could not keep, in the order a person reads it.
///
/// Two of these are the picture's and the rest are the metadata's. A format with
/// no alpha channel has to decide what a see-through pixel becomes, and this
/// build composites onto white; saying so is the difference between a conversion
/// a person can judge and one they have to discover by looking.
fn what_was_lost(img: &crate::pix::Pix, ext: &str, meta: &crate::meta::Meta) -> Vec<Dropped> {
    let mut dropped = Vec::new();
    if meta.icc.is_some() && !CARRIES_ICC.contains(&ext) {
        dropped.push(Dropped::Icc);
    }
    if let Some(block) = &meta.exif {
        if !CARRIES_EXIF.contains(&ext) {
            dropped.push(Dropped::Exif);
        } else if block.len() > crate::meta::EXIF_MAX && matches!(ext, "jpg" | "jpeg") {
            dropped.push(Dropped::ExifTooLarge);
        }
    }
    if !CARRIES_ALPHA.contains(&ext) {
        let pixels = img.translucent();
        if pixels > 0 {
            dropped.push(Dropped::Transparency { pixels });
        }
    }
    dropped
}

pub fn dims(path: &str) -> Option<(u32, u32)> {
    let data = std::fs::read(path).ok()?;
    if crate::tiff_read::sniff(&data) {
        return crate::tiff_read::dimensions(&data);
    }
    if crate::jpeg_read::sniff(&data) {
        return crate::jpeg_read::dimensions(&data);
    }
    if crate::png_read::is_png(&data) {
        return crate::png_read::dimensions(&data);
    }
    if crate::bmp_read::is_bmp(&data) {
        return crate::bmp_read::dimensions(&data);
    }
    if crate::webp::is_webp(&data) {
        return crate::webp::dimensions(&data);
    }
    None
}

pub fn exif_orientation(data: &[u8]) -> Option<u8> {
    let tiff: &[u8] = if data.starts_with(&[0xFF, 0xD8]) {
        let mut pos = 2usize;
        loop {
            if pos + 4 > data.len() || data[pos] != 0xFF {
                return None;
            }
            let m = data[pos + 1];
            if m == 0xFF {
                pos += 1;
                continue;
            }
            if m == 0xDA || m == 0xD9 {
                return None;
            }
            let len = ((data[pos + 2] as usize) << 8) | data[pos + 3] as usize;
            let body = data.get(pos + 4..pos + 2 + len)?;
            if m == 0xE1 && body.starts_with(b"Exif\0\0") {
                break &body[6..];
            }
            pos += 2 + len;
        }
    } else if data.starts_with(b"II*\0") || data.starts_with(b"MM\0*") {
        data
    } else {
        return None;
    };
    let le = tiff.starts_with(b"II");
    let u16_at = |o: usize| -> Option<u16> {
        let b = tiff.get(o..o + 2)?;
        Some(if le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    };
    let u32_at = |o: usize| -> Option<usize> {
        let b = tiff.get(o..o + 4)?;
        Some(if le { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } as usize)
    };
    let ifd = u32_at(4)?;
    let n = u16_at(ifd)? as usize;
    for i in 0..n.min(512) {
        let e = ifd + 2 + i * 12;
        if u16_at(e)? == 0x0112 {
            let v = u16_at(e + 8)? as u8;
            return (1..=8).contains(&v).then_some(v);
        }
    }
    None
}

pub fn read_picture(path: &str) -> Res<crate::pix::Pix> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    decode_bytes(path, &data)
}

pub fn save_pix(img: &crate::pix::Pix, path: &str) -> Res<()> {
    match crate::util::ext_of(path).as_str() {
        "png" => crate::png_write::save(img, path),
        
        "tif" | "tiff" | "bmp" | "jpg" | "jpeg" | "webp" | "gif" => write_pix(img, path, 90),
        other => Err(format!(
            "{}: .{} is not a format this tool writes; it writes png, jpg, webp, tif, bmp and gif",
            path, other
        )),
    }
}

pub fn write_pix(img: &crate::pix::Pix, output: &str, quality: u8) -> Res<()> {
    write_pix_meta(img, output, quality, &crate::meta::Meta::default(), crate::util::Stop::NONE)
}

/// The same write, stopped where the caller says, so that a test can prove what
/// an interrupted picture write leaves behind by driving the write this tool uses.
pub fn write_pix_stopped(img: &crate::pix::Pix, output: &str, quality: u8, stop: crate::util::Stop) -> Res<()> {
    write_pix_meta(img, output, quality, &crate::meta::Meta::default(), stop)
}

pub fn write_pix_meta(
    img: &crate::pix::Pix,
    output: &str,
    quality: u8,
    meta: &crate::meta::Meta,
    stop: crate::util::Stop,
) -> Res<()> {
    let ext = crate::util::ext_of(output);
    ensure_parent(output)?;
    
    let data: Res<Vec<u8>> = (|| -> Res<Vec<u8>> {
    match ext.as_str() {
        "jpg" | "jpeg" => {
            
            if img.width() > 65_535 || img.height() > 65_535 {
                return Err(format!(
                    "{}: a JPEG cannot be wider or taller than 65535 pixels, this picture is {} x {}",
                    output,
                    img.width(),
                    img.height()
                ));
            }
            let opt = crate::jpeg_write::Options {
                quality,
                subsample: true,
                icc: meta.icc.clone(),
                exif: meta.exif.clone(),
                ..Default::default()
            };
            let data = crate::jpeg_write::encode_image(img, &opt).map_err(|e| format!("{}: {}", output, e))?;
            Ok(data)
        }
        "webp" => {
            
            let rgba = img.to_rgba8();
            let data = crate::webp::encode_lossless_with_meta(
                rgba.width(),
                rgba.height(),
                rgba.as_raw(),
                meta.icc.as_deref(),
                meta.exif.as_deref(),
            )
            .map_err(|e| format!("{}: {}", output, e))?;
            Ok(data)
        }
        "tif" | "tiff" => {
            let data = crate::tiff_write::encode(img);
            Ok(data)
        }
        "png" => {
            let data = crate::png_write::encode_with_icc(img, meta.icc.as_deref());
            Ok(data)
        }
        "bmp" => {
            let data = crate::bmp_write::encode(img)?;
            Ok(data)
        }
        "gif" => {
            let data = crate::gif_write::encode(img)?;
            Ok(data)
        }
        other => {
            return Err(format!(
                "{}: .{} is not a format this tool writes; it writes png, jpg, webp, tif, bmp and gif",
                output, other
            ));
        }
    }
    })();
    let data = data?;
    crate::util::write_new_stopped(output, &data, stop)
}

#[cfg(test)]
mod write_tests {
    use super::*;
    use crate::pix::{Pix, Rgb8};

    fn square() -> Pix {
        Pix::Rgb8(Rgb8::from_raw(2, 2, vec![255u8; 12]).unwrap())
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-pix-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    struct Locked(std::path::PathBuf);

    impl Drop for Locked {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }

    #[test]
    fn a_picture_is_written_whole_and_reads_back() {
        let dir = scratch("whole");
        let out = dir.join("out.png").to_string_lossy().to_string();
        write_pix(&square(), &out, 90).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(&bytes[1..4], b"PNG", "the file must be a whole picture, not a fragment");
        let back = decode_bytes(&out, &bytes).unwrap();
        assert_eq!((back.width(), back.height()), (2, 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picture_write_that_cannot_finish_leaves_the_old_file_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("locked");
        let out = dir.join("out.png").to_string_lossy().to_string();
        write_pix(&square(), &out, 90).unwrap();
        let before = std::fs::read(&out).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let guard = Locked(dir.clone());
        let err = write_pix(&square(), &out, 90).expect_err("no new file can be made in this directory");
        assert!(err.contains(&out), "the refusal must name the file: {err}");
        assert_eq!(std::fs::read(&out).unwrap(), before, "the old picture must be untouched");
        drop(guard);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stopped_picture_write_leaves_the_shared_writes_temporary() {
        let dir = scratch("crash");
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "imgconv::write_tests::a_picture_that_is_stopped_part_way", "--nocapture"])
            .env("SIGHA_WRITE_STOP_AFTER", "4")
            .env("SIGHA_PIX_DIR", dir.to_string_lossy().to_string())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(70), "the child must stop the way the hook stops it: {out:?}");
        assert!(!dir.join("out.png").exists(), "no picture may appear under the name a person is about to open");
        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().any(|n| n.contains(".sigha-tmp-")),
            "the temporary must be the shared write's family, not a name of this writer's own: {names:?}"
        );
        assert!(
            !names.iter().any(|n| n.contains(".sigha-part-")),
            "this writer must not keep a temporary family of its own: {names:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picture_that_is_stopped_part_way() {
        let Ok(dir) = std::env::var("SIGHA_PIX_DIR") else { return };
        let out = std::path::PathBuf::from(dir).join("out.png").to_string_lossy().to_string();
        let stop = match std::env::var("SIGHA_WRITE_STOP_AFTER").ok().and_then(|v| v.parse::<usize>().ok()) {
            Some(after) => crate::util::Stop::part_way(after),
            None => return,
        };
        let _ = write_pix_stopped(&square(), &out, 90, stop);
    }
}

#[cfg(test)]
mod loss_tests {
    use super::*;
    use crate::pix::{Pix, Rgba8};

    /// One opaque pixel, one fully clear, one half: two of the three are not
    /// opaque, which is the number the conversion has to say out loud.
    fn see_through() -> Pix {
        Pix::Rgba8(
            Rgba8::from_raw(3, 1, vec![255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 128]).expect("3x1"),
        )
    }

    #[test]
    fn a_format_with_no_alpha_channel_says_how_much_became_white() {
        let lost = what_was_lost(&see_through(), "jpg", &crate::meta::Meta::default());
        assert_eq!(lost, vec![Dropped::Transparency { pixels: 2 }]);
        let text = lost[0].text("jpg");
        assert!(text.contains("transparent areas became white: 2"), "{text}");
        assert!(text.contains("no transparency"), "{text}");
    }

    #[test]
    fn a_format_that_keeps_the_alpha_says_nothing_about_it() {
        for ext in CARRIES_ALPHA {
            let lost = what_was_lost(&see_through(), ext, &crate::meta::Meta::default());
            assert!(lost.is_empty(), "{ext} said {lost:?}");
        }
    }
}

/// The run line is what a person reads, so the test that matters runs a real
/// conversion and reads the line, not the value behind it.
#[cfg(test)]
mod transparency_tests {
    use super::*;
    use crate::pix::{Pix, Rgba8};

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sigha-alpha-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_see_through_picture_written_to_jpeg_says_the_backdrop_and_the_count() {
        let dir = scratch("jpg");
        let src = dir.join("in.png");
        let out = dir.join("out.jpg");
        // Seven of the eight pixels are clear, so the count is not a guess.
        let mut data = vec![255u8, 0, 0, 255];
        for _ in 0..7 {
            data.extend_from_slice(&[0, 0, 0, 0]);
        }
        let img = Pix::Rgba8(Rgba8::from_raw(4, 2, data).expect("4x2"));
        write_pix_meta(&img, src.to_str().unwrap(), 90, &crate::meta::Meta::default(), crate::util::Stop::NONE)
            .expect("the png writes");
        let (written, _) =
            convert_read(src.to_str().unwrap(), out.to_str().unwrap(), 90, None).expect("converts");
        let line = written.line();
        assert!(line.contains("transparent areas became white: 7"), "{line}");
    }

    #[test]
    fn the_same_picture_written_to_png_keeps_its_alpha_and_says_nothing() {
        let dir = scratch("png");
        let src = dir.join("in.png");
        let out = dir.join("out.png");
        let mut data = vec![255u8, 0, 0, 255];
        for _ in 0..7 {
            data.extend_from_slice(&[0, 0, 0, 0]);
        }
        let img = Pix::Rgba8(Rgba8::from_raw(4, 2, data).expect("4x2"));
        write_pix_meta(&img, src.to_str().unwrap(), 90, &crate::meta::Meta::default(), crate::util::Stop::NONE)
            .expect("the png writes");
        let (written, _) =
            convert_read(src.to_str().unwrap(), out.to_str().unwrap(), 90, None).expect("converts");
        assert!(!written.line().contains("transparent"), "{}", written.line());
    }
}
