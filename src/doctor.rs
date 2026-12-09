use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    
    Ok,
    
    Degraded,
    
    Silent,
    
    Unavailable,
}

impl Verdict {
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Ok => "OK",
            Verdict::Degraded => "DEGRADED",
            Verdict::Silent => "SILENT",
            Verdict::Unavailable => "UNAVAILABLE",
        }
    }
}

pub struct FeatureSpec {
    pub id: &'static str,
    pub title: &'static str,
    pub requires: &'static str,
    pub when_missing: &'static str,
    
    pub kind: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
}

pub const FEATURES: &[FeatureSpec] = &[
    FeatureSpec {
        id: "window",
        title: "window and rendering",
        requires: "a Wayland or X11 session; a Vulkan driver with an adapter (a software one counts) makes it faster",
        when_missing: "unavailable without a session, because there is nothing to draw into; without Vulkan the window opens on the CPU presenter, slower, same output",
        kind: "REFUSAL / SLOWER",
        en: "The window cannot open on this machine: {x}. Run sigha --doctor for the full report.",
        ar: "تعذّر فتح النافذة على هذا الجهاز: {x}. شغّل sigha --doctor للتقرير الكامل.",
    },
    FeatureSpec {
        id: "pdf_output",
        title: "PDF output",
        requires: "a face that can draw Latin and a face that can draw Arabic, from the system font directories, from assets/fonts beside the program, or from the folder FILECONV_ASSETS names",
        when_missing: "unavailable, nothing written",
        kind: "REFUSAL",
        en: "PDF output needs a font that can draw {x}, and this machine has none: not in the system font directories, not beside the program, and not under FILECONV_ASSETS. Nothing was written.",
        ar: "إخراج PDF يحتاج إلى خط يرسم {x}، ولا يوجد على هذا الجهاز: لا في مجلدات خطوط النظام، ولا بجانب البرنامج، ولا تحت FILECONV_ASSETS. لم يُكتب شيء.",
    },
    FeatureSpec {
        id: "pdf_text",
        title: "PDF text",
        requires: "nothing; the reader in this program is the only one",
        when_missing: "a page it cannot read is refused by name, with its page number and the reason",
        kind: "REFUSAL",
        en: "PDF text is read by this program's own reader. There is no second reader: a page it cannot read is named, with its page number and the reason, rather than replaced by another program's text.",
        ar: "يُقرأ نص PDF بقارئ البرنامج نفسه. لا يوجد قارئ ثانٍ: الصفحة التي يتعذّر قراءتها تُسمّى برقمها وسببها، ولا يُستبدل نصّها بنص برنامج آخر.",
    },
    FeatureSpec {
        id: "scripts_no_font",
        title: "text in Chinese, Japanese or Korean",
        requires: "the CJK font file; it is not in the tree",
        when_missing: "the text in that script is not drawn, and the window names the script in its status line for as long as the document is open; a conversion that would need that script is refused by name and nothing is written",
        kind: "DEGRADED / NAMED",
        en: "Text in {x} is not drawn on this machine: the font for that script was not found. The window names the script while the document is open, and a conversion that would need that script is refused by name rather than written without it.",
        ar: "لا يُرسم النص {x} على هذا الجهاز: لم يُعثر على خط هذا النص. تُسمّي النافذة النص في شريط الحالة ما دام المستند مفتوحًا، والتحويل الذي يحتاج هذا النص يُرفض بالاسم ولا يُكتب شيء.",
    },
    FeatureSpec {
        id: "ocr_tesseract",
        title: "OCR with Tesseract",
        requires: "tesseract on PATH; the language model of the chosen language (Arabic is bundled)",
        when_missing: "OCR text extraction is unavailable; page rendering is unaffected, and Qari is a separate engine",
        kind: "REFUSAL",
        en: "This conversion needs {x}, and it is not installed on this machine. Nothing was written.",
        ar: "هذا التحويل يحتاج إلى أداة {x}، وهي غير مثبتة على هذا الجهاز. لم يُكتب شيء.",
    },
    FeatureSpec {
        id: "ocr_qari",
        title: "OCR with Qari",
        requires: "an x86-64 CPU with AVX2 and FMA; the Qari model and mmproj files",
        when_missing: "unavailable, never replaced silently by Tesseract",
        kind: "REFUSAL",
        en: "This conversion needs Qari, and it is not installed on this machine. Nothing was written.",
        ar: "هذا التحويل يحتاج إلى أداة Qari، وهي غير مثبتة على هذا الجهاز. لم يُكتب شيء.",
    },
    FeatureSpec {
        id: "video_audio",
        title: "audio and video through ffmpeg",
        requires: "ffmpeg on PATH",
        when_missing: "unavailable for those pairs, nothing written",
        kind: "REFUSAL",
        en: "This conversion needs ffmpeg, and it is not installed on this machine. Nothing was written.",
        ar: "هذا التحويل يحتاج إلى أداة ffmpeg، وهي غير مثبتة على هذا الجهاز. لم يُكتب شيء.",
    },
    FeatureSpec {
        id: "builtin",
        title: "images, documents, spreadsheets, EPUB, CSV, Markdown",
        requires: "nothing outside the program",
        when_missing: "always ok",
        kind: "OK",
        en: "(no message: nothing external is used)",
        ar: "(لا رسالة: لا شيء خارجي مستخدم)",
    },
];

