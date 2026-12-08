//! Exporting a drawing: a page of pixels, and the table of what the file lost.
//!
//! A drawing is geometry, so an export is not a screenshot of a window: the page
//! is the drawing's own bound at the width asked for, drawn from the same command
//! list the window draws, so what a person exports is what they were looking at.
//! A second path to a page would disagree with the first, and the disagreement
//! would be found by a user rather than by a test.
//!
//! The losses travel with the page. The reader counted what it could not carry
//! when it read the file, and that count is the table written beside the export:
//! a drawing that lost its hatching and its dimension text says so in writing,
//! rather than looking complete.

use std::path::Path;

use crate::base::draw::{Drawing, Report, aci::Background, view::View};
use crate::gfx_backend::Backend;
use crate::pix::{Pix, Rgba8};
use crate::wui::cad::page_commands;
use crate::base::font::Font;
use crate::wui::tree::Size;

/// How wide an exported page is when the caller does not say.
pub const DEFAULT_PX: u32 = 2400;


/// The face text is placed with, and the name the loss table calls it.
///
/// A DXF names a font and carries none, so every text record is drawn with this
/// face or with nothing. Loaded once: a window redraws many times a second and a
/// font parse per frame is a stall a person can feel.
pub struct TextFace {
    pub font: Font,
    pub label: &'static str,
    /// What the loss table says about every text record drawn with it.
    pub reason: &'static str,
}

pub fn text_face() -> Option<&'static TextFace> {
    use std::sync::OnceLock;
    static FACE: OnceLock<Option<TextFace>> = OnceLock::new();
    FACE.get_or_init(|| {
        let face = crate::font_source::face(crate::font_source::Slot::Latin).ok()?;
        let font = Font::parse(&face.bytes).ok()?;
        let stem = Path::new(&face.origin)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "a substituted face".to_string());
        // The label lives as long as the process, because the loss table's bucket
        // carries a `&'static str` and the face is loaded once.
        let label: &'static str = Box::leak(stem.into_boxed_str());
        let reason: &'static str = Box::leak(
            format!(
                "placed with {label} substituted for the font the style names, which the file does not carry"
            )
            .into_boxed_str(),
        );
        Some(TextFace { font, label, reason })
    })
    .as_ref()
}

/// The page a drawing exports as, at the width asked for and the drawing's own
/// aspect: a drawing is not a photograph and does not get cropped to a shape.
///
/// Returns the pixels, and the size they came out at.
pub fn page(drawing: &Drawing, px_w: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let extents = drawing
        .drawn_extents_with_face(text_face().map(|t| &t.font))
        .or(drawing.extents)
        .unwrap_or(([0.0, 0.0], [1.0, 1.0]));
    let (lo, hi) = extents;
    let span_x = (hi[0] - lo[0]).abs().max(1e-9);
    let span_y = (hi[1] - lo[1]).abs().max(1e-9);
    let w = px_w.max(64);
    // No margin: the page is the drawing's bound exactly. A stroke is a quad half
    // a pixel wider than its centre line, so the edge of the page carries geometry
    // at -0.09 of a pixel and past the right edge by the same; that used to stop
    // the rasteriser, and the raster series clamps the span instead. A margin here
    // would compensate for a defect that no longer exists and hide the next one.
    let margin = 0.0;
    let h = ((((w as f64 - 2.0 * margin) * span_y / span_x).ceil() as u32) + 2 * margin as u32)
        .clamp(64, 40_000);
    let view = View::fit(extents, w as f64, h as f64, margin);
    let cmds = page_commands(
        drawing,
        &view,
        Size { w: w as f32, h: h as f32 },
        [1.0, 1.0, 1.0, 1.0],
        Background::Light,
        1.0,
    );
    let mut gfx = crate::gfx_cpu::CpuBackend::headless(w, h);
    let rgba = gfx.render_offscreen(&cmds, 1.0, [1.0, 1.0, 1.0, 1.0])?;
    Ok((rgba, w, h))
}

/// Write the page as an image, in whatever format the path's extension names.
pub fn write_image(drawing: &Drawing, path: &Path, px_w: u32) -> Result<(u32, u32), String> {
    let (rgba, w, h) = page(drawing, px_w)?;
    let pix = Rgba8::from_raw(w, h, rgba).ok_or_else(|| "page buffer size mismatch".to_string())?;
    crate::imgconv::save_pix(&Pix::Rgba8(pix), &path.to_string_lossy())?;
    Ok((w, h))
}

