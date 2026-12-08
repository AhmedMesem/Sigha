





use crate::base::std14_widths::{Face, FACES};





pub fn face_for(base_font: &str) -> Option<&'static Face> {
    let name = match base_font.split_once('+') {
        Some((p, rest)) if p.len() == 6 && p.chars().all(|c| c.is_ascii_uppercase()) => rest,
        _ => base_font,
    };
    let lower: String = name
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == ',' { '-' } else { c.to_ascii_lowercase() })
        .collect();
    let (family, style) = match lower.split_once('-') {
        Some((f, s)) => (f, s),
        None => (lower.as_str(), ""),
    };
    let bold = style.contains("bold");
    let italic = style.contains("italic") || style.contains("oblique");
    
    
    let pick = |names: [&'static str; 4]| -> &'static str {
        match (bold, italic) {
            (false, false) => names[0],
            (false, true) => names[1],
            (true, false) => names[2],
            (true, true) => names[3],
        }
    };
    let face = match family {
        "symbol" => "Symbol",
        "zapfdingbats" => "ZapfDingbats",
        "helvetica" | "arial" | "arialmt" => {
            pick(["Helvetica", "Helvetica-Oblique", "Helvetica-Bold", "Helvetica-BoldOblique"])
        }
        "times" | "timesnewroman" | "timesnewromanps" | "timesnewromanpsmt" => {
            pick(["Times-Roman", "Times-Italic", "Times-Bold", "Times-BoldItalic"])
        }
        "courier" | "couriernew" | "couriernewps" | "couriernewpsmt" => {
            pick(["Courier", "Courier-Oblique", "Courier-Bold", "Courier-BoldOblique"])
        }
        _ => return None,
    };
    
    let known = ["", "roman", "bold", "italic", "oblique", "bolditalic", "boldoblique", "mt", "boldmt", "italicmt", "bolditalicmt"];
    if !known.contains(&style) {
        return None;
    }
    FACES.iter().find(|f| f.name == face)
}

impl Face {
    
    
    pub fn width(&self, key: u32) -> Option<f32> {
        self.widths
            .binary_search_by_key(&key, |e| e.0)
            .ok()
            .and_then(|i| self.widths.get(i))
            .map(|e| e.1 as f32)
    }
}
