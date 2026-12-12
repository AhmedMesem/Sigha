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

use fileconv::draw::{Drawing, Report, aci::Background, view::View};
use crate::gfx_backend::Backend;
use fileconv::pix::{Pix, Rgba8};
use crate::cad::page_commands;
use fileconv::text::font::Font;
use crate::tree::Size;

/// How wide an exported page is when the caller does not say.
pub const DEFAULT_PX: u32 = 2400;

/// The raster width a line's floor is one pixel of, in both exports.
///
/// One constant and not two, because the defect this replaced was two: the page
/// floored at one pixel of a 1600 px raster while the image export's default was
/// 2400 px, so the comment promising that they weigh a line the same was true of
/// a width neither export used.
const WEIGHT_RASTER_PX: f64 = DEFAULT_PX as f64;

/// The thinnest a line is drawn, in the caller's own device unit.
///
/// Half a pixel of the reference raster, expressed in the unit the caller is
/// working in: 0.5 px for a pixel raster of that width, and `page / (2 x 2400)`
/// points for a page. One function and not a constant, because a constant is a
/// number that means half a pixel to one caller and half a point to another.
///
/// The residual, stated rather than fixed: the floor is half a pixel of the
/// reference raster and not of the raster the caller actually asked for, so a
/// 1600 px image floors at 0.33 of its own pixels. That is the same residual the
/// one-pixel floor had, and it is what keeps the page and a default image equal.
fn weight_floor(unit_width: f64) -> f64 {
    0.5 * unit_width / WEIGHT_RASTER_PX
}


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
        // A drawing names a font and carries none, so any face this program has
        // is a substitute and any of them beats none: the Latin text a DXF
        // draws is covered by the mono face and by the Arabic one, so an export
        // whose Latin slot is empty draws its text rather than losing every
        // text record because the one slot it asked for was missing.
        let face = first_face(|slot| fileconv::font_source::face(slot).ok())?;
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
        let font = Font::parse(&face.bytes).ok()?;
        Some(TextFace { font, label, reason })
    })
    .as_ref()
}

/// The first face this program can load, tried in the order a drawing's text
/// wants it: the Latin face, then the mono face, then the Arabic one. Split out
/// of `text_face` with the lookup passed in, so the fallback can be tested on a
/// machine that has every font: the search is the whole of it, and a test can
/// say which slot each lookup answers for.
fn first_face(try_face: impl FnMut(fileconv::font_source::Slot) -> Option<fileconv::font_source::Face>) -> Option<fileconv::font_source::Face> {
    use fileconv::font_source::Slot;
    [Slot::Latin, Slot::Mono, Slot::Arabic]
        .into_iter()
        .find_map(try_face)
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
        weight_floor(w as f64),
    );
    let mut gfx = crate::gfx_cpu::CpuBackend::headless(w, h);
    let rgba = gfx.render_offscreen(&cmds, 1.0, [1.0, 1.0, 1.0, 1.0])?;
    Ok((rgba, w, h))
}

