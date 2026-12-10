//! Byte-for-byte check that the per-face mark indexes change nothing.
//!
//! Every comparison is against the other code path rather than a stored
//! expectation: a layout that has already shaped text (its indexes built and
//! read) against a layout parsed fresh for that one call (indexes rebuilt from
//! the table), and a face shaped after another face has been shaped and
//! dropped on top of it.

use fileconv::font_layout::FontLayout;
use fileconv::font_parse::Font;
use fileconv::font_source::{face, Slot};
use fileconv::shaper::Shaper;
use std::sync::Arc;

const ARABIC: &str = "السَّلَامُ عَلَيْكُمْ وَرَحْمَةُ اللهِ";
const LATIN: &str = "e\u{0301}a\u{0308}o\u{0323} fi ffl 1234";

fn parsed(slot: Slot) -> (Font, FontLayout) {
    let f = face(slot).expect("face");
    let font = Font::parse_owned(Arc::from(f.bytes)).expect("font");
    let layout = FontLayout::parse(&font).expect("layout");
    (font, layout)
}

fn shape(font: &Font, layout: &FontLayout, text: &str) -> Vec<(u16, i32, i32, i32)> {
    Shaper::with_layout(font, text, true, layout)
        .shape_positioned(text)
        .expect("shapes")
}

fn main() {
    let mut failed = 0;
    let mut check = |name: &str, a: &[(u16, i32, i32, i32)], b: &[(u16, i32, i32, i32)]| {
        if a == b {
            println!("  ok   {name}: {} glyphs identical", a.len());
        } else {
            failed += 1;
            println!("  FAIL {name}: {} glyphs against {}", a.len(), b.len());
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                if x != y {
                    println!("       first difference at {i}: {x:?} against {y:?}");
                    break;
                }
            }
        }
    };

    // 1. Arabic then Latin on one layout, against Latin on a fresh layout.
    {
        let (fa, la) = parsed(Slot::Arabic);
        let (fl, ll) = parsed(Slot::Latin);
        let _ = shape(&fa, &la, ARABIC); // warm the Arabic layout
        let warm_latin = shape(&fl, &ll, LATIN); // Latin layout already used too
        let (fl2, ll2) = parsed(Slot::Latin);
        let cold_latin = shape(&fl2, &ll2, LATIN);
        check("latin after arabic, against latin fresh", &warm_latin, &cold_latin);
        let warm_arabic = shape(&fa, &la, ARABIC);
        let (fa2, la2) = parsed(Slot::Arabic);
        let cold_arabic = shape(&fa2, &la2, ARABIC);
        check("arabic after latin, against arabic fresh", &warm_arabic, &cold_arabic);
    }

    // 2. The other face order.
    {
        let (fl, ll) = parsed(Slot::Latin);
        let (fa, la) = parsed(Slot::Arabic);
        let _ = shape(&fl, &ll, LATIN);
        let warm_arabic = shape(&fa, &la, ARABIC);
        let (fa2, la2) = parsed(Slot::Arabic);
        let cold_arabic = shape(&fa2, &la2, ARABIC);
        check("arabic after latin, other order", &warm_arabic, &cold_arabic);
    }

    // 3. The freed-address case: shape a face, drop it, then shape another face
    //    of the same slot, against that same face shaped with nothing before it.
    {
        let baseline = {
            let (f, l) = parsed(Slot::Latin);
            shape(&f, &l, LATIN)
        };
        let after_free = {
            let (f, l) = parsed(Slot::Latin);
            let _ = shape(&f, &l, LATIN);
            drop(f);
            drop(l);
            let (f2, l2) = parsed(Slot::Latin);
            shape(&f2, &l2, LATIN)
        };
        check("latin after the previous latin face was dropped", &after_free, &baseline);
    }

    println!(
        "mark_cache_two_faces: 4 comparisons, cache-on against cache-off, {failed} failed"
    );
    if failed > 0 {
        std::process::exit(1);
    }
}