/// Write the page as a vector PDF.
///
/// A drawing in a PDF is strokes, not pixels: a line stays a line at any zoom, and
/// the file stays small because a wall is two numbers and not a run of grey
/// squares. The page is the drawing's own aspect, and the page's y axis is
/// flipped once, here, because a PDF's y goes up and a drawing's screen y does
/// not.
///
/// No font is embedded. Text is placed with a substituted face and written as the
/// outline of each glyph, so the page carries the letters' shapes and not a font:
/// a reader cannot select the text, and the loss table names the face that drew it.
pub fn write_pdf(drawing: &Drawing, path: &Path, page_w_pt: f32) -> Result<(f32, f32), String> {
    let extents = drawing
        .drawn_extents_with_face(text_face().map(|t| &t.font))
        .or(drawing.extents)
        .unwrap_or(([0.0, 0.0], [1.0, 1.0]));
    let (lo, hi) = extents;
    let span_x = (hi[0] - lo[0]).abs().max(1e-9);
    let span_y = (hi[1] - lo[1]).abs().max(1e-9);
    let w = page_w_pt.max(72.0);
    let h = (w as f64 * span_y / span_x) as f32;
    let view = View::fit(extents, w as f64, h as f64, 0.0);
    let mut lines = Vec::new();
    // One pixel at the raster width the image export uses, so the page and the
    // image weigh a line the same way.
    let line_px = (w as f64 / 1600.0).max(0.05);
    for (layer, color, quad) in view.strokes(drawing, line_px) {
        let ink = drawing.ink(layer, color, Background::Light);
        let mid = |a: [f64; 2], b: [f64; 2]| ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
        let (x0, y0) = mid(quad[0], quad[3]);
        let (x1, y1) = mid(quad[1], quad[2]);
        // The quad's short edge is its width, whichever way round the corners
        // arrive; the long edge is the length of the stroke.
        let edge = |a: [f64; 2], b: [f64; 2]| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let dw = edge(quad[0], quad[1]).min(edge(quad[1], quad[2]));
        lines.push(crate::pdf_write::PageLine {
            x0: x0 as f32,
            y0: h - y0 as f32,
            x1: x1 as f32,
            y1: h - y1 as f32,
            w: dw as f32,
            rgb: ink,
        });
    }
    // Text is filled, not stroked: the contours go in as closed paths so a letter
    // is a shape with its counters open, and the page stays small because a glyph
    // is a few dozen points instead of a run of quads.
    let mut fills = Vec::new();
    if let Some(face) = text_face() {
        for (layer, color, contours) in crate::base::draw::face::text_contours(&face.font, drawing) {
            let ink = drawing.ink(layer, color, Background::Light);
            // One path per text record, every contour a subpath of it: the winding
            // rule then cancels a counter against the contour around it.
            let subpaths: Vec<Vec<(f32, f32)>> = contours
                .iter()
                .filter(|c| c.len() > 2)
                .map(|c| {
                    c.iter()
                        .map(|p| {
                            let s = view.to_screen(*p);
                            (s[0] as f32, h - s[1] as f32)
                        })
                        .collect()
                })
                .collect();
            if !subpaths.is_empty() {
                fills.push(crate::pdf_write::PageFill { subpaths, rgb: ink });
            }
        }
    }
    crate::pdf_write::render_page_filled(&lines, &fills, (w, h), &path.to_string_lossy())?;
    Ok((w, h))
}

/// The losses the reader recorded, as the table that travels with the export.
pub fn loss_table(report: &Report, drawing: &Drawing) -> String {
    // The partition, not the exception list: every record in one bucket, the total
    // at the top, and the sum printed so a person can check the arithmetic.
    crate::base::draw::account::account_with_face(drawing, report, text_face().map(|t| t.label)).text()
}

