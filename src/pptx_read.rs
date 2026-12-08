


use crate::model::*;
use crate::util::Res;
use crate::formats::xml;

fn slide_no(name: &str) -> u32 {
    name.rsplit('/')
        .next()
        .unwrap_or("")
        .trim_start_matches("slide")
        .trim_end_matches(".xml")
        .parse()
        .unwrap_or(0)
}







fn slide_order(zip: &mut crate::formats::compat::Zip, present: &[String]) -> Option<Vec<String>> {
    let pres = zip.read_part("pptx", "ppt/presentation.xml").ok()??;
    let rels = zip.read_part("pptx", "ppt/_rels/presentation.xml.rels").ok()??;
    let mut target_of: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    
    
    
    
    if let Ok(root) = xml::parse(rels.as_bytes()) {
        for el in root.elements() {
            if el.local() != "Relationship" {
                continue;
            }
            if let (Some(id), Some(t)) = (el.attr("Id"), el.attr("Target")) {
                
                let full = match t.strip_prefix('/') {
                    Some(abs) => abs.to_string(),
                    None => format!("ppt/{}", t.trim_start_matches("./")),
                };
                target_of.insert(id.to_string(), full);
            }
        }
    }
    let mut ordered = Vec::new();
    if let Ok(root) = xml::parse(pres.as_bytes()) {
        if let Some(list) = root.child("sldIdLst") {
            for el in list.elements() {
                if el.local() != "sldId" {
                    continue;
                }
                
                
                if let Some(t) = el.attr_prefixed("id").and_then(|r| target_of.get(r)) {
                    if present.contains(t) && !ordered.contains(t) {
                        ordered.push(t.clone());
                    }
                }
            }
        }
    }
    if ordered.is_empty() {
        None
    } else {
        Some(ordered)
    }
}

pub fn read(path: &str) -> Res<Doc> {
    read_noted(path).map(|(doc, _)| doc)
}




pub fn read_noted(path: &str) -> Res<(Doc, Vec<String>)> {
    let _prof = crate::prof::guard(crate::prof::PARSE);
    let mut zip = crate::formats::compat::Zip::open(path)?;
    let mut names: Vec<String> = zip
        .names()
        .into_iter()
        .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
        .collect();
    if names.is_empty() {
        return Err("pptx: no slides found (is this a .pptx file?)".to_string());
    }
    
    
    names.sort_by_key(|n| slide_no(n));
    let mut notes: Vec<String> = Vec::new();
    if let Some(shown) = slide_order(&mut zip, &names) {
        let left_out = names.len() - shown.len();
        if left_out > 0 {
            notes.push(format!(
                "{left_out} slide part{} in the file {} not in the deck's slide list and {} left out",
                if left_out == 1 { "" } else { "s" },
                if left_out == 1 { "is" } else { "are" },
                if left_out == 1 { "was" } else { "were" },
            ));
        }
        names = shown;
    }

    let mut doc = Doc::new();
    for (i, name) in names.iter().enumerate() {
        let xml = zip
            .read_part("pptx", name)?
            .ok_or_else(|| format!("pptx part {}: missing", name))?;
        let paras = slide_paragraphs(&xml);
        if paras.is_empty() {
            continue;
        }
        doc.push(Block::Heading(
            2,
            plain(&format!("Slide {}", i + 1)),
        ));
        for p in paras {
            doc.push(Block::Para(plain(&p)));
        }
    }
    if doc.blocks.is_empty() {
        return Err("pptx: the slides carry no text (pictures only?)".to_string());
    }
    Ok((doc, notes))
}





fn slide_paragraphs(xml: &str) -> Vec<String> {
    fn go(el: &xml::El, out: &mut Vec<String>) {
        if el.local() == "p" {
            let t = el.text().trim().to_string();
            if !t.is_empty() {
                out.push(t);
            }
            return;
        }
        for child in el.elements() {
            go(child, out);
        }
    }
    let mut out: Vec<String> = Vec::new();
    if let Ok(root) = xml::parse(xml.as_bytes()) {
        go(&root, &mut out);
    }
    out
}

