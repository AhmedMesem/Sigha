use crate::{routes, DOC_OUTS};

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
    use crate::LossKind::*;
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
    use crate::wui::strings::{loss_phrase, Lang};
    let langs = [
        Lang::En, Lang::Ar, Lang::Fr, Lang::De, Lang::Es, Lang::Tr, Lang::Ru, Lang::Uk, Lang::Fa,
        Lang::Pt,
    ];
    let kinds = [
        crate::LossKind::Reencoded,
        crate::LossKind::PaletteLimited,
        crate::LossKind::TextOnly,
        crate::LossKind::RecognisedText,
        crate::LossKind::GeometryOnly,
        crate::LossKind::OneFrame,
        crate::LossKind::SoundOnly,
        crate::LossKind::Rasterised,
        crate::LossKind::StructureRebuilt,
    ];
    for l in langs {
        for k in kinds {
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
