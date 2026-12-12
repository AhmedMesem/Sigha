//! The mesh cases a tidy torus is not, generated instead of stored.
//!
//! These were seven `.obj` files under `fixtures/mesh/`, pinned by sha256 and
//! checked in. They are not samples from the world: every byte of them was
//! written by the program that reads them back, so the file on disk was a second
//! copy of this module that git happened to carry. On 12 December the owner's
//! rule took the fixture files out of the repository - a repository is code, and
//! a test's input is code - so the cases are generated into a scratch directory
//! at run time and nothing is stored.
//!
//! Both harnesses that used them call `materialise` and read the files from the
//! directory it returns: `mesh_edge_cases` states the right answer to each case,
//! `scene_prove` draws the two n-gon cases. A person who wants to look at the
//! bytes runs `mesh_edge_cases --write DIR` and gets them on disk, outside the
//! repository.
//!
//! Nothing here is part of the app.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

type V3 = [f64; 3];

/// The first line of every generated file: where it came from, so a copy found
/// on a disk is not mistaken for something a person wrote.
pub const HEADER: &str = "# generated at run time by tests/harness/src/mesh_cases.rs; not stored in the repository\n";

struct Face {
    vertices: Vec<String>,
    normals: Vec<String>,
}

fn face(vs: &[i64], ns: &[usize]) -> Face {
    Face { vertices: vs.iter().map(|v| v.to_string()).collect(), normals: ns.iter().map(|n| n.to_string()).collect() }
}

fn write_obj(name: &str, comment: &str, positions: &[V3], normals: &[V3], faces: &[Face]) -> String {
    let mut s = String::from(HEADER);
    let _ = writeln!(s, "# {name}: {comment}");
    let _ = writeln!(s, "o {name}");
    for p in positions {
        let _ = writeln!(s, "v {:.6} {:.6} {:.6}", p[0], p[1], p[2]);
    }
    for n in normals {
        let _ = writeln!(s, "vn {:.6} {:.6} {:.6}", n[0], n[1], n[2]);
    }
    for f in faces {
        let mut line = String::from("f");
        for (k, v) in f.vertices.iter().enumerate() {
            match f.normals.get(k) {
                Some(n) => {
                    let _ = write!(line, " {v}//{n}");
                }
                None => {
                    let _ = write!(line, " {v}");
                }
            }
        }
        let _ = writeln!(s, "{line}");
    }
    s
}

fn non_manifold_file() -> (&'static str, String) {
    let p = vec![
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, -1.0, 0.0],
    ];
    let faces = vec![face(&[1, 2, 3], &[]), face(&[2, 1, 4], &[]), face(&[1, 2, 5], &[])];
    (
        "non-manifold-edge",
        write_obj(
            "non-manifold-edge",
            "three faces share the edge from vertex 1 to vertex 2",
            &p,
            &[],
            &faces,
        ),
    )
}

fn index_files() -> Vec<(&'static str, String)> {
    let p = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
    let positive = write_obj(
        "indices-positive",
        "two triangles, every index counted forward from the start of the file",
        &p,
        &[],
        &[face(&[1, 2, 3], &[]), face(&[1, 3, 4], &[])],
    );
    let negative = write_obj(
        "indices-negative",
        "the same two triangles, every index counted back from the last vertex defined: -1 is vertex 4",
        &p,
        &[],
        &[face(&[-4, -3, -2], &[]), face(&[-4, -2, -1], &[])],
    );
    let forward = {
        let mut s = String::from(HEADER);
        let _ = writeln!(s, "# indices-forward: a negative index that reaches past what has been defined");
        let _ = writeln!(s, "o indices-forward");
        for q in &p {
            let _ = writeln!(s, "v {:.6} {:.6} {:.6}", q[0], q[1], q[2]);
        }
        // Four vertices are defined, so -5 would be one before the first: out
        // of range, and the right answer is to say so.
        let _ = writeln!(s, "f -5 -4 -3");
        s
    };
    vec![("indices-positive", positive), ("indices-negative", negative), ("indices-forward", forward)]
}

fn ngon_files() -> Vec<(&'static str, String)> {
    let mut out = vec![];
    for (name, convex) in [("ngon-convex", true), ("ngon-concave", false)] {
        let p: Vec<V3> = if convex {
            (0..6)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / 6.0;
                    [a.cos(), a.sin(), 0.0]
                })
                .collect()
        } else {
            // A pentagon with a notch: the vertex at (1, 0.4) is pulled in from
            // the straight edge between (2, 1) and (0, 1).
            vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [1.0, 0.4, 0.0], [0.0, 1.0, 0.0]]
        };
        let n = p.len() as i64;
        let faces = vec![face(&(1..=n).collect::<Vec<_>>(), &vec![1usize; n as usize])];
        let comment = if convex {
            "one six-vertex face, convex, so a fan from vertex 1 is the polygon"
        } else {
            "one five-vertex face with a notch, so a fan from vertex 1 is not the polygon"
        };
        out.push((name, write_obj(name, comment, &p, &[[0.0, 0.0, 1.0]], &faces)));
    }
    out
}

fn disagreeing_normals_file() -> (&'static str, String) {
    let p = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0]];
    let n = vec![[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
    // Vertex 1 carries normal 1 in the first face and normal 3 in the second.
    let faces = vec![face(&[1, 2, 3], &[1, 1, 2]), face(&[2, 1, 4], &[1, 3, 2])];
    (
        "normals-disagree",
        write_obj(
            "normals-disagree",
            "two faces share vertex 1 and give it normals ninety degrees apart",
            &p,
            &n,
            &faces,
        ),
    )
}

/// Every case this module owns, in the order they are worth having: the two
/// that will find real defects first, the two that confirm what is already
/// believed after.
pub fn all_files() -> Vec<(&'static str, String)> {
    let mut files: Vec<(&'static str, String)> = Vec::new();
    files.push(non_manifold_file());
    files.extend(index_files());
    files.extend(ngon_files());
    files.push(disagreeing_normals_file());
    files
}

/// Write every case into `dir` as `<name>.obj`, creating the directory, and
/// return the paths in the same order as `all_files`.
///
/// The directory is the caller's: a scratch directory under the system
/// temporary path for a run, or wherever a person pointed `--write`.
pub fn materialise(dir: &Path) -> Result<Vec<(&'static str, PathBuf)>, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("could not make {}: {e}", dir.display()))?;
    let mut out = Vec::new();
    for (name, text) in all_files() {
        let path = dir.join(format!("{name}.obj"));
        std::fs::write(&path, text.as_bytes())
            .map_err(|e| format!("could not write {}: {e}", path.display()))?;
        out.push((name, path));
    }
    Ok(out)
}
