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

use fileconv::base::draw::{Drawing, Report, aci::Background, view::View};
use crate::gfx_backend::Backend;
use fileconv::pix::{Pix, Rgba8};
use crate::cad::page_commands;
use fileconv::base::font::Font;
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
fn first_face(mut try_face: impl FnMut(fileconv::font_source::Slot) -> Option<fileconv::font_source::Face>) -> Option<fileconv::font_source::Face> {
    use fileconv::font_source::Slot;
    [Slot::Latin, Slot::Mono, Slot::Arabic]
        .into_iter()
        .find_map(|slot| try_face(slot))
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
        for (layer, color, contours) in fileconv::base::draw::face::text_contours(&face.font, drawing) {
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
        if narrowest.map_or(true, |(_, p)| px < p) {
            narrowest = Some((mm, px));
        }
        if widest.map_or(true, |(_, p)| px > p) {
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
        fileconv::base::draw::account::account_with_face(drawing, report, text_face().map(|t| t.label)).text();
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
        .filter(|(_, _, g)| matches!(g, fileconv::base::draw::Geometry::Text { .. } | fileconv::base::draw::Geometry::MText { .. }))
        .count();
    let account = fileconv::base::draw::account::account_with_face(drawing, report, text_face().map(|t| t.label));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A drawing names a font and carries none, so the export takes any face it
    /// can get. It used to ask for the Latin slot alone and give up when that
    /// was missing, which lost every text record on a machine with a mono or an
    /// Arabic face but no Latin one.
    #[test]
    fn a_drawing_draws_its_text_with_any_face_before_none() {
        use fileconv::font_source::{Face, Slot};
        let face = |origin: &str| Face {
            bytes: Vec::new(),
            origin: origin.to_string(),
            from_system: false,
            bold_missing: false,
            weight: 400,
            italic: false,
        };
        let tried = std::cell::RefCell::new(Vec::new());
        let chosen = first_face(|slot| {
            tried.borrow_mut().push(slot);
            if slot == Slot::Latin { None } else { Some(face("/fonts/DejaVuSansMono-Regular.ttf")) }
        });
        assert_eq!(
            chosen.map(|f| f.origin),
            Some("/fonts/DejaVuSansMono-Regular.ttf".to_string()),
            "a machine without a Latin face still draws its text"
        );
        assert_eq!(
            *tried.borrow(),
            vec![Slot::Latin, Slot::Mono],
            "the Latin face is asked for first, then the mono one"
        );
        assert!(first_face(|_| None).is_none(), "no face anywhere is still no face");
    }
    use fileconv::base::draw::dxf;

    fn floorplan() -> (Drawing, Report) {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/draw/floorplan.dxf");
        let bytes = std::fs::read(path).expect("the fixture is in the tree");
        dxf::read(&bytes).expect("the fixture reads")
    }

    /// Two lines a hundred units long, one stating 0.50 mm and one 0.13 mm, in a
    /// file that declares millimetres, with the bound set to 0..100 by two points
    /// so neither measured line sits on the page edge.
    fn synthetic_weighted_dxf() -> String {
        let mut s = String::new();
        s.push_str("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1018\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n");
        s.push_str("0\nSECTION\n2\nENTITIES\n");
        s.push_str("0\nLINE\n8\n0\n10\n0\n20\n30\n11\n100\n21\n30\n370\n50\n");
        s.push_str("0\nLINE\n8\n0\n10\n0\n20\n70\n11\n100\n21\n70\n370\n13\n");
        s.push_str("0\nPOINT\n8\n0\n10\n0\n20\n0\n");
        s.push_str("0\nPOINT\n8\n0\n10\n100\n20\n100\n");
        s.push_str("0\nENDSEC\n0\nEOF\n");
        s
    }

    #[test]
    fn the_weight_lines_print_the_width_when_the_floor_does_not_decide() {
        // The other side of the sentence: a file whose stated weights are above
        // the floor must print the width it is drawn at, not the floor it escaped.
        // Same fixture as the measurement test, so the two agree on the scale.
        let s = synthetic_weighted_dxf();
        let (drawing, _r) = dxf::read(&s.replace('\n', "\r\n").into_bytes()).expect("the reader takes it");
        let text = weight_lines(&drawing, 1600.0);
        // Four drawn entities: the two lines, which state a weight, and the two
        // points that set the bound and state none. A point inks nothing, so it is
        // in the count and not in the picture.
        assert!(
            text.contains("line weights: 2 of 4 drawn entities state a weight; 2 do not and are drawn at the 0.33 pt floor"),
            "{text}"
        );
        assert!(
            text.contains("the widest stated weight is 0.50 mm, which is 8.000 pt (16.0000 pt per unit at 1600 pt across), and the floor is 0.33 pt"),
            "{text}"
        );

        assert!(!text.contains("below the floor"), "the floor does not decide here: {text}");
    }

    #[test]
    fn the_weight_line_moves_with_the_page_and_its_verdict_does_not() {
        // The floor is one pixel of the raster the page is written from, so it
        // moves with the page: at twice the width the scale doubles and the floor
        // doubles with it, and a stated weight keeps its ratio to the floor. The
        // numbers are therefore the page's and the verdict is the file's, which is
        // why the line has to print the width it is talking about. Widening the
        // raster instead of the page is the case that does change the verdict, and
        // it is a fact about the export rather than about the drawing.
        let s = synthetic_weighted_dxf();
        let (drawing, _r) = dxf::read(&s.replace('\n', "\r\n").into_bytes()).expect("the reader takes it");
        let wide = weight_lines(&drawing, 1600.0);
        let narrow = weight_lines(&drawing, 800.0);
        assert!(narrow.contains("4.000 pt (8.0000 pt per unit at 800 pt across)"), "{narrow}");
        assert!(narrow.contains("the floor is 0.17 pt"), "{narrow}");
        assert!(!narrow.contains("below the floor"), "{narrow}");
        assert_ne!(wide, narrow, "the numbers are the page's, so they move with it");
    }

    #[test]
    fn a_line_with_no_stated_weight_is_drawn_at_the_callers_floor() {
        // The table's floor and the page's floor are two facts, and a test on the
        // first cannot fail because of a change to the second. So this one reads
        // the geometry the page draws: the short edge of each stroke's quad is
        // the width that stroke is drawn at.
        //
        // 1643 of floorplan's 1647 drawn entities state no weight and fall to the
        // floor, so the median width must be the floor the caller passed.
        // 0.2 is chosen because it is below the 0.5 that `push_geometry` used to
        // clamp to: with that clamp back, the median becomes 0.5 and this fails.
        //
        // The width is the second edge and not the shorter of the two. A quad is
        // [a+n, b+n, b-n, a-n], so that edge is the normal offset whatever the
        // piece's length; the shorter of the two is the piece's length once a dash
        // is shorter than the line is wide, which on this drawing it is.
        let (drawing, _r) = floorplan();
        let extents = drawing
            .drawn_extents_with_face(text_face().map(|t| &t.font))
            .or(drawing.extents)
            .expect("the fixture has a bound");
        let view = View::fit(extents, 842.0, 595.0, 0.0);
        let edge = |a: [f64; 2], b: [f64; 2]| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let mut widths: Vec<f64> = view
            .strokes_weighted(&drawing, 0.2)
            .iter()
            .map(|(_, _, q)| edge(q[1], q[2]))
            .collect();
        widths.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = widths[widths.len() / 2];
        assert!(
            (median - 0.2).abs() < 1e-9,
            "the caller asked for a 0.2 floor and the page draws at {median}"
        );
    }

    /// The wrong answers this row is written against, counted first.
    ///
    /// A row that measured the window with the page's floor would print a ratio of
    /// 0.30 at fit where the truth is 0.099, and it would never say that zooming
    /// changes anything, which is the one thing a person reading it needs to know.
    /// A row that measured the page against a fixed 1 pt width instead of the page's
    /// floor would print 0.30 at 842 pt and 0.16 at 1600 pt, and would be a lie at
    /// every page size but the one it was written at. Both are why the assertions
    /// below name the numbers and the pane.
    #[test]
    fn the_linetype_row_says_carried_and_at_what_ratio_not_lost() {
        // Two facts a person has to be able to check: what is carried, and the two
        // lengths that decide whether it can be seen. The floorplan defines 26
        // linetypes, 4 layers name a non-Continuous one, 26 entities name their own,
        // and 118 drawn records come out dashed. Its shortest dash is 0.125 drawing
        // units, which at 842 pt across a 2022.52 unit span is 0.0520 pt, against a
        // stroke width of weight_floor(842) = 0.1754 pt.
        let (drawing, _r) = floorplan();
        let line = linetype_lines(&drawing, 842.0);
        assert!(
            line.contains("26 defined, 4 named by a layer and 26 by an entity, 118 drawn record(s) dashed"),
            "{line}"
        );
        assert!(
            line.contains("0.0520 pt against a stroke width of 0.1754 pt at 842 pt across"),
            "{line}"
        );
        assert!(line.contains("not visible at this scale"), "{line}");
        assert!(
            line.contains("at fit in a 1600 px pane the shortest dash is 0.0989 px against a 1 px stroke"),
            "{line}"
        );
        assert!(line.contains("about 10.1x the fit zoom"), "{line}");
        assert!(
            line.contains("has no way to tell it from a drawing whose entities name no linetype"),
            "the row has to say what a person cannot tell, not only what is carried: {line}"
        );
        assert!(!line.contains("lost"), "the row must not call a carried linetype lost: {line}");

        // The same drawing with every pattern a hundred times longer: the ratio
        // crosses over and the row has to say the other thing. A row that only ever
        // prints one verdict is a row nobody can tell from a constant.
        let mut longer = drawing.clone();
        for lt in &mut longer.linetypes {
            for e in &mut lt.pattern {
                *e *= 100.0;
            }
        }
        let line = linetype_lines(&longer, 842.0);
        assert!(line.contains("the pattern is visible at this scale"), "{line}");
        assert!(line.contains("the pattern is visible at fit in that pane"), "{line}");
    }

    #[test]
    fn the_export_table_has_a_column_per_format_and_no_row_left_out() {
        // Ten properties, each with both cells filled. A row that is missing reads
        // as a property that was fine, so the count is asserted and not just the
        // presence of the ones this test happens to name.
        let (drawing, report) = floorplan();
        let table = format_table(&report, &drawing, 842.0, 1600.0);
        let rows: Vec<&str> = table.lines().skip(2).collect();
        assert_eq!(rows.len(), 10, "ten property rows: {table}");
        assert!(table.contains("carried: under the piece budget"), "{table}");
        for r in &rows {
            assert!(!r.trim().is_empty(), "{table}");
        }
        assert!(table.contains("no: 0 text operators, glyphs are paths"), "{table}");
        assert!(table.contains("substituted: 161 records"), "{table}");
        assert!(table.contains("not drawn: 26 hatch fill(s)"), "{table}");
        assert!(table.contains("millimetre, 842 x 574.61 pt"), "{table}");
        assert!(table.contains("millimetre, 1600 x 1092 px"), "{table}");
        assert!(table.contains("floor 0.1754 pt"), "{table}");
        assert!(table.contains("width range"), "{table}");
        assert!(table.contains("floor 0.3333 px"), "{table}");
        assert!(!table.contains("unmeasured"), "every row is measured here: {table}");
    }

    #[test]
    fn the_default_image_and_the_page_floor_a_line_at_the_same_pixel() {
        // The two exports agree at one width and the code should say which. The
        // image export floors at one pixel of whatever raster the caller asks for;
        // the page floors at one pixel of a raster DEFAULT_PX wide. At that width
        // the two are the same pixel, and the numbers are equal in their own
        // units: one pixel of floor and the same pixels per unit.
        let (drawing, _r) = floorplan();
        let text = weight_lines(&drawing, DEFAULT_PX as f64);
        assert!(
            text.contains(&format!("drawn at the 0.50 pt floor, half a pixel of a {DEFAULT_PX} px raster at {DEFAULT_PX} pt across")),
            "{text}"
        );
        // And the scale the page reports there is the image export's own scale at
        // its default width, which is what makes the two floors the same pixel.
        let extents = drawing
            .drawn_extents_with_face(text_face().map(|t| &t.font))
            .or(drawing.extents)
            .expect("the fixture has a bound");
        let span = (extents.1[0] - extents.0[0]).abs();
        let expected = format!("{:.4} pt per unit", DEFAULT_PX as f64 / span);
        assert!(text.contains(&expected), "expected {expected} in {text}");
        // At any other width the two are different pixels, and the line says so by
        // naming its raster rather than claiming an equality that is not there.
        let other = weight_lines(&drawing, 842.0);
        assert!(other.contains("half a pixel of a 2400 px raster at 842 pt across"), "{other}");
        assert!(!other.contains("0.50 pt floor"), "{other}");
    }

    #[test]
    fn a_stated_weight_draws_at_its_own_width_and_the_unit_is_what_decides_it() {
        // A hundred units across at 1600 px is 16 px per unit, and the file states
        // millimetres in $INSUNITS, so 0.50 mm is 8 px and 0.13 mm is 2.08 px. Both
        // are clear of the one-device-pixel floor, which is the point: at the
        // floorplan's own scale (0.79 px per unit) both weights floor to 1.0 and
        // the measurement would prove the floor and nothing else. Two numbers that
        // cannot both come out of a wrong conversion is what makes this a test.
        //
        // The two points at the corners set the bound to 0..100 by 0..100 so
        // neither measured line sits on the page edge, where half of every stroke
        // is outside the frame and clipping would be measured instead of width. A
        // point inks nothing, so the bands are the two lines and only those.
        let s = synthetic_weighted_dxf();
        let (drawing, _r) = dxf::read(&s.replace('\n', "\r\n").into_bytes()).expect("the reader takes it");
        let (rgba, w, h) = page(&drawing, 1600).expect("a page");
        // Each line is a horizontal band, so the ink in a row divided by the page
        // width is that row's coverage: summed over a band it is the band's
        // thickness in pixels.
        let mut rows: Vec<f64> = vec![0.0; h as usize];
        for (y, row) in rows.iter_mut().enumerate() {
            for x in 0..w as usize {
                let i = (y * w as usize + x) * 4;
                *row += (255.0 - rgba[i] as f64) / 255.0;
            }
        }
        let mut bands: Vec<(usize, usize)> = Vec::new();
        let mut start: Option<usize> = None;
        for (y, ink) in rows.iter().enumerate() {
            if *ink > 1.0 {
                if start.is_none() {
                    start = Some(y);
                }
            } else if let Some(st) = start.take() {
                bands.push((st, y));
            }
        }
        if let Some(st) = start {
            bands.push((st, h as usize));
        }
        let widths: Vec<f64> = bands.iter().map(|(a, b)| rows[*a..*b].iter().sum::<f64>() / w as f64).collect();
        assert_eq!(widths.len(), 2, "two lines, two bands: bands {bands:?} widths {widths:?}");
        // Sorted, because the bands come in page order and the page's y is flipped:
        // the 0.13 mm line is the upper one and is therefore found first.
        let mut sorted = widths.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!(
            (sorted[0] - 2.08).abs() < 0.5,
            "0.13 mm at 16 px per unit is 2.08 px, measured {} in {widths:?}",
            sorted[0]
        );
        assert!(
            (sorted[1] - 8.0).abs() < 0.5,
            "0.50 mm at 16 px per unit is 8.0 px, measured {} in {widths:?}",
            sorted[1]
        );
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
        assert_eq!(strokes, view.strokes_weighted(&drawing, 1.0).len(), "one path per stroke");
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
        write_loss_table(&report, &drawing, 842.0, &path).expect("written");
        let text = std::fs::read_to_string(&path).expect("read back");
        // The table is a partition: it prints the total, and it refuses to print
        // unless its own buckets add up to that total.
        assert!(text.contains("closed: "), "{text}");
        assert!(text.contains("reached, not drawn"), "{text}");
        assert!(text.contains("hatch"), "{text}");
        assert!(text.contains("not reached from model space"), "{text}");
        // The weights, and the floor saying which of the two numbers decided:
        // this fixture states 0.00 mm on eight entities and nothing else, so every
        // stated weight is below the floor and the table has to say so with both
        // numbers rather than printing "1 px" and letting a reader guess.
        // The weight lines, on this fixture at the page width the export uses.
        // Measured, not predicted: 1647 drawn entities, of which 4 carry a stated
        // weight and 1643 fall to the layer, which states nothing. The file marks
        // eight entities 370 = 0, but four of them sit inside blocks that nothing
        // places, so four is what the page draws.
        // Measured on this fixture at the page width the export uses: 1647 drawn
        // entities, 4 carrying a stated weight, 1643 falling to the layer. The
        // file marks eight entities 370 = 0 but four sit in blocks nothing places,
        // so four is what the page draws.
        assert!(
            text.contains(
                "line weights: 4 of 1647 drawn entities state a weight; 1643 do not and are drawn at the 0.18 pt floor, half a pixel of a 2400 px raster at 842 pt across"
            ),
            "{text}"
        );
        assert!(text.contains("every stated weight is below the floor at this size"), "{text}");
        assert!(
            text.contains("the narrowest is 0.00 mm, which is 0.000 pt (0.4163 pt per unit at 842 pt across), and the floor is 0.18 pt"),
            "{text}"
        );
        assert!(text.contains("every stated weight is below the floor at this size"), "{text}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_width_range_reaches_the_export() {
        // The table computed this and then printed a pointer to another row, so the
        // numbers were measured, formatted and dropped. The test is on the text a
        // person reads, not on the value being computed: a computation that never
        // reaches the page is what went wrong the first time.
        let s = synthetic_weighted_dxf();
        let (drawing, report) = dxf::read(s.as_bytes()).expect("the synthetic file reads");
        let text = loss_table(&report, &drawing, 842.0);
        let line = text
            .lines()
            .find(|l| l.contains("width range"))
            .unwrap_or_else(|| panic!("no width range row in:\n{text}"));
        assert!(line.contains("distinct"), "{line}");
        assert!(!line.contains("unmeasured"), "{line}");
        assert!(line.contains(" pt"), "{line}");
        assert!(line.contains(" px"), "{line}");
    }
}
