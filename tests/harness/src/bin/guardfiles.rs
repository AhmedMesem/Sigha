//! Development harness: files built to ask the two guards on the drawing path
//! something, and what a level of each costs.
//!
//! The tree's PDF fixtures never draw a form XObject and never compose a page
//! out of one oversized image, so a run over them leaves `MAX_FORM_DEPTH` and
//! `MAX_CANVAS_PIXELS` at zero, and a zero there is "not measured", not "room".
//! These two files are built here, in memory, for that reason and no other:
//!
//!   a chain of `--forms` nested form XObjects, drawn once, so the depth guard
//!   is asked the depth the file declares, and the resident set is read before
//!   and after so a level of the chain has a cost in bytes;
//!
//!   a page holding one small image scaled to a point wide, which is what makes
//!   the composition path ask for a canvas far larger than the page: the canvas
//!   guard is asked that number and refuses it.
//!
//! Neither file is a fixture and neither is committed: they exist for the run.

use std::fmt::Write as _;

fn rss_kb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    let pages: u64 = s.split_whitespace().nth(1).and_then(|p| p.parse().ok()).unwrap_or(0);
    pages * 4
}

/// Assemble a PDF from objects given in order, object 1 first.
fn pdf(objects: &[String]) -> Vec<u8> {
    let mut out = String::from("%PDF-1.7\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        let _ = write!(out, "{} 0 obj\n{}\nendobj\n", i + 1, body);
    }
    let xref_at = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for off in &offsets {
        let _ = write!(out, "{off:010} 00000 n \n");
    }
    let _ = write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
        objects.len() + 1
    );
    out.into_bytes()
}

fn stream(dict: &str, data: &str) -> String {
    format!("<< {dict} /Length {} >>\nstream\n{}\nendstream", data.len(), data)
}

/// A page whose content draws `/Fm0`, and `depth` forms where each draws the
/// next: the last one draws nothing.
fn nested_forms(depth: usize) -> Vec<u8> {
    let mut objs: Vec<String> = Vec::new();
    objs.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    objs.push("<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string());
    objs.push(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] \
         /Resources << /XObject << /Fm0 5 0 R >> >> /Contents 4 0 R >>"
            .to_string(),
    );
    objs.push(stream("", "q 100 0 0 100 0 0 cm /Fm0 Do Q"));
    for level in 0..depth {
        let body = if level + 1 < depth {
            stream(
                &format!(
                    "/Type /XObject /Subtype /Form /BBox [0 0 100 100] \
                     /Resources << /XObject << /Fm{} {} 0 R >> >>",
                    level + 1,
                    6 + level
                ),
                &format!("/Fm{} Do", level + 1),
            )
        } else {
            stream("/Type /XObject /Subtype /Form /BBox [0 0 100 100]", "")
        };
        objs.push(body);
    }
    pdf(&objs)
}

/// A page 100x100 holding a 1000x1000 one-bit image drawn one point wide, so
/// the composition path computes a canvas of 1000 * 100 * ... pixels for it.
fn one_wide_image() -> Vec<u8> {
    let (w, h) = (2000usize, 2000usize);
    let row = w.div_ceil(8);
    let mut bits = String::new();
    for y in 0..h {
        for x in 0..w {
            bits.push(if (x / 50 + y / 50) % 2 == 0 { '0' } else { '1' });
        }
        let _ = y;
    }
    let _ = row;
    let mut objs: Vec<String> = Vec::new();
    objs.push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
    objs.push("<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string());
    objs.push(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] \
         /Resources << /XObject << /Im0 5 0 R >> >> /Contents 4 0 R >>"
            .to_string(),
    );
    objs.push(stream("", "q 1 0 0 1 0 0 cm /Im0 Do Q"));
    objs.push(stream(
        &format!("/Type /XObject /Subtype /Image /Width {w} /Height {h} /BitsPerComponent 1 /ColorSpace /DeviceGray /Filter /ASCIIHexDecode"),
        &format!("{bits}>"),
    ));
    pdf(&objs)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let depth: usize = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(200);
    sigha_guardmax::enable(true);

    let forms = nested_forms(depth);
    let before = rss_kb();
    let drawn = fileconv::pdf_raster::Doc::open("nested-forms.pdf", &forms)
        .and_then(|doc| doc.render(1, 72, Some(1)));
    let after = rss_kb();
    match &drawn {
        Ok((r, _)) => println!("nested forms: {depth} levels drawn, page {}x{}", r.w, r.h),
        Err(e) => println!("nested forms: {depth} levels refused: {e}"),
    }
    let grew = after.saturating_sub(before);
    println!("nested forms: resident set grew {grew} KiB, {:.1} KiB per level", grew as f64 / depth as f64);
    for (name, value) in sigha_guardmax::report() {
        if name.contains("FORM_DEPTH") {
            println!("nested forms: {name} = {value}");
        }
    }

    let wide = one_wide_image();
    let scratch = std::env::temp_dir().join("sigha-guardfiles");
    let _ = std::fs::create_dir_all(&scratch);
    let file = scratch.join("one-wide-image.pdf");
    std::fs::write(&file, &wide).expect("the built file is written");
    let made = fileconv::pdf_read::extract_embedded_images(
        &file.to_string_lossy(),
        &scratch.to_string_lossy(),
        "png",
    );
    match made {
        Ok(p) => println!("one wide image: composed to {p:?}"),
        Err(e) => println!("one wide image: refused: {e}"),
    }
    for (name, value) in sigha_guardmax::report() {
        if name.contains("CANVAS") {
            println!("one wide image: {name} = {value}");
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
}
