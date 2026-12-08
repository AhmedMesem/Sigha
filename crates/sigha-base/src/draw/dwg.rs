//! DWG: refused by name and by version, never guessed at.
//!
//! The binary drafting format is what most drawings in the world are saved as, and
//! this build cannot read it. What it can do is say which format it is and which
//! release wrote it, because a DWG states that in its first six bytes: the tag `AC`
//! and four digits. A refusal that names the version is a refusal a person can act
//! on, because it tells them whether their copy of the file came from a program
//! this build has ever seen; "unsupported file" tells them nothing.
//!
//! Nothing here opens the file past those six bytes. A refusal that reads first and
//! then declines is not a refusal, and a half-read drawing is worse than an
//! unopened one.
//!
//! The version list is the one in the Open Design Alliance's DWG specification,
//! section 3.2.1, and the release history beside it; both read 2026-12-08. A tag
//! that is not in the list is still refused as DWG, with the tag quoted, because a
//! format this build does not read does not become readable by being newer.

/// A DWG version tag and the release that writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub tag: &'static str,
    pub release: &'static str,
}

/// The version tags this build can name.
pub const VERSIONS: [Version; 6] = [
    Version { tag: "AC1015", release: "AutoCAD 2000" },
    Version { tag: "AC1018", release: "AutoCAD 2004" },
    Version { tag: "AC1021", release: "AutoCAD 2007" },
    Version { tag: "AC1024", release: "AutoCAD 2010" },
    Version { tag: "AC1027", release: "AutoCAD 2013" },
    Version { tag: "AC1032", release: "AutoCAD 2018" },
];

/// The version a DWG's first bytes name, when they name one this build knows.
pub fn version(bytes: &[u8]) -> Option<Version> {
    let head = bytes.get(..6)?;
    VERSIONS.iter().copied().find(|v| v.tag.as_bytes() == head)
}

/// The six bytes a DWG starts with, if this looks like one at all.
pub fn tag(bytes: &[u8]) -> Option<String> {
    let head = bytes.get(..6)?;
    if head.starts_with(b"AC") && head.iter().skip(2).all(|b| b.is_ascii_digit()) {
        return std::str::from_utf8(head).ok().map(|s| s.to_string());
    }
    None
}

/// The sentence a person gets when they open a DWG.
///
/// It names the format, names the version when the file names one, and says what
/// this build does read, so the next thing they try is not a guess.
pub fn refusal(bytes: &[u8]) -> String {
    let reads = "This build reads DXF drawings; DWG is a different format and needs a reader of its own, which is not written yet. Nothing was read.";
    match (tag(bytes), version(bytes)) {
        (Some(t), Some(v)) => {
            format!("this is a DWG file, version tag {t} ({0}). {reads}", v.release)
        }
        (Some(t), None) => format!(
            "this is a DWG file, version tag {t}, which is not a release this build can name. {reads}"
        ),
        _ => format!("this file is not a DWG: its first bytes are not a version tag. {reads}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_known_tag_names_its_release() {
        for v in VERSIONS {
            let mut bytes = v.tag.as_bytes().to_vec();
            bytes.extend_from_slice(&[0u8; 24]);
            let sentence = refusal(&bytes);
            assert!(sentence.contains(v.tag), "{sentence}");
            assert!(sentence.contains(v.release), "{sentence}");
            assert!(sentence.contains("Nothing was read"), "{sentence}");
        }
    }

    #[test]
    fn an_unknown_tag_is_still_refused_as_dwg_and_quoted() {
        let mut bytes = b"AC1099".to_vec();
        bytes.extend_from_slice(&[0u8; 8]);
        let sentence = refusal(&bytes);
        assert!(sentence.contains("AC1099"), "{sentence}");
        assert!(sentence.contains("DWG"), "{sentence}");
        assert!(sentence.contains("not a release this build can name"), "{sentence}");
    }

    #[test]
    fn a_file_that_is_not_a_dwg_says_so_rather_than_claiming_to_be_one() {
        let sentence = refusal(b"0\nSECTION\n2\nHEADER\n");
        assert!(sentence.contains("not a DWG"), "{sentence}");
        // A short file is not a DWG either: six bytes is the least a header can be.
        assert!(refusal(b"AC10").contains("not a DWG"));
    }
}
