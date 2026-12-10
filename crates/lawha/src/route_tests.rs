use fileconv::{routes, DOC_OUTS};

/// The nine kinds the interface can name, kept once.
///
/// Both the language walk and the route walk read this list, and
/// `the_kinds_the_picker_can_name_are_the_kinds_the_table_can_cost` holds it
/// against the table in both directions, so a kind added to the table cannot
/// slip past either check and a kind that no route costs cannot sit here
/// pretending to be reachable.
const KINDS: [fileconv::LossKind; 9] = [
    fileconv::LossKind::Reencoded,
    fileconv::LossKind::PaletteLimited,
    fileconv::LossKind::TextOnly,
    fileconv::LossKind::RecognisedText,
    fileconv::LossKind::GeometryOnly,
    fileconv::LossKind::OneFrame,
    fileconv::LossKind::SoundOnly,
    fileconv::LossKind::Rasterised,
    fileconv::LossKind::StructureRebuilt,
];

/// The sources the walk reads, every one the table answers for.
const SOURCES: &[&str] = &[
    "pdf", "mesh", "image", "video", "audio", "docx", "odt", "epub", "rtf", "xlsx", "pptx", "md",
    "html", "txt", "csv", "tsv",
];

#[test]
fn every_cell_of_the_output_table_is_a_route_the_window_can_take() {
    for (from, outs) in DOC_OUTS {
        for to in *outs {
            assert!(
                !routes(from, to).is_empty(),
                "the table offers {from} to {to}, and routes refuses it"
            );
        }
    }
}

#[test]
fn a_pptx_target_is_refused_and_never_offered() {
    assert!(routes("docx", "pptx").is_empty());
    assert!(DOC_OUTS
        .iter()
        .all(|(_, outs)| !outs.contains(&"pptx")));
}

#[test]
fn a_route_carries_the_losses_its_own_detail_used_to_describe() {
    use fileconv::LossKind::*;
    assert_eq!(routes("pdf", "txt")[0].losses, &[TextOnly]);
    assert_eq!(routes("pdf", "txt")[1].losses, &[TextOnly, RecognisedText]);
    assert_eq!(routes("mesh", "stl")[0].losses, &[GeometryOnly]);
    assert_eq!(routes("pdf", "png")[0].losses, &[Rasterised]);
    assert_eq!(routes("docx", "pdf")[0].losses, &[StructureRebuilt]);
    assert_eq!(routes("image", "gif")[0].losses, &[Reencoded, PaletteLimited]);
    assert!(routes("image", "webp")[0].losses.is_empty());
    assert_eq!(routes("video", "flac")[0].losses, &[SoundOnly]);
    assert_eq!(routes("video", "gif")[0].losses, &[Reencoded, PaletteLimited]);
    assert_eq!(routes("video", "jpg")[0].losses, &[OneFrame]);
    assert_eq!(routes("video", "mp4")[0].losses, &[Reencoded]);
    assert!(routes("audio", "wav")[0].losses.is_empty());
}

#[test]
fn every_loss_kind_is_named_in_every_language() {
    use crate::strings::{loss_phrase, Lang};
    let langs = [
        Lang::En, Lang::Ar, Lang::Fr, Lang::De, Lang::Es, Lang::Tr, Lang::Ru, Lang::Uk, Lang::Fa,
        Lang::Pt,
    ];
    for l in langs {
        for k in KINDS {
            let p = loss_phrase(l, k);
            assert!(!p.trim().is_empty(), "{:?} has no phrase for {:?}", l, k);
            assert!(
                p.chars().any(|c| c.is_alphabetic()),
                "{:?} phrase for {:?} has no letters: {}",
                l,
                k,
                p
            );
        }
    }
}

/// No two loss kinds are indistinguishable by any route.
///
/// The property, stated so it can be argued with: for any two kinds, some route
/// in the table carries one without the other. If a pair fails that, the picker
/// is telling a person the same thing twice and the report cannot say which of
/// the two a conversion costs. The walk is over every source kind and every
/// target the table offers, so a route added later is in it without an edit.
#[test]
fn no_route_tells_two_of_the_nine_kinds_apart() {
    let mut walked: Vec<Vec<fileconv::LossKind>> = Vec::new();
    for source in SOURCES {
        for target in fileconv::TARGET_EXTS {
            for route in routes(source, target) {
                walked.push(route.losses.to_vec());
            }
        }
    }
    assert!(walked.len() > 50, "the walk found {} routes, so it is not reading the table", walked.len());
    let mut pairs = Vec::new();
    for (i, a) in KINDS.iter().enumerate() {
        for b in KINDS.iter().skip(i + 1) {
            let both = walked.iter().filter(|r| r.contains(a) && r.contains(b)).count();
            let a_only = walked.iter().filter(|r| r.contains(a) && !r.contains(b)).count();
            let b_only = walked.iter().filter(|r| r.contains(b) && !r.contains(a)).count();
            if both > 0 && a_only == 0 && b_only == 0 {
                pairs.push((*a, *b, both));
            }
        }
    }
    assert!(pairs.is_empty(), "two kinds are indistinguishable: {:?}", pairs);
}

/// The list the two walks read is the table's own list, not a wish.
///
/// A kind in the list that no route costs would let the language walk prove a
/// phrase for something a person can never be told, and a kind the table costs
/// that is missing from the list would never be walked at all.
#[test]
fn the_kinds_the_picker_can_name_are_the_kinds_the_table_can_cost() {
    let mut in_table: Vec<fileconv::LossKind> = Vec::new();
    for source in SOURCES {
        for target in fileconv::TARGET_EXTS {
            for route in routes(source, target) {
                for k in route.losses {
                    if !in_table.contains(k) {
                        in_table.push(*k);
                    }
                }
            }
        }
    }
    for k in KINDS {
        assert!(
            in_table.contains(&k),
            "{:?} is in the list and no route costs it, so it is a phrase with nothing behind it",
            k
        );
    }
    for k in &in_table {
        assert!(
            KINDS.contains(k),
            "{:?} is cost by a route and is not in the list, so neither walk reads it",
            k
        );
    }
    assert_eq!(in_table.len(), KINDS.len());
}
