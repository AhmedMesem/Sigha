//! Open every file in a corpus directory, count what came through, write it back,
//! re-open it and diff the two models.
//!
//! usage: corpus_roundtrip CORPUS_DIR REPORT_MD

use fileconv::formats::{docx_model, images::ImageLimits, opc::Limits, rtf, xlsx};
use fileconv::{docx_write, rtf_write, xlsx_write};
use std::path::Path;

#[derive(Default, Debug, PartialEq, Eq)]
struct Counts {
    blocks: usize,
    headings: usize,
    paras: usize,
    lists: usize,
    code: usize,
    quotes: usize,
    tables: usize,
    cells: usize,
    inlines: usize,
    links: usize,
    bold: usize,
    italic: usize,
    chars: usize,
    images: usize,
    rules: usize,
}

fn count(doc: &fileconv::base::model::Doc) -> Counts {
    use fileconv::base::model::Block;
    let mut c = Counts::default();
    for b in &doc.blocks {
        c.blocks += 1;
        let inlines: &[fileconv::base::model::Inline] = match b {
            Block::Heading(_, i) => { c.headings += 1; i }
            Block::Para(i) => { c.paras += 1; i }
            Block::List { items, .. } => { c.lists += 1; for (_, i) in items { walk(i, &mut c); } &[] }
            Block::Code(s) => { c.code += 1; c.chars += s.chars().count(); &[] }
            Block::Quote(i) => { c.quotes += 1; i }
            Block::Rule => { c.rules += 1; &[] }
            Block::Image { .. } => { c.images += 1; &[] }
            Block::Table { header, rows, .. } => {
                c.tables += 1;
                if let Some(h) = header { c.cells += h.len(); }
                for r in rows { c.cells += r.len(); }
                &[]
            }
        };
        walk(inlines, &mut c);
    }
    c
}

fn walk(inlines: &[fileconv::base::model::Inline], c: &mut Counts) {
    for i in inlines {
        c.inlines += 1;
        c.chars += i.text.chars().count();
        if i.link.is_some() { c.links += 1; }
        if i.bold { c.bold += 1; }
        if i.italic { c.italic += 1; }
    }
}

fn diff(a: &Counts, b: &Counts) -> Vec<String> {
    let mut out = Vec::new();
    let pairs: [(&str, usize, usize); 15] = [
        ("blocks", a.blocks, b.blocks), ("headings", a.headings, b.headings),
        ("paras", a.paras, b.paras), ("lists", a.lists, b.lists),
        ("code", a.code, b.code), ("quotes", a.quotes, b.quotes),
        ("tables", a.tables, b.tables), ("cells", a.cells, b.cells),
        ("inlines", a.inlines, b.inlines), ("links", a.links, b.links),
        ("bold", a.bold, b.bold), ("italic", a.italic, b.italic),
        ("chars", a.chars, b.chars),
        ("images", a.images, b.images), ("rules", a.rules, b.rules),
    ];
    for (name, x, y) in pairs {
        if x != y { out.push(format!("{name} {x}->{y}")); }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let report = &args[2];
    // A directory of its own for every run: an output file left over from an earlier run is
    // what made one round of numbers a lie, and a reused path must fail loudly, not silently.
    let tmp = std::env::temp_dir().join(format!("corpus-roundtrip-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("the run's own output directory");
    let mut rows: Vec<String> = Vec::new();
    let mut clean = 0usize;
    let mut dirty = 0usize;
    let mut failed = 0usize;
    for kind in ["docx", "rtf", "xlsx"] {
        let dir = root.join(kind);
        let mut entries: Vec<_> = match std::fs::read_dir(&dir) {
            Ok(e) => e.filter_map(|x| x.ok()).map(|x| x.path()).collect(),
            Err(_) => continue,
        };
        entries.sort();
        for path in entries {
            let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let bytes = match std::fs::read(&path) { Ok(b) => b, Err(e) => {
                failed += 1; rows.push(format!("| `{name}` | {kind} | read error: {e} | |")); continue; } };
            let first = match kind {
                "docx" => docx_model::read(&bytes, Limits::DOCUMENT, ImageLimits::DEFAULT).map(|p| p.doc),
                "rtf" => rtf::read(&bytes, ImageLimits::DEFAULT).map(|p| p.doc),
                _ => xlsx::read_doc(&bytes, Limits::DOCUMENT).map(|p| p.doc),
            };
            let first = match first { Ok(d) => d, Err(e) => {
                failed += 1; rows.push(format!("| `{name}` | {kind} | open failed: {e} | |")); continue; } };
            let c1 = count(&first);
            let written: Result<Vec<u8>, String> = match kind {
                "docx" => {
                    let out = tmp.join(format!("{name}.out.docx"));
                    assert!(
                        !out.exists(),
                        "the output path {} already exists: refusing to read back a file this run did not write",
                        out.display()
                    );
                    docx_write::write(&first, &out.to_string_lossy()).map(|()| std::fs::read(&out).unwrap_or_default())
                }
                "rtf" => Ok(rtf_write::to_rtf(&first)),
                _ => xlsx_write::write(&first),
            };
            let written = match written { Ok(b) => b, Err(e) => {
                failed += 1; rows.push(format!("| `{name}` | {kind} | write failed: {e} | |")); continue; } };
            let second = match kind {
                "docx" => docx_model::read(&written, Limits::DOCUMENT, ImageLimits::DEFAULT).map(|p| p.doc),
                "rtf" => rtf::read(&written, ImageLimits::DEFAULT).map(|p| p.doc),
                _ => xlsx::read_doc(&written, Limits::DOCUMENT).map(|p| p.doc),
            };
            let second = match second { Ok(d) => d, Err(e) => {
                failed += 1; rows.push(format!("| `{name}` | {kind} | re-open failed: {e} | |")); continue; } };
            let c2 = count(&second);
            let d = diff(&c1, &c2);
            if d.is_empty() { clean += 1; } else { dirty += 1; }
            rows.push(format!(
                "| `{name}` | {kind} | {} | {} |",
                if d.is_empty() { "clean".to_string() } else { format!("{} lost", d.len()) },
                d.join("; ")
            ));
        }
    }
    let mut md = String::from("# Corpus round-trip report\n\n| File | Kind | Round trip | What changed |\n|---|---|---|---|\n");
    for r in &rows { md.push_str(r); md.push('\n'); }
    md.push_str(&format!(
        "\nClean: {clean}  Changed: {dirty}  Failed: {failed}  Total: {}\n",
        clean + dirty + failed
    ));
    std::fs::write(report, &md).ok();
    print!("{md}");
}