#[derive(Clone, Debug)]
pub enum Gpu {
    
    Skipped,
    Found { name: String, backend: String, kind: String, driver: String },
    
    None(String),
}

#[derive(Clone, Debug)]
pub struct Env {
    pub os: String,
    pub arch: String,
    pub kernel: String,
    pub session: String,
    pub wayland_display: Option<String>,
    pub display: Option<String>,
    pub wayland_socket: bool,
    pub x11_socket: bool,
    pub scale: String,
    pub trace_log: String,
    pub gpu: Gpu,
    
    pub fonts: Vec<(String, Option<String>)>,
    pub bundled_fonts: Vec<String>,
    pub tools: Vec<(String, Option<String>)>,
    
    pub vulkan: Option<String>,
    pub tess_langs: Vec<String>,
    pub bundled_langs: Vec<String>,
    
    pub qari: Result<(), String>,
}

pub const FONT_FILES: &[&str] = &[
    "fonts/LiberationSans-Regular.ttf",
    "fonts/LiberationSans-Bold.ttf",
    "fonts/NotoNaskhArabic-Regular.ttf",
    "fonts/NotoNaskhArabic-Bold.ttf",
    "fonts/NotoSansCJK-Regular.otf",
];

const SCRIPT_FONTS: &[(&str, &str)] = &[("Chinese, Japanese or Korean", "fonts/NotoSansCJK-Regular.otf")];
pub const TOOLS: &[&str] = &["tesseract", "ffmpeg"];
fn lib_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("LD_LIBRARY_PATH") {
        for d in p.split(':').filter(|d| !d.is_empty()) {
            v.push(PathBuf::from(d));
        }
    }
    for d in [
        "/lib",
        "/lib64",
        "/usr/lib",
        "/usr/lib64",
        "/usr/local/lib",
        "/lib/x86_64-linux-gnu",
        "/usr/lib/x86_64-linux-gnu",
        "/lib/aarch64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
    ] {
        v.push(PathBuf::from(d));
    }
    v
}

pub fn find_lib(soname: &str) -> Option<String> {
    lib_dirs()
        .into_iter()
        .map(|d| d.join(soname))
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().to_string())
}

fn read_trim(p: &str) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn os_name() -> String {
    if let Ok(s) = std::fs::read_to_string("/etc/os-release") {
        for line in s.lines() {
            if let Some(v) = line.strip_prefix("PRETTY_NAME=") {
                return v.trim_matches('"').to_string();
            }
        }
    }
    std::env::consts::OS.to_string()
}

