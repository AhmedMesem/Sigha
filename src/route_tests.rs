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
