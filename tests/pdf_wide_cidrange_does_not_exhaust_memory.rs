//! A CMap may name a span of four billion codes in twenty bytes, and the
//! cidrange arm of the font CMap reader inserted one map entry per code.
//!
//! One page, one font, an embedded CMap encoding holding
//! `begincidrange <0000> <FFFFFFFF> 0`, one and a bit kilobytes of PDF: the
//! process climbed past four hundred megabytes of resident memory in six
//! seconds and had written no output. The bfrange arm of the same reader has
//! always bounded its span at 65536. The test builds that page, converts it,
//! and requires the conversion to finish.

use std::sync::mpsc;
use std::time::Duration;

/// Assemble a one page PDF whose single font carries the CMap given.
fn pdf_with_cmap(cmap: &str) -> Vec<u8> {
    let content = "BT /F1 24 Tf 20 100 Td <0001> Tj ET\n";
    let objs: Vec<String> = vec![
        "<</Type/Catalog/Pages 2 0 R>>".to_string(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".to_string(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]/Resources<</Font<</F1 5 0 R>>>>/Contents 4 0 R>>".to_string(),
        format!("<</Length {}>>\nstream\n{}endstream", content.len(), content),
        "<</Type/Font/Subtype/Type0/BaseFont/Test/Encoding 6 0 R/DescendantFonts[7 0 R]>>".to_string(),
        format!("<</Length {}>>\nstream\n{}endstream", cmap.len(), cmap),
        "<</Type/Font/Subtype/CIDFontType2/BaseFont/Test/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>/FontDescriptor 8 0 R/W[0[1000]]>>".to_string(),
        "<</Type/FontDescriptor/FontName/Test/Flags 4/FontBBox[0 0 1000 1000]/ItalicAngle 0/Ascent 1000/Descent 0/CapHeight 700/StemV 80>>".to_string(),
    ];
    let mut out = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (n, body) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{}\nendobj\n", n + 1, body));
    }
    let xref = out.len();
    out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
    for off in offsets {
        out.push_str(&format!("{off:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{}\n%%EOF\n",
        objs.len() + 1,
        xref
    ));
    out.into_bytes()
}

const WIDE: &str = "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
/CMapName /Test def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n\
1 begincidrange\n<0000> <FFFFFFFF> 0\nendcidrange\nendcmap\n\
CMapName currentdict /CMap defineresource pop\nend\nend\n";

fn extract_with_a_deadline(bytes: Vec<u8>) -> String {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(fileconv::formats::pdf_text::extract(&bytes));
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(text)) => text,
        Ok(Err(e)) => panic!("the conversion failed: {e}"),
        Err(_) => panic!(
            "the conversion did not return within five seconds. A cidrange of \
             <0000> <FFFFFFFF> makes the font CMap reader insert one entry per \
             code, four billion of them, and it grows until the machine dies"
        ),
    }
}

#[test]
fn a_cidrange_of_four_billion_codes_does_not_exhaust_memory() {
    let text = extract_with_a_deadline(pdf_with_cmap(WIDE));
    // The page draws code 1, which the range maps to cid 1. What matters here
    // is that the conversion returns at all, on a bounded map.
    let _ = text;
}

#[test]
fn the_same_cmap_without_the_wide_range_still_converts() {
    // The control: the same page, an ordinary two-code range. It must convert
    // both before and after the cap, so a green here is not the cap working.
    let narrow = WIDE.replace("<0000> <FFFFFFFF> 0", "<0000> <0001> 0");
    let _ = extract_with_a_deadline(pdf_with_cmap(&narrow));
}