fn session_type(wayland_display: &Option<String>, display: &Option<String>) -> String {
    let xdg = std::env::var("XDG_SESSION_TYPE").unwrap_or_default().to_lowercase();
    if xdg == "wayland" || xdg == "x11" {
        return xdg;
    }
    if wayland_display.is_some() {
        "wayland".into()
    } else if display.is_some() {
        "x11".into()
    } else {
        "none".into()
    }
}

fn scale_hint() -> String {
    let mut hints: Vec<String> = Vec::new();
    for var in ["GDK_SCALE", "QT_SCALE_FACTOR", "GDK_DPI_SCALE"] {
        if let Ok(v) = std::env::var(var) {
            hints.push(format!("{var}={v}"));
        }
    }
    let hint = if hints.is_empty() { "no scale variable set".to_string() } else { hints.join(", ") };
    format!("not known without a window (the window reads it from the session when it opens; {hint})")
}

fn probe_gpu() -> Gpu {
    match std::panic::catch_unwind(crate::vk::probe) {
        Ok(Ok(a)) => Gpu::Found {
            name: a.name,
            backend: "Vulkan".to_string(),
            kind: a.device_type.to_string(),
            driver: format!("{} {} (API {})", a.driver_name, a.driver_info, a.api_version)
                .trim()
                .to_string(),
        },
        Ok(Err(e)) if e.contains("cannot load libvulkan") => {
            crate::trace::log("doctor", &format!("no Vulkan loader: {e}"));
            Gpu::None(format!(
                "no Vulkan on this machine ({e}); a default run uses our CPU presenter"
            ))
        }
        Ok(Err(e)) => {
            crate::trace::log("doctor", &format!("Vulkan could not start: {e}"));
            Gpu::None(format!("Vulkan is present but no device could be started: {e}"))
        }
        Err(_) => {
            crate::trace::log("doctor", "the GPU probe panicked");
            Gpu::None("the GPU probe panicked".into())
        }
    }
}

pub fn gather(with_gpu: bool) -> Env {
    let wayland_display = std::env::var("WAYLAND_DISPLAY").ok().filter(|s| !s.is_empty());
    let display = std::env::var("DISPLAY").ok().filter(|s| !s.is_empty());
    let wayland_socket = match (&wayland_display, std::env::var("XDG_RUNTIME_DIR")) {
        (Some(w), Ok(dir)) => {
            let p = Path::new(w);
            if p.is_absolute() { p.exists() } else { Path::new(&dir).join(w).exists() }
        }
        _ => false,
    };
    let x11_socket = display
        .as_ref()
        .and_then(|d| d.split(':').nth(1).map(|n| n.split('.').next().unwrap_or("0").to_string()))
        .map(|n| Path::new("/tmp/.X11-unix").join(format!("X{n}")).exists())
        .unwrap_or(false);
    let session = session_type(&wayland_display, &display);
    let fonts = FONT_FILES
        .iter()
        .map(|f| (f.to_string(), crate::util::asset(f)))
        .collect();
    let tools = TOOLS.iter().map(|t| (t.to_string(), crate::util::which(t))).collect();
    let vulkan = find_lib("libvulkan.so.1");
    let tools_have_tess = crate::util::which("tesseract").is_some();
    Env {
        os: os_name(),
        arch: std::env::consts::ARCH.to_string(),
        kernel: read_trim("/proc/sys/kernel/osrelease").unwrap_or_else(|| "unknown".into()),
        session,
        wayland_display,
        display,
        wayland_socket,
        x11_socket,
        scale: scale_hint(),
        trace_log: crate::trace::path().display().to_string(),
        gpu: if with_gpu { probe_gpu() } else { Gpu::Skipped },
        fonts,
        
        bundled_fonts: Vec::new(),
        tools,
        vulkan,
        tess_langs: if tools_have_tess { crate::ocr::system_langs() } else { Vec::new() },
        bundled_langs: crate::ocr::bundled_langs(),
        qari: crate::qari::status().map(|_| ()).map_err(|u| u.text()),
    }
}

