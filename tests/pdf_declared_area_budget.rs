//! The declared area of a page's pictures is summed and bounded before any of
//! them is decoded.
//!
//! Each picture on the page is checked against the decoder's own limit when it
//! is opened, but the page's total is not the decoder's business: four pictures
//! of 7504 by 10000 are seventy five megapixels each, under the eighty megapixel
//! limit, and three hundred together. `MAX_DECODED_PIXELS` at
//! `src/pdf_read.rs:236` is the only check that sees the sum, and it runs before
//! the first `decode_image` call.
//!
//! The four pictures are one bit a sample, so the document is thirty seven
//! megabytes and every byte of it decodes. That matters for what the green state
//! below can claim: the check prevents 300,160,000 bytes of decoded pictures,
//! which is above the 189,157,376 byte peak the process already stands on, so a
//! `VmPeak` that does not move is evidence and not arithmetic. A smaller page
//! would prove the message and nothing about the allocation. The document is
//! assembled as bytes and not as a `String`: the samples are not UTF-8, and
//! `from_utf8_lossy` turns each of them into three, which raises the peak the
//! measurement is taken against.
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

/// One page carrying four pictures of `w` by `h`, one bit a sample, all drawn
/// over the same hundred point square at two hundred points across. The composed
/// canvas is five thousand by five thousand (twenty five megapixels, under the
/// canvas limit) and the four pictures declare three hundred
/// megapixels between them, so the declared-area check is the only one that sees
/// the sum.
fn page_with_four(w: u32, h: u32) -> Vec<u8> {
    let content = b"q 200 0 0 200 0 0 cm /Im0 Do Q\nq 200 0 0 200 0 0 cm /Im1 Do Q\nq 200 0 0 200 0 0 cm /Im2 Do Q\nq 200 0 0 200 0 0 cm /Im3 Do Q\n";
    // One bit a sample, and a row is padded to a whole byte: the decoder wants
    // that many bytes and answers "no picture" when the stream is short, which
    // is what a width that is not a multiple of eight produces.
    let data_len = (w as usize).div_ceil(8) * h as usize;
    let image = |_n: u32| {
        let mut o = format!(
            "<</Type/XObject/Subtype/Image/Width {w}/Height {h}\
             /ColorSpace/DeviceGray/BitsPerComponent 1/Length {data_len}>>\nstream\n"
        )
        .into_bytes();
        o.extend(std::iter::repeat_n(0xAAu8, data_len));
        o.extend_from_slice(b"\nendstream");
        o
    };

    let mut objs: Vec<Vec<u8>> = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]\
          /Resources<</XObject<</Im0 5 0 R/Im1 6 0 R/Im2 7 0 R/Im3 8 0 R>>>>/Contents 4 0 R>>"
            .to_vec(),
        {
            let mut o = format!("<</Length {}>>\nstream\n", content.len()).into_bytes();
            o.extend_from_slice(content);
            o.extend_from_slice(b"endstream");
            o
        },
        image(0),
        image(1),
        image(2),
        image(3),
    ];

    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (n, body) in objs.iter_mut().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", n + 1).as_bytes());
        out.append(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[test]
fn a_page_whose_pictures_declare_too_much_area_in_all_is_refused_before_the_first_decode() {
    let dir = std::env::temp_dir().join(format!("sigha-declared-area-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("three.pdf");
    let out_dir = dir.join("out");
    std::fs::create_dir_all(&out_dir).expect("the output directory");
    let doc = page_with_four(7504, 10000);
    std::fs::write(&input, &doc).expect("the document");
    drop(doc);

    let before = peak_vm_bytes();
    let r = fileconv::pdf_read::extract_embedded_images(
        &input.to_string_lossy(),
        &out_dir.to_string_lossy(),
        "png",
    );
    let grew = peak_vm_bytes().saturating_sub(before);
    let _ = std::fs::remove_dir_all(&dir);

    let why = match r {
        Ok(files) => panic!("a page declaring three hundred megapixels was decoded: {files:?}"),
        Err(e) => e,
    };
    assert!(
        why.contains("the page's 4 image(s) declare 300160000 pixels in all, past the limit of 40000000 pixels"),
        "the refusal is not the declared-area check: {why}"
    );
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
}
