//! A page is not clean when part of its drawing never arrived.
//!
//! The reader already knows: `Pdf::streams_lost` counts the content streams it
//! could not decode, and the text path turns that count into a warning. The
//! render path used to throw the count away, so the same file gave two verdicts:
//! `sigha in.pdf out.txt` said the page's text was lost, and `sigha in.pdf
//! out.png` reported the page as drawn, with a png that is byte-identical to the
//! same page without the damaged stream. A stamp, a signature or a table rule
//! that lives in the stream that failed vanished from the picture and nothing
//! said so.

use crate::pdf_read;

fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("sigha-render-loss-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A one-page file whose page draws through two content streams: the first one
/// sets a line of text, the second one paints the page. When `damage` is set the
/// second stream's Flate body is cut short, so it cannot be decoded at all.
fn page_with_two_streams(damage: bool) -> Vec<u8> {
    let text = b"BT /F1 18 Tf 30 100 Td (VISIBLE LINE) Tj ET".to_vec();
    let paint = b"0 0 0 rg 0 0 300 200 re f".to_vec();
    // Damaged: a zlib header followed by bytes that are not a deflate block, so
    // the stream cannot be decoded as zlib and cannot be decoded as raw deflate
    // either (the first byte 0xff asks for the reserved block type 3).
    let flate = if damage {
        let mut junk = vec![0x78u8, 0x9c];
        junk.extend_from_slice(&[0xffu8; 10]);
        junk
    } else {
        deflate(&paint)
    };

    let objs: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F1 10 0 R >> >> /Contents [4 0 R 5 0 R] >>".to_vec(),
        stream(&text, None),
        stream(&flate, Some("/Filter /FlateDecode")),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];

    let mut out: Vec<u8> = b"%PDF-1.4\n".to_vec();
    let mut offsets: Vec<usize> = Vec::new();
    for (i, body) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objs.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn stream(body: &[u8], extra: Option<&str>) -> Vec<u8> {
    let dict = match extra {
        Some(e) => format!("<< /Length {} {e} >>", body.len()),
        None => format!("<< /Length {} >>", body.len()),
    };
    let mut out = format!("{dict}\nstream\n").into_bytes();
    out.extend_from_slice(body);
    out.extend_from_slice(b"\nendstream");
    out
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut scratch = crate::base::deflate::Scratch::new();
    crate::base::deflate::zlib::compress_with(data, &mut scratch)
}

fn render(pdf: &std::path::Path, dir: &std::path::Path) -> Vec<pdf_read::PageOutcome> {
    let out = dir.join("out");
    pdf_read::render_pages(
        &pdf.to_string_lossy(),
        &out.to_string_lossy(),
        "p",
        "png",
        72,
    )
    .expect("a page this small renders")
}

#[test]
fn a_page_that_lost_a_content_stream_says_so_on_the_render_path() {
    let dir = scratch("damaged");
    let pdf = dir.join("one-damaged.pdf");
    std::fs::write(&pdf, page_with_two_streams(true)).unwrap();
    let pages = render(&pdf, &dir);
    assert_eq!(pages.len(), 1, "one page");
    let note = pages[0].note.clone().unwrap_or_default();
    assert!(
        note.contains("content stream"),
        "the page is missing a stream it named and the note has to say so; the note was {note:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_that_lost_nothing_still_says_nothing() {
    let dir = scratch("clean");
    let pdf = dir.join("both-streams.pdf");
    std::fs::write(&pdf, page_with_two_streams(false)).unwrap();
    let pages = render(&pdf, &dir);
    assert_eq!(pages.len(), 1, "one page");
    assert_eq!(
        pages[0].note, None,
        "a page that lost nothing must stay quiet, or the note teaches a person to skip it"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