/// The two faces the PDF writer needs, resolved the way the writer resolves them.
fn resolved_pdf_faces() -> Vec<(crate::font_source::Slot, Option<crate::font_source::Found>)> {
    [crate::font_source::Slot::Latin, crate::font_source::Slot::Arabic]
        .into_iter()
        .map(|slot| (slot, crate::font_source::find_styled(slot, false).ok()))
        .collect()
}

/// The PDF output line, built from the faces each slot resolved to.
///
/// The list is a parameter rather than a search inside this function so that the
/// line can be asked what it says when a slot resolves to nothing. With the faces
/// compiled in, no machine this binary runs on reaches that state any more, and a
/// verdict that cannot say UNAVAILABLE is a verdict that cannot report a build
/// with the faces stripped. `verdicts` passes what the writer's own search found.
pub fn pdf_output_line(
    faces: &[(crate::font_source::Slot, Option<crate::font_source::Found>)],
) -> Line {
    let mut pdf_faces: Vec<String> = Vec::new();
    let mut pdf_missing: Vec<&str> = Vec::new();
    for (slot, found) in faces {
        match found {
            Some(f) => {
                let mut line = format!("{} {} ({})", slot.label(), f.place(), f.path.display());
                if matches!(crate::font_source::find_styled(*slot, true), Ok(b) if b.bold_missing) {
                    line.push_str(", and bold is drawn with the regular face");
                }
                pdf_faces.push(line);
            }
            None => pdf_missing.push(slot.label()),
        }
    }
    if pdf_missing.is_empty() {
        good("pdf_output", pdf_faces.join("; "))
    } else {
        let named: Vec<String> = pdf_missing.iter().map(|l| format!("no {l} face")).collect();
        bad(
            "pdf_output",
            Verdict::Unavailable,
            format!("{} on this machine or beside the program", named.join(" and ")),
            &pdf_missing.join(" and "),
        )
    }
}

fn tool_found(env: &Env, name: &str) -> bool {
    env.tools.iter().any(|(n, p)| n == name && p.is_some())
}

fn spec(id: &str) -> &'static FeatureSpec {
    FEATURES.iter().find(|f| f.id == id).expect("known feature id")
}

pub struct Line {
    pub spec: &'static FeatureSpec,
    pub verdict: Verdict,
    pub detail: String,
    pub en: Option<String>,
    pub ar: Option<String>,
}

fn fill(template: &str, x: &str) -> String {
    template.replace("{x}", x)
}

fn bad(id: &str, verdict: Verdict, detail: String, name: &str) -> Line {
    let s = spec(id);
    Line { spec: s, verdict, detail, en: Some(fill(s.en, name)), ar: Some(fill(s.ar, name)) }
}

fn good(id: &str, detail: String) -> Line {
    Line { spec: spec(id), verdict: Verdict::Ok, detail, en: None, ar: None }
}

fn degraded(id: &str, detail: String) -> Line {
    Line { spec: spec(id), verdict: Verdict::Degraded, detail, en: None, ar: None }
}

