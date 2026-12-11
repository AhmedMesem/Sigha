use sigha_base::json::{self, Value};
use sigha_base::size::Size32;
use sigha_base::base64;
use crate::mesh::loss::Kind;
use crate::mesh::*;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

fn mal(loc: impl Into<String>, m: impl Into<String>) -> Error {
    Error::malformed("glTF", loc, m)
}

pub fn read(bytes: &[u8]) -> Result<(Mesh, Report), Error> {
    read_with(bytes, &|uri| {
        Err(Error::unsupported(
            "external glTF resource in bytes-only mode",
            format!("uri '{}' needs a directory to resolve against; use read_path", uri),
        ))
    })
}

pub fn read_path(path: &Path) -> Result<(Mesh, Report), Error> {
    let bytes = std::fs::read(path).map_err(Error::io)?;
    
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => ".".into(),
    };
    read_with(&bytes, &|uri| resolve_external(&dir, uri))
}

#[allow(clippy::indexing_slicing)]
fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn resolve_external(dir: &Path, uri: &str) -> Result<Vec<u8>, Error> {
    let dec = percent_decode(uri).ok_or_else(|| mal("buffers", format!("bad percent-encoding in uri '{}'", uri)))?;
    let first_seg = dec.split('/').next().unwrap_or("");
    if first_seg.contains(':') {
        return Err(Error::unsupported("remote or absolute URI for glTF buffer", format!("uri '{}'", uri)));
    }
    if dec.starts_with('/') || dec.contains('\\') || dec.contains('\0') {
        return Err(Error::PathEscape(uri.to_string()));
    }
    let mut stack: Vec<&str> = vec![];
    for c in dec.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                if stack.pop().is_none() {
                    return Err(Error::PathEscape(uri.to_string()));
                }
            }
            c => stack.push(c),
        }
    }
    if stack.is_empty() {
        return Err(mal("buffers", format!("uri '{}' names no file", uri)));
    }
    let mut p = dir.to_path_buf();
    for c in &stack {
        p.push(c);
    }
    let base = dir.canonicalize().map_err(Error::io)?;
    let real = p.canonicalize().map_err(|e| Error::Io(format!("{}: {}", uri, e)))?;
    if !real.starts_with(&base) {
        return Err(Error::PathEscape(uri.to_string()));
    }
    std::fs::read(real).map_err(Error::io)
}

type Resolver<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, Error>;

#[allow(clippy::indexing_slicing)]
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

#[allow(clippy::indexing_slicing)]
fn split_glb(b: &[u8]) -> Result<(String, Option<Vec<u8>>), Error> {
    if b.len() < 12 {
        return Err(mal("byte 0", "GLB header truncated"));
    }
    let ver = u32le(b, 4);
    if ver != 2 {
        return Err(Error::unsupported(format!("GLB container version {}", ver), "only version 2"));
    }
    let total = u32le(b, 8) as usize;
    if total > b.len() {
        return Err(mal("byte 8", format!("GLB declares {} bytes, file has {}", total, b.len())));
    }
    let (mut o, mut json, mut bin) = (12, None, None);
    while o + 8 <= total {
        let (l, t) = (u32le(b, o) as usize, u32le(b, o + 4));
        if o + 8 + l > total {
            return Err(mal(format!("byte {}", o), "chunk exceeds GLB length"));
        }
        let data = &b[o + 8..o + 8 + l];
        match t {
            0x4E4F534A if json.is_none() => json = Some(String::from_utf8(data.to_vec()).map_err(|_| mal(format!("byte {}", o), "JSON chunk is not UTF-8"))?),
            0x004E4942 if bin.is_none() => bin = Some(data.to_vec()),
            _ => {}
        }
        o += 8 + ((l + 3) & !3);
    }
    Ok((json.ok_or_else(|| mal("chunks", "no JSON chunk"))?, bin))
}

struct Doc {
    j: Value,
    buffers: Vec<Vec<u8>>,
}

fn idx_of(v: Option<&Value>, loc: &str) -> Result<usize, Error> {
    v.and_then(|v| v.usize()).ok_or_else(|| mal(loc, "expected a non-negative integer index"))
}

fn list<'a>(j: &'a Value, k: &str) -> &'a [Value] {
    j.get(k).and_then(|v| v.arr()).unwrap_or(&[])
}

/// An accessor with no bufferView is all zeros and costs nothing in the file, so
/// its count is the only thing that limits what it allocates.
const MAX_ZERO_ACCESSOR_ELEMS: usize = 4_194_304;

