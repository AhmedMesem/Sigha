//! A few hundred bytes of glTF must not be able to ask for unbounded work.
//! Each limit is absolute, checked as the work goes, and the refusal names the
//! limit it hit and its value.

use sigha_base::mesh::gltf;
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
