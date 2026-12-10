//! Times a page of Arabic lines and prints the mark-attachment counters.
//!
//! Run with `cargo run -p harness --features devtools --bin shape_page`.
//! Without the feature the counters are empty and only the timing prints.

use fileconv::wui::text::{Font, Fonts, TextEngine};
use std::time::Instant;

fn engine() -> TextEngine {
    let ar = include_bytes!("../../../../assets/fonts/NotoNaskhArabic-Regular.ttf");
    let la = include_bytes!("../../../../assets/fonts/LiberationSans-Regular.ttf");
    TextEngine::new(Fonts {
        mono: None,
        arabic: Font::from_bytes(ar.to_vec()).expect("arabic font"),
        latin: Font::from_bytes(la.to_vec()).expect("latin font"),
    })
}

fn main() {
    use fileconv::base::bidi::Dir;
    let base = "\u{062a}\u{0642}\u{0631}\u{064a}\u{0631}-\u{0627}\u{0644}\u{0633}\u{0646}\u{0629}-\u{0627}\u{0644}\u{0645}\u{0627}\u{0644}\u{064a}\u{0629}-\u{0627}\u{0644}\u{0637}\u{0648}\u{064a}\u{0644}\u{0629}";
    let line = format!("{base} {base}");

    let mut e = engine();
    // The page's own faces are parsed by `engine()`, so the counters start here:
    // every number below is the page and nothing else.
    let _ = fileconv::shaper_gpos::take_gpos_counts();

    let mut glyphs = 0usize;
    let t_all = Instant::now();
    for i in 0..251 {
        let s = format!("{line} {i}");
        glyphs += e.shape_run(&s, Dir::Rtl, 13.0, 1.0).glyphs.len();
    }
    let total = t_all.elapsed().as_secs_f64() * 1000.0;

    println!(
        "page: 251 lines, {glyphs} glyphs, {total:.1} ms, {:.2} ms mean, {:.1} us/glyph",
        total / 251.0,
        total * 1000.0 / glyphs as f64
    );
    for (name, n) in fileconv::shaper_gpos::take_gpos_counts() {
        println!("  {name}: {n}");
    }
}