pub fn verdicts(env: &Env) -> Vec<Line> {
    let mut out = Vec::new();

    let mut causes: Vec<(&str, &str)> = Vec::new();
    let mut slower: Vec<(&str, &str)> = Vec::new();
    if env.session != "wayland" && env.session != "x11" {
        causes.push(("no Wayland or X11 session was found (neither WAYLAND_DISPLAY nor DISPLAY is set)", "لم يُعثر على جلسة Wayland أو X11 (لا WAYLAND_DISPLAY ولا DISPLAY معرَّف)"));
    }
    if env.vulkan.is_none() {
        slower.push(("no Vulkan driver was found, so the window draws on our CPU presenter: slower, same output", "لم يُعثر على مشغّل Vulkan، لذا ترسم النافذة على عارض المعالج: أبطأ، والناتج نفسه"));
    } else if let Gpu::None(_) = &env.gpu {
        
        slower.push(("no Vulkan adapter was found, so the window draws on our CPU presenter: slower, same output", "لم يُعثر على محوّل Vulkan، لذا ترسم النافذة على عارض المعالج: أبطأ، والناتج نفسه"));
    }
    if !causes.is_empty() {
        let en: Vec<&str> = causes.iter().map(|c| c.0).collect();
        let ar: Vec<&str> = causes.iter().map(|c| c.1).collect();
        let (en, ar) = (en.join("; "), ar.join("؛ "));
        let sp = spec("window");
        out.push(Line { spec: sp, verdict: Verdict::Unavailable, detail: en.clone(), en: Some(fill(sp.en, &en)), ar: Some(fill(sp.ar, &ar)) });
    } else if !slower.is_empty() {
        let en: Vec<&str> = slower.iter().map(|c| c.0).collect();
        out.push(degraded("window", en.join("; ")));
    } else {
        let d = match &env.gpu {
            Gpu::Found { name, backend, kind, .. } => {
                let soft = if kind == "Cpu" { "; software rendering, slower, same output" } else { "" };
                format!("{} session, {backend} on {name}{soft}", env.session)
            }
            _ => format!("{} session; GPU not probed", env.session),
        };
        out.push(good("window", d));
    }

    // The verdict asks the question the writer asks, by running the writer's own
    // search: each face is resolved the way src/font_source.rs resolves it, so the
    // answer names the file that will be used and where it came from. Asking only
    // about the bundled copy made this line say UNAVAILABLE on a machine that had
    // just written a PDF from the system's fonts.
    out.push(pdf_output_line(&resolved_pdf_faces()));

    out.push(good("pdf_text", "this program's reader is the only one; no second reader".into()));

    let missing_scripts: Vec<&str> = SCRIPT_FONTS
        .iter()
        .filter(|(_, f)| !env.fonts.iter().any(|(n, p)| n.as_str() == *f && p.is_some()))
        .map(|(script, _)| *script)
        .collect();
    if missing_scripts.is_empty() {
        out.push(good("scripts_no_font", "every script font found".into()));
    } else {
        let sp = spec("scripts_no_font");
        out.push(Line {
            spec: sp,
            verdict: Verdict::Degraded,
            detail: format!(
                "{}: no font file in the tree or beside the program; the window names the script, and a conversion that needs it is refused",
                missing_scripts.join(", ")
            ),
            en: Some(fill(sp.en, &missing_scripts.join(" and "))),
            ar: Some(fill(sp.ar, &missing_scripts.join(" و"))),
        });
    }

    if !tool_found(env, "tesseract") {
        out.push(bad("ocr_tesseract", Verdict::Unavailable, "tesseract is not on PATH".into(), "tesseract"));
    } else {
        let mut langs: Vec<String> = env.tess_langs.clone();
        langs.extend(env.bundled_langs.iter().cloned());
        langs.sort();
        langs.dedup();
        out.push(good("ocr_tesseract", format!("tesseract found; models: {}", if langs.is_empty() { "none".into() } else { langs.join(", ") })));
    }

    match &env.qari {
        Ok(()) => out.push(good("ocr_qari", "CPU and model files found".into())),
        Err(e) => out.push(bad("ocr_qari", Verdict::Unavailable, e.clone(), "Qari")),
    }

    if tool_found(env, "ffmpeg") {
        out.push(good("video_audio", "ffmpeg found".into()));
    } else {
        out.push(bad("video_audio", Verdict::Unavailable, "ffmpeg not on PATH".into(), "ffmpeg"));
    }

    out.push(good("builtin", "no external program involved".into()));
    out
}

