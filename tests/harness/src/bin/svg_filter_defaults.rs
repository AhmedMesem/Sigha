//! A filter attribute that does not parse takes the value a missing attribute
//! takes, and the document says so through the scene's dropped list.
//!
//! Every expected number here comes from the SVG specification, not from this
//! renderer. SVG 1.1 section 15.7.4 fixes the filter region:
//!
//!   "If 'x' or 'y' is not specified, the effect is as if a value of -10% were
//!    specified. If 'width' or 'height' is not specified, the effect is as if a
//!    value of 120% were specified."
//!
//! and of feGaussianBlur's stdDeviation: "A value of zero disables the effect of
//! the given filter primitive (i.e., the result is the filter input image)", which
//! is what this renderer does by not attaching a filter at all. So a filter that
//! names none of its four region attributes covers [-0.1, -0.1, 1.2, 1.2] of the
//! object bounding box, and a filter whose x is "abc" covers the same region as a
//! filter with no x: the value did not parse, so there is no value, and the
//! specification's default is what applies.
//!
//! What this check does not claim, because the specification does not say it:
//! SVG 1.1's normative appendix F.2 puts a document in error when "an element has
//! an attribute or property value which is not permissible according to this
//! specification", and would render it up to but not including that element. The
//! rule pinned below is narrower and is the one the fix states: a value that does
//! not parse is treated as an absent value, so the default applies and the
//! attribute is reported. That is this tree's choice; the check proves the tree
//! keeps it, not that the standard demands it.
//!
//! The reader this replaced answered 0.0 for anything it could not parse, and
//! zero is not "no value" in a filter region: x="abc" became a region starting at
//! the left edge of the bounding box instead of 10% outside it, and width="wide"
//! became a region of no width at all, so the shape drew without the filter the
//! file asked for and nothing said so. Each malformed case below therefore
//! asserts two things: the region is the specification's default, and the scene
//! reports that attribute as the one that did not parse.
//!
//! stdDeviation is a <number-optional-number> and the same section makes a
//! negative value an error: "A negative value is an error (see Error processing)."
//! The answer this renderer gives a value it cannot use is the one below, report
//! it and disable the effect, so stdDeviation="-4" must be reported and blur
//! nothing. Read as a value it is worse than unreadable: it is not over zero, so
//! the filter was dropped for that reason and the document was never told. A
//! number too large for the kernel, like 1e400, is the same shape and reaches the
//! blur as an infinite radius.
//!
//! One half cannot be told apart by a value, and it is written here rather than
//! left to be discovered: zero is what disables the effect, so a malformed
//! stdDeviation and an absent one both end at sigma 0 and the filter is not
//! attached either way. For that half the assertion is on the report alone.

use fileconv::svg::{Filter, Scene, parse};

/// SVG 1.1 section 15.7.4: x and y default to -10%, width and height to 120%.
const DEFAULT_REGION: [f32; 4] = [-0.1, -0.1, 1.2, 1.2];

const NO_REGION: &str = r##"<defs><filter id="f"><feGaussianBlur stdDeviation="4"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const BAD_X: &str = r##"<defs><filter id="f" x="abc"><feGaussianBlur stdDeviation="4"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const BAD_Y: &str = r##"<defs><filter id="f" y=""><feGaussianBlur stdDeviation="4"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const BAD_WIDTH: &str = r##"<defs><filter id="f" width="wide"><feGaussianBlur stdDeviation="4"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const BAD_HEIGHT: &str = r##"<defs><filter id="f" height="12x%"><feGaussianBlur stdDeviation="4"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const VALID_REGION: &str = r##"<defs><filter id="f" x="-50%" y="-0.25" width="150%" height="2"><feGaussianBlur stdDeviation="4"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const BAD_SD: &str = r##"<defs><filter id="f"><feGaussianBlur stdDeviation="abc"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const NO_SD: &str = r##"<defs><filter id="f"><feGaussianBlur/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const NEGATIVE_SD: &str = r##"<defs><filter id="f"><feGaussianBlur stdDeviation="-4"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const INFINITE_SD: &str = r##"<defs><filter id="f"><feGaussianBlur stdDeviation="1e400"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const SD0: &str = r##"<defs><filter id="f"><feGaussianBlur stdDeviation="0"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;
const SD4: &str = r##"<defs><filter id="f"><feGaussianBlur stdDeviation="4"/></filter></defs><rect x="10" y="10" width="20" height="40" fill="#000" filter="url(#f)"/>"##;