/// Write the page as an image, in whatever format the path's extension names.
pub fn write_image(drawing: &Drawing, path: &Path, px_w: u32) -> Result<(u32, u32), String> {
    let (rgba, w, h) = page(drawing, px_w)?;
    let pix = Rgba8::from_raw(w, h, rgba).ok_or_else(|| "page buffer size mismatch".to_string())?;
    fileconv::imgconv::save_pix(&Pix::Rgba8(pix), &path.to_string_lossy())?;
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
    // One pixel of a raster DEFAULT_PX wide, which is the image export's default
    // width, so a default image and this page weigh a line the same way. It is an
    // equality at that width and not at every width: the image export floors at
    // one pixel of whatever width the caller asks for, so a wider image shows
    // weights this page floors away. The loss table names the raster it is
    // talking about for that reason.
    let line_px = weight_floor(w as f64);
    for (layer, color, quad) in view.strokes_weighted(drawing, line_px) {
        let ink = drawing.ink(layer, color, Background::Light);
        let mid = |a: [f64; 2], b: [f64; 2]| ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
        let (x0, y0) = mid(quad[0], quad[3]);
        let (x1, y1) = mid(quad[1], quad[2]);
        // The quad's short edge is its width, whichever way round the corners
        // arrive; the long edge is the length of the stroke.
        let edge = |a: [f64; 2], b: [f64; 2]| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let dw = edge(quad[0], quad[1]).min(edge(quad[1], quad[2]));
        lines.push(fileconv::pdf_write::PageLine {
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
        for (layer, color, contours) in fileconv::draw::text::text_contours(&face.font, drawing) {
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
                fills.push(fileconv::pdf_write::PageFill { subpaths, rgb: ink });
            }
        }
    }
    fileconv::pdf_write::render_page_filled(&lines, &fills, (w, h), &path.to_string_lossy())?;
    Ok((w, h))
}

/// What the drawing says about line weight, as the lines the loss table carries.
///
/// Two numbers are printed wherever the floor decides: the width the file states,
/// converted, and the floor it was raised to. A table that printed only the
/// result would say "drawn at 1 px" and leave a reader unable to tell whether the
/// file asked for that or whether we did.
///
/// The numbers are the page's own, in the page's own units, because the sentence
/// answers "is this drawing's weight visible in the file I am holding" and a
/// nominal page would answer it about a file the reader is not looking at.
///
/// The floor is one pixel of the raster the page is written from, which is why it
/// moves with the page: a page twice as wide is 1600 px of raster twice as wide,
/// so the floor in points doubles and the scale in points per unit doubles with
/// it, and a given weight keeps its ratio to the floor. The ratio is not a
/// property of the drawing alone - it is a property of the raster width - so the
/// line names the raster it is talking about. Export the same drawing into a
/// wider raster and more stated weights clear the floor, which is a fact about
/// the export and not about the file.
fn weight_lines(drawing: &Drawing, page_w_pt: f64) -> String {
    const RASTER_PX: f64 = WEIGHT_RASTER_PX;
    let extents = drawing
        .drawn_extents_with_face(text_face().map(|t| &t.font))
        .or(drawing.extents)
        .unwrap_or(([0.0, 0.0], [1.0, 1.0]));
    let span_x = (extents.1[0] - extents.0[0]).abs().max(1e-9);
    let scale = page_w_pt / span_x;
    // Half a pixel of the raster, in the page's points.
    let floor = weight_floor(page_w_pt);
    let per_metre = drawing.convention.unit.per_metre().unwrap_or(0.0);
    let mut drawn = 0usize;
    let mut stated = 0usize;
    let mut unknown = 0usize;
    let mut below = 0usize;
    let mut narrowest: Option<(f64, f64)> = None;
    let mut widest: Option<(f64, f64)> = None;
    for (_layer, _color, _g, mm, _dash) in drawing.drawn_entities_weighted() {
        drawn += 1;
        let mm = match mm {
            Some(mm) if per_metre > 0.0 => mm as f64,
            _ => {
                unknown += 1;
                continue;
            }
        };
        stated += 1;
        let px = mm / 1000.0 * per_metre * scale;
        if px < floor {
            below += 1;
        }
        if narrowest.is_none_or(|(_, p)| px < p) {
            narrowest = Some((mm, px));
        }
        if widest.is_none_or(|(_, p)| px > p) {
            widest = Some((mm, px));
        }
    }
    if drawn == 0 {
        return String::new();
    }
    let mut out = String::new();
    out.push_str(&format!(
        "line weights: {stated} of {drawn} drawn entities state a weight; {unknown} do not and are drawn at the {floor:.2} pt floor, half a pixel of a {RASTER_PX:.0} px raster at {page_w_pt:.0} pt across\n"
    ));
    if per_metre <= 0.0 {
        out.push_str(&format!(
            "line weights: the drawing does not state its unit, so a stated weight cannot be turned into points - every line is drawn at the {floor:.2} pt floor\n"
        ));
        return out;
    }
    if let Some((mm, px)) = narrowest {
        let scale_txt = format!("{scale:.4} pt per unit at {page_w_pt:.0} pt across");
        if below == stated {
            out.push_str(&format!(
                "line weights: every stated weight is below the floor at this size - the narrowest is {mm:.2} mm, which is {px:.3} pt ({scale_txt}), and the floor is {floor:.2} pt, so this page draws every line at the floor and the file's weights are not visible in it\n"
            ));
        } else if below > 0 {
            out.push_str(&format!(
                "line weights: {below} of {stated} stated weights are below the floor at this size - the narrowest is {mm:.2} mm, which is {px:.3} pt ({scale_txt}), against a floor of {floor:.2} pt, so the floor decides those\n"
            ));
        } else if let Some((wmm, wpx)) = widest {
            out.push_str(&format!(
                "line weights: the widest stated weight is {wmm:.2} mm, which is {wpx:.3} pt ({scale_txt}), and the floor is {floor:.2} pt\n"
            ));
        }
    }
    out
}

/// The losses the reader recorded, as the table that travels with the export.
pub fn loss_table(report: &Report, drawing: &Drawing, page_w_pt: f32) -> String {
    // The partition, not the exception list: every record in one bucket, the total
    // at the top, and the sum printed so a person can check the arithmetic.
    let mut text =
        fileconv::draw::account::account_with_face(drawing, report, text_face().map(|t| t.label)).text();
    text.push_str(&weight_lines(drawing, page_w_pt as f64));
    text.push_str(&linetype_lines(drawing, page_w_pt as f64));
    text.push_str(&format_table(report, drawing, page_w_pt as f64, WEIGHT_RASTER_PX));
    text
}

/// The losses that are inherent to each export, one row per property and one
/// column per format, each cell either a measured number or the word unmeasured.
///
/// A row is never left out for not having been measured: a person deciding whether
/// to trust an export needs to know which properties were checked and which were
/// not, and a missing row reads as a property that was fine. Both exports are made
/// from the same quads, so a property that is lost is lost in both and says so
/// once rather than twice in different words.
fn format_table(report: &Report, drawing: &Drawing, page_w_pt: f64, px_w: f64) -> String {
    let drawn = drawing.drawn_entities();
    let text_records = drawn
        .iter()
        .filter(|(_, _, g)| matches!(g, fileconv::draw::Geometry::Text { .. } | fileconv::draw::Geometry::MText { .. }))
        .count();
    let account = fileconv::draw::account::account_with_face(drawing, report, text_face().map(|t| t.label));
    let fills = account
        .buckets
        .iter()
        .find(|b| b.name == "hatch fill")
        .map(|b| b.count)
        .unwrap_or(0);
    let extents = drawing
        .drawn_extents_with_face(text_face().map(|t| &t.font))
        .or(drawing.extents)
        .unwrap_or(([0.0, 0.0], [1.0, 1.0]));
    let view = View::fit(extents, page_w_pt, page_w_pt, 0.0);
    let (widths_pt, dash_pt) = width_range(&view, drawing, weight_floor(page_w_pt), "pt");
    let px_view = View::fit(extents, px_w, px_w, 0.0);
    let (widths_px, dash_px) = width_range(&px_view, drawing, weight_floor(px_w), "px");
    let (page_h_pt, _) = page_size(drawing, page_w_pt);
    let png_h = (px_w * page_h_pt / page_w_pt).round();
    let mut out = String::from("export losses, one column per format:\n");
    let row = |out: &mut String, name: &str, pdf: &str, png: &str| {
        out.push_str(&format!("  {name:<18} {pdf:<34} {png}\n"));
    };
    out.push_str(&format!("  {:<18} {:<34} {}\n", "property", format!("PDF ({page_w_pt:.0} pt)"), format!("PNG ({px_w:.0} px)")));
    row(&mut out, "selectable text", "no: 0 text operators, glyphs are paths", "no: a raster has no text");
    row(
        &mut out,
        "stroke widths",
        &format!("see the weight row above; floor {:.4} pt", weight_floor(page_w_pt)),
        &format!("floor {:.4} px", weight_floor(px_w)),
    );
    row(&mut out, "width range", &widths_pt, &widths_px);
    // A dash walk that ran out of pieces still draws the rest of the line, as one
    // solid quad, so nothing is lost from the page; the note says where the page
    // stopped cutting, which is what a reader needs to judge the dashes they see.
    row(
        &mut out,
        "dash pieces",
        dash_pt.as_deref().unwrap_or("carried: under the piece budget"),
        dash_px.as_deref().unwrap_or("carried: under the piece budget"),
    );
    row(&mut out, "layer separation", "lost: a stroke carries rgb and width", "lost: the same");
    row(&mut out, "colours", "carried: one rgb per stroke", "carried: one rgb per stroke");
    row(&mut out, "line types", "carried: see the linetype row above", "carried: see the linetype row above");
    row(&mut out, "text face", &format!("substituted: {text_records} records"), &format!("substituted: {text_records} records"));
    row(&mut out, "fills", &format!("not drawn: {fills} hatch fill(s)"), &format!("not drawn: {fills} hatch fill(s)"));
    row(
        &mut out,
        "units",
        &format!("{}, {page_w_pt:.0} x {page_h_pt:.2} pt", drawing.convention.unit),
        &format!("{}, {px_w:.0} x {png_h:.0} px", drawing.convention.unit),
    );
    out
}

/// How many widths survive the export and how far apart they are, in the
/// column's own unit.
///
/// The table used to compute this and print a pointer to another row instead,
/// so the one number a person needs to judge a drawing whose widths matter, how
/// much of the range is still there, never reached the page.
fn width_range(view: &View, drawing: &Drawing, floor: f64, unit: &str) -> (String, Option<String>) {
    let mut notes = Vec::new();
    let mut widths: Vec<f64> = view
        .strokes_weighted_noting(drawing, floor, &mut notes)
        .iter()
        .map(|(_, _, q)| {
            let edge = |a: [f64; 2], b: [f64; 2]| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            edge(q[1], q[2])
        })
        .collect();
    let note = notes.into_iter().next();
    if widths.is_empty() {
        return ("unmeasured".to_string(), note);
    }
    widths.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    (
        format!(
            "{} distinct, {:.4} to {:.4} {unit}",
            widths.windows(2).filter(|w| (w[1] - w[0]).abs() > 1e-9).count() + 1,
            widths[0],
            widths[widths.len() - 1]
        ),
        note,
    )
}

/// The page's height for a width, from the drawing's own aspect.
fn page_size(drawing: &Drawing, page_w_pt: f64) -> (f64, f64) {
    let extents = drawing
        .drawn_extents_with_face(text_face().map(|t| &t.font))
        .or(drawing.extents)
        .unwrap_or(([0.0, 0.0], [1.0, 1.0]));
    let span_x = (extents.1[0] - extents.0[0]).abs().max(1e-9);
    let span_y = (extents.1[1] - extents.0[1]).abs().max(1e-9);
    (page_w_pt * span_y / span_x, span_x)
}

/// What the page does with the linetypes, in the page's own units.
///
/// A linetype is not lost. It is carried, and at some page scales it stops being
/// visible, which is a different fact and the one worth printing: the shortest dash
/// the page draws and the width that same stroke is drawn at, in the same unit. When
/// the dash is shorter than the width, the pattern is applied and cannot be seen.
fn linetype_lines(drawing: &Drawing, page_w_pt: f64) -> String {
    let Some((lo, hi)) = drawing
        .drawn_extents_with_face(text_face().map(|t| &t.font))
        .or(drawing.extents)
    else {
        return String::new();
    };
    let scale = page_w_pt / (hi[0] - lo[0]).abs().max(1e-9);
    let per_metre = drawing.convention.unit.per_metre().unwrap_or(0.0);
    let floor = weight_floor(page_w_pt);
    let named_by_layer = drawing.layers.iter().filter(|l| l.linetype.as_deref().is_some_and(|n| !n.eq_ignore_ascii_case("Continuous"))).count();
    let named_by_entity = drawing.entities.iter().filter(|e| e.linetype.is_some()).count();
    let mut dashed = 0usize;
    let mut shortest: Option<f64> = None;
    let mut shortest_units: Option<f64> = None;
    let mut width_of_shortest = 0.0f64;
    for (_, _, _, mm, dash) in drawing.drawn_entities_weighted() {
        let Some(p) = dash else { continue };
        dashed += 1;
        let w = match mm {
            Some(mm) if per_metre > 0.0 => (mm as f64 / 1000.0 * per_metre * scale).max(floor),
            _ => floor,
        };
        for e in &p {
            if *e > 0.0 {
                let d = e * drawing.linetype_scale * scale;
                if shortest.is_none_or(|s| d < s) {
                    shortest = Some(d);
                    shortest_units = Some(*e);
                    width_of_shortest = w;
                }
            }
        }
    }
    let mut out = format!(
        "linetypes: {} defined, {named_by_layer} named by a layer and {named_by_entity} by an entity, {dashed} drawn record(s) dashed\n",
        drawing.linetypes.len()
    );
    if let Some(d) = shortest {
        let verdict = if d < width_of_shortest {
            "so each dash is shorter than the line is thick and the pattern is applied but not visible at this scale"
        } else {
            "so the pattern is visible at this scale"
        };
        out.push_str(&format!(
            "linetypes: the shortest dash on this page is {d:.4} pt against a stroke width of {width_of_shortest:.4} pt at {page_w_pt:.0} pt across, {verdict}\n"
        ));
    }
    // The window does not scale its floor with anything: CadPane holds one device
    // pixel (src/wui/cad.rs:57), so zooming grows the dash and leaves the floor
    // where it is. The pane width is named because both numbers depend on it.
    // The boundary, said plainly rather than left for the reader to infer: when the
    // pattern cannot be seen, a person has no way to tell this drawing from one whose
    // entities have no linetype at all, and this row is the only place that says so.
    if shortest.is_some_and(|d| d < width_of_shortest) {
        out.push_str(
            "linetypes: a person who opens this drawing and does not see dashes has no way to tell it from a drawing whose entities name no linetype, and this row is the only thing that does\n",
        );
    }
    if let Some(units) = shortest_units {
        let pane_w = 1600.0f64;
        let pane_px_per_unit = pane_w / (hi[0] - lo[0]).abs().max(1e-9);
        let floor_px = 1.0f64;
        let dash_px = units * drawing.linetype_scale * pane_px_per_unit;
        let visible_at = floor_px / (units * drawing.linetype_scale);
        let on_screen = if dash_px < floor_px {
            format!(
                "so the pattern is drawn and not visible; it reaches the stroke's width at {visible_at:.1} px per unit, about {:.1}x the fit zoom",
                visible_at / pane_px_per_unit
            )
        } else {
            "so the pattern is visible at fit in that pane".to_string()
        };
        out.push_str(&format!(
            "linetypes on screen: at fit in a {pane_w:.0} px pane the shortest dash is {dash_px:.4} px against a {floor_px:.0} px stroke, {on_screen}\n"
        ));
    }
    out
}

/// Write the loss table beside the page.
pub fn write_loss_table(
    report: &Report,
    drawing: &Drawing,
    page_w_pt: f32,
    path: &Path,
) -> Result<(), String> {
    std::fs::write(path, loss_table(report, drawing, page_w_pt))
        .map_err(|e| format!("{}: {e}", path.display()))
}
