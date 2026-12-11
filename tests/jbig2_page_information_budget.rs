//! A JBIG2 stream that carries its own page size is held to the megapixel
//! ceiling, not to the size the image dictionary declares.
//!
//! A JBIG2 stream inside a pdf is decoded by `src/jbig2.rs`. The image
//! dictionary says how big the picture is, and that is what the caller passes
//! down as the fallback - but a stream may carry a page information segment
//! (type 48) whose own width and height override it, four bytes each, in a
//! thirty byte stream. `decode_segments` (`src/jbig2.rs:895`) reads them and the
//! guard at `:911` refuses `w * h` past `MAX_PIXELS` before `Bitmap::new`
//! (`:12`) builds `w * h` bytes.
//!
//! The fixture is thirty bytes of segments and a page that draws it. The image
//! dictionary says eight by eight; the segment says a hundred thousand square,
//! which is ten billion bytes of bitmap for a file that fits in a pocket.
//!
//! Call path: `fileconv in.pdf out.png` -> `src/lib.rs` -> `pdf_read::render_pages`
//! -> `Doc::render` -> the image decode -> `jbig2::decode` (`src/pdf_read.rs:759`)
//! -> `decode_bitmap` -> `decode_segments`.
//!
//! `VmPeak` is the observable and it needs its own process: per process, never
//! comes back down. This file holds one test.

#![cfg(target_os = "linux")]

const MIB: usize = 1 << 20;
const BOUND: u64 = 100 * MIB as u64;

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

/// One page information segment claiming `w` by `h`, as a stream inside a pdf:
/// no file header, one segment, thirty bytes.
fn page_information(w: u32, h: u32) -> Vec<u8> {
    let mut o = Vec::new();
    o.extend_from_slice(&0u32.to_be_bytes()); // segment number
    o.push(48); // page information
    o.push(0); // referred-to count
    o.push(1); // page association
    o.extend_from_slice(&19u32.to_be_bytes()); // data length
    o.extend_from_slice(&w.to_be_bytes());
    o.extend_from_slice(&h.to_be_bytes());
    o.extend_from_slice(&0u32.to_be_bytes()); // x resolution
    o.extend_from_slice(&0u32.to_be_bytes()); // y resolution
    o.push(0); // flags: default pixel 0, no combination operator
    o.extend_from_slice(&[0, 0]); // striping
    o
}

/// One page drawing one JBIG2 image whose stream is `stream`, with the image
/// dictionary declaring eight by eight.
fn page_with_jbig2(stream: &[u8]) -> Vec<u8> {
    let content = b"q 100 0 0 100 0 0 cm /Im0 Do Q\n";
    let mut objs: Vec<Vec<u8>> = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]\
          /Resources<</XObject<</Im0 5 0 R>>>>/Contents 4 0 R>>"
            .to_vec(),
        {
            let mut o = format!("<</Length {}>>\nstream\n", content.len()).into_bytes();
            o.extend_from_slice(content);
            o.extend_from_slice(b"endstream");
            o
        },
        {
            let mut o = format!(
                "<</Type/XObject/Subtype/Image/Width 8/Height 8\
                 /ColorSpace/DeviceGray/BitsPerComponent 1/Filter/JBIG2Decode/Length {}>>\nstream\n",
                stream.len()
            )
            .into_bytes();
            o.extend_from_slice(stream);
            o.extend_from_slice(b"\nendstream");
            o
        },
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
fn a_jbig2_page_information_segment_past_the_ceiling_is_refused_before_its_bitmap() {
    // The twin first: the same generator at eight by eight, decoded by the same
    // function the reader calls. This is the proof that the segment is parsed at
    // all - a stream the parser rejected would also refuse the big one.
    let small = page_information(8, 8);
    assert_eq!(small.len(), 30, "the segment is not the size the header says");
    let bits = fileconv::jbig2::decode(&small, None, 8, 8).expect("the twin decodes");
    assert_eq!(bits.len(), 8, "the twin is not eight by eight at one bit a pixel");
    assert!(
        bits.iter().all(|b| *b == 0xFF),
        "the twin did not come back as a white eight by eight bitmap"
    );

    let stream = page_information(100_000, 100_000);
    let doc = page_with_jbig2(&stream);
    let dir = std::env::temp_dir().join(format!("sigha-jbig2-page-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch directory");
    let input = dir.join("page.pdf");
    let out_dir = dir.join("out");
    std::fs::create_dir_all(&out_dir).expect("the output directory");
    std::fs::write(&input, &doc).expect("the document");

    let before = peak_vm_bytes();
    let made = fileconv::pdf_read::render_pages(
        &input.to_string_lossy(),
        &out_dir.to_string_lossy(),
        "p",
        "png",
        72,
    );
    let grew = peak_vm_bytes().saturating_sub(before);
    let _ = std::fs::remove_dir_all(&dir);

    assert!(
        made.is_ok(),
        "a page whose image is refused is still a page: {:?}",
        made.err()
    );
    assert!(
        grew < BOUND,
        "the refusal reserved {grew} bytes for a ten billion byte bitmap"
    );
}
