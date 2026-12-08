



















#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Prim {
    Rect { x: f32, y: f32, w: f32, h: f32 },
    Tri { p: [(f32, f32); 3] },
    
    Disc { x: f32, y: f32, r: f32 },
}


pub const GRID: f32 = 16.0;




#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fam {
    Pdf,
    Doc,
    Text,
    Sheet,
    Slides,
    Image,
    Audio,
    Video,
    
    Model,
    Archive,
    Folder,
    Generic,
}




pub type GlyphMap = &'static [(Fam, &'static [&'static str])];





pub fn glyph_for(map: GlyphMap, fallback: Fam, kind: &str) -> Fam {
    for (fam, kinds) in map.iter() {
        if kinds.contains(&kind) {
            return *fam;
        }
    }
    fallback
}




pub const MEDIA_MAP: GlyphMap = &[
    (Fam::Pdf, &["pdf"]),
    
    
    (Fam::Doc, &["docx", "odt", "rtf", "office", "epub"]),
    (Fam::Text, &["txt", "md", "html"]),
    (Fam::Sheet, &["xlsx", "csv", "tsv"]),
    (Fam::Slides, &["pptx"]),
    (Fam::Image, &["image"]),
    (Fam::Audio, &["audio"]),
    (Fam::Video, &["video"]),
    
    (Fam::Archive, &["zip"]),
    (Fam::Model, &["model"]),
];




pub fn family(kind: &str) -> Fam {
    glyph_for(MEDIA_MAP, Fam::Generic, kind)
}





pub fn family_of_name(name: &str) -> Fam {
    let ext = match name.rsplit_once('.') {
        Some((_, e)) => e.to_ascii_lowercase(),
        None => return Fam::Generic,
    };
    
    
    
    if ext == "zip" {
        return Fam::Archive;
    }
    
    
    
    if matches!(
        ext.as_str(),
        "stl" | "obj" | "3ds" | "fbx" | "blend" | "blend1" | "gltf" | "glb" | "ply" | "dae"
            | "usd" | "usdz" | "step" | "stp" | "iges" | "igs" | "max" | "c4d"
    ) {
        return Fam::Model;
    }
    family(crate::kind_of(&ext))
}








const PAGE_LEFT: Prim = Prim::Rect { x: 2.0, y: 1.0, w: 2.0, h: 13.0 };
const PAGE_TOP: Prim = Prim::Rect { x: 2.0, y: 1.0, w: 12.0, h: 2.0 };
const PAGE_RIGHT: Prim = Prim::Rect { x: 12.0, y: 1.0, w: 2.0, h: 13.0 };
const PAGE_BOTTOM: Prim = Prim::Rect { x: 2.0, y: 12.0, w: 12.0, h: 2.0 };


const GENERIC: [Prim; 4] = [PAGE_LEFT, PAGE_TOP, PAGE_RIGHT, PAGE_BOTTOM];


const TEXT: [Prim; 7] = [
    PAGE_LEFT,
    PAGE_TOP,
    PAGE_RIGHT,
    PAGE_BOTTOM,
    Prim::Rect { x: 5.0, y: 4.0, w: 6.0, h: 2.0 },
    Prim::Rect { x: 5.0, y: 7.0, w: 6.0, h: 2.0 },
    Prim::Rect { x: 5.0, y: 10.0, w: 6.0, h: 2.0 },
];



const DOC: [Prim; 6] = [
    PAGE_LEFT,
    PAGE_TOP,
    PAGE_RIGHT,
    PAGE_BOTTOM,
    Prim::Rect { x: 5.0, y: 4.0, w: 6.0, h: 2.0 },
    Prim::Rect { x: 5.0, y: 10.0, w: 6.0, h: 2.0 },
];



const PDF: [Prim; 5] = [
    PAGE_LEFT,
    PAGE_TOP,
    PAGE_RIGHT,
    PAGE_BOTTOM,
    Prim::Rect { x: 5.0, y: 7.0, w: 6.0, h: 4.0 },
];


const IMAGE: [Prim; 6] = [
    PAGE_LEFT,
    PAGE_TOP,
    PAGE_RIGHT,
    PAGE_BOTTOM,
    Prim::Tri { p: [(4.5, 12.0), (8.5, 5.5), (12.5, 12.0)] },
    Prim::Disc { x: 10.5, y: 5.0, r: 1.5 },
];


const AUDIO: [Prim; 6] = [
    PAGE_LEFT,
    PAGE_TOP,
    PAGE_RIGHT,
    PAGE_BOTTOM,
    Prim::Rect { x: 9.0, y: 3.0, w: 2.0, h: 6.0 },
    Prim::Disc { x: 8.0, y: 9.0, r: 2.0 },
];



const SHEET: [Prim; 6] = [
    Prim::Rect { x: 2.0, y: 1.0, w: 2.0, h: 12.0 },
    Prim::Rect { x: 2.0, y: 1.0, w: 12.0, h: 2.0 },
    Prim::Rect { x: 12.0, y: 1.0, w: 2.0, h: 12.0 },
    Prim::Rect { x: 2.0, y: 11.0, w: 12.0, h: 2.0 },
    Prim::Rect { x: 7.0, y: 3.0, w: 2.0, h: 8.0 },
    Prim::Rect { x: 4.0, y: 7.0, w: 8.0, h: 2.0 },
];



const SLIDES: [Prim; 6] = [
    Prim::Rect { x: 1.0, y: 3.0, w: 2.0, h: 10.0 },
    Prim::Rect { x: 1.0, y: 3.0, w: 14.0, h: 2.0 },
    Prim::Rect { x: 13.0, y: 3.0, w: 2.0, h: 10.0 },
    Prim::Rect { x: 1.0, y: 11.0, w: 14.0, h: 2.0 },
    Prim::Rect { x: 3.0, y: 5.0, w: 10.0, h: 3.0 },
    Prim::Rect { x: 3.0, y: 9.0, w: 6.0, h: 2.0 },
];


const VIDEO: [Prim; 5] = [
    Prim::Rect { x: 1.0, y: 3.0, w: 2.0, h: 10.0 },
    Prim::Rect { x: 1.0, y: 3.0, w: 14.0, h: 2.0 },
    Prim::Rect { x: 13.0, y: 3.0, w: 2.0, h: 10.0 },
    Prim::Rect { x: 1.0, y: 11.0, w: 14.0, h: 2.0 },
    Prim::Tri { p: [(5.5, 5.0), (5.5, 11.0), (11.0, 8.0)] },
];




const MODEL: [Prim; 10] = [
    PAGE_LEFT,
    PAGE_TOP,
    PAGE_RIGHT,
    PAGE_BOTTOM,
    
    Prim::Tri { p: [(8.0, 3.5), (11.5, 5.5), (8.0, 7.5)] },
    Prim::Tri { p: [(8.0, 3.5), (4.5, 5.5), (8.0, 7.5)] },
    
    Prim::Tri { p: [(4.5, 6.5), (8.0, 8.5), (8.0, 11.5)] },
    Prim::Tri { p: [(4.5, 6.5), (8.0, 11.5), (4.5, 9.5)] },
    
    Prim::Tri { p: [(11.5, 6.5), (8.0, 8.5), (8.0, 11.5)] },
    Prim::Tri { p: [(11.5, 6.5), (8.0, 11.5), (11.5, 9.5)] },
];


const ARCHIVE: [Prim; 6] = [
    Prim::Rect { x: 2.0, y: 2.0, w: 2.0, h: 12.0 },
    Prim::Rect { x: 2.0, y: 2.0, w: 12.0, h: 2.0 },
    Prim::Rect { x: 12.0, y: 2.0, w: 2.0, h: 12.0 },
    Prim::Rect { x: 2.0, y: 12.0, w: 12.0, h: 2.0 },
    Prim::Rect { x: 7.0, y: 2.0, w: 2.0, h: 10.0 },
    Prim::Rect { x: 9.0, y: 5.0, w: 2.0, h: 3.0 },
];


const FOLDER: [Prim; 6] = [
    Prim::Rect { x: 2.0, y: 4.0, w: 5.0, h: 2.0 },
    Prim::Rect { x: 2.0, y: 4.0, w: 2.0, h: 2.0 },
    Prim::Rect { x: 2.0, y: 6.0, w: 12.0, h: 2.0 },
    Prim::Rect { x: 2.0, y: 6.0, w: 2.0, h: 8.0 },
    Prim::Rect { x: 12.0, y: 6.0, w: 2.0, h: 8.0 },
    Prim::Rect { x: 2.0, y: 12.0, w: 12.0, h: 2.0 },
];


pub fn shapes(fam: Fam) -> &'static [Prim] {
    match fam {
        Fam::Pdf => &PDF,
        Fam::Doc => &DOC,
        Fam::Text => &TEXT,
        Fam::Sheet => &SHEET,
        Fam::Slides => &SLIDES,
        Fam::Image => &IMAGE,
        Fam::Audio => &AUDIO,
        Fam::Video => &VIDEO,
        Fam::Model => &MODEL,
        Fam::Archive => &ARCHIVE,
        Fam::Folder => &FOLDER,
        Fam::Generic => &GENERIC,
    }
}










