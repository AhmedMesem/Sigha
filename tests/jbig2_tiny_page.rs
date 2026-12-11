//! A hand-built JBIG2 page in a PDF, decoded through the user's page reader.
//!
//! The stream has one page-information segment and one generic MMR region. The
//! region codes a black top row and seven white rows in an 8x8 image. The PDF
//! draws that image over an 8x8 point page at 72 dpi, so the rendered pixels
//! have the same dimensions and each output sample can be checked directly.

fn segment(number: u32, kind: u8, page: u8, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&number.to_be_bytes());
    out.push(kind);
    out.push(0); // zero referred-to segments
    out.push(page);
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(data);
    out
}

fn page_info(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // x resolution
    out.extend_from_slice(&0u32.to_be_bytes()); // y resolution
    out.push(0); // default white pixel and OR combination
    out.extend_from_slice(&[0, 0]); // default striping
    out
}

fn generic_mmr_region(width: u32, height: u32, coded: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes()); // x
    out.extend_from_slice(&0u32.to_be_bytes()); // y
    out.push(0); // OR combination
    out.push(1); // MMR coding
    out.extend_from_slice(coded);
    out
}

/// Rows: eight black pixels, then seven white rows. The first two rows use
/// horizontal mode because the reference line changes; the remaining rows are
/// vertical-0 codes. Bits are packed most-significant first.
fn black_row_then_white_rows() -> Vec<u8> {
    let bits = concat!(
        "001",
        "00110101",
        "000101", // white run 0, black run 8
        "001",
        "10011",
        "0000110111", // white run 8, black run 0
        "1",
        "1",
        "1",
        "1",
        "1",
        "1", // six vertical-0 rows
    );
    let mut out = Vec::new();
    for chunk in bits.as_bytes().chunks(8) {
        let mut byte = 0u8;
        for bit in chunk {
            byte = (byte << 1) | u8::from(*bit == b'1');
        }
        byte <<= 8 - chunk.len();
        out.push(byte);
    }
    out
}

fn jbig2_page() -> Vec<u8> {
    let mut stream = segment(0, 48, 1, &page_info(8, 8));
    stream.extend_from_slice(&segment(
        1,
        38,
        1,
        &generic_mmr_region(8, 8, &black_row_then_white_rows()),
    ));
    stream
}

fn pdf_with_jbig2(stream: &[u8]) -> Vec<u8> {
    let content = b"q 8 0 0 8 0 0 cm /Im0 Do Q\n";
    let mut objects = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 8 8]/Resources<</XObject<</Im0 5 0 R>>>>/Contents 4 0 R>>".to_vec(),
    ];
    let mut content_obj = format!("<</Length {}>>\nstream\n", content.len()).into_bytes();
    content_obj.extend_from_slice(content);
    content_obj.extend_from_slice(b"endstream");
    objects.push(content_obj);

    let mut image_obj = format!(
        "<</Type/XObject/Subtype/Image/Width 8/Height 8/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/JBIG2Decode/Length {}>>\nstream\n",
        stream.len()
    )
    .into_bytes();
    image_obj.extend_from_slice(stream);
    image_obj.extend_from_slice(b"\nendstream");
    objects.push(image_obj);

    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[test]
fn a_pdf_jbig2_mmr_region_renders_the_black_row_and_white_paper() {
    let stream = jbig2_page();
    let direct =
        fileconv::jbig2::decode(&stream, None, 8, 8).expect("the hand-built JBIG2 stream decodes");
    assert_eq!(
        direct.len(),
        8,
        "an 8x8 one-bit image has eight packed rows"
    );
    assert_eq!(direct[0], 0x00, "the first row is black");
    assert_eq!(&direct[1..], &[0xFF; 7], "the remaining rows are white");

    let dir = std::env::temp_dir().join(format!("sigha-jbig2-tiny-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch directory");
    let input = dir.join("tiny.pdf");
    let output = dir.join("rendered");
    std::fs::write(&input, pdf_with_jbig2(&stream)).expect("write hand-built PDF");
    let pages = fileconv::pdf_read::render_pages(
        &input.to_string_lossy(),
        &output.to_string_lossy(),
        "jbig2",
        "png",
        72,
    )
    .expect("the PDF page renders");
    assert_eq!(pages.len(), 1, "the document has one page");
    assert!(
        pages[0].note.is_none(),
        "the image was refused: {:?}",
        pages[0].note
    );
    let png = std::fs::read(&pages[0].file).expect("rendered PNG exists");
    let pix = fileconv::png_read::decode(&png).expect("rendered PNG decodes");
    assert_eq!(
        pix.dimensions(),
        (8, 8),
        "the page is rendered without rescaling"
    );
    let rgba = pix.to_rgba8();
    for y in 0..8u32 {
        for x in 0..8u32 {
            let at = ((y * 8 + x) * 4) as usize;
            let expected = if y == 0 { 0 } else { 255 };
            assert_eq!(rgba.as_raw()[at], expected, "pixel ({x},{y}) red channel");
            assert_eq!(
                rgba.as_raw()[at + 1],
                expected,
                "pixel ({x},{y}) green channel"
            );
            assert_eq!(
                rgba.as_raw()[at + 2],
                expected,
                "pixel ({x},{y}) blue channel"
            );
            assert_eq!(rgba.as_raw()[at + 3], 255, "pixel ({x},{y}) alpha");
        }
    }
    eprintln!("rendered verification image: {}", pages[0].file);
    // Keep the rendered page available for visual inspection by the runner.
}
