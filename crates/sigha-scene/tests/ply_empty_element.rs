//! An element that declares rows but no properties holds no bytes per row, so a
//! count in the billions costs nothing to write and a gigabyte to read. The
//! reader refuses it at the header.

use sigha_scene::mesh::ply;

fn refusal(header_tail: &str) -> String {
    let f = format!("ply\nformat ascii 1.0\n{header_tail}end_header\n").into_bytes();
    match ply::read(&f) {
        Ok(_) => "read".to_string(),
        Err(e) => format!("{e:?}"),
    }
}

#[test]
fn a_vertex_element_with_no_properties_and_a_count_is_refused_before_it_allocates() {
    for n in ["20000000", "4000000000"] {
        let got = refusal(&format!("element vertex {n}\n"));
        assert!(got.contains("no properties"), "vertex {n}: {got}");
    }
}

#[test]
fn any_element_with_no_properties_and_a_count_is_refused() {
    let got = refusal("element vertex 1\nproperty float x\nelement edge 5000000\n");
    assert!(got.contains("no properties"), "{got}");
}

#[test]
fn an_empty_element_with_a_zero_count_is_still_fine() {
    let got = refusal("element vertex 0\nproperty float x\nelement face 0\nproperty list uchar int vertex_indices\nelement edge 0\n");
    assert!(!got.contains("no properties"), "{got}");
}
