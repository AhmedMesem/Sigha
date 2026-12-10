//! Four files a tidy torus is not, and the right answer to each.
//!
//! A generator that only makes smooth, convex, positively-indexed geometry
//! proves that the readers work on geometry that was made for them. These are
//! the cases where a reader has to decide something, written as OBJ files this
//! program owns, checked against an answer stated here rather than against
//! whatever the reader happens to do.
//!
//! The files are pinned under `fixtures/mesh/`, with a `.gitattributes`
//! beside them that marks them not-text so nothing in the toolchain rewrites
//! their line endings. Run this program with `--write` to regenerate them; run it with
//! no argument to check them, which also fails if a pinned file has drifted from
//! the text this program would write today. Every write and every check prints
//! the file's sha256, so the pinned copy can be shown to be this generator's
//! output and not a survivor of an edit.
//!
//! The four questions, in the order they are worth having:
//!
//! 1. **A non-manifold edge.** Three triangles share one edge. OBJ can say it,
//!    `Mesh` can hold it, so the right answer is that it reads back with all
//!    three triangles and the edge still has three. A reader that quietly
//!    merged or dropped a triangle would pass a triangle-count check on a
//!    manifold mesh and fail here.
//!
//! 2. **A negative index.** `f -4 -3 -2` means the last four vertices named so
//!    far. The right answer is the same triangles as the file written with
//!    positive indices, and an index that reaches forward past what has been
//!    defined is out of range and has to be refused rather than clamped.
//!
//! 3. **An n-gon face.** A face with six vertices has to become triangles. The
//!    reader fans it from its first vertex, which is right for a convex face
//!    and wrong for a face with a notch, and it says so. Two files: the convex
//!    hexagon, where the fan's area has to equal the polygon's, and the notched
//!    pentagon, where the fan's area has to exceed the polygon's by the area of
//!    the notch. The second number is what makes the reader's caveat a fact
//!    about the code instead of a sentence in a report.
//!
//! 4. **Corner normals that disagree at a shared vertex.** Two triangles share
//!    a vertex and give it normals ninety degrees apart. The right answer is
//!    both normals, kept per corner, with the position shared and not split,
//!    and no averaging: an averager would answer with one normal at forty-five
//!    degrees from each, which is a different surface.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sigha_scene::mesh::loss::Kind;
use sigha_scene::mesh::{self, Mesh};

type V3 = [f64; 3];

const HEADER: &str = "# pinned fixture, written by harness/src/bin/mesh_edge_cases.rs; regenerate with --write\n";

// `-text` is the attribute that pins the bytes: it turns off line-ending
// conversion in both directions, so the file on disk is the file the generator
// wrote. The `binary` macro would add `-diff` on top, and these fixtures are
// ASCII that a reviewer should be able to read in a patch, so it is not used.
const GITATTRIBUTES: &str = "\
# Pinned bytes, not text: no line-ending conversion in or out, so what is on
# disk is what the generator wrote. A fixture whose bytes can change under the
# toolchain is not a witness.
*.obj -text
";