fn yes(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

pub fn render(env: &Env) -> String {
    let mut s = String::new();
    s.push_str("sigha doctor\n");
    s.push_str(&format!("version: {}\n", crate::VERSION));
    s.push_str(&format!("commit: {}\n\n", crate::build_stamp()));

    s.push_str("[system]\n");
    s.push_str(&format!("os: {}\n", env.os));
    s.push_str(&format!("kernel: {}\n", env.kernel));
    s.push_str(&format!("arch: {}\n", env.arch));
    s.push_str(&format!("session: {}\n", env.session));
    s.push_str(&format!(
        "WAYLAND_DISPLAY: {} (socket present: {})\n",
        env.wayland_display.as_deref().unwrap_or("unset"),
        yes(env.wayland_socket)
    ));
    s.push_str(&format!(
        "DISPLAY: {} (socket present: {})\n",
        env.display.as_deref().unwrap_or("unset"),
        yes(env.x11_socket)
    ));
    s.push_str(&format!("scale factor: {}\n", env.scale));
    s.push_str(&format!("trace log: {}\n\n", env.trace_log));

    s.push_str("[graphics]\n");
    match &env.gpu {
        Gpu::Skipped => s.push_str("GPU adapter: not probed\ngraphics backend: not probed\n"),
        Gpu::Found { name, backend, kind, driver } => {
            s.push_str(&format!("GPU adapter: {name} ({kind})\n"));
            s.push_str(&format!("graphics backend: {backend}\n"));
            s.push_str(&format!("driver: {}\n", if driver.is_empty() { "unknown" } else { driver }));
        }
        Gpu::None(why) => {
            s.push_str("GPU adapter: none\n");
            s.push_str("graphics backend: none\n");
            
            s.push_str(&format!("cause: {why}\n"));
        }
    }
    s.push('\n');

    s.push_str("[fonts]\n");
    for f in &env.bundled_fonts {
        s.push_str(&format!("{f}: compiled into the program\n"));
    }
    // Each face, resolved the way the writer resolves it, so this section and the
    // feature line below cannot disagree about whether a font is there.
    for (slot, bold) in [
        (crate::font_source::Slot::Latin, false),
        (crate::font_source::Slot::Latin, true),
        (crate::font_source::Slot::Arabic, false),
        (crate::font_source::Slot::Arabic, true),
        (crate::font_source::Slot::Mono, false),
    ] {
        let name = format!("{}{}", slot.label(), if bold { " bold" } else { "" });
        match crate::font_source::find_styled(slot, bold) {
            Ok(f) => {
                let place = if f.from_system { "from the system" } else { "from the tree" };
                let stands = if f.bold_missing { ", the regular face stands in" } else { "" };
                s.push_str(&format!("{name}: {place} ({}){stands}\n", f.path.display()));
            }
            Err(_) => s.push_str(&format!("{name}: none on this machine and none beside the program\n")),
        }
    }
    s.push('\n');

    s.push_str("[external tools]\n");
    for (name, found) in &env.tools {
        match found {
            Some(p) => s.push_str(&format!("{name}: found at {p}\n")),
            None => s.push_str(&format!("{name}: MISSING\n")),
        }
    }
    match &env.vulkan {
        Some(p) => s.push_str(&format!("Vulkan driver: found at {p}\n")),
        None => s.push_str("Vulkan driver: MISSING\n"),
    }
    s.push('\n');

    s.push_str("[features]\n");
    let lines = verdicts(env);
    for l in &lines {
        s.push_str(&format!("{}: {} ({})\n", l.spec.title, l.verdict.word(), l.detail));
        if let (Some(en), Some(ar)) = (&l.en, &l.ar) {
            s.push_str(&format!("  en: {en}\n"));
            s.push_str(&format!("  ar: {ar}\n"));
        }
    }
    s.push('\n');
    let count = |v: Verdict| lines.iter().filter(|l| l.verdict == v).count();
    let worst = if count(Verdict::Unavailable) > 0 {
        "some features are unavailable on this machine"
    } else if count(Verdict::Silent) > 0 && count(Verdict::Degraded) > 0 {
        "all features work, some with a reduction, and some differences are silent"
    } else if count(Verdict::Silent) > 0 {
        "all features work; some differences are silent"
    } else if count(Verdict::Degraded) > 0 {
        "all features work, some with a reduction"
    } else {
        "all features available"
    };
    s.push_str(&format!("summary: {worst}\n"));
    s
}

pub fn run() -> i32 {
    print!("{}", render(&gather(true)));
    0
}