fn scene(name: &str, inner: &str) -> Scene {
    let doc =
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200">{inner}</svg>"#);
    match parse(doc.as_bytes()) {
        Ok(s) => s,
        Err(e) => panic!("{name}: the document did not parse at all: {e}"),
    }
}

fn filter(s: &Scene) -> Option<&Filter> {
    s.items.iter().flat_map(|i| i.filters.iter()).next()
}

fn reports(s: &Scene) -> Vec<(String, String)> {
    s.dropped.iter().map(|d| (d.element.clone(), d.attribute.clone())).collect()
}

fn wanted(reported: &[(&str, &str)]) -> Vec<(String, String)> {
    reported.iter().map(|(e, a)| ((*e).to_string(), (*a).to_string())).collect()
}

/// The region this filter covers, and the attributes the scene reports as
/// unreadable. Both are asserted: a fix that reached the right default by
/// ignoring the attribute silently would pass the first and fail the second.
fn expect_region(name: &str, inner: &str, want: [f32; 4], reported: &[(&str, &str)]) {
    let s = scene(name, inner);
    let f = match filter(&s) {
        Some(f) => f,
        None => panic!(
            "{name}: no filter reached the item, so its region cannot be read; the filter was \
             dropped entirely, which is not what a filter with a readable stdDeviation does"
        ),
    };
    assert_eq!(
        f.region, want,
        "{name}: the region is {:?} and SVG 1.1 section 15.7.4 makes it {want:?} for this document",
        f.region
    );
    let got = reports(&s);
    assert_eq!(
        got,
        wanted(reported),
        "{name}: the scene reports {got:?} and this document should report {:?}",
        wanted(reported)
    );
}

/// The blur radius, or the absence of a filter, plus the same report check.
fn expect_sigma(name: &str, inner: &str, want: Option<f32>, reported: &[(&str, &str)]) {
    let s = scene(name, inner);
    match (filter(&s), want) {
        (Some(f), Some(w)) => assert_eq!(
            f.sigma, w,
            "{name}: the sigma is {} and the document's stdDeviation is {w}",
            f.sigma
        ),
        (None, None) => {}
        (Some(f), None) => panic!(
            "{name}: a filter reached the item with sigma {}, and this document must attach none",
            f.sigma
        ),
        (None, Some(w)) => panic!("{name}: no filter reached the item and this document asks for sigma {w}"),
    }
    let got = reports(&s);
    assert_eq!(
        got,
        wanted(reported),
        "{name}: the scene reports {got:?} and this document should report {:?}",
        wanted(reported)
    );
}

fn main() {
    // The default itself, from a document with nothing wrong in it. This is the
    // value the four malformed cases below have to land on.
    expect_region("no region attributes", NO_REGION, DEFAULT_REGION, &[]);

    // One attribute at a time, each unreadable in a different way: a word, an
    // empty string, a word, and a number with a stray character in it.
    expect_region("x does not parse", BAD_X, DEFAULT_REGION, &[("filter", "x")]);
    expect_region("y does not parse", BAD_Y, DEFAULT_REGION, &[("filter", "y")]);
    expect_region("width does not parse", BAD_WIDTH, DEFAULT_REGION, &[("filter", "width")]);
    expect_region("height does not parse", BAD_HEIGHT, DEFAULT_REGION, &[("filter", "height")]);

    // A readable value is still read as a value, in both the number and the
    // percentage form, and nothing is reported.
    expect_region("all four given", VALID_REGION, [-0.5, -0.25, 1.5, 2.0], &[]);

    // stdDeviation: a malformed value, an absent one, and a good one.
    expect_sigma("stdDeviation does not parse", BAD_SD, None, &[("feGaussianBlur", "stdDeviation")]);
    expect_sigma("stdDeviation absent", NO_SD, None, &[]);
    expect_sigma("stdDeviation 0", SD0, None, &[]);
    // A negative radius is an error, not a small blur, and it is reported here
    // rather than dropped in silence.
    expect_sigma(
        "stdDeviation is negative",
        NEGATIVE_SD,
        None,
        &[("feGaussianBlur", "stdDeviation")],
    );
    // 1e400 is over f32's range, so it parses to infinity: reported and disabled
    // rather than handed to the kernel as a radius.
    expect_sigma(
        "stdDeviation is infinite",
        INFINITE_SD,
        None,
        &[("feGaussianBlur", "stdDeviation")],
    );
    expect_sigma("stdDeviation 4", SD4, Some(4.0), &[]);

    println!(
        "svg_filter_defaults: 12 documents, 4 malformed region attributes and 3 unusable stdDeviation \
         values checked against SVG 1.1's own rules, 0 failed"
    );
}
