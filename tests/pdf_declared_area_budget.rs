//! The declared area of a page's pictures is summed and bounded before any of
//! them is decoded.
//!
//! Each picture on the page is checked against the decoder's own limit when it
//! is opened, but the page's total is not the decoder's business: two pictures
//! of six thousand by four thousand are twenty four megapixels each, under the
//! eighty megapixel limit, and forty eight megapixels together. Both are one bit
//! a sample, so the fixture is six megabytes and every byte of it decodes - the
//! red state below allocates the pictures, which is what the check prevents.
//! `MAX_DECODED_PIXELS` at `src/pdf_read.rs:236` is the only check that sees the
//! sum, and it runs before the first `decode_image` call.
//!
//! Call path: `pdf_read::extract_embedded_images` -> `compose_page_image` ->
//! the declared-area check -> `decode_image`. This function has no caller in the
//! binary: the only thing that reaches it is the fuzz harness
//! (`tests/harness/src/bin/fuzz.rs:1013`), so this gate is reachable from a test
//! and from the harness, not from a user entry point.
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

/// One page carrying two pictures of `w` by `h`, one bit a sample, both drawn
/// over the same hundred point square. The composed canvas is six thousand by
/// six thousand (thirty six megapixels, under the canvas limit) and the two
/// pictures declare forty eight megapixels between them, so the declared-area
/// check is the only one that sees the sum.
fn page_with_two(w: u32, h: u32) -> Vec<u8> {
    let content = "q 100 0 0 100 0 0 cm /Im0 Do Q\nq 100 0 0 100 0 0 cm /Im1 Do Q\n";
    let data = vec![0xAAu8; (w as usize * h as usize).div_ceil(8)];
    let image = format!(
        "<</Type/XObject/Subtype/Image/Width {w}/Height {h}\
         /ColorSpace/DeviceGray/BitsPerComponent 1/Length {}>>\nstream\n",
        data.len()
    ) + &String::from_utf8_lossy(&data)
        + "\nendstream";
    let objs = [
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]\
         /Resources<</XObject<</Im0 5 0 R/Im1 6 0 R>>>>/Contents 4 0 R>>"
            .to_string(),
        format!("<</Length {}>>\nstream\n{content}endstream", content.len()),
        image.clone(),
        image,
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
fn a_page_whose_pictures_declare_too_much_area_in_all_is_refused_before_the_first_decode() {
    let dir = std::env::temp_dir().join(format!("sigha-declared-area-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("two.pdf");
    let out_dir = dir.join("out");
    std::fs::create_dir_all(&out_dir).expect("the output directory");
    std::fs::write(&input, page_with_two(6000, 4000)).expect("the document");

    let before = peak_vm_bytes();
    let r = fileconv::pdf_read::extract_embedded_images(
        &input.to_string_lossy(),
        &out_dir.to_string_lossy(),
        "png",
    );
    let grew = peak_vm_bytes().saturating_sub(before);
    let _ = std::fs::remove_dir_all(&dir);

    let why = match r {
        Ok(files) => panic!("a page declaring forty eight megapixels was decoded: {files:?}"),
        Err(e) => e,
    };
    assert!(
        why.contains("the page's 2 image(s) declare 48000000 pixels in all, past the limit of 40000000 pixels"),
        "the refusal is not the declared-area check: {why}"
    );
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
}
