use crate::pdf_page_images::{self, deref, float_of, int_of, Oid};
use crate::util::Res;
use sigha_formats::pdf_text::{PageBody, PageCause, PageOutcome as TextPageOutcome};
use sigha_formats::pdf::{Dict, Obj, Pdf, Stream};

pub fn page_count(path: &str) -> Res<usize> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    let pdf = Pdf::open(&bytes).map_err(|e| crate::pdf_access::open_error(path, e))?;
    
    if pdf.catalog().map_err(|e| format!("{}: {}", path, e))?.is_none() {
        return Err(format!("{}: no document catalog", path));
    }
    Ok(pdf.pages().map_err(|e| format!("{}: {}", path, e))?.len())
}

fn crate_text(path: &str) -> Res<String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    sigha_formats::pdf_text::extract(&bytes).map_err(|e| format!("{}: {}", path, e))
}

pub fn has_text_layer(path: &str) -> Res<bool> {
    
    let t = crate_text(path)?;
    Ok(t.chars().filter(|c| !c.is_whitespace()).count() > 40)
}

pub struct PageOutcome {
    
    pub page: usize,
    
    pub file: String,
    
    pub note: Option<String>,
    
    pub pictures: Vec<String>,

    /// Text the page asked for that could not be drawn, with the reason. Kept
    /// apart from `pictures` so a warning list is the whole account of what the
    /// page lost, not only the pictures.
    pub text: Vec<String>,
}

pub fn render_pages(path: &str, out_dir: &str, prefix: &str, fmt: &str, dpi: u32) -> Res<Vec<PageOutcome>> {
    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {}", out_dir, e))?;
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    let doc = crate::pdf_raster::Doc::open(path, &bytes)?;
    let total = doc.page_count();
    let ext = match fmt {
        "jpg" | "jpeg" => "jpg",
        "tif" | "tiff" => "tiff",
        _ => "png",
    };
    let mut out: Vec<PageOutcome> = Vec::new();
    for page in 1..=total {
        let file = std::path::Path::new(out_dir)
            .join(format!("{}-page-{}.{}", prefix, page, ext))
            .to_string_lossy()
            .to_string();
        match doc.render(page, dpi, None) {
            Ok((raster, stats)) => {
                crate::stageclock::mark("page.draw");
                save_page(&raster, &file)?;
                crate::stageclock::mark("page.encode");
                let pictures = stats.image_refusals.iter().map(|(why, _)| why.clone()).collect();
                let text = stats.text_refusals.iter().map(|(why, _)| why.clone()).collect();
                out.push(PageOutcome { page, file, note: drawn_note(&stats), pictures, text });
            }
            Err(e) => out.push(PageOutcome {
                page,
                file: String::new(),
                note: Some(e),
                pictures: Vec::new(),
                text: Vec::new(),
            }),
        }
    }
    if out.iter().all(|o| o.file.is_empty()) {
        let why: Vec<String> = out.iter().filter_map(|o| o.note.clone()).collect();
        return Err(format!(
            "no page of {} could be drawn: {}",
            path,
            if why.is_empty() { "the document has no pages".to_string() } else { why.join("; ") }
        ));
    }
    Ok(out)
}

fn save_page(r: &crate::pdf_raster::Raster, path: &str) -> Res<()> {
    let pix = crate::pix::Rgb8::from_raw(r.w, r.h, r.rgb.clone()).ok_or("bad raster size")?;
    crate::imgconv::save_pix(&crate::pix::Pix::Rgb8(pix), path)
}

fn counted(v: &[(String, usize)]) -> String {
    v.iter()
        .map(|(why, n)| if *n == 1 { why.clone() } else { format!("{why} x{n}") })
        .collect::<Vec<String>>()
        .join(", ")
}

