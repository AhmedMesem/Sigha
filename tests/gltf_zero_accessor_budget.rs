//! A glTF accessor with no bufferView costs nothing in the file, so its
//! `count` is the only thing standing between the document and the allocation.
//!
//! `read_accessor` turns such an accessor into `vec![0.0; count * 3]` - eight
//! bytes a number, three numbers a VEC3 vertex - so a `count` of a hundred
//! million asks for 2.4 GB out of a two hundred byte file.
//! `MAX_ZERO_ACCESSOR_ELEMS` at `crates/sigha-scene/src/mesh/gltf.rs:139` is
//! asked before that vector exists.
//!
//! Call path: `fileconv model.gltf out.obj` -> `src/lib.rs:1158` ->
//! `scene::mesh::read_path` -> `mesh::gltf::read_path` -> `read_with` ->
//! `read_accessor`.
//!
//! `VmPeak` is the observable, and it needs its own process: it is per process
//! and never comes back down, so two measurements in one binary are one
//! observation. This file holds one test.

#![cfg(target_os = "linux")]

const BOUND: u64 = 100 * 1024 * 1024;

fn peak_vm_bytes() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmPeak:") {
            let kb: u64 = rest.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
            return kb * 1024;
        }
    }
    0
}

/// One node, one mesh, one triangle primitive, one POSITION accessor that names
/// no bufferView and declares `count` vertices.
fn document(count: usize) -> Vec<u8> {
    format!(
        r#"{{"asset":{{"version":"2.0"}},
            "scene":0,
            "scenes":[{{"nodes":[0]}}],
            "nodes":[{{"mesh":0}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],
            "accessors":[{{"componentType":5126,"count":{count},"type":"VEC3"}}]}}"#
    )
    .into_bytes()
}

#[test]
fn a_zero_accessor_past_the_budget_is_refused_before_the_vector_exists() {
    let doc = document(100_000_000);
    let before = peak_vm_bytes();
    let r = fileconv::scene::mesh::gltf::read(&doc);
    let grew = peak_vm_bytes().saturating_sub(before);

    let why = match r {
        Ok((mesh, _)) => panic!(
            "a hundred million vertices came out of a {} byte file: {} vertices",
            doc.len(),
            mesh.positions.len()
        ),
        Err(e) => format!("{e}"),
    };
    assert!(
        why.contains("has no bufferView and declares 100000000 elements"),
        "the refusal is not the budget's: {why}"
    );
    assert!(why.contains("the limit for an accessor with no bufferView is 4194304"), "{why}");
    assert!(grew < BOUND, "the refusal reserved {grew} bytes before refusing");
}