pub fn material(name: &str) -> Option<(u32, &'static [&'static [(f32, f32)]])> {
    let (_, ext) = name.rsplit_once('.')?;
    let want = ext_icon(&ext.to_ascii_lowercase())?;
    let idx = super::fileicon_data::ICONS.iter().position(|(n, _)| *n == want)?;
    
    
    Some((idx as u32 + 1, super::fileicon_data::ICONS[idx].1))
}


pub fn icon_of_name(name: &str) -> Option<&'static str> {
    let (_, ext) = name.rsplit_once('.')?;
    ext_icon(&ext.to_ascii_lowercase())
}



pub fn converted(name: &str) -> Option<(u32, &'static [&'static [(f32, f32)]])> {
    let idx = super::fileicon_data::ICONS.iter().position(|(n, _)| *n == name)?;
    Some((idx as u32 + 1, super::fileicon_data::ICONS[idx].1))
}




fn ext_icon(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "pdf" => "pdf",
        "csv" | "tsv" | "xlsx" | "xls" | "xlsm" | "ods" | "numbers" => "table",
        "stl" | "obj" | "3ds" | "fbx" | "gltf" | "glb" | "ply" | "dae" | "usd" | "usdz" | "step"
        | "stp" | "iges" | "igs" | "max" | "c4d" => "3d",
        "doc" | "docx" | "odt" | "rtf" | "pages" => "word",
        "ppt" | "pptx" | "odp" | "keynote" => "powerpoint",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" => "image",
        "svg" => "svg",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" => "audio",
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" => "video",
        "zip" | "tar" | "gz" | "tgz" | "7z" | "rar" | "bz2" | "xz" => "zip",
        "rs" => "rust",
        "py" | "pyi" => "python",
        "js" | "mjs" | "cjs" => "javascript",
        "ts" | "tsx" | "mts" => "typescript",
        "jsx" => "react",
        "vue" => "vue",
        "go" => "go",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" => "cpp",
        "java" | "class" | "jar" => "java",
        "php" => "php",
        "rb" | "gemspec" => "ruby",
        "sh" | "bash" | "zsh" | "fish" | "bat" | "cmd" => "console",
        "json" | "jsonc" | "ndjson" => "json",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "xml" | "xhtml" | "plist" => "xml",
        "html" | "htm" => "html",
        "css" => "css",
        "scss" => "sass",
        "sass" => "sass",
        "less" => "sass",
        "md" | "markdown" | "mdx" => "markdown",
        "db" | "sqlite" | "sqlite3" | "mdb" | "accdb" => "database",
        "sql" => "database",
        "ttf" | "otf" | "woff" | "woff2" | "eot" => "font",
        "blend" | "blend1" => "blender",
        "unity" | "unitypackage" | "prefab" | "asset" => "unity",
        "pem" | "p12" | "pfx" | "jks" | "keystore" => "key",
        "crt" | "cer" | "cert" | "der" | "csr" => "certificate",
        "exe" | "dll" | "so" | "dylib" | "msi" | "app" => "exe",
        "log" | "out" => "log",
        "gitignore" | "gitattributes" | "gitmodules" => "git",
        "dockerfile" | "dockerignore" => "docker",
        "npmrc" | "npmignore" => "npm",
        "graphql" | "gql" => "graphql",
        "lock" => "lock",
        "txt" | "text" | "nfo" | "readme" => "document",
        _ => return None,
    })
}







