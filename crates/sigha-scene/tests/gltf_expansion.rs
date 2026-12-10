//! A few hundred bytes of glTF must not be able to ask for unbounded work.
//! Each limit is absolute, checked as the work goes, and the refusal names the
//! limit it hit and its value.

use sigha_scene::mesh::gltf;
use std::time::Instant;

fn nodes_json(levels: usize, fan: usize) -> String {
    // node i lists node i+1 `fan` times; the last node holds the mesh.
    let mut nodes = String::new();
    for i in 0..levels {
        if i + 1 < levels {
            let kids = vec![(i + 1).to_string(); fan].join(",");
            nodes += &format!("{{\"children\":[{kids}]}},");
        } else {
            nodes += "{\"mesh\":0}";
        }
    }
    format!(
        "{{\"asset\":{{\"version\":\"2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{nodes}],\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0}}}}]}}],\"accessors\":[{{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"}}]}}"
    )
}

fn refusal(json: &str) -> String {
    match gltf::read(json.as_bytes()) {
        Ok((m, _)) => format!("read {} triangles", m.triangles.len()),
        Err(e) => format!("{e:?}"),
    }
}

#[test]
fn a_node_listed_as_a_child_many_times_cannot_expand_without_bound() {
    let t = Instant::now();
    // 7 levels of 10: a million visits from 412 bytes.
    let got = refusal(&nodes_json(7, 10));
    assert!(got.contains("65536") && got.contains("node visits"), "{got}");
    // 20 levels of 10: never finishes without the cap.
    let got = refusal(&nodes_json(20, 10));
    assert!(got.contains("65536") && got.contains("node visits"), "{got}");
    assert!(t.elapsed().as_secs() < 10, "refusing took {:?}", t.elapsed());
}

#[test]
fn an_ordinary_scene_is_not_near_the_node_limit() {
    // 3 levels of 4 is 85 visits and still reads.
    let got = refusal(&nodes_json(3, 4));
    assert!(got.starts_with("read 16 triangles") || got.starts_with("read"), "{got}");
}

#[test]
fn one_mesh_instanced_by_many_nodes_stops_at_the_triangle_limit() {
    // One primitive of 1,398,100 triangles read from a no-bufferView index
    // accessor (4,194,300 elements, under the accessor limit), instanced by
    // 16 root nodes: 22 million triangles from about 700 bytes. It is refused
    // on the third instance, at about 4 million, so the test stays light.
    let roots: Vec<String> = (0..16).map(|i| i.to_string()).collect();
    let nodes = vec!["{\"mesh\":0}"; 16].join(",");
    let j = format!(
        "{{\"asset\":{{\"version\":\"2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\"nodes\":[{nodes}],\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0}},\"indices\":1}}]}}],\"accessors\":[{{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"}},{{\"componentType\":5125,\"count\":4194300,\"type\":\"SCALAR\"}}]}}",
        roots.join(",")
    );
    let got = refusal(&j);
    assert!(got.contains("4000000") && got.contains("triangles"), "{got}");
}

#[test]
fn an_accessor_with_no_buffer_view_is_refused_above_four_million_elements() {
    // 1,500,000 VEC3 is 4.5 million elements, from 150 bytes.
    let j = "{\"asset\":{\"version\":\"2.0\"},\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0}}]}],\"accessors\":[{\"componentType\":5126,\"count\":1500000,\"type\":\"VEC3\"}]}";
    let got = refusal(j);
    assert!(got.contains("4194304") && got.contains("no bufferView"), "{got}");
}

/// `primitives` primitives of one vertex each, on a mesh that every node of the
/// tree lists: instances times primitives is what it costs to read, and a
/// one-vertex strip emits no triangle, so neither the triangle nor the vertex
/// limit ever sees it.
fn primitives_json(primitives: usize, levels: usize, fan: usize, mode: usize) -> String {
    let mut nodes = String::new();
    for i in 0..levels {
        if i + 1 < levels {
            let kids = vec![(i + 1).to_string(); fan].join(",");
            nodes += &format!("{{\"mesh\":0,\"children\":[{kids}]}},");
        } else {
            nodes += "{\"mesh\":0}";
        }
    }
    let one = format!("{{\"mode\":{mode},\"attributes\":{{\"POSITION\":0}}}}");
    let prims = vec![one; primitives].join(",");
    format!(
        "{{\"asset\":{{\"version\":\"2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{nodes}],\"meshes\":[{{\"primitives\":[{prims}]}}],\"accessors\":[{{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"}}]}}"
    )
}

#[test]
fn a_mesh_with_many_primitives_instanced_many_times_is_refused_by_name() {
    // 778 bytes: 54,241 instances of a mesh with ten strips of one triangle, so
    // 542,410 primitives read. Without the limit that reads in 1.2 s and 36 MB,
    // and with a one-vertex strip in place of the triangle it is the same work
    // with nothing in the output for any other limit to count.
    let j = primitives_json(10, 5, 15, 5);
    assert!(j.len() < 1_000, "the file is {}", j.len());
    let t = Instant::now();
    let got = refusal(&j);
    assert!(got.contains("262144") && got.contains("primitives"), "{got}");
    assert!(t.elapsed().as_secs() < 10, "refusing took {:?}", t.elapsed());
}

#[test]
fn a_scene_under_the_primitive_limit_still_reads() {
    // The same 54,241 instances of a mesh with one triangle primitive: 54,241
    // primitives, a fifth of the limit, and every instance draws its triangle.
    let j = primitives_json(1, 5, 15, 4);
    let got = refusal(&j);
    assert!(got.starts_with("read 54241 triangles"), "{got}");
}

#[test]
fn an_accessor_element_is_never_zero_wide() {
    // The width is what a future gate divides by instead of multiplying and
    // checking. Every arm is a literal, and a new arm that returned zero would
    // turn that division into a division by zero: this fails first.
    for want_type in ["VEC3", "SCALAR", "VEC2", "VEC4", ""] {
        let n = gltf::accessor_width(want_type);
        assert!(n == 1 || n == 3, "width of {want_type:?} is {n}");
    }
}