fn drawn_note(s: &crate::pdf_raster::Stats) -> Option<String> {
    let mut notes: Vec<String> = Vec::new();
    // A content stream that failed to decode is a piece of the page that never
    // arrived. The text path already names it (`Warning::StreamsDamaged`); the
    // page drawn from the same file used to be reported as clean, which is the
    // one verdict a person cannot check for themselves.
    if s.streams_lost > 0 {
        notes.push(format!(
            "content stream not drawn: {} (damaged, so part of this page is missing)",
            s.streams_lost
        ));
    }
    if !s.image_refusals.is_empty() {
        notes.push(format!("image not drawn: {}", counted(&s.image_refusals)));
    }
    if !s.text_refusals.is_empty() {
        notes.push(format!("text not drawn: {}", counted(&s.text_refusals)));
    }
    // Operators the renderer did not honour, minus the ones that cannot change a
    // pixel (marked-content markers, the interpolation flag): an operator that
    // cannot change the page is not a loss and saying it would teach a person to
    // skip the note.
    let risky: Vec<(String, usize)> = s
        .ignored_ops
        .iter()
        .filter(|(op, _)| crate::pdf_raster::op_can_change_pixels(op))
        .cloned()
        .collect();
    if !risky.is_empty() {
        notes.push(format!("operator not drawn: {}", counted(&risky)));
    }
    if !s.colour_refused.is_empty() {
        notes.push(format!("colour not drawn: {}", counted(&s.colour_refused)));
    }
    if !s.shading_refusals.is_empty() {
        notes.push(format!("shading not drawn: {}", counted(&s.shading_refusals)));
    }
    if !s.type3_glyph_refusals.is_empty() {
        notes.push(format!("Type 3 glyph not drawn: {}", counted(&s.type3_glyph_refusals)));
    }
    if s.annotation_streams_refused > 0 {
        notes.push(format!(
            "an annotation's picture was not drawn: {} stream(s) refused",
            s.annotation_streams_refused
        ));
    }
    if s.defaulted_media_box {
        notes.push("no /MediaBox: drawn at the default page size".to_string());
    }
    if notes.is_empty() {
        None
    } else {
        Some(notes.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A page drawn without its text is not a clean page: the note has to say so,
    // and it has to say why, in the words the shaper or the face lookup used.
    #[test]
    fn a_page_whose_text_could_not_be_drawn_says_so() {
        let mut s = crate::pdf_raster::Stats::default();
        s.text_refusals
            .push(("no font covers the text (first character U+6F22)".to_string(), 2));
        let note = drawn_note(&s).expect("a note for a page that lost its text");
        assert!(note.contains("text not drawn"), "{note}");
        assert!(note.contains("U+6F22) x2"), "{note}");
    }

    // The two losses are reported together: a page can lose a picture and its
    // text, and reporting only the first hid the second.
    #[test]
    fn a_page_that_lost_a_picture_and_its_text_says_both() {
        let mut s = crate::pdf_raster::Stats::default();
        s.image_refusals.push(("no filter for the stream".to_string(), 1));
        s.text_refusals.push(("no font covers the text (first character U+0E2A)".to_string(), 1));
        let note = drawn_note(&s).expect("a note");
        assert!(note.contains("image not drawn"), "{note}");
        assert!(note.contains("text not drawn"), "{note}");
    }
}

pub fn extract_embedded_images(path: &str, out_dir: &str, fmt: &str) -> Res<Vec<String>> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    let pdf = Pdf::open(&bytes).map_err(|e| crate::pdf_access::open_error(path, e))?;
    let pages = pdf.pages().map_err(|e| format!("{}: {}", path, e))?;
    let mut out: Vec<String> = Vec::new();
    let mut page_no = 0usize;
    for page in &pages {
        page_no += 1;
        let file = std::path::Path::new(out_dir)
            .join(format!("page-{:03}.{}", page_no, if fmt == "jpeg" { "jpg" } else { fmt }));
        let file_s = file.to_string_lossy().to_string();
        let mut placements = pdf_page_images::placements(&pdf, page);
        let mut from_annotations = false;
        if placements.is_empty() {
            
            placements = pdf_page_images::annotation_placements(&pdf, page);
            from_annotations = true;
        }
        let rotate = page_rotation(&pdf, &page.dict);
        
        if placements.len() == 1 && rotate == 0 && (fmt == "jpg" || fmt == "jpeg")
            && let Some(stream) = stream_at(&pdf, placements[0].0)
                && filter_name(&stream) == "DCTDecode"
                    && let Ok(data) = pdf.decode_stream(&stream)
                        && std::fs::write(&file, &data).is_ok() {
                            out.push(file_s);
                            continue;
                        }
        
        if from_annotations && placements.len() == 1
            && let Some(stream) = stream_at(&pdf, placements[0].0)
                && let Some(img) = decode_image(&pdf, &stream) {
                    let turned = match rotate {
                        90 => img.orient(6),
                        180 => img.orient(3),
                        270 => img.orient(8),
                        _ => img,
                    };
                    
                    crate::imgconv::save_pix(&turned, &file_s)?;
                    out.push(file_s);
                    continue;
                }
        let cap = if from_annotations { MAX_CANVAS_PIXELS as f32 } else { f32::INFINITY };
        match compose_page_image(&pdf, &page.dict, &placements, rotate, cap) {
            Ok(Some(img)) => {
                crate::imgconv::save_pix(&img, &file_s)?;
                out.push(file_s)
            }
            Ok(_) => out.push(String::new()), 
            
            Err(e) => return Err(format!("{}: page {}: {}", path, page_no, e)),
        }
    }
    if out.iter().all(|s| s.is_empty()) {
        
        let n = out.len();
        return Err(format!(
            "could not get images out of this PDF: {n} page{} read, and none carries an image this \
             reader can extract. Nothing needs installing for this: the app draws PDF pages itself, \
             so render the pages to get them as pictures",
            if n == 1 { "" } else { "s" }
        ));
    }
    Ok(out)
}

fn page_rotation(pdf: &Pdf, page: &Dict) -> i64 {
    match pdf_page_images::inherited(pdf, page, "Rotate") {
        Some(Obj::Int(r)) => r.rem_euclid(360) / 90 * 90,
        _ => 0,
    }
}

fn compose_page_image(
    pdf: &Pdf,
    page: &Dict,
    placements: &[(Oid, [f32; 6])],
    rotate: i64,
    max_px: f32,
) -> Result<Option<crate::pix::Pix>, String> {
    
    let mut declared: u64 = 0;
    for (id, _) in placements {
        let Some(stream) = stream_at(pdf, *id) else { return Ok(None) };
        let w = stream.dict.get("Width").and_then(int_of).unwrap_or(0).max(0) as u64;
        let h = stream.dict.get("Height").and_then(int_of).unwrap_or(0).max(0) as u64;
        declared = declared.saturating_add(w.saturating_mul(h));
    }
    sigha_guardmax::note(sigha_guardmax::PDF_READ_DECODED_PIXELS, declared);
    if declared > MAX_DECODED_PIXELS {
        return Err(format!(
            "the page's {} image(s) declare {declared} pixels in all, past the limit of {MAX_DECODED_PIXELS} pixels",
            placements.len()
        ));
    }
    let mut decoded: Vec<(crate::pix::Pix, [f32; 6])> = Vec::new();
    for (id, m) in placements {
        let Some(stream) = stream_at(pdf, *id) else { return Ok(None) };
        match decode_image(pdf, &stream) {
            Some(img) => decoded.push((img, *m)),
            None => return Ok(None), 
        }
    }
    if decoded.is_empty() {
        return Ok(None);
    }
    
    let boxv = pdf_page_images::inherited(pdf, page, "CropBox")
        .or_else(|| pdf_page_images::inherited(pdf, page, "MediaBox"));
    let mut bx = [0.0f32, 0.0, 612.0, 792.0];
    if let Some(Obj::Array(a)) = boxv
        && a.len() == 4 {
            for (k, v) in a.iter().enumerate() {
                if let Some(f) = float_of(v) {
                    bx[k] = f;
                }
            }
        }
    let (x0, x1) = (bx[0].min(bx[2]), bx[0].max(bx[2]));
    let (y0, y1) = (bx[1].min(bx[3]), bx[1].max(bx[3]));
    let (pw, ph) = (x1 - x0, y1 - y0);
    
    let finish = |img: crate::pix::Pix| match rotate {
        90 => img.orient(6),
        180 => img.orient(3),
        270 => img.orient(8),
        _ => img,
    };
    
    if decoded.len() == 1 {
        let (img, m) = &decoded[0];
        let upright = m[1].abs() < 1e-3 && m[2].abs() < 1e-3 && m[0] > 0.0 && m[3] > 0.0;
        let covers = (m[0] - pw).abs() <= pw * 0.02 && (m[3] - ph).abs() <= ph * 0.02
            && (m[4] - x0).abs() <= pw * 0.02 && (m[5] - y0).abs() <= ph * 0.02;
        if upright && covers {
            return Ok(Some(finish(img.clone())));
        }
    }
    
    let mut s = 0.0f32;
    for (img, m) in &decoded {
        let wpt = (m[0] * m[0] + m[1] * m[1]).sqrt().max(1e-3);
        let hpt = (m[2] * m[2] + m[3] * m[3]).sqrt().max(1e-3);
        s = s.max(img.width() as f32 / wpt).max(img.height() as f32 / hpt);
    }
    if !(s > 0.0) {
        return Ok(None);
    }
    
    if max_px.is_finite() && pw * s * ph * s > max_px {
        s = (max_px / (pw * ph)).sqrt();
    }
    let cw = ((pw * s).round() as u32).clamp(1, 20000);
    let ch = ((ph * s).round() as u32).clamp(1, 20000);
    
    let total = u64::from(cw) * u64::from(ch);
    sigha_guardmax::note(sigha_guardmax::PDF_READ_CANVAS_PIXELS, total);
    if total > MAX_CANVAS_PIXELS {
        return Err(format!(
            "a page image would be {cw} by {ch} pixels ({total} in all), past the limit of {MAX_CANVAS_PIXELS} pixels"
        ));
    }
    let mut canvas = crate::pix::Rgb8::from_pixel(cw, ch, [255, 255, 255]);
    for (img, m) in &decoded {
        let det = m[0] * m[3] - m[1] * m[2];
        if det.abs() < 1e-9 {
            continue;
        }
        let rgb = img.to_rgb8();
        let (iw, ih) = (rgb.width() as f32, rgb.height() as f32);
        
        let corners = [(0.0f32, 0.0f32), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
        let mut minx = f32::MAX;
        let mut maxx = f32::MIN;
        let mut miny = f32::MAX;
        let mut maxy = f32::MIN;
        for (u, v) in corners {
            let px = u * m[0] + v * m[2] + m[4];
            let py = u * m[1] + v * m[3] + m[5];
            let dx = (px - x0) * s;
            let dy = (y1 - py) * s;
            minx = minx.min(dx);
            maxx = maxx.max(dx);
            miny = miny.min(dy);
            maxy = maxy.max(dy);
        }
        let (bx0, bx1) = ((minx.floor().max(0.0)) as u32, (maxx.ceil().min(cw as f32)) as u32);
        let (by0, by1) = ((miny.floor().max(0.0)) as u32, (maxy.ceil().min(ch as f32)) as u32);
        for dy in by0..by1 {
            for dx in bx0..bx1 {
                
                let px = x0 + (dx as f32 + 0.5) / s;
                let py = y1 - (dy as f32 + 0.5) / s;
                let (tx, ty) = (px - m[4], py - m[5]);
                let u = (tx * m[3] - ty * m[2]) / det;
                let v = (ty * m[0] - tx * m[1]) / det;
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                let sx = ((u * iw) as u32).min(rgb.width() - 1);
                let sy = (((1.0 - v) * ih) as u32).min(rgb.height() - 1);
                canvas.put_pixel(dx, dy, rgb.get_pixel(sx, sy));
            }
        }
    }
    Ok(Some(finish(crate::pix::Pix::Rgb8(canvas))))
}

/// One canvas, `cw x ch`, and the source image a page image is sampled from:
/// the memory of the picture being built. Not the sum of a page's images.
const MAX_CANVAS_PIXELS: u64 = 40_000_000;

/// The sum of every image declared on one page, before any of them is decoded:
/// the memory the page's images can ask for together. Not one canvas.
const MAX_DECODED_PIXELS: u64 = 40_000_000;

struct Cs {
    n: usize,
    
    palette: Option<Vec<u8>>,
}

fn stream_at(pdf: &Pdf, id: Oid) -> Option<Stream> {
    match pdf.object(id.0, id.1).ok().flatten()? {
        Obj::Stream(s) => Some(s),
        _ => { sigha_base::law!(catchall); None },
    }
}

fn cs_info(pdf: &Pdf, o: &Obj) -> Cs {
    let o = deref(pdf, o);
    match o {
        Obj::Name(n) => Cs {
            n: match n.as_str() {
                "DeviceRGB" | "CalRGB" | "RGB" => 3,
                "DeviceCMYK" | "CMYK" => 4,
                _ => 1,
            },
            palette: None,
        },
        Obj::Array(a) if !a.is_empty() => {
            let kind = match deref(pdf, &a[0]) {
                Obj::Name(n) => n,
                _ => String::new(),
            };
            match kind.as_str() {
                "ICCBased" => {
                    let n = a
                        .get(1)
                        .map(|x| deref(pdf, x))
                        .and_then(|x| match x {
                            Obj::Stream(st) => st.dict.int("N"),
                            _ => { sigha_base::law!(catchall); None },
                        })
                        .unwrap_or(3) as usize;
                    Cs { n, palette: None }
                }
                "CalRGB" => Cs { n: 3, palette: None },
                "CalGray" | "Separation" => Cs { n: 1, palette: None },
                "Indexed" | "I" => {
                    let base = a.get(1).map(|b| cs_info(pdf, b)).unwrap_or(Cs { n: 3, palette: None });
                    let hival = a.get(2).and_then(int_of).unwrap_or(255) as usize;
                    let table: Vec<u8> = match a.get(3).map(|t| deref(pdf, t)) {
                        Some(Obj::Str(s)) => s,
                        Some(Obj::Stream(st)) => pdf.decode_stream(&st).unwrap_or_else(|_| st.raw.clone()),
                        _ => Vec::new(),
                    };
                    
                    let entries = if base.n == 0 { 0 } else { table.len() / base.n };
                    let hival = hival.min(entries.saturating_sub(1));
                    let mut pal = Vec::with_capacity((hival + 1) * 3);
                    for i in 0..=hival {
                        let e = &table[(i * base.n).min(table.len())..((i + 1) * base.n).min(table.len())];
                        let rgb = to_rgb(e, base.n);
                        pal.extend_from_slice(&rgb);
                    }
                    Cs { n: 1, palette: Some(pal) }
                }
                _ => Cs { n: 3, palette: None },
            }
        }
        _ => Cs { n: 1, palette: None },
    }
}

fn to_rgb(px: &[u8], n: usize) -> [u8; 3] {
    match n {
        1 => [px.first().copied().unwrap_or(0); 3],
        3 => [px.first().copied().unwrap_or(0), px.get(1).copied().unwrap_or(0), px.get(2).copied().unwrap_or(0)],
        4 => {
            let g = |i: usize| px.get(i).copied().unwrap_or(0) as u32;
            let k = 255 - g(3);
            [((255 - g(0)) * k / 255) as u8, ((255 - g(1)) * k / 255) as u8, ((255 - g(2)) * k / 255) as u8]
        }
        _ => [0; 3],
    }
}

fn decode_map(pdf: &Pdf, obj: Option<&Obj>, n: usize) -> Option<Vec<(f32, f32)>> {
    let Obj::Array(a) = deref(pdf, obj?) else { return None };
    if n == 0 || a.len() < 2 * n {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    for c in 0..n {
        let lo = float_of(&deref(pdf, &a[2 * c]))?;
        let hi = float_of(&deref(pdf, &a[2 * c + 1]))?;
        out.push((lo, hi));
    }
    Some(out)
}

fn colour_key_ranges(pdf: &Pdf, obj: Option<&Obj>, n: usize) -> Option<Vec<(f32, f32)>> {
    let Obj::Array(a) = deref(pdf, obj?) else { return None };
    if n == 0 || a.len() < 2 * n {
        return None;
    }
    let mut out = Vec::with_capacity(n);
    for c in 0..n {
        let lo = float_of(&deref(pdf, &a[2 * c]))?;
        let hi = float_of(&deref(pdf, &a[2 * c + 1]))?;
        out.push((lo, hi));
    }
    Some(out)
}

fn key_alpha(samples: &[u8], n: usize, ranges: &[(f32, f32)]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() / n.max(1));
    for px in samples.chunks_exact(n.max(1)) {
        let inside = px.iter().enumerate().all(|(c, v)| {
            let t = *v as f32 / 255.0;
            let (lo, hi) = ranges.get(c).copied().unwrap_or((0.0, 1.0));
            t >= lo.min(hi) && t <= lo.max(hi)
        });
        out.push(if inside { 0 } else { 255 });
    }
    out
}

fn decoded_sample(v: u8, pair: Option<(f32, f32)>) -> u8 {
    match pair {
        None => v,
        Some((lo, hi)) => {
            let t = v as f32 / 255.0;
            ((lo + t * (hi - lo)).clamp(0.0, 1.0) * 255.0).round() as u8
        }
    }
}

fn apply_decode_map(pix: crate::pix::Pix, map: &[(f32, f32)]) -> crate::pix::Pix {
    use crate::pix::{L8, Pix, Rgb8};
    match pix {
        Pix::L8(l) => {
            let (w, h) = l.dimensions();
            let mut raw = l.into_raw();
            let pair = map.first().copied();
            for v in raw.iter_mut() {
                *v = decoded_sample(*v, pair);
            }
            Pix::L8(L8::from_raw(w, h, raw).expect("same size, same length"))
        }
        Pix::Rgb8(p) => {
            let (w, h) = p.dimensions();
            let mut raw = p.into_raw();
            for (i, v) in raw.iter_mut().enumerate() {
                *v = decoded_sample(*v, map.get(i % 3).copied());
            }
            Pix::Rgb8(Rgb8::from_raw(w, h, raw).expect("same size, same length"))
        }
        other => other,
    }
}

pub(crate) fn decode_image(pdf: &Pdf, stream: &Stream) -> Option<crate::pix::Pix> {
    decode_image_with_key(pdf, stream).ok().map(|(pix, _)| pix)
}

pub(crate) fn decode_image_with_key(
    pdf: &Pdf,
    stream: &Stream,
) -> Result<(crate::pix::Pix, Option<Vec<u8>>), String> {
    
    let dw = stream.dict.get("Width").and_then(int_of);
    let dh = stream.dict.get("Height").and_then(int_of);
    if let (Some(w), Some(h)) = (dw, dh) {
        sigha_guardmax::note(
            sigha_guardmax::PDF_READ_IMAGE_SIDE,
            w.max(h).max(0) as u64,
        );
        if w <= 0 || h <= 0 || w > u32::MAX as i64 || h > u32::MAX as i64 {
            return Err(format!(
                "the picture declares {w}x{h}, which is not a size a picture can have, so it is not drawn"
            ));
        }
        
        if let Err(why) = crate::util::check_pixels("pdf image", w as u32, h as u32) {
            return Err(format!("the picture declares {w}x{h}, so it is not drawn: {why}"));
        }
    }
    let filter = filter_name(stream);
    if filter.split(',').next_back() == Some("DCTDecode") {
        
        if filter.split(',').next_back() == Some("DCTDecode") {
            
            let jpeg = pdf
                .decode_stream(stream)
                .map_err(|e| format!("the JPEG's data could not be unwrapped: {e}"))?;
            let pix = crate::jpeg_read::decode(&jpeg)
                .map_err(|e| format!("the JPEG did not decode: {e}"))?;
            
            let n = stream
                .dict
                .get("ColorSpace")
                .map(|o| cs_info(pdf, o).n)
                .unwrap_or(1);
            if n == 4 {
                return Ok((pix, None));
            }
            let pix = match decode_map(pdf, stream.dict.get("Decode"), n) {
                Some(map) => apply_decode_map(pix, &map),
                None => pix,
            };
            
            let key = colour_key_ranges(pdf, stream.dict.get("Mask"), n).map(|r| {
                let raw = pix.to_rgb8().into_raw();
                let samples: Vec<u8> = if n == 1 { raw.chunks(3).map(|c| c[0]).collect() } else { raw };
                key_alpha(&samples, n, &r)
            });
            return Ok((pix, key));
        }
        return Err(format!(
            "the picture's filter is {filter}, which is a JPEG this reader does not open"
        ));
    }
    if filter.contains("JPXDecode") || (filter.contains("JBIG2Decode") && filter != "JBIG2Decode") {
        return Err(format!(
            "the picture's filter is {filter}: this reader does not open JPX, and a JBIG2 stream behind another filter is not read"
        ));
    }
    let raw = if filter == "JBIG2Decode" {
        decode_jbig2(pdf, stream).ok_or_else(|| {
            "the JBIG2 picture did not decode".to_string()
        })?
    } else if filter == "CCITTFaxDecode" {
        decode_ccitt(pdf, stream).ok_or_else(|| {
            "the CCITT picture did not decode".to_string()
        })?
    } else if filter.contains("CCITTFaxDecode") {
        return Err(format!(
            "the picture's filter is {filter}: a CCITT stream behind another filter is not read"
        ));
    } else {
        pdf.decode_stream(stream)
            .map_err(|e| format!("the picture's data could not be unwrapped: {e}"))?
    };
    let w = stream
        .dict
        .get("Width")
        .and_then(int_of)
        .ok_or_else(|| "the picture has no /Width, so its samples have no shape".to_string())?
        as usize;
    let h = stream
        .dict
        .get("Height")
        .and_then(int_of)
        .ok_or_else(|| "the picture has no /Height, so its samples have no shape".to_string())?
        as usize;
    if w == 0 || h == 0 {
        return Err(format!("the picture declares {w}x{h}, so it is not drawn"));
    }
    let is_mask = matches!(stream.dict.get("ImageMask"), Some(Obj::Bool(true)));
    let bpc = if is_mask {
        1
    } else {
        stream.dict.get("BitsPerComponent").and_then(int_of).unwrap_or(8) as usize
    };
    let cs = if is_mask {
        Cs { n: 1, palette: None }
    } else {
        stream.dict.get("ColorSpace").map(|o| cs_info(pdf, o)).unwrap_or(Cs { n: 1, palette: None })
    };
    let n = cs.n;
    let stride = (w * n * bpc).div_ceil(8);
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return Err(format!(
            "the picture declares {bpc} bits per component, and this reader reads 1, 2, 4, 8 and 16"
        ));
    }
    if raw.len() < stride * h {
        return Err(format!(
            "the picture is {w}x{h} at {bpc} bits per component, which needs {} bytes of samples, and its data is {} bytes",
            stride * h,
            raw.len()
        ));
    }
    let map = decode_map(pdf, stream.dict.get("Decode"), n);
    
    let max = (1u32 << bpc.min(8)) - 1;
    let mut samples = Vec::with_capacity(w * h * n);
    for y in 0..h {
        let row = &raw[y * stride..(y + 1) * stride];
        for i in 0..w * n {
            let v: u32 = match bpc {
                8 => row[i] as u32,
                16 => row[i * 2] as u32,
                _ => {
                    let bit = i * bpc;
                    ((row[bit / 8] as u32) >> (8 - bpc - (bit % 8))) & max
                }
            };
            let v = if cs.palette.is_some() || bpc >= 8 { v } else { v * 255 / max };
            sigha_guardmax::note(sigha_guardmax::PDF_READ_SAMPLE_SCALE, u64::from(v));
            
            let v = match (cs.palette.is_some(), &map) {
                (false, Some(m)) => decoded_sample(v.min(255) as u8, m.get(i % n).copied()) as u32,
                _ => v.min(255),
            };
            samples.push(v as u8);
        }
    }
    
    let key = match cs.palette {
        Some(_) => None,
        None => colour_key_ranges(pdf, stream.dict.get("Mask"), n).map(|r| key_alpha(&samples, n, &r)),
    };
    if let Some(pal) = &cs.palette {
        let mut rgb = Vec::with_capacity(w * h * 3);
        for &i in &samples {
            let k = (i as usize * 3).min(pal.len().saturating_sub(3));
            rgb.extend_from_slice(&pal[k..k + 3]);
        }
        return crate::pix::Rgb8::from_raw(w as u32, h as u32, rgb)
            .map(|p| (crate::pix::Pix::Rgb8(p), key))
            .ok_or_else(|| format!("the picture is {w}x{h} and its palette samples do not fill it"));
    }
    let too_big = || format!("the picture is {w}x{h} and its samples do not fill it");
    let made = match n {
        1 => crate::pix::L8::from_raw(w as u32, h as u32, samples)
            .map(crate::pix::Pix::L8)
            .ok_or_else(too_big)?,
        3 => crate::pix::Rgb8::from_raw(w as u32, h as u32, samples)
            .map(crate::pix::Pix::Rgb8)
            .ok_or_else(too_big)?,
        4 => {
            let mut rgb = Vec::with_capacity(w * h * 3);
            for px in samples.as_chunks::<4>().0 {
                rgb.extend_from_slice(&to_rgb(px, 4));
            }
            crate::pix::Rgb8::from_raw(w as u32, h as u32, rgb)
                .map(crate::pix::Pix::Rgb8)
                .ok_or_else(too_big)?
        }
        _ => {
            return Err(format!(
                "the picture has {n} components, and this reader draws 1, 3 and 4"
            ))
        }
    };
    Ok((made, key))
}

fn decode_jbig2(pdf: &Pdf, stream: &Stream) -> Option<Vec<u8>> {
    let w = stream.dict.get("Width").and_then(int_of)? as usize;
    let h = stream.dict.get("Height").and_then(int_of)? as usize;
    let parms = match stream.dict.get("DecodeParms").map(|o| deref(pdf, o)) {
        Some(Obj::Dict(d)) => Some(d),
        Some(Obj::Array(a)) => a.first().and_then(|o| match deref(pdf, o) {
            Obj::Dict(d) => Some(d),
            _ => { sigha_base::law!(catchall); None },
        }),
        _ => { sigha_base::law!(catchall); None },
    };
    let globals: Option<Vec<u8>> = parms.as_ref().and_then(|p| {
        let (n, g) = match p.get("JBIG2Globals")? {
            Obj::Ref(n, g) => (*n, *g),
            _ => return None,
        };
        let st = match pdf.object(n, g).ok().flatten()? {
            Obj::Stream(s) => s,
            _ => return None,
        };
        Some(pdf.decode_stream(&st).unwrap_or_else(|_| st.raw.clone()))
    });
    crate::jbig2::decode(&pdf.decode_stream(stream).ok()?, globals.as_deref(), w, h)
}

fn decode_ccitt(pdf: &Pdf, stream: &Stream) -> Option<Vec<u8>> {
    let parms = stream.dict.get("DecodeParms").or_else(|| stream.dict.get("DP")).map(|o| deref(pdf, o));
    let dict = match parms {
        Some(Obj::Dict(d)) => Some(d),
        Some(Obj::Array(a)) => a.first().and_then(|x| match deref(pdf, x) {
            Obj::Dict(d) => Some(d),
            _ => { sigha_base::law!(catchall); None },
        }),
        _ => { sigha_base::law!(catchall); None },
    };
    let int = |key: &str, default: i64| -> i64 {
        dict.as_ref().and_then(|d| d.get(key)).map(|o| deref(pdf, o)).and_then(|o| int_of(&o)).unwrap_or(default)
    };
    let flag = |key: &str| -> bool {
        matches!(dict.as_ref().and_then(|d| d.get(key)).map(|o| deref(pdf, o)), Some(Obj::Bool(true)))
    };
    let width = stream.dict.get("Width").and_then(int_of)?;
    let height = stream.dict.get("Height").and_then(int_of)?;
    let columns = int("Columns", 1728);
    if columns != width || columns <= 0 {
        return None;
    }
    let rows = int("Rows", height).max(0) as usize;
    let rows = if rows == 0 { height as usize } else { rows };
    crate::ccitt::decode(
        &pdf.decode_stream(stream).ok()?,
        int("K", 0) as i32,
        columns as usize,
        rows.max(height as usize),
        flag("BlackIs1"),
        flag("EncodedByteAlign"),
    )
}

fn filter_name(stream: &Stream) -> String {
    match stream.dict.get("Filter") {
        Some(Obj::Name(n)) => n.clone(),
        Some(Obj::Array(a)) => a
            .iter()
            .filter_map(|o| match o {
                Obj::Name(n) => Some(n.clone()),
                _ => { sigha_base::law!(catchall); None },
            })
            .collect::<Vec<_>>()
            .join(","),
        _ => String::new(),
    }
}

pub fn page_to_image(doc: &crate::pdf_raster::Doc, page: usize, dpi: u32, tmpdir: &str) -> Res<String> {
    std::fs::create_dir_all(tmpdir).map_err(|e| format!("{}: {}", tmpdir, e))?;
    let (raster, _stats) = doc
        .render(page, dpi, None)
        .map_err(|e| format!("{}: page {}: {}", doc.path(), page, e))?;
    let out = std::path::Path::new(tmpdir).join(format!("ocrpage-{:03}.png", page));
    let out_s = out.to_string_lossy().to_string();
    save_page(&raster, &out_s)?;
    Ok(out_s)
}

fn is_unreadable_char(c: char) -> bool {
    let u = c as u32;
    sigha_guardmax::note(sigha_guardmax::PDF_READ_UNREADABLE_CHAR, u64::from(u));
    u == 0xFFFD || (0xE000..=0xF8FF).contains(&u) || (u < 0x20 && c != '\n' && c != '\t')
}

pub fn unreadable_chars(s: &str) -> usize {
    s.chars().filter(|c| is_unreadable_char(*c)).count()
}

fn text_ok_over(s: &str, min: usize) -> bool {
    let n = s.chars().filter(|c| !c.is_whitespace()).count();
    if n < min {
        return false;
    }
    (unreadable_chars(s) as f32) < 0.05 * n as f32
}

pub fn page_text(pages: &[TextPageOutcome], index: usize) -> String {
    match pages.get(index).map(|p| &p.outcome) {
        Some(PageBody::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

pub fn cause_note(cause: PageCause) -> String {
    match cause {
        PageCause::MissingFont => {
            "text is drawn with a font the page does not have, so its codes cannot be decoded".to_string()
        }
        PageCause::ContentStreamUnreadable => "the page's content stream could not be read".to_string(),
        PageCause::NestingRefused => format!(
            "the text is nested deeper than this reader follows ({} nested forms), so its text was not read",
            sigha_formats::pdf_text::MAX_FORM_DEPTH
        ),
    }
}

/// Whether the reader stopped at its nesting cap on any page. Asked before a
/// refusal is worded: the cap is the reader's own limit, and a refusal that
/// says the page has no text sends the person after the wrong thing.
pub fn nesting_stopped(pages: &[TextPageOutcome]) -> bool {
    pages.iter().any(|p| matches!(p.outcome, PageBody::Failed(PageCause::NestingRefused)))
}

pub fn failed_pages(pages: &[TextPageOutcome]) -> Vec<(u32, PageCause)> {
    pages
        .iter()
        .filter_map(|p| match p.outcome {
            PageBody::Failed(cause) => Some((p.page, cause)),
            _ => { sigha_base::law!(catchall); None },
        })
        .collect()
}

/// What a whole file's text read amounted to: whether the cross-reference had
/// to be rebuilt, and what the reader had to guess on the way. The route passes
/// these on instead of dropping them here.
pub struct TextReport {
    pub rebuilt: bool,
    pub warnings: Vec<sigha_formats::warn::Warning>,
    /// Characters the reader was asked to read and could not, and how many it
    /// was asked for. Carried out of the read so that a page whose text is a
    /// fraction of what was drawn is said to be that much shorter: a count, not
    /// a threshold, because a cut-off would turn a fact into a verdict.
    pub dropped: usize,
    pub total: usize,
}

impl TextReport {
    fn nothing() -> TextReport {
        TextReport { rebuilt: false, warnings: Vec::new(), dropped: 0, total: 0 }
    }
}

pub fn page_texts(path: &str) -> (Vec<TextPageOutcome>, TextReport) {
    let Ok(bytes) = std::fs::read(path) else {
        return (Vec::new(), TextReport::nothing());
    };
    match sigha_formats::pdf_text::extract_pages(&bytes) {
        Ok((p, stats)) => (
            p,
            TextReport {
                rebuilt: stats.rebuilt,
                warnings: stats.warnings(),
                dropped: stats.dropped(),
                total: stats.codes,
            },
        ),
        Err(_) => (Vec::new(), TextReport::nothing()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LayerVerdict {
    
    Good,
    
    Absent,
    
    Garbage,
    
    WrongScript { wanted: String },
}

pub const PAGE_MIN_CHARS: usize = 8;

/// Page numbers as a sentence: "page 3", "pages 1 and 7", "pages 1, 7 and 12".
///
/// A document that converts some pages and cannot read others has to say which
/// ones, because a count tells a person nothing they can act on: the number of
/// the page is what they take to the scanner or to the installer.
pub fn pages_list(pages: &[usize]) -> String {
    match pages {
        [] => String::new(),
        [one] => format!("page {one}"),
        [a, b] => format!("pages {a} and {b}"),
        many => {
            let head: Vec<String> =
                many[..many.len() - 1].iter().map(|n| n.to_string()).collect();
            format!("pages {} and {}", head.join(", "), many[many.len() - 1])
        }
    }
}

fn wanted_script(lang: &str) -> Option<(fn(char) -> bool, &'static str)> {
    let has = |code: &str| lang.split('+').any(|l| l.trim().eq_ignore_ascii_case(code));
    if has("ara") {
        return Some((crate::script::is_arabic_letter, "Arabic"));
    }
    None
}

pub fn layer_verdict(text: &str, lang: &str) -> LayerVerdict {
    let n = text.chars().filter(|c| !c.is_whitespace()).count();
    if n == 0 {
        return LayerVerdict::Absent;
    }
    sigha_guardmax::note(sigha_guardmax::PDF_READ_PAGE_CHARS, n as u64);
    if n < PAGE_MIN_CHARS {
        return LayerVerdict::Absent;
    }
    if !text_ok_over(text, PAGE_MIN_CHARS) {
        return LayerVerdict::Garbage;
    }
    if let Some((in_script, name)) = wanted_script(lang)
        && !text.chars().any(in_script) {
            return LayerVerdict::WrongScript {
                wanted: name.to_string(),
            };
        }
    LayerVerdict::Good
}

pub fn extract_text_best(path: &str) -> Res<String> {
    let _prof = crate::prof::guard(crate::prof::PARSE);
    
    Ok(crate_text(path).unwrap_or_default())
}


#[cfg(test)]
mod text_report_tests {
    use super::*;

    /// One page whose three text bytes have no glyph in the standard table, so
    /// the reader has to guess all of them.
    fn guessed_pdf() -> Vec<u8> {
        let content = "BT /F1 12 Tf 1 0 0 1 72 700 Tm <818283> Tj ET";
        let mut out = String::new();
        out.push_str("%PDF-1.4\n");
        out.push_str("1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n");
        out.push_str("2 0 obj\n<</Type/Pages/Kids[3 0 R]/Count 1>>\nendobj\n");
        out.push_str("3 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<</Font<</F1 4 0 R>>>>/Contents 5 0 R>>\nendobj\n");
        out.push_str("4 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>\nendobj\n");
        out.push_str(&format!(
            "5 0 obj\n<</Length {}>>\nstream\n{}\nendstream\nendobj\n",
            content.len(),
            content
        ));
        out.push_str("trailer\n<</Root 1 0 R>>\n%%EOF\n");
        out.into_bytes()
    }

    #[test]
    fn the_report_carries_what_the_reader_guessed() {
        let dir = std::env::temp_dir().join(format!("sigha-text-report-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temp directory");
        let path = dir.join("guessed.pdf");
        std::fs::write(&path, guessed_pdf()).expect("the fixture is written");
        let (pages, report) = page_texts(&path.to_string_lossy());
        assert!(!pages.is_empty(), "the page still reads");
        assert!(
            report
                .warnings
                .iter()
                .any(|w| matches!(w, sigha_formats::warn::Warning::TextGuessed { .. })),
            "the guesses are reported rather than dropped: {:?}",
            report.warnings
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same page with a font that defines its three characters: a clean
    /// read, which has no loss to report.
    fn clean_pdf() -> Vec<u8> {
        let content = "BT /F1 12 Tf 1 0 0 1 72 700 Tm (ABC) Tj ET";
        let mut out = String::new();
        out.push_str("%PDF-1.4\n");
        out.push_str("1 0 obj\n<</Type/Catalog/Pages 2 0 R>>\nendobj\n");
        out.push_str("2 0 obj\n<</Type/Pages/Kids[3 0 R]/Count 1>>\nendobj\n");
        out.push_str("3 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<</Font<</F1 4 0 R>>>>/Contents 5 0 R>>\nendobj\n");
        out.push_str("4 0 obj\n<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>\nendobj\n");
        out.push_str(&format!(
            "5 0 obj\n<</Length {}>>\nstream\n{}\nendstream\nendobj\n",
            content.len(),
            content
        ));
        out.push_str("trailer\n<</Root 1 0 R>>\n%%EOF\n");
        out.into_bytes()
    }

    #[test]
    fn the_report_carries_how_much_of_the_text_could_not_be_read() {
        let dir = std::env::temp_dir().join(format!("sigha-text-loss-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a temp directory");
        let lost = dir.join("guessed.pdf");
        std::fs::write(&lost, guessed_pdf()).expect("the fixture is written");
        let (_pages, report) = page_texts(&lost.to_string_lossy());
        assert_eq!(report.total, 3, "three codes are drawn: {:?}", report.total);
        assert_eq!(report.dropped, 3, "and all three were guessed: {:?}", report.dropped);
        let clean = dir.join("clean.pdf");
        std::fs::write(&clean, clean_pdf()).expect("the fixture is written");
        let (_pages, report) = page_texts(&clean.to_string_lossy());
        assert_eq!(report.total, 3, "three codes are drawn here too: {:?}", report.total);
        assert_eq!(report.dropped, 0, "and none of them was lost: {:?}", report.dropped);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