/// How many components one element of an accessor has. A literal in every arm,
/// so a width never comes from the file and is never zero: the ceiling proof
/// that replaces `checked_mul` divides by it, and a zero width would be a
/// division by zero instead of a check.
pub fn accessor_width(want_type: &str) -> usize {
    match want_type {
        "VEC3" => 3,
        _ => 1,
    }
}
/// Nodes visited walking one scene. A node may be listed as a child by many
/// parents, so the walk can expand without bound from a few hundred bytes.
const MAX_NODE_VISITS: usize = 65_536;
/// Triangles summed over every instance of every mesh. Each triangle costs about
/// 50 bytes (indices, a normals triple, a flag), so this bounds memory near 200 MB.
const MAX_INSTANCED_TRIANGLES: usize = 4_000_000;
/// Vertices summed over every instance of every mesh: a mesh with many vertices
/// and few indices, instanced many times, passes the triangle limit unseen.
const MAX_INSTANCED_VERTICES: usize = 16_777_216;
/// Primitives read, counted once per instance. Every instance reads every
/// primitive of its mesh, and a primitive that emits no triangle - a strip of one
/// vertex - never reaches the triangle or vertex limit, so this product had no
/// bound of its own: 16 KB of file took 34.5 s and 840 MB. Measured on this
/// machine, 262,144 primitive-instances is refused after 0.65 s having built
/// 29 MB, so the limit is where the worst case stays under a second.
const MAX_PRIMITIVE_INSTANCES: usize = 262_144;

fn read_accessor(doc: &Doc, ai: usize, want_type: &str, comps: &[u32], loc: &str) -> Result<(Vec<f64>, usize, usize), Error> {
    let acc = list(&doc.j, "accessors").get(ai).ok_or_else(|| mal(loc, format!("accessor {} does not exist", ai)))?;
    if acc.get("sparse").is_some() {
        return Err(Error::unsupported("sparse accessor", format!("accessor {} used by {}", ai, loc)));
    }
    let ty = acc.get("type").and_then(|v| v.str()).unwrap_or("");
    if ty != want_type {
        return Err(mal(loc, format!("accessor {} has type {}, expected {}", ai, ty, want_type)));
    }
    let ct = idx_of(acc.get("componentType"), loc)? as u32;
    if !comps.contains(&ct) {
        let n = match ct {
            5120 => "BYTE",
            5121 => "UNSIGNED_BYTE",
            5122 => "SHORT",
            5123 => "UNSIGNED_SHORT",
            5125 => "UNSIGNED_INT",
            5126 => "FLOAT",
            _ => "unknown",
        };
        return Err(Error::unsupported(format!("{} component type {} ({})", loc, ct, n), format!("accessor {}", ai)));
    }
    let count = idx_of(acc.get("count"), loc)?;
    let (n, csz) = (accessor_width(want_type), match want_type {
        "VEC3" => 4,
        _ => match ct { 5121 => 1, 5123 => 2, _ => 4 },
    });
    let elem = n * csz;
    let bvi = match acc.get("bufferView") {
        None => {
            
            let cap = count
                .checked_mul(n)
                .filter(|c| *c <= MAX_ZERO_ACCESSOR_ELEMS)
                .ok_or_else(|| mal(loc, format!("accessor {} has no bufferView and declares {} elements; the limit for an accessor with no bufferView is {}", ai, count, MAX_ZERO_ACCESSOR_ELEMS)))?;
            return Ok((vec![0.0; cap], count, n));
        }
        Some(v) => v.usize().ok_or_else(|| mal(loc, "bad bufferView"))?,
    };
    let bv = list(&doc.j, "bufferViews").get(bvi).ok_or_else(|| mal(loc, format!("bufferView {} does not exist", bvi)))?;
    for name in ["EXT_meshopt_compression", "KHR_meshopt_compression"] {
        if bv.get("extensions").and_then(|e| e.get(name)).is_some() {
            return Err(Error::unsupported(name, format!("bufferView {}", bvi)));
        }
    }
    let buf = doc.buffers.get(idx_of(bv.get("buffer"), loc)?).ok_or_else(|| mal(loc, "bufferView names a missing buffer"))?;
    let bv_off = bv.get("byteOffset").and_then(|v| v.usize()).unwrap_or(0);
    let bv_len = idx_of(bv.get("byteLength"), loc)?;
    let stride = bv.get("byteStride").and_then(|v| v.usize()).unwrap_or(elem);
    if stride < elem {
        return Err(mal(loc, format!("byteStride {} smaller than element size {}", stride, elem)));
    }
    let start = bv_off
        .checked_add(acc.get("byteOffset").and_then(|v| v.usize()).unwrap_or(0))
        .ok_or_else(|| mal(loc, format!("accessor {} byte offset overflows", ai)))?;
    let limit = bv_off.saturating_add(bv_len).min(buf.len());
    
    if count > 0 {
        let need = stride
            .checked_mul(count - 1)
            .and_then(|x| x.checked_add(start))
            .and_then(|x| x.checked_add(elem));
        if need.is_none_or(|end| end > limit) {
            return Err(mal(loc, format!("accessor {} reads past the end of its buffer view/buffer", ai)));
        }
    }
    
    let cap = count
        .checked_mul(n)
        .ok_or_else(|| mal(loc, format!("accessor {} count is too large", ai)))?;
    let mut out = Vec::with_capacity(cap);
    for i in 0..count {
        let o = start + i * stride;
        for k in 0..n {
            let p = o + k * csz;
            let w = match ct {
                5121 => 1,
                5123 => 2,
                _ => 4,
            };
            let at = buf
                .get(p..p + w)
                .ok_or_else(|| mal(loc, format!("accessor {} reads past the end of its buffer", ai)))?;
            let v = match ct {
                5126 => f32::from_le_bytes(at.try_into().map_err(|_| mal(loc, "short read"))?) as f64,
                5121 => u8::from_le_bytes(at.try_into().map_err(|_| mal(loc, "short read"))?) as f64,
                5123 => u16::from_le_bytes(at.try_into().map_err(|_| mal(loc, "short read"))?) as f64,
                _ => u32::from_le_bytes(at.try_into().map_err(|_| mal(loc, "short read"))?) as f64,
            };
            out.push(v);
        }
    }
    Ok((out, count, n))
}

