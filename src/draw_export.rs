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
use crate::wui::tree::Size;

/// How wide an exported page is when the caller does not say.
pub const DEFAULT_PX: u32 = 2400;

/// The page a drawing exports as, at the width asked for and the drawing's own
/// aspect: a drawing is not a photograph and does not get cropped to a shape.
///
/// Returns the pixels, and the size they came out at.
pub fn page(drawing: &Drawing, px_w: u32) -> Result<(Vec<u8>, u32, u32), String> {
    let extents = drawing.drawn_extents().or(drawing.extents).unwrap_or(([0.0, 0.0], [1.0, 1.0]));
    let (lo, hi) = extents;
    let span_x = (hi[0] - lo[0]).abs().max(1e-9);
    let span_y = (hi[1] - lo[1]).abs().max(1e-9);
    let w = px_w.max(64);
    // Two pixels of margin, not for looks: a stroke is a quad half a pixel wider
    // than its centre line, so a drawing fitted to the page exactly puts geometry
    // at -0.5, and the rasteriser's band arithmetic does not take negative rows.
    let margin = 2.0;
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

/// The losses the reader recorded, as the table that travels with the export.
pub fn loss_table(report: &Report, drawing: &Drawing) -> String {
    report.view_loss_table(drawing)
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
        let (lo, hi) = drawing.drawn_extents().expect("a real plan has a bound");
        let want = (hi[1] - lo[1]) / (hi[0] - lo[0]);
        let (_, w, h) = page(&drawing, 800).expect("a page");
        let got = (h as f64) / (w as f64);
        assert!((got - want).abs() < 0.01, "aspect {got} against the drawing's {want}");
    }

    #[test]
    fn the_loss_table_travels_with_the_export_and_names_what_is_missing() {
        let (drawing, report) = floorplan();
        let dir = std::env::temp_dir().join(format!("sigha-loss-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("floorplan.loss.txt");
        write_loss_table(&report, &drawing, &path).expect("written");
        let text = std::fs::read_to_string(&path).expect("read back");
        assert!(text.contains("not stroked"), "{text}");
        assert!(text.contains("hatch") || text.contains("fill"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
