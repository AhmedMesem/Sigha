mod base64;
pub mod json;
pub mod loss;
mod model;
pub mod gltf;
pub mod obj;
pub mod ply;
pub mod stl;
pub use model::*;

use std::path::Path;

pub fn read_path(path: &Path) -> Result<(Mesh, Report), Error> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "gltf" | "glb" => gltf::read_path(path),
        "stl" => stl::read(&std::fs::read(path).map_err(Error::io)?),
        "obj" => obj::read(&std::fs::read(path).map_err(Error::io)?),
        "ply" => ply::read(&std::fs::read(path).map_err(Error::io)?),
        other => Err(Error::Unsupported {
            feature: format!("file extension .{}", other),
            detail: "expected .stl, .obj, .gltf or .glb".into(),
        }),
    }
}

pub fn write_path(mesh: &Mesh, path: &Path) -> Result<Report, Error> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let w = match ext.as_str() {
        "stl" => stl::write_binary(mesh)?,
        "obj" => obj::write(mesh)?,
        "ply" => ply::write_binary(mesh)?,
        "gltf" => gltf::write_gltf_embedded(mesh)?,
        "glb" => gltf::write_glb(mesh)?,
        other => {
            return Err(Error::Unsupported {
                feature: format!("file extension .{}", other),
                detail: "expected .stl, .obj, .gltf, .glb or .ply".into(),
            })
        }
    };
    std::fs::write(path, &w.bytes).map_err(Error::io)?;
    Ok(w.report)
}