type M = [f64; 16];
const ID: M = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

#[allow(clippy::indexing_slicing)]
fn mmul(a: &M, b: &M) -> M {
    let mut r = [0.0; 16];
    for c in 0..4 {
        for row in 0..4 {
            r[c * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[c * 4 + k]).sum();
        }
    }
    r
}

fn nums(v: Option<&Value>, n: usize, loc: &str) -> Result<Option<Vec<f64>>, Error> {
    match v {
        None => Ok(None),
        Some(v) => {
            let a = v.arr().ok_or_else(|| mal(loc, "expected an array"))?;
            if a.len() != n {
                return Err(mal(loc, format!("expected {} numbers, found {}", n, a.len())));
            }
            a.iter().map(|x| x.f64().ok_or_else(|| mal(loc, "expected a number"))).collect::<Result<Vec<_>, _>>().map(Some)
        }
    }
}

#[allow(clippy::indexing_slicing)]
fn local_matrix(node: &Value, loc: &str) -> Result<M, Error> {
    if let Some(m) = nums(node.get("matrix"), 16, loc)? {
        let mut r = [0.0; 16];
        r.copy_from_slice(&m);
        return Ok(r);
    }
    let t = nums(node.get("translation"), 3, loc)?.unwrap_or(vec![0.0; 3]);
    let q = nums(node.get("rotation"), 4, loc)?.unwrap_or(vec![0.0, 0.0, 0.0, 1.0]);
    let s = nums(node.get("scale"), 3, loc)?.unwrap_or(vec![1.0; 3]);
    let ql = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    if ql == 0.0 {
        return Err(mal(loc, "zero-length rotation quaternion"));
    }
    let (x, y, z, w) = (q[0] / ql, q[1] / ql, q[2] / ql, q[3] / ql);
    let r = [
        1. - 2. * (y * y + z * z), 2. * (x * y + z * w), 2. * (x * z - y * w), 0.,
        2. * (x * y - z * w), 1. - 2. * (x * x + z * z), 2. * (y * z + x * w), 0.,
        2. * (x * z + y * w), 2. * (y * z - x * w), 1. - 2. * (x * x + y * y), 0.,
        t[0], t[1], t[2], 1.,
    ];
    let mut m = r;
    for c in 0..3 {
        for row in 0..3 {
            m[c * 4 + row] *= s[c];
        }
    }
    Ok(m)
}

fn apply_point(m: &M, p: Vec3) -> Vec3 {
    [
        m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
        m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
        m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
    ]
}

#[allow(clippy::indexing_slicing)]
fn normal_transform(m: &M) -> (M, f64) {
    let (a, b, c) = ([m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]);
    let det = dot(a, cross(b, c));
    let sg = if det < 0.0 { -1.0 } else { 1.0 };
    let (x, y, z) = (cross(b, c), cross(c, a), cross(a, b));
    let mut r = ID;
    for (i, v) in [x, y, z].iter().enumerate() {
        for k in 0..3 {
            r[i * 4 + k] = v[k] * sg;
        }
    }
    (r, sg)
}

