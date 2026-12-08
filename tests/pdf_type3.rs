//! Colour in a Type 3 glyph procedure.
//!
//! Each fixture is a one-page document with one Type 3 glyph, a 100 by 100
//! square, drawn at 72 dpi so a page unit is a pixel. The numbers asserted are
//! pixel values and counts of refused colour operators, read off the render.

use fileconv::pdf_raster::{Doc, Stats};

/// A page that shows the glyph `a` of font 5 at size 1, so the glyph's own
/// 100 unit square is a 100 pixel square. `font_extra` is spliced into the
/// font dictionary, `proc_extra` into the glyph procedure's dictionary and
/// `page_extra` into the page's resources, `proc_body` is the glyph description.
fn document(font_extra: &str, proc_extra: &str, page_extra: &str, proc_body: &str) -> Vec<u8> {
    document_showing("BT /F3 1 Tf 0 0 Td (a) Tj ET", font_extra, proc_extra, page_extra, proc_body)
}

/// The same page with its own content stream.
fn document_showing(
    content: &str,
    font_extra: &str,
    proc_extra: &str,
    page_extra: &str,
    proc_body: &str,
) -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] \
             /Resources << /Font << /F3 5 0 R >> {page_extra} >> /Contents 4 0 R >>"
        ),
        format!("<< /Length {} >>\nstream\n{}\nendstream", content.len(), content),
        format!(
            "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 100 100] \
             /FontMatrix [1 0 0 1 0 0] /FirstChar 97 /LastChar 97 /Widths [100] \
             /CharProcs << /sq 6 0 R >> \
             /Encoding << /Type /Encoding /Differences [97 /sq] >> {font_extra} >>"
        ),
        format!(
            "<< {proc_extra} /Length {} >>\nstream\n{}\nendstream",
            proc_body.len(),
            proc_body
        ),
        "<< /N 3 /Alternate /DeviceRGB /Length 0 >>\nstream\n\nendstream".to_string(),
    ];
    let mut out = String::from("%PDF-1.4\n");
    let mut offs = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
    }
    let xref = out.len();
    out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
    for o in &offs {
        out.push_str(&format!("{o:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objs.len() + 1
    ));
    out.into_bytes()
}

/// Render page 1 and give back the centre pixel and the stats.
fn render(name: &str, pdf: &[u8]) -> ([u8; 3], Stats) {
    let path = std::env::temp_dir().join(format!("sigha-type3-{}-{name}.pdf", std::process::id()));
    std::fs::write(&path, pdf).expect("write the fixture");
    let bytes = std::fs::read(&path).expect("read the fixture");
    let doc = Doc::open(path.to_str().expect("utf-8 path"), &bytes).expect("open");
    let (r, stats) = doc.render(1, 72, None).expect("render");
    let _ = std::fs::remove_file(&path);
    let i = ((50 * r.w + 50) * 3) as usize;
    ([r.rgb[i], r.rgb[i + 1], r.rgb[i + 2]], stats)
}

fn refused(stats: &Stats) -> usize {
    stats.colour_refused.iter().map(|(_, n)| n).sum()
}

const SPACE: &str = "/ColorSpace << /CS0 [/ICCBased 7 0 R] >>";
const RED: &str = "100 0 d0 /CS0 cs 1 0 0 sc 0 0 100 100 re f";

/// The font dictionary carries the resources, and the glyph selects the space
/// by name. The space is not a Device name, so it resolves only if the glyph is
/// given the font's own dictionary.
#[test]
fn a_glyph_resolves_a_colour_space_the_font_declares() {
    let pdf = document(&format!("/Resources << {SPACE} >>"), "", "", RED);
    let (px, stats) = render("font", &pdf);
    assert_eq!(refused(&stats), 0, "refused: {:?}", stats.colour_refused);
    assert_eq!(px, [255, 0, 0], "the glyph is red");
}

/// The glyph procedure's own dictionary carries the resources, and the font
/// has none.
#[test]
fn a_glyph_resolves_a_colour_space_its_procedure_declares() {
    let pdf = document("", &format!("/Resources << {SPACE} >>"), "", RED);
    let (px, stats) = render("proc", &pdf);
    assert_eq!(refused(&stats), 0, "refused: {:?}", stats.colour_refused);
    assert_eq!(px, [255, 0, 0], "the glyph is red");
}

/// Neither the font nor the procedure declares it, the page does. This is the
/// fallback; it is reasoned from documents that leave the font's resources out,
/// and this fixture is the only measurement of it.
#[test]
fn a_glyph_falls_back_to_the_resources_of_the_page_that_shows_it() {
    let pdf = document("", "", SPACE, RED);
    let (px, stats) = render("page", &pdf);
    assert_eq!(refused(&stats), 0, "refused: {:?}", stats.colour_refused);
    assert_eq!(px, [255, 0, 0], "the glyph is red");
}

/// A space that no dictionary in reach declares is still refused, and the glyph
/// keeps the colour the text state gave it: black.
#[test]
fn a_space_nobody_declares_is_still_refused() {
    let pdf = document("", "", "", RED);
    let (px, stats) = render("none", &pdf);
    assert_eq!(refused(&stats), 2, "refused: {:?}", stats.colour_refused);
    assert_eq!(px, [0, 0, 0]);
}

/// Three strings in one font read the font dictionary once.
#[test]
fn a_font_dictionary_is_read_once_however_many_strings_use_it() {
    let content = "BT /F3 1 Tf 0 0 Td (a) Tj (a) Tj (a) Tj ET";
    let pdf = document_showing(content, &format!("/Resources << {SPACE} >>"), "", "", RED);
    let (_, stats) = render("reads", &pdf);
    assert_eq!(stats.type3_loads, 1);
}

/// A glyph that declares d1 is uncoloured: the text state's fill colour paints
/// it, and a colour operator inside its description is ignored. The page sets
/// red; the glyph's own description asks for green.
#[test]
fn an_uncoloured_glyph_is_painted_with_the_fill_colour_of_the_text_state() {
    let content = "1 0 0 rg BT /F3 1 Tf 0 0 Td (a) Tj ET";
    let body = "100 0 0 0 100 100 d1 0 1 0 rg 0 0 100 100 re f";
    let pdf = document_showing(content, "", "", "", body);
    let (px, stats) = render("d1", &pdf);
    assert_eq!(px, [255, 0, 0], "the glyph takes the text state's red, not its own green");
    assert_eq!(refused(&stats), 0);
}

/// A glyph that declares d0 is coloured, and its own colour operators stand.
#[test]
fn a_coloured_glyph_keeps_the_colour_it_asks_for() {
    let content = "1 0 0 rg BT /F3 1 Tf 0 0 Td (a) Tj ET";
    let body = "100 0 d0 0 1 0 rg 0 0 100 100 re f";
    let pdf = document_showing(content, "", "", "", body);
    let (px, _) = render("d0", &pdf);
    assert_eq!(px, [0, 255, 0]);
}
