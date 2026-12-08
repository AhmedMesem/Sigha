









#[derive(Default)]
pub struct MarkAnchors {
    
    
    subs: Vec<(
        std::collections::HashMap<u16, (u16, crate::font_layout::Anchor)>,
        std::collections::HashMap<(u16, u16), crate::font_layout::Anchor>,
    )>,
}

impl MarkAnchors {
    pub fn new(font: &crate::font_parse::Font) -> MarkAnchors {
        let Some(gpos) = font.table(b"GPOS") else { return MarkAnchors::default() };
        let Ok(layout) = crate::font_layout::Layout::parse(gpos) else {
            return MarkAnchors::default();
        };
        let mut decoded = Vec::new();
        for lookup in layout.lookups.iter().filter(|l| l.kind == 4) {
            for &off in &lookup.subtable_offsets {
                if let Ok(m) = crate::font_layout::mark_attach(gpos, off, 4) {
                    decoded.push(m);
                }
            }
        }
        MarkAnchors::from_subtables(&decoded)
    }

    pub fn from_subtables(subs: &[crate::font_layout::MarkAttach]) -> MarkAnchors {
        MarkAnchors {
            subs: subs
                .iter()
                .map(|m| {
                    (
                        m.marks.iter().map(|&(g, c, a)| (g, (c, a))).collect(),
                        m.attaches.iter().map(|&(g, _, c, a)| ((g, c), a)).collect(),
                    )
                })
                .collect(),
        }
    }

    
    pub fn mark_glyphs(&self) -> Vec<u16> {
        self.subs.iter().flat_map(|s| s.0.keys().copied()).collect()
    }

    
    
    pub fn anchor(&self, base: u16, mark: u16) -> Option<(i32, i32)> {
        for (marks, bases) in &self.subs {
            let Some(&(class, ma)) = marks.get(&mark) else { continue };
            let Some(ba) = bases.get(&(base, class)) else { continue };
            return Some((
                i32::from(ba.x) - i32::from(ma.x),
                i32::from(ba.y) - i32::from(ma.y),
            ));
        }
        None
    }
}