#[allow(clippy::indexing_slicing)]
fn read_with(bytes: &[u8], resolver: Resolver) -> Result<(Mesh, Report), Error> {
    let mut report = Report::new(Convention::of(Format::Gltf));
    let (text, glb_bin, fmt) = if bytes.starts_with(b"glTF") {
        let (t, b) = split_glb(bytes)?;
        (t, b, Format::Glb)
    } else {
        let t = String::from_utf8(bytes.to_vec()).map_err(|_| mal("byte 0", "file is not UTF-8 JSON and has no GLB header"))?;
        (t.trim_start_matches('\u{feff}').to_string(), None, Format::Gltf)
    };
    let mut mesh = Mesh::new(Convention::of(fmt));
    report.convention = mesh.convention;
    let j = json::parse(&text).map_err(|e| mal("JSON", e))?;
    let ver = j.get("asset").and_then(|a| a.get("version")).and_then(|v| v.str()).ok_or_else(|| mal("asset.version", "missing"))?;
    if !ver.starts_with("2.") && ver != "2" {
        return Err(Error::unsupported(format!("glTF version {}", ver), "only 2.x"));
    }
    let required: Vec<&str> = list(&j, "extensionsRequired").iter().map(|e| e.str().unwrap_or("?")).collect();
    if let Some(&n) = required.first() {
        let all = required.join(", ");
        return Err(match n {
            "KHR_draco_mesh_compression" => Error::unsupported("KHR_draco_mesh_compression", format!("Draco-compressed geometry (required by the file); all required extensions: {}", all)),
            "EXT_meshopt_compression" | "KHR_meshopt_compression" => Error::unsupported(n.to_string(), format!("meshopt-compressed buffers (required by the file); all required extensions: {}", all)),
            "KHR_mesh_quantization" => Error::unsupported("KHR_mesh_quantization", format!("quantized attributes (required by the file); all required extensions: {}", all)),
            n => Error::unsupported(format!("glTF extension {}", n), format!("listed in extensionsRequired; all required extensions: {}", all)),
        });
    }
    for e in list(&j, "extensionsUsed") {
        if let Some(n) = e.str() {
            report.loss(
                "gltf.extension_ignored",
                Kind::ExtensionData,
                1,
                format!("extension used but not required, ignored: {}", n),
            );
        }
    }
    if !list(&j, "skins").is_empty() {
        report.loss(
            "gltf.skins",
            Kind::Skinning,
            list(&j, "skins").len(),
            format!(
                "{} skin(s) ignored; geometry is the bind pose",
                list(&j, "skins").len()
            ),
        );
    }
    if !list(&j, "animations").is_empty() {
        report.loss(
            "gltf.animations",
            Kind::Animation,
            list(&j, "animations").len(),
            format!("{} animation(s) ignored", list(&j, "animations").len()),
        );
    }
    let mats = list(&j, "materials").len();
    let imgs = list(&j, "images").len();
    if mats > 0 || imgs > 0 {
        // The count is both, because both are what a surface needs and neither is
        // read; the sentence names each one, because "2 material statements" for a
        // file with two images and no materials is a number that does not mean what
        // the words beside it say.
        let what = match (mats, imgs) {
            (m, 0) => format!("{m} material statement(s)"),
            (0, i) => format!("{i} image(s)"),
            (m, i) => format!("{m} material statement(s) and {i} image(s)"),
        };
        report.loss(
            "gltf.materials",
            Kind::Materials,
            mats + imgs,
            format!("{what} are not read, so every surface comes out as plain geometry"),
        );
    }
    let mut buffers = vec![];
    for (i, b) in list(&j, "buffers").iter().enumerate() {
        let loc = format!("buffers[{}]", i);
        let data = match b.get("uri").and_then(|u| u.str()) {
            None => {
                if i == 0 {
                    glb_bin.clone().ok_or_else(|| mal(&loc, "no uri and no GLB binary chunk"))?
                } else {
                    return Err(mal(&loc, "no uri"));
                }
            }
            Some(u) if u.starts_with("data:") => {
                let (meta, payload) = u.split_once(',').ok_or_else(|| mal(&loc, "data URI has no ','"))?;
                if !meta.ends_with(";base64") {
                    return Err(Error::unsupported("non-base64 data URI", loc));
                }
                base64::decode(payload).map_err(|e| mal(&loc, e.to_string()))?
            }
            Some(u) => resolver(u)?,
        };
        let want = idx_of(b.get("byteLength"), &loc)?;
        if data.len() < want {
            return Err(mal(&loc, format!("byteLength {} but only {} bytes available", want, data.len())));
        }
        buffers.push(data);
    }
    let doc = Doc { j, buffers };
    let j = &doc.j;

    let nodes = list(j, "nodes");
    let mut instances: Vec<(usize, Option<usize>, M)> = vec![]; 
    let mut roots: Vec<usize> = vec![];
    let scenes = list(j, "scenes");
    if !scenes.is_empty() {
        let si = j.get("scene").and_then(|v| v.usize()).unwrap_or(0);
        let sc = scenes.get(si).ok_or_else(|| mal("scene", format!("scene {} does not exist", si)))?;
        for n in list(sc, "nodes") {
            let ni = idx_of(Some(n), "scenes.nodes")?;
            if ni >= nodes.len() {
                return Err(mal("scenes.nodes", format!("node {} does not exist; the file has {}", ni, nodes.len())));
            }
            roots.push(ni);
        }
    } else if !nodes.is_empty() {
        let mut child = vec![false; nodes.len()];
        for n in nodes {
            for c in list(n, "children") {
                if let Some(c) = c.usize()
                    && c < child.len() {
                        child[c] = true;
                    }
            }
        }
        roots = (0..nodes.len()).filter(|i| !child[*i]).collect();
        report.note("gltf.no_scene", "file has no scenes; every root node was used".into());
    } else {
        for m in 0..list(j, "meshes").len() {
            instances.push((m, None, ID));
        }
        report.note("gltf.no_scene", "file has no scenes or nodes; every mesh was used untransformed".into());
    }
    let mut stack: Vec<(usize, M, usize)> = roots.iter().rev().map(|r| (*r, ID, 0)).collect();
    let mut visits = 0usize;
    while let Some((ni, parent, depth)) = stack.pop() {
        visits += 1;
        if visits > MAX_NODE_VISITS {
            sigha_base::law!(limits, unclassified);
            return Err(mal(
                "nodes",
                format!("the scene reaches more than {} node visits (limit {}); a node listed as a child by several parents expands without bound", MAX_NODE_VISITS, MAX_NODE_VISITS),
            ));
        }
        if depth > 256 {
            sigha_base::law!(limits, unclassified);
            return Err(mal("nodes", "node hierarchy deeper than 256 or cyclic"));
        }
        let n = nodes.get(ni).ok_or_else(|| mal("nodes", format!("node {} does not exist", ni)))?;
        let world = mmul(&parent, &local_matrix(n, &format!("nodes[{}]", ni))?);
        if let Some(m) = n.get("mesh") {
            instances.push((idx_of(Some(m), "node.mesh")?, Some(ni), world));
            if n.get("skin").is_some() {
                // The count-bearing skins loss above says these same words, so this
                // adds nothing when the file defines its skins; it only speaks for a
                // node naming a skin the file never defines, which is not a loss.
                report.note("gltf.skins", "skins ignored; geometry is the bind pose".into());
            }
        }
        for c in list(n, "children").iter().rev() {
            stack.push((idx_of(Some(c), "node.children")?, world, depth + 1));
        }
    }

    let meshes = list(j, "meshes");
    let mut corner: Vec<[Vec3; 3]> = vec![];
    let mut tri_has_normals: Vec<bool> = vec![];
    let mut ignored: Vec<String> = vec![];
    let mut skipped: Vec<(String, usize)> = vec![];
    let mut converted: Vec<(&str, usize)> = vec![];
    let mut primitive_instances = 0usize;
    for (mi, node, world) in instances {
        let m = meshes.get(mi).ok_or_else(|| mal("meshes", format!("mesh {} does not exist", mi)))?;
        let prims = list(m, "primitives");
        primitive_instances = primitive_instances.saturating_add(prims.len());
        if primitive_instances > MAX_PRIMITIVE_INSTANCES {
            sigha_base::law!(limits, unclassified);
            return Err(mal(
                "meshes",
                format!("the instanced meshes pass {} primitives (limit {}); every instance of a mesh reads every one of its primitives, and a primitive that draws no triangle never reaches the triangle or vertex limit", primitive_instances, MAX_PRIMITIVE_INSTANCES),
            ));
        }
        // The location text is the same for every primitive of this instance but the
        // index, and formatting it whole per primitive was most of what the
        // measurement spent: it is built once here and only the index appended.
        let mut loc = String::with_capacity(40);
        loc.push_str("meshes[");
        let _ = write!(loc, "{}", mi);
        loc.push_str("].primitives[");
        for (pi, p) in prims.iter().enumerate() {
            let loc_base = loc.len();
            let _ = write!(loc, "{}]", pi);
            if p.get("extensions").and_then(|e| e.get("KHR_draco_mesh_compression")).is_some() {
                return Err(Error::unsupported("KHR_draco_mesh_compression", format!("{} is Draco-compressed", loc)));
            }
            if p.get("extensions").and_then(|e| e.get("EXT_meshopt_compression")).is_some() {
                return Err(Error::unsupported("EXT_meshopt_compression", loc));
            }
            let mode = p.get("mode").and_then(|v| v.usize()).unwrap_or(4);
            if mode != 4 && mode != 5 && mode != 6 {
                let n = ["POINTS", "LINES", "LINE_LOOP", "LINE_STRIP", "TRIANGLES", "TRIANGLE_STRIP", "TRIANGLE_FAN"].get(mode).copied().unwrap_or("unknown");
                match skipped.iter_mut().find(|(k, _)| k == n) {
                    Some((_, c)) => *c += 1,
                    None => skipped.push((n.to_string(), 1)),
                }
                loc.truncate(loc_base);
                continue;
            }
            if p.get("targets").is_some() {
                return Err(Error::unsupported("morph targets", loc));
            }
            let attrs = p.get("attributes").ok_or_else(|| mal(&loc, "no attributes"))?;
            for k in attrs.keys() {
                if k != "POSITION" && k != "NORMAL" && !ignored.contains(&k.to_string()) {
                    ignored.push(k.to_string());
                }
            }
            let pa = idx_of(attrs.get("POSITION"), &format!("{} POSITION", loc))?;
            let (pos, count, _) = read_accessor(&doc, pa, "VEC3", &[5126], &format!("{} POSITION", loc))?;
            let nrm = match attrs.get("NORMAL") {
                Some(v) => {
                    let (n, c, _) = read_accessor(&doc, idx_of(Some(v), "NORMAL")?, "VEC3", &[5126], &format!("{} NORMAL", loc))?;
                    if c != count {
                        return Err(mal(&loc, "NORMAL count differs from POSITION count"));
                    }
                    Some(n)
                }
                None => None,
            };
            let idx: Vec<usize> = match p.get("indices") {
                Some(v) => read_accessor(&doc, idx_of(Some(v), "indices")?, "SCALAR", &[5121, 5123, 5125], &format!("{} indices", loc))?.0.into_iter().map(|x| x as usize).collect(),
                None => (0..count).collect(),
            };
            if let Some(&bad) = idx.iter().find(|&&i| i >= count) {
                return Err(mal(&loc, format!("index {} out of range for {} vertices", bad, count)));
            }
            let idx: Vec<usize> = match mode {
                4 => {
                    if !idx.len().is_multiple_of(3) {
                        return Err(mal(&loc, format!("index count {} is not a multiple of 3", idx.len())));
                    }
                    idx
                }
                
                5 => {
                    converted.push(("TRIANGLE_STRIP", 1));
                    (0..idx.len().saturating_sub(2)).flat_map(|i| if i % 2 == 0 { [idx[i], idx[i + 1], idx[i + 2]] } else { [idx[i + 1], idx[i], idx[i + 2]] }).collect()
                }
                _ => {
                    converted.push(("TRIANGLE_FAN", 1));
                    (1..idx.len().saturating_sub(1)).flat_map(|i| [idx[0], idx[i], idx[i + 1]]).collect()
                }
            };
            if mesh.triangles.len().saturating_add(idx.len() / 3) > MAX_INSTANCED_TRIANGLES {
                sigha_base::law!(limits, unclassified);
                return Err(mal(&loc, format!("the instanced meshes pass {} triangles (limit {})", MAX_INSTANCED_TRIANGLES, MAX_INSTANCED_TRIANGLES)));
            }
            if mesh.positions.len().saturating_add(count) > MAX_INSTANCED_VERTICES {
                sigha_base::law!(limits, unclassified);
                return Err(mal(&loc, format!("the instanced meshes pass {} vertices (limit {})", MAX_INSTANCED_VERTICES, MAX_INSTANCED_VERTICES)));
            }
            let (nm, sg) = normal_transform(&world);
            let base = mesh.positions.len() as u32;
            for k in 0..count {
                mesh.positions.push(apply_point(&world, [pos[k * 3], pos[k * 3 + 1], pos[k * 3 + 2]]));
            }
            let first = mesh.triangles.len();
            for t in idx.chunks(3) {
                let mut tri = [t[0], t[1], t[2]];
                let mut cn = [[0.0; 3]; 3];
                if let Some(n) = &nrm {
                    for c in 0..3 {
                        let v = [n[tri[c] * 3], n[tri[c] * 3 + 1], n[tri[c] * 3 + 2]];
                        cn[c] = normalize(apply_normal(&nm, v)).unwrap_or([0.0; 3]);
                    }
                }
                if sg < 0.0 {
                    tri.swap(1, 2);
                    cn.swap(1, 2);
                }
                mesh.triangles.push([base + tri[0] as u32, base + tri[1] as u32, base + tri[2] as u32]);
                corner.push(cn);
                tri_has_normals.push(nrm.is_some());
            }
            let name = node.and_then(|n| nodes.get(n).and_then(|v| v.get("name")).and_then(|v| v.str())).or_else(|| m.get("name").and_then(|v| v.str())).map(|s| s.to_string()).unwrap_or_else(|| format!("mesh{}", mi));
            let name = if prims.len() > 1 { format!("{}.{}", name, pi) } else { name };
            let cnt = mesh.triangles.len() - first;
            if cnt > 0 {
                mesh.parts.push(Part { name, first_triangle: first, triangle_count: cnt });
            }
            loc.truncate(loc_base);
        }
    }
    if !converted.is_empty() {
        let strips = converted.iter().filter(|c| c.0 == "TRIANGLE_STRIP").count();
        let fans = converted.len() - strips;
        report.note("gltf.strips_fans_converted", format!("converted to triangle lists with winding kept: {} TRIANGLE_STRIP and {} TRIANGLE_FAN primitives", strips, fans));
    }
    if !skipped.is_empty() {
        let total: usize = skipped.iter().map(|(_, c)| c).sum();
        let list = skipped.iter().map(|(n, c)| format!("{} x{}", n, c)).collect::<Vec<_>>().join(", ");
        if mesh.triangles.is_empty() {
            return Err(Error::unsupported(
                "glTF has no TRIANGLES primitives",
                format!("only non-triangle primitives found: {}; points, lines, strips and fans are not converted", list),
            ));
        }
        report.loss(
            "gltf.primitives_skipped",
            Kind::NonTrianglePrimitives,
            total,
            format!("{} non-triangle primitives skipped and not present in the output: {}", total, list),
        );
    }
    if !ignored.is_empty() {
        report.loss(
            "gltf.attributes",
            Kind::VertexAttributes,
            ignored.len(),
            format!("vertex attributes ignored: {}", ignored.join(", ")),
        );
    }
    if tri_has_normals.iter().any(|h| *h) {
        let missing = tri_has_normals.iter().filter(|h| !**h).count();
        if missing > 0 {
            report.note("gltf.normals_computed", format!("{} triangles had no NORMAL; normals computed from winding", missing));
            for (t, h) in tri_has_normals.iter().enumerate() {
                if !*h {
                    let n = mesh.winding_normal(t).unwrap_or([0.0; 3]);
                    corner[t] = [n, n, n];
                }
            }
        }
        mesh.corner_normals = Some(corner);
    }
    finish(mesh, report, "glTF")
}

