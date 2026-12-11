//! Generic XML must be refused as XML, not passed through the HTML reader.
//!
//! The HTML reader extracts text and ignores unknown element structure. That is
//! the wrong result for an XML document: successful conversion to incomplete
//! text hides that this build has no general XML reader.

use fileconv::{Args, RefusalKind, convert_detailed};

#[test]
fn generic_xml_is_refused_by_name_without_writing_truncated_text() {
    let dir = std::env::temp_dir().join(format!("sigha-xml-refusal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temporary directory");
    let input = dir.join("document.xml");
    let output = dir.join("document.txt");
    std::fs::write(
        &input,
        br#"<?xml version="1.0"?><root><item>value</item></root>"#,
    )
    .expect("small XML document");
    let xml = br#"<?xml version="1.0"?><root><item>value</item></root>"#;
    assert_eq!(
        fileconv::sniff::sniff_bytes(xml),
        None,
        "XML must not be named HTML"
    );
    assert_eq!(fileconv::sniff::unreadable_format(xml), Some("XML"));

    let result = convert_detailed(&Args {
        input: input.display().to_string(),
        target: output.display().to_string(),
        ..Args::default()
    });
    let refusal = result.expect_err("XML must not be passed to the HTML reader");
    assert!(
        matches!(refusal.kind, RefusalKind::RecognisedNotCarried { ref format, .. } if format == "XML"),
        "the refusal must identify XML as the unsupported format, got {:?}: {}",
        refusal.kind,
        refusal.text
    );
    assert!(
        refusal.text.contains("XML") && refusal.text.contains("no reader"),
        "the refusal should say this build has no XML reader: {}",
        refusal.text
    );
    assert!(
        !output.exists(),
        "a refused XML file must not leave incomplete text behind"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