pub fn mask(
    polys: &'static [&'static [(f32, f32)]],
    id: u32,
    dev: u32,
) -> std::rc::Rc<super::text::GlyphRaster> {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static CACHE: RefCell<HashMap<(u32, u32), std::rc::Rc<super::text::GlyphRaster>>> =
            RefCell::new(HashMap::new());
    }
    if let Some(r) = CACHE.with(|c| c.borrow().get(&(id, dev)).cloned()) {
        return r;
    }
    let k = dev as f32 / GRID;
    let edges = super::raster::poly_edges(polys, k, 0.0, 0.0);
    let cov = super::raster::fill_edges(&edges, dev, dev, 0.0, 0.0);
    let r = std::rc::Rc::new(super::text::GlyphRaster {
        w: dev,
        h: dev,
        cov,
        x_off: 0.0,
        y_off: 0.0,
    });
    CACHE.with(|c| c.borrow_mut().insert((id, dev), r.clone()));
    r
}







pub const ICON_INK: [(&str, super::theme::Rgba); 46] = [
    ("pdf", super::theme::INK_RED),
    ("rust", super::theme::INK_PEACH),
    ("python", super::theme::INK_SAPPHIRE),
    ("javascript", super::theme::INK_YELLOW),
    ("typescript", super::theme::INK_BLUE),
    ("react", super::theme::INK_SKY),
    ("vue", super::theme::INK_GREEN),
    ("go", super::theme::INK_SKY),
    ("c", super::theme::INK_BLUE),
    ("cpp", super::theme::INK_BLUE),
    ("java", super::theme::INK_RED),
    ("php", super::theme::INK_LAVENDER),
    ("ruby", super::theme::INK_RED),
    ("console", super::theme::INK_GREEN),
    ("json", super::theme::INK_YELLOW),
    ("yaml", super::theme::INK_PINK),
    ("toml", super::theme::INK_PEACH),
    ("xml", super::theme::INK_PEACH),
    ("html", super::theme::INK_PEACH),
    ("css", super::theme::INK_SAPPHIRE),
    ("sass", super::theme::INK_PINK),
    ("markdown", super::theme::INK_SKY),
    ("database", super::theme::INK_SAPPHIRE),
    ("font", super::theme::INK_LAVENDER),
    ("blender", super::theme::INK_PEACH),
    ("unity", super::theme::INK_LAVENDER),
    ("zip", super::theme::INK_YELLOW),
    ("key", super::theme::INK_YELLOW),
    ("certificate", super::theme::INK_RED),
    ("exe", super::theme::INK_GREEN),
    ("log", super::theme::INK_GREY),
    ("git", super::theme::INK_PEACH),
    ("docker", super::theme::INK_BLUE),
    ("npm", super::theme::INK_RED),
    ("graphql", super::theme::INK_PINK),
    ("lock", super::theme::INK_YELLOW),
    ("image", super::theme::INK_TEAL),
    ("video", super::theme::INK_LAVENDER),
    ("audio", super::theme::INK_MAUVE),
    ("word", super::theme::INK_BLUE),
    ("powerpoint", super::theme::INK_PEACH),
    ("svg", super::theme::INK_GREEN),
    ("document", super::theme::INK_GREY),
    ("folder-base", super::theme::INK_SAPPHIRE),
    ("table", super::theme::INK_GREEN),
    ("3d", super::theme::INK_PINK),
];



pub fn hue_of(icon: &str) -> super::theme::Rgba {
    ICON_INK
        .iter()
        .find(|(n, _)| *n == icon)
        .map(|(_, c)| *c)
        .unwrap_or(super::theme::INK_GREY)
}





pub fn unified(name: &str, dir: bool) -> (u32, &'static [&'static [(f32, f32)]]) {
    let want = if dir { "folder-base" } else { icon_of_name(name).unwrap_or("document") };
    converted(want)
        .or_else(|| converted("document"))
        .expect("the document icon is always in the table")
}
