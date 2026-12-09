//! The app icon: the vector source in `assets/icons/sigha.svg`, rendered to
//! every raster the tree ships.
//!
//! usage: cargo run --release --example icon
//!
//! Why every size is rendered and none is scaled: a size drawn from the vector
//! carries the edge the shape actually has, one pixel of it, and a size scaled
//! down from a bigger raster carries that bigger raster's edge resampled, which
//! is how a 16 ends up a smear and a 256 stair-steps. All seven sizes here go
//! through the same path, so what the theme installs is what the window would
//! draw at that size.
//!
//! Why the source is an SVG and not a table of numbers in this file: the mark is
//! eight numbers and two shapes, and a vector source is the form a person can
//! open, look at and correct. The renderer that draws it is the one the tree
//! already carries for SVG documents, so there is no second drawing path that
//! has to be kept in agreement with the first.
//!
//! Why the 1024 is not under hicolor: the theme directories hold the sizes a
//! Linux icon theme looks in, 16 through 512. The 1024 is for macOS, where the
//! icon is packed into an .icns, and no hicolor directory holds it, so it sits
//! beside the source as `assets/icons/sigha-1024.png`.
//!
//! The rasters are written into the tree on purpose: they are what packaging
//! copies, and a generator whose output is not in the tree is a generator
//! nobody can tell has been run.

use std::path::{Path, PathBuf};

use fileconv::pix::Pix;
use fileconv::png_write;
use fileconv::svg;
use fileconv::svg_draw;

/// The theme directories and the size each holds, in the order they are written.
const THEME: [(u32, &str); 6] = [
    (16, "16x16"),
    (32, "32x32"),
    (64, "64x64"),
    (128, "128x128"),
    (256, "256x256"),
    (512, "512x512"),
];

/// The size macOS asks for, which no hicolor directory holds.
const LARGE: u32 = 1024;

const SOURCE: &str = "assets/icons/sigha.svg";

fn main() -> Result<(), String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let scene = read(&root.join(SOURCE))?;
    // One scale per size needs one box: a square source means the scale is the
    // size over the box, and nothing else has to be decided per size.
    if scene.width <= 0.0 || (scene.width - scene.height).abs() > 0.01 {
        return Err(format!(
            "{SOURCE}: the source is {} x {}, so there is no single scale for a size",
            scene.width, scene.height
        ));
    }
    for (size, dir) in THEME {
        write(
            &scene,
            size,
            &root,
            &format!("assets/icons/hicolor/{dir}/apps/sigha.png"),
        )?;
    }
    write(&scene, LARGE, &root, "assets/icons/sigha-1024.png")
}

fn read(path: &Path) -> Result<svg::Scene, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    svg::parse(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn write(scene: &svg::Scene, size: u32, root: &Path, rel: &str) -> Result<(), String> {
    let target = svg_draw::render(scene, size as f32 / scene.width);
    let rgb = target
        .into_rgb8()
        .ok_or_else(|| format!("{rel}: the renderer produced no pixels"))?;
    if rgb.dimensions() != (size, size) {
        return Err(format!(
            "{rel}: the renderer produced {:?}, not {size} x {size}",
            rgb.dimensions()
        ));
    }
    // Three channels and not four: the source paints the box black and leaves
    // nothing transparent, so an alpha channel would be 255 on every pixel and
    // only make each file a quarter bigger.
    let bytes = png_write::encode(&Pix::Rgb8(rgb));
    let path = root.join(rel);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("{size:>4} x {size:<4} {:>7} bytes  {rel}", bytes.len());
    Ok(())
}