// ---------------------------------------------------------------------------
// SHA-256, written here because the tree has no dependency to spare and this
// program is not allowed one. It checks itself against the published test
// vectors before it is used for anything: a hash that is quietly wrong would
// make every pinned file look like the generator's output.
// ---------------------------------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ ((!v[4]) & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// The published vectors. If this ever fails, no sha256 this program prints can
/// be believed, and it says so before it prints one.
fn sha256_self_test() -> Result<(), String> {
    let vectors: [(&str, &str); 3] = [
        ("", "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"),
        ("abc", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"),
        (
            "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        ),
    ];
    for (input, want) in vectors {
        let got = sha256(input.as_bytes());
        if got != want {
            return Err(format!("sha256({input:?}) is {got}, the published value is {want}"));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The arithmetic the answers are stated in, written here.
// ---------------------------------------------------------------------------

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The area of a closed planar polygon: half the length of the sum of the cross
/// products of neighbouring vertices taken as vectors from the origin. It does
/// not care where the origin is, and it does not care which way it is wound.
fn polygon_area(p: &[V3]) -> f64 {
    let mut sum = [0.0f64; 3];
    for i in 0..p.len() {
        let c = cross(p[i], p[(i + 1) % p.len()]);
        for k in 0..3 {
            sum[k] += c[k];
        }
    }
    len(sum) / 2.0
}

fn triangle_area(a: V3, b: V3, c: V3) -> f64 {
    len(cross(sub(b, a), sub(c, a))) / 2.0
}

fn triangle_sum_area(m: &Mesh) -> f64 {
    m.triangles
        .iter()
        .filter_map(|t| {
            let a = *m.positions.get(t[0] as usize)?;
            let b = *m.positions.get(t[1] as usize)?;
            let c = *m.positions.get(t[2] as usize)?;
            Some(triangle_area(a, b, c))
        })
        .sum()
}

fn angle_between(a: V3, b: V3) -> f64 {
    len(cross(a, b)).atan2(dot(a, b)).to_degrees()
}

/// How many triangles each undirected edge has.
fn edge_incidence(m: &Mesh) -> HashMap<(u32, u32), usize> {
    let mut counts: HashMap<(u32, u32), usize> = HashMap::new();
    for t in &m.triangles {
        for (i, j) in [(0usize, 1usize), (1, 2), (2, 0)] {
            let (a, b) = (t[i], t[j]);
            let key = if a < b { (a, b) } else { (b, a) };
            *counts.entry(key).or_insert(0) += 1;
        }
    }
    counts
}

// ---------------------------------------------------------------------------
// Writing the files.
// ---------------------------------------------------------------------------

/// A face as it goes into the file: the vertex tokens and the normal tokens,
/// kept as text so a fixture can write `-4` where it means a relative index.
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

// ---------------------------------------------------------------------------

struct Found {
    lines: Vec<String>,
    failures: Vec<String>,
}

impl Found {
    fn new() -> Found {
        Found { lines: vec![], failures: vec![] }
    }
    fn say(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
    }
    fn require(&mut self, ok: bool, what: impl Into<String>) {
        let what = what.into();
        if !ok {
            self.failures.push(what.clone());
        }
        self.say(format!("  {} {}", if ok { "yes" } else { "NO " }, what));
    }
}

fn read_pinned(dir: &Path, name: &str) -> Result<(Mesh, mesh::Report, Vec<u8>), String> {
    let path = dir.join(format!("{name}.obj"));
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (m, r) = mesh::read_path(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((m, r, bytes))
}

fn check_non_manifold(dir: &Path, f: &mut Found) {
    let name = "non-manifold-edge";
    let (m, report, bytes) = match read_pinned(dir, name) {
        Ok(v) => v,
        Err(e) => {
            f.failures.push(e.clone());
            f.say(format!("  could not read: {e}"));
            return;
        }
    };
    f.say(format!("  {name}.obj {} bytes, sha256 {}", bytes.len(), sha256(&bytes)));
    f.say(format!("  read {} positions, {} triangles", m.positions.len(), m.triangles.len()));
    f.require(m.positions.len() == 5, "five positions");
    f.require(m.triangles.len() == 3, "all three triangles are kept, none merged and none dropped");
    let inc = edge_incidence(&m);
    let shared = inc.get(&(0, 1)).copied().unwrap_or(0);
    let most = inc.values().copied().max().unwrap_or(0);
    f.say(format!(
        "  edge (0,1) has {shared} triangles, the most any edge has is {most}, {} edges in all",
        inc.len()
    ));
    f.require(shared == 3, "the edge that three faces share still has three faces after the read");
    f.require(most == 3, "no edge has more than three, so no triangle was invented");
    f.require(inc.len() == 7, "seven distinct edges: three per face less the two shared pairs");
    let real: Vec<String> = report.losses.iter().map(|l| format!("{:?}", l.kind)).collect();
    f.require(
        report.losses.is_empty() || real == ["UnitsAndUpAxis"],
        format!("the read records no content loss beyond the convention, and it recorded {real:?}"),
    );
}

fn check_indices(dir: &Path, f: &mut Found) {
    let pos = read_pinned(dir, "indices-positive");
    let neg = read_pinned(dir, "indices-negative");
    match (pos, neg) {
        (Ok((p, _, pb)), Ok((n, _, nb))) => {
            f.say(format!("  indices-positive.obj {} bytes, sha256 {}", pb.len(), sha256(&pb)));
            f.say(format!("  indices-negative.obj {} bytes, sha256 {}", nb.len(), sha256(&nb)));
            f.require(pb != nb, "the two files are not the same bytes, so this compares two readings and not one file twice");
            f.require(p.triangles.len() == 2 && n.triangles.len() == 2, "both files read as two triangles");
            let same_positions = p.positions.len() == n.positions.len()
                && p.positions.iter().zip(n.positions.iter()).all(|(a, b)| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-12));
            f.require(same_positions, "both files give the same positions");
            f.require(
                p.triangles == n.triangles,
                format!("both files give the same triangles: {:?}", n.triangles),
            );
        }
        (Err(e), _) | (_, Err(e)) => {
            f.failures.push(e.clone());
            f.say(format!("  could not read: {e}"));
        }
    }
    // A negative index that reaches forward past what has been defined is not a
    // vertex, and clamping it to the first one would be a picture of the wrong
    // geometry rather than an error.
    let path = dir.join("indices-forward.obj");
    match std::fs::read(&path) {
        Ok(bytes) => {
            f.say(format!("  indices-forward.obj {} bytes, sha256 {}", bytes.len(), sha256(&bytes)));
        }
        Err(e) => {
            f.failures.push(format!("{}: {e}", path.display()));
            return;
        }
    }
    match mesh::read_path(&path) {
        Ok((m, _)) => {
            f.failures.push("an index reaching forward was accepted".into());
            f.say(format!("  NO  an index reaching forward was accepted, giving {} triangles", m.triangles.len()));
        }
        Err(e) => {
            let text = format!("{e}");
            f.say(format!("  refused: {text}"));
            f.require(text.contains("out of range"), "the refusal says the index is out of range rather than clamping it");
        }
    }
}

fn check_ngon(dir: &Path, name: &str, convex: bool, f: &mut Found) {
    let (m, report, bytes) = match read_pinned(dir, name) {
        Ok(v) => v,
        Err(e) => {
            f.failures.push(e.clone());
            f.say(format!("  could not read: {e}"));
            return;
        }
    };
    let n = if convex { 6 } else { 5 };
    f.say(format!("  {name}.obj {} bytes, sha256 {}", bytes.len(), sha256(&bytes)));
    f.say(format!(
        "  read {} positions, {} triangles, {} losses",
        m.positions.len(),
        m.triangles.len(),
        report.losses.len()
    ));
    f.require(m.positions.len() == n, format!("{n} positions survive"));
    f.require(m.triangles.len() == n - 2, format!("the {n}-vertex face became {} triangles", n - 2));
    f.require(
        report.lost(Kind::PolygonsTriangulated) == Some(1),
        "the report records one triangulated polygon, which is where the convexity assumption is said out loud",
    );
    let mut fan_ok = true;
    for (k, t) in m.triangles.iter().enumerate() {
        if *t != [0u32, k as u32 + 1, k as u32 + 2] {
            fan_ok = false;
        }
    }
    f.require(fan_ok, "the triangles are the fan from the face's first vertex, in order");

    let poly = polygon_area(&m.positions);
    let fan = triangle_sum_area(&m);
    f.say(format!("  polygon area {poly:.12}, fan area {fan:.12}, difference {:+.12}", fan - poly));
    if convex {
        f.require((fan - poly).abs() < 1e-12, "on a convex face the fan's area equals the polygon's");
    } else {
        let gap = fan - poly;
        f.require(
            gap > 0.19 && gap < 0.21,
            format!("on the notched face the fan covers {gap:.12} more than the polygon, so the caveat is a fact and not a sentence"),
        );
        f.say("  that difference is the notch: a renderer given this file draws ground the polygon does not enclose");
    }
    if let Some(check) = report.normal_check {
        f.say(format!("  normals checked {}, reversed {}", check.checked, check.reversed));
    }
    for note in report.warnings() {
        f.say(format!("  warning [{}] {}", note.code, note.text));
    }
}

fn check_disagreeing(dir: &Path, f: &mut Found) {
    let name = "normals-disagree";
    let (m, report, bytes) = match read_pinned(dir, name) {
        Ok(v) => v,
        Err(e) => {
            f.failures.push(e.clone());
            f.say(format!("  could not read: {e}"));
            return;
        }
    };
    f.say(format!("  {name}.obj {} bytes, sha256 {}", bytes.len(), sha256(&bytes)));
    f.say(format!("  read {} positions, {} triangles", m.positions.len(), m.triangles.len()));
    f.require(m.positions.len() == 4, "the shared vertex is one position, not two");
    f.require(m.triangles.len() == 2, "two triangles");
    let Some(cn) = &m.corner_normals else {
        f.failures.push("the file's normals did not survive the read".into());
        f.say("  NO  the file's normals did not survive the read");
        return;
    };
    f.require(cn.len() == 2, "one set of corner normals per triangle");
    if cn.len() < 2 {
        return;
    }
    // Vertex 1 is index 0. In the first triangle it is the first corner; in the
    // second it is the second corner.
    let a = cn[0][0];
    let b = cn[1][1];
    f.say(format!("  vertex 1 carries {a:?} in the first triangle and {b:?} in the second"));
    f.require(
        (a[0]).abs() < 1e-12 && (a[1]).abs() < 1e-12 && (a[2] - 1.0).abs() < 1e-12,
        "the first triangle's normal at the shared vertex is the one the file gave it",
    );
    f.require(
        (b[0] - 1.0).abs() < 1e-12 && (b[1]).abs() < 1e-12 && (b[2]).abs() < 1e-12,
        "the second triangle's normal at the shared vertex is the one the file gave it",
    );
    let angle = angle_between(a, b);
    f.say(format!("  the two are {angle:.9} degrees apart; an averager would have written one normal at 45 degrees from each"));
    f.require((angle - 90.0).abs() < 1e-9, "the disagreement is kept at ninety degrees and not averaged away");
    for note in report.warnings() {
        f.say(format!("  warning [{}] {}", note.code, note.text));
    }
}

/// Every fixture this program owns, in the order the cases are worth having:
/// the two that will find real defects first, the two that confirm what is
/// already believed after.
fn all_files() -> Vec<(&'static str, String)> {
    let mut files: Vec<(&'static str, String)> = Vec::new();
    files.push(non_manifold_file());
    files.extend(index_files());
    files.extend(ngon_files());
    files.push(disagreeing_normals_file());
    files
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let write = args.iter().any(|a| a == "--write");
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mesh");

    let mut report = String::new();
    let mut failures: Vec<String> = Vec::new();

    if let Err(e) = sha256_self_test() {
        println!("FAIL: the sha256 in this program does not match its own test vectors: {e}");
        return ExitCode::FAILURE;
    }

    let files = all_files();

    if write {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("could not make {}: {e}", dir.display());
            return ExitCode::FAILURE;
        }
        if let Err(e) = std::fs::write(dir.join(".gitattributes"), GITATTRIBUTES.as_bytes()) {
            eprintln!("could not write .gitattributes: {e}");
            return ExitCode::FAILURE;
        }
        for (name, text) in &files {
            let path = dir.join(format!("{name}.obj"));
            if let Err(e) = std::fs::write(&path, text.as_bytes()) {
                eprintln!("could not write {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
            let _ = writeln!(report, "wrote {} ({} bytes) sha256 {}", path.display(), text.len(), sha256(text.as_bytes()));
        }
        let _ = writeln!(report, "wrote {} ({} bytes)", dir.join(".gitattributes").display(), GITATTRIBUTES.len());
        let _ = writeln!(report);
    }

    let _ = writeln!(report, "fixtures in {}", dir.display());

    // The pinned file has to be the file this program would write today, byte
    // for byte. A fixture that has drifted from its generator is a test of
    // nothing, and its sha256 would be a witness to the wrong bytes.
    for (name, text) in &files {
        match std::fs::read(dir.join(format!("{name}.obj"))) {
            Ok(bytes) => {
                if bytes != text.as_bytes() {
                    failures.push(format!("{name}.obj has drifted from the text this program writes"));
                    let _ = writeln!(report, "DRIFT {name}.obj: pinned sha256 {}, generator {}", sha256(&bytes), sha256(text.as_bytes()));
                }
            }
            Err(e) => {
                failures.push(format!("{name}.obj: {e}"));
                let _ = writeln!(report, "MISSING {name}.obj: {e}");
            }
        }
    }

    let mut f = Found::new();
    let _ = writeln!(report, "\n== 1. a non-manifold edge");
    f.say("  question: three faces share one edge. Does the mesh survive it?");
    check_non_manifold(&dir, &mut f);
    report.push_str(&f.lines.join("\n"));
    report.push('\n');
    failures.extend(f.failures.iter().map(|x| format!("non-manifold-edge: {x}")));

    let mut f = Found::new();
    let _ = writeln!(report, "\n== 2. a negative index");
    f.say("  question: 'f -4 -3 -2' counts back from the last vertex defined. Does it mean the same face?");
    check_indices(&dir, &mut f);
    report.push_str(&f.lines.join("\n"));
    report.push('\n');
    failures.extend(f.failures.iter().map(|x| format!("indices: {x}")));

    let mut f = Found::new();
    let _ = writeln!(report, "\n== 3. an n-gon face, convex: the fan is the polygon");
    f.say("  question: a six-vertex face has to become triangles. Which ones?");
    check_ngon(&dir, "ngon-convex", true, &mut f);
    report.push_str(&f.lines.join("\n"));
    report.push('\n');
    failures.extend(f.failures.iter().map(|x| format!("ngon-convex: {x}")));

    let mut f = Found::new();
    let _ = writeln!(report, "\n== 4. an n-gon face with a notch: the fan is not the polygon");
    f.say("  question: the same fan on a face that is not convex. What is the right answer?");
    check_ngon(&dir, "ngon-concave", false, &mut f);
    report.push_str(&f.lines.join("\n"));
    report.push('\n');
    failures.extend(f.failures.iter().map(|x| format!("ngon-concave: {x}")));

    let mut f = Found::new();
    let _ = writeln!(report, "\n== 5. corner normals that disagree at a shared vertex");
    f.say("  question: two faces meet at a vertex and give it two normals. Which does the vertex get?");
    check_disagreeing(&dir, &mut f);
    report.push_str(&f.lines.join("\n"));
    report.push('\n');
    failures.extend(f.failures.iter().map(|x| format!("normals-disagree: {x}")));

    let _ = writeln!(report);
    if failures.is_empty() {
        let _ = writeln!(report, "PASS: every fixture reads to the answer stated for it");
    } else {
        let _ = writeln!(report, "FAIL:");
        for x in &failures {
            let _ = writeln!(report, "  - {x}");
        }
    }
    print!("{report}");
    if failures.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/mesh")
    }

    #[test]
    fn the_sha256_in_this_program_matches_its_published_vectors() {
        sha256_self_test().unwrap();
    }

    /// The check a person has to remember to run is a check that runs once, so
    /// the drift comparison is a test as well as a mode of this program.
    #[test]
    fn every_pinned_fixture_is_the_text_the_generator_writes() {
        let dir = fixture_dir();
        for (name, text) in all_files() {
            let path = dir.join(format!("{name}.obj"));
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!(
                sha256(&bytes),
                sha256(text.as_bytes()),
                "{name}.obj is not what the generator writes today"
            );
            assert_eq!(bytes, text.as_bytes(), "{name}.obj is not what the generator writes today");
        }
    }

    /// The decision on the record: the fixtures are marked not-text so nothing
    /// rewrites their bytes, and not `-diff` so a reviewer can read them.
    #[test]
    fn the_fixtures_are_pinned_as_not_text_and_stay_readable() {
        let path = fixture_dir().join(".gitattributes");
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(text.contains("*.obj -text"), "the fixtures are no longer marked not-text: {text}");
        assert!(!text.contains("-diff"), "the fixtures are no longer readable in a patch: {text}");
    }

    #[test]
    fn every_fixture_reads_to_the_answer_stated_for_it() {
        let dir = fixture_dir();
        let mut f = Found::new();
        check_non_manifold(&dir, &mut f);
        check_indices(&dir, &mut f);
        check_ngon(&dir, "ngon-convex", true, &mut f);
        check_ngon(&dir, "ngon-concave", false, &mut f);
        check_disagreeing(&dir, &mut f);
        assert!(f.failures.is_empty(), "{}", f.failures.join("\n"));
    }
}
