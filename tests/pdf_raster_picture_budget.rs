//! The page's picture budget is asked before the picture is decoded.
//!
//! `image_pixels` reads /Width and /Height out of the image dictionary, and
//! those two numbers are whatever the document says they are. A page that
//! declares a 100000 by 100000 picture asks for 30,000,000,000 bytes of RGB from
//! a sixteen-byte stream. `fits_budget` at `src/pdf_raster.rs:843` is asked
//! before `decode_image_with_key`, so the page draws without the picture and the
//! note says why.
//!
//! Call path: `fileconv in.pdf out.png` -> `src/lib.rs:1074` ->
//! `pdf_read::render_pages` -> `Doc::render` -> `decode_image` -> `image_pixels`
//! -> `fits_budget`.
//!
//! `VmPeak` is the observable, and it needs its own process: it is per process
//! and never comes back down, so two measurements in one binary are one
//! observation. This file holds one test.

#![cfg(target_os = "linux")]

const BOUND: u64 = 100 * 1024 * 1024;

fn peak_vm_bytes() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmPeak:") {
            let kb: u64 = rest.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
            return kb * 1024;
        }
    }
    0
}

/// A one-page document whose only content is an image XObject declaring
/// `w` by `h`, drawn across a 100 by 100 point page, over a stream of `data`.
fn page_with_picture(w: u32, h: u32, data: &[u8]) -> Vec<u8> {
    let content = "q 100 0 0 100 0 0 cm /Im0 Do Q\n";
    let objs = [
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]\
         /Resources<</XObject<</Im0 5 0 R>>>>/Contents 4 0 R>>"
            .to_string(),
        format!("<</Length {}>>\nstream\n{content}endstream", content.len()),
        format!(
            "<</Type/XObject/Subtype/Image/Width {w}/Height {h}\
             /ColorSpace/DeviceGray/BitsPerComponent 8/Length {}>>\nstream\n",
            data.len()
        ) + &String::from_utf8_lossy(data)
            + "\nendstream",
    ];
    let mut out = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (n, body) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", n + 1));
    }
    let xref = out.len();
    out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
    for off in offsets {
        out.push_str(&format!("{off:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n",
        objs.len() + 1
    ));
    out.into_bytes()
}

#[test]
fn a_picture_whose_declared_size_is_past_the_budget_is_not_decoded() {
    let dir = std::env::temp_dir().join(format!("sigha-pdf-budget-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("wide.pdf");
    let out_dir = dir.join("out");
    std::fs::write(&input, page_with_picture(100_000, 100_000, &[0u8; 16]))
        .expect("the document");

    let before = peak_vm_bytes();
    let made = fileconv::pdf_read::render_pages(
        &input.to_string_lossy(),
        &out_dir.to_string_lossy(),
        "p",
        "png",
        96,
    );
    let grew = peak_vm_bytes().saturating_sub(before);
    let made = match made {
        Ok(made) => made,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            panic!("the page was not drawn at all: {e}");
        }
    };
    let note = made
        .iter()
        .find_map(|o| o.note.clone())
        .unwrap_or_else(|| {
            let _ = std::fs::remove_dir_all(&dir);
            let pages: Vec<(usize, Option<String>)> =
                made.iter().map(|o| (o.page, o.note.clone())).collect();
            panic!("a page that lost its picture reported a clean read: {pages:?}")
        });
    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        note.contains("100000x100000"),
        "the note does not name the size the document declared: {note}"
    );
    assert!(
        note.contains("30000000000 bytes of RGB are past the 1073741824 bytes a page may draw"),
        "the note is not the budget's: {note}"
    );
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
}