/// Write the loss table beside the page.
pub fn write_loss_table(report: &Report, drawing: &Drawing, path: &Path) -> Result<(), String> {
    std::fs::write(path, loss_table(report, drawing)).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::draw::dxf;

    fn floorplan() -> (Drawing, Report) {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/harness/fixtures/draw/floorplan.dxf");
        let bytes = std::fs::read(path).expect("the fixture is in the tree");
        dxf::read(&bytes).expect("the fixture reads")
    }

    #[test]
    fn a_real_drawing_exports_a_page_that_is_inked_and_not_solid() {
        let (drawing, _) = floorplan();
        let (rgba, w, h) = page(&drawing, 1000).expect("a page");
        assert_eq!(rgba.len(), (w as usize) * (h as usize) * 4);
        let total = (w as usize) * (h as usize);
        let inked = rgba.chunks(4).filter(|p| p[0] < 240 || p[1] < 240 || p[2] < 240).count();
        assert!(inked * 100 > total, "a plan inks more than one percent of its page: {inked} of {total}");
        assert!(inked * 4 < total, "and it is not a solid block: {inked} of {total}");
    }

    #[test]
    fn the_page_keeps_the_drawings_aspect_rather_than_a_paper_shape() {
        let (drawing, _) = floorplan();
        let (lo, hi) = drawing
            .drawn_extents_with_face(text_face().map(|t| &t.font))
            .expect("a real plan has a bound");
        let want = (hi[1] - lo[1]) / (hi[0] - lo[0]);
        let (_, w, h) = page(&drawing, 800).expect("a page");
        let got = (h as f64) / (w as f64);
        assert!((got - want).abs() < 0.01, "aspect {got} against the drawing's {want}");
    }

    #[test]
    fn the_page_is_the_drawings_bound_and_the_origin_is_its_corner() {
        let (drawing, _) = floorplan();
        let (lo, hi) = drawing
            .drawn_extents_with_face(text_face().map(|t| &t.font))
            .expect("a real plan has a bound");
        let (rgba, w, h) = page(&drawing, 800).expect("a page");
        // No margin, and no tolerance: the height is the bound's aspect at this
        // width and nothing else. A margin taken off the width and added back to
        // the height moves this by whole pixels, so it is caught here.
        let want_h = (w as f64 * (hi[1] - lo[1]) / (hi[0] - lo[0])).ceil() as u32;
        assert_eq!(h, want_h, "the page is the drawing's bound at {w} px");
        // And the bound reaches the page's edge: a margin would leave the edge
        // column blank, which is what this counts.
        let inked_in_column_0 = (0..h as usize).any(|y| {
            let i = y * w as usize * 4;
            rgba[i] < 240 || rgba[i + 1] < 240 || rgba[i + 2] < 240
        });
        assert!(inked_in_column_0, "the drawing's left edge is the page's left edge, so column 0 carries ink");
    }

    #[test]
    fn a_drawing_exports_a_vector_pdf_whose_stroke_count_is_the_drawings() {
        let (drawing, _) = floorplan();
        let dir = std::env::temp_dir().join(format!("sigha-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("floorplan.pdf");
        let (w, h) = write_pdf(&drawing, &path, 842.0).expect("a pdf");
        let text = std::fs::read_to_string(&path).expect("read back");
        assert!(text.starts_with("%PDF-1.4"), "a pdf header");
        assert!(text.trim_end().ends_with("%%EOF"), "a pdf trailer");
        assert!(w > 800.0 && h > 100.0, "page {w} by {h}");
        // Every quad is one stroke, and every stroke is one path in the stream.
        let strokes = text.matches(" l S\n").count();
        let view = View::fit(
            drawing.drawn_extents_with_face(text_face().map(|t| &t.font)).expect("a bound"),
            w as f64,
            h as f64,
            0.0,
        );
        assert_eq!(strokes, view.strokes(&drawing, 1.0).len(), "one path per stroke");
        // And the text is on the page as filled shapes rather than as strokes, which
        // is what keeps a letter a letter: one closed path per glyph contour.
        let fills = text.matches("\nf\n").count();
        assert!(fills > 50, "text arrives as filled paths, got {fills}");
        // One path per text record, its glyph contours as subpaths of it: filled
        // one contour at a time, a letter's counter comes out as a filled disc.
        assert!(text.matches("h\n").count() > fills, "contours are subpaths of one path");
        // The page is numbers, not pixels - but text makes it big numbers: every
        // glyph outline is flattened and stroked, so this plan is 9.2 MB where it
        // was 300 KB. The bound is set above that on purpose rather than tightened
        // around it: the number to bring down is the flattening, and a test that
        // pretends otherwise would hide the cost instead of recording it.
        assert!(text.len() < 12_000_000, "{} bytes", text.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_loss_table_travels_with_the_export_and_names_what_is_missing() {
        let (drawing, report) = floorplan();
        let dir = std::env::temp_dir().join(format!("sigha-loss-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("floorplan.loss.txt");
        write_loss_table(&report, &drawing, &path).expect("written");
        let text = std::fs::read_to_string(&path).expect("read back");
        // The table is a partition: it prints the total, and it refuses to print
        // unless its own buckets add up to that total.
        assert!(text.contains("closed: "), "{text}");
        assert!(text.contains("reached, not drawn"), "{text}");
        assert!(text.contains("hatch"), "{text}");
        assert!(text.contains("not reached from model space"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
