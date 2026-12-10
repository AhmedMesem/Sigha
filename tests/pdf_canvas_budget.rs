//! The composed page canvas is bounded before it is reserved.
//!
//! `compose_page_image` scales the page's pictures onto a canvas the size of the
//! page box at the resolution the pictures carry, and that scale is set by the
//! widest picture, not by the page: one 2000 by 8000 picture drawn across a
//! hundred point square asks for a 16000 by 16000 canvas. `MAX_CANVAS_PIXELS` at
//! `src/pdf_read.rs:303` is asked before `Rgb8::from_pixel(cw, ch, ...)`.
//!
//! The picture is drawn across half the page and not all of it: a single
//! picture that covers the page exactly is handed back as it is, and the canvas
//! is never built.
//!
//! This is the gate that decides in the ordinary case, pictures side by side:
//! the declared-area check at `:236` sees sixteen megapixels here and passes,
//! and the canvas is sixty four.
//!
//! Call path: `pdf_read::extract_embedded_images` -> `compose_page_image`. That
//! function has no caller in the binary; the fuzz harness
//! (`tests/harness/src/bin/fuzz.rs:1013`) is the only thing that reaches it.
//!
//! `VmPeak` is the observable, and it needs its own process: it is per process
//! and never comes back down, so two measurements in one binary are one
//! observation. This file holds one test.

#![cfg(target_os = "linux")]

/// The picture itself is decoded before the canvas is computed, so the bound has
/// to sit above sixteen megapixels of gray.
/// anything near that means the check did not come first. The canvas is
/// 768,000,000 bytes.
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

/// One page, a hundred points square, carrying one `w` by `h` picture drawn
/// across half of it, one bit a sample. Half, not all: a single picture that
/// covers the page exactly is handed back as it is, and no canvas is built.
fn page_with_one(w: u32, h: u32) -> Vec<u8> {
    let content = "q 50 0 0 50 0 0 cm /Im0 Do Q\n";
    let data = vec![0xAAu8; (w as usize * h as usize).div_ceil(8)];
    let objs = [
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]\
         /Resources<</XObject<</Im0 5 0 R>>>>/Contents 4 0 R>>"
            .to_string(),
        format!("<</Length {}>>\nstream\n{content}endstream", content.len()),
        format!(
            "<</Type/XObject/Subtype/Image/Width {w}/Height {h}\
             /ColorSpace/DeviceGray/BitsPerComponent 1/Length {}>>\nstream\n",
            data.len()
        ) + &String::from_utf8_lossy(&data)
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
fn a_canvas_past_the_budget_is_refused_before_the_canvas_is_reserved() {
    let dir = std::env::temp_dir().join(format!("sigha-canvas-budget-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("tall.pdf");
    let out_dir = dir.join("out");
    std::fs::create_dir_all(&out_dir).expect("the output directory");
    std::fs::write(&input, page_with_one(2000, 8000)).expect("the document");

    let before = peak_vm_bytes();
    let r = fileconv::pdf_read::extract_embedded_images(
        &input.to_string_lossy(),
        &out_dir.to_string_lossy(),
        "png",
    );
    let grew = peak_vm_bytes().saturating_sub(before);
    let wrote: Vec<String> = std::fs::read_dir(&out_dir)
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);

    let why = match r {
        Ok(files) => panic!("a two hundred and fifty six megapixel canvas was composed: {files:?}"),
        Err(e) => e,
    };
    assert!(wrote.is_empty(), "the refusal left files behind: {wrote:?}");
    assert!(
        why.contains("a page image would be 16000 by 16000 pixels (256000000 in all), past the limit of 40000000 pixels"),
        "the refusal is not the canvas check: {why}"
    );
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
}