fn apply_normal(m: &M, v: Vec3) -> Vec3 {
    [m[0] * v[0] + m[4] * v[1] + m[8] * v[2], m[1] * v[0] + m[5] * v[1] + m[9] * v[2], m[2] * v[0] + m[6] * v[1] + m[10] * v[2]]
}

fn esc(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

struct Built {
    json: String,
    bin: Vec<u8>,
}

#[allow(clippy::indexing_slicing)]
fn build(mesh: &Mesh, report: &mut Report, uri: Option<String>) -> Result<Built, Error> {
    mesh.validate("glTF")?;
    if mesh.triangles.is_empty() {
        return Err(mal("mesh", "mesh has no triangles; glTF buffers cannot be empty"));
    }
    let mut bin: Vec<u8> = vec![];
    let mut written_floats = 0usize;
    let (mut views, mut accs, mut meshes, mut nodes) = (vec![], vec![], vec![], vec![]);
    let mut split = 0usize;
    for part in mesh.effective_parts() {
        if part.triangle_count == 0 {
            continue;
        }
        let mut vmap: HashMap<(u32, [u32; 3]), u32> = HashMap::new();
        let (mut pos, mut nrm, mut idx): (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<u32>) = (vec![], vec![], vec![]);
        for t in part.first_triangle..part.first_triangle + part.triangle_count {
            for c in 0..3 {
                let pi = mesh.triangles[t][c];
                let n = mesh.corner_normals.as_ref().map(|n| {
                    let v = n[t][c];
                    [v[0] as f32, v[1] as f32, v[2] as f32]
                });
                let k = (pi, n.map(|n| [n[0].to_bits(), n[1].to_bits(), n[2].to_bits()]).unwrap_or([0; 3]));
                let id = *vmap.entry(k).or_insert_with(|| {
                    let p = mesh.positions[pi as usize];
                    pos.push([p[0] as f32, p[1] as f32, p[2] as f32]);
                    if let Some(n) = n {
                        nrm.push(n);
                    }
                    (pos.len() - 1) as u32
                });
                idx.push(id);
            }
        }
        if mesh.corner_normals.is_some() && pos.len() > mesh.positions.len() {
            split += 1;
        }
        written_floats += (pos.len() + nrm.len()) * 3;
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in &pos {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let mut view = |data: Vec<u8>, target: u32, views: &mut Vec<String>| -> usize {
            let off = bin.len();
            let l = data.len();
            bin.extend(data);
            views.push(format!("{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":{}}}", off, l, target));
            views.len() - 1
        };
        let f3 = |v: &Vec<[f32; 3]>| v.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        let pv = view(f3(&pos), 34962, &mut views);
        accs.push(format!(
            "{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\",\"min\":[{},{},{}],\"max\":[{},{},{}]}}",
            pv, pos.len(), lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]
        ));
        let pacc = accs.len() - 1;
        let mut attrs = format!("\"POSITION\":{}", pacc);
        if !nrm.is_empty() {
            let nv = view(f3(&nrm), 34962, &mut views);
            accs.push(format!("{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"}}", nv, nrm.len()));
            attrs.push_str(&format!(",\"NORMAL\":{}", accs.len() - 1));
        }
        let iv = view(idx.iter().flat_map(|i| i.to_le_bytes()).collect(), 34963, &mut views);
        accs.push(format!("{{\"bufferView\":{},\"componentType\":5125,\"count\":{},\"type\":\"SCALAR\"}}", iv, idx.len()));
        let mi = meshes.len();
        meshes.push(format!("{{\"primitives\":[{{\"attributes\":{{{}}},\"indices\":{},\"mode\":4}}]}}", attrs, accs.len() - 1));
        let name = if part.name.is_empty() { String::new() } else { format!(",\"name\":{}", esc(&part.name)) };
        nodes.push(format!("{{\"mesh\":{}{}}}", mi, name));
    }
    report.loss(
        "gltf.f32",
        Kind::Precision,
        written_floats,
        "glTF stores f32; coordinates were rounded to f32 (relative error about 6e-8)".into(),
    );
    if split > 0 {
        report.note("gltf.vertices_split", format!("{} parts needed extra vertices because glTF stores one normal per vertex and corners disagreed", split));
    }
    let c = Convention::of(Format::Gltf);
    let extras = format!(
        "{{\"mesh_convert\":{{\"units\":\"metres\",\"upAxis\":\"+Y\",\"note\":{}}}}}",
        esc(&format!("coordinates were written unchanged; glTF convention is {}. Source: {:?}", c.statement(), mesh.convention.source))
    );
    let buf = match uri {
        Some(u) => format!("{{\"byteLength\":{},\"uri\":{}}}", bin.len(), esc(&u)),
        None => format!("{{\"byteLength\":{}}}", bin.len()),
    };
    let ids: Vec<String> = (0..nodes.len()).map(|i| i.to_string()).collect();
    let json = format!(
        "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"mesh_convert\",\"extras\":{}}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\"nodes\":[{}],\"meshes\":[{}],\"accessors\":[{}],\"bufferViews\":[{}],\"buffers\":[{}]}}",
        extras, ids.join(","), nodes.join(","), meshes.join(","), accs.join(","), views.join(","), buf
    );
    Ok(Built { json, bin })
}

fn new_report(mesh: &Mesh, to: Format) -> Report {
    let mut r = Report::new(Convention::of(to));
    writer_convention_note(&mut r, mesh.convention, to);
    r
}

pub fn write_glb(mesh: &Mesh) -> Result<Written, Error> {
    let mut report = new_report(mesh, Format::Glb);
    let b = build(mesh, &mut report, None)?;
    let mut json = b.json.into_bytes();
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let mut bin = b.bin;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total_len = 12 + 8 + json.len() + 8 + bin.len();
    // A GLB states three lengths in four bytes each: the file's, the JSON
    // chunk's and the binary chunk's. The file's length bounds the other two, so
    // one conversion covers all three - and it refuses rather than truncating,
    // because a file that says it is smaller than it is stops a reader in the
    // middle of a chunk.
    let too_big = |e: sigha_base::size::Size32Error| {
        Error::malformed("glb", "write_glb", e.to_string())
    };
    let total = Size32::try_from(total_len).map_err(too_big)?;
    let json_len = Size32::try_from(json.len()).map_err(too_big)?;
    let bin_len = Size32::try_from(bin.len()).map_err(too_big)?;
    let mut o = Vec::with_capacity(total_len);
    o.extend_from_slice(b"glTF");
    o.extend_from_slice(&2u32.to_le_bytes());
    o.extend_from_slice(&total.to_le_bytes());
    o.extend_from_slice(&json_len.to_le_bytes());
    o.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
    o.extend(json);
    o.extend_from_slice(&bin_len.to_le_bytes());
    o.extend_from_slice(&0x004E4942u32.to_le_bytes());
    o.extend(bin);
    Ok(Written { bytes: o, report })
}

pub fn write_gltf_embedded(mesh: &Mesh) -> Result<Written, Error> {
    let mut report = new_report(mesh, Format::Gltf);
    let b = build(mesh, &mut report, Some(String::new()))?;
    
    let uri = format!("data:application/octet-stream;base64,{}", base64::encode(&b.bin));
    let json = b.json.replacen("\"uri\":\"\"", &format!("\"uri\":\"{}\"", uri), 1);
    Ok(Written { bytes: json.into_bytes(), report })
}

pub fn write_gltf_external(mesh: &Mesh, gltf_path: &Path) -> Result<Report, Error> {
    let stem = gltf_path.file_stem().and_then(|s| s.to_str()).ok_or_else(|| mal("path", "no file name"))?;
    let bin_name = format!("{}.bin", stem);
    let mut report = new_report(mesh, Format::Gltf);
    let b = build(mesh, &mut report, Some(bin_name.clone()))?;
    std::fs::write(gltf_path.with_file_name(&bin_name), &b.bin).map_err(Error::io)?;
    std::fs::write(gltf_path, b.json).map_err(Error::io)?;
    Ok(report)
}

#[cfg(test)]
mod depth_tests {
    //! The depth ceiling, stood on at 256 and at 257.
    //!
    //! It lives here rather than in `tests/gltf_expansion.rs` because the
    //! mutation step runs `cargo test -p sigha-scene --lib` for this file, and a
    //! test outside the lib cannot kill the mutant it makes.
    #![allow(clippy::expect_used)]
    use super::*;

    /// A chain of `n` nodes, each the only child of the one before it, with the
    /// mesh at the bottom: the root is depth 0, so the last node is depth n-1.
    fn chain(n: usize) -> String {
        let mut nodes = String::new();
        for i in 0..n {
            if i + 1 < n {
                nodes += &format!("{{\"children\":[{}]}},", i + 1);
            } else {
                nodes += "{\"mesh\":0}";
            }
        }
        format!(
            "{{\"asset\":{{\"version\":\"2.0\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{nodes}],\"meshes\":[{{\"primitives\":[{{\"attributes\":{{\"POSITION\":0}}}}]}}],\"accessors\":[{{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"}}]}}"
        )
    }

    #[test]
    fn a_chain_at_the_depth_ceiling_is_followed_and_one_past_it_is_refused() {
        let at = read(chain(257).as_bytes());
        assert!(at.is_ok(), "a chain exactly at the depth ceiling was refused: {:?}", at.err());
        let past = read(chain(258).as_bytes());
        assert!(past.is_err(), "a chain one node past the ceiling was followed");
    }
}
