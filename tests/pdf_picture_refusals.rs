//! The picture filters this build refuses, refused on purpose.
//!
//! Each fixture is a one-page document whose only content is an image XObject
//! with one filter. The point is not that the picture cannot be decoded - it is
//! that the refusal fires and says which filter it was, instead of the stream
//! being half-decoded into something that looks like a picture. The control at
//! the end is a plain sample image with no filter, which must still come back:
//! without it a reader that refused every picture would pass every test above.

use fileconv::formats::images::ImageLimits;
use fileconv::formats::pdf_image::extract;

/// A one-page document whose single XObject is an image with `extra` spliced
/// into its dictionary and `data` as its stream.
fn document(extra: &str, data: &[u8]) -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] \
         /Resources << /XObject << /Im0 4 0 R >> >> >>"
            .to_string(),
        format!(
            "<< /Type /XObject /Subtype /Image /Width 8 /Height 8 \
             /ColorSpace /DeviceGray /BitsPerComponent 8 {extra} /Length {} >>\nstream\n",
            data.len()
        ) + &String::from_utf8_lossy(data)
            + "\nendstream",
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

/// The one reason the document was skipped, and nothing found.
fn refused_by(extra: &str, data: &[u8]) -> String {
    let pdf = document(extra, data);
    let (found, skipped) = extract(&pdf, ImageLimits::DEFAULT).expect("the document parses");
    assert!(
        found.is_empty(),
        "a picture this build refuses must not be handed back as data: {} found",
        found.len()
    );
    assert_eq!(skipped.len(), 1, "one picture, one reason: {skipped:?}");
    skipped[0].reason.clone()
}

#[test]
fn a_jpeg_2000_picture_is_refused_by_name() {
    // The bytes are a JPEG 2000 signature and nothing else: the refusal must
    // come from the filter, not from how much of the stream is there. The
    // reason carries the reader's own prefix, which is what a caller sees.
    let reason = refused_by("/Filter /JPXDecode", &[0x00, 0x00, 0x00, 0x0C, 0x6A, 0x50, 0x20, 0x20]);
    assert_eq!(reason, "pdf: a JPEG 2000 picture is not carried yet", "{reason}");
}

#[test]
fn a_fax_coded_picture_is_refused_by_name() {
    let reason = refused_by("/Filter /CCITTFaxDecode", &[0x00, 0x00, 0x00]);
    assert_eq!(reason, "pdf: a fax-coded picture is not carried yet", "{reason}");
}

#[test]
fn a_jbig2_picture_is_refused_by_name() {
    let reason = refused_by("/Filter /JBIG2Decode", &[0x97, 0x4A, 0x42, 0x32]);
    assert_eq!(reason, "pdf: a JBIG2 picture is not carried yet", "{reason}");
}

#[test]
fn a_plain_sample_picture_still_comes_back() {
    // Eight by eight, one byte per sample, no filter. Without this the three
    // tests above would pass on a reader that refused every picture it saw.
    let samples: Vec<u8> = (0..64u8).collect();
    let pdf = document("", &samples);
    let (found, skipped) = extract(&pdf, ImageLimits::DEFAULT).expect("the document parses");
    assert!(skipped.is_empty(), "nothing to refuse here: {skipped:?}");
    assert_eq!(found.len(), 1, "the picture is carried");
    assert_eq!(found[0].data.media_type, "image/png", "samples become a PNG");
}
