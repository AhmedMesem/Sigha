use crate::pdf_text::{mul, tokenize, Tok};
use sigha_formats::pdf::{Dict, Obj, Page, Pdf};

pub(crate) type Oid = (u32, u16);

const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub(crate) fn inherited(pdf: &Pdf, page: &Dict, key: &str) -> Option<Obj> {
    let mut d = page.clone();
    for _ in 0..32 {
        if let Some(v) = d.get(key) {
            return pdf.resolve(v).ok();
        }
        let parent = d.get("Parent")?.clone();
        d = pdf.resolve(&parent).ok()?.as_dict()?.clone();
    }
    None
}

pub(crate) fn placements(pdf: &Pdf, page: &Page) -> Vec<(Oid, [f32; 6])> {
    let mut out = Vec::new();
    walk(pdf, &page.contents, Some(&page.resources), IDENTITY, 0, &mut out);
    out
}

pub(crate) fn annotation_placements(pdf: &Pdf, page: &Page) -> Vec<(Oid, [f32; 6])> {
    let mut out: Vec<(Oid, [f32; 6])> = Vec::new();
    let annots = match inherited(pdf, &page.dict, "Annots") {
        Some(Obj::Array(a)) => a,
        _ => return out,
    };
    let page_res = page.resources.clone();
    let mut seen: Vec<Oid> = Vec::new();
    for a in annots.iter() {
        let annot = match a {
            Obj::Ref(n, g) => pdf.object(*n, *g).ok().flatten().and_then(|o| o.as_dict().cloned()),
            Obj::Dict(d) => Some(d.clone()),
            _ => { sigha_base::law!(catchall); None },
        };
        let Some(annot) = annot else { continue };
        
        let rect = match annot.get("Rect").map(|o| deref(pdf, o)) {
            Some(Obj::Array(a)) if a.len() == 4 => {
                let mut r = [0.0f32; 4];
                let mut ok = true;
                for (k, v) in a.iter().enumerate() {
                    match deref(pdf, v) {
                        Obj::Int(i) => r[k] = i as f32,
                        Obj::Real(f) => r[k] = f as f32,
                        _ => ok = false,
                    }
                }
                if ok { Some(r) } else { None }
            }
            _ => { sigha_base::law!(catchall); None },
        };
        let Some(r) = rect else { continue };
        
        let ap = match annot.get("AP").map(|o| deref(pdf, o)) {
            Some(Obj::Dict(d)) => Some(d),
            _ => { sigha_base::law!(catchall); None },
        };
        let Some(ap) = ap else { continue };
        
        let mut forms: Vec<Oid> = Vec::new();
        if let Some(Obj::Ref(n, g)) = ap.get("N") { match pdf.object(*n, *g).ok().flatten() {
            Some(Obj::Stream(_)) => forms.push((*n, *g)),
            Some(Obj::Dict(d)) => {
                for (_, v) in d.entries() {
                    if let Obj::Ref(nn, gg) = v {
                        forms.push((*nn, *gg));
                    }
                }
            }
            _ => {}
        } }
        for id in forms {
            
            if seen.contains(&id) {
                continue;
            }
            seen.push(id);
            let Some(Obj::Stream(stream)) = pdf.object(id.0, id.1).ok().flatten() else { continue };
            if stream.dict.name("Subtype") != Some("Form") {
                continue;
            }
            let m = floats::<6>(&stream.dict, "Matrix").unwrap_or(IDENTITY);
            let bbox = floats::<4>(&stream.dict, "BBox").unwrap_or([0.0, 0.0, 1.0, 1.0]);
            
            let (mut bx0, mut by0) = (f32::INFINITY, f32::INFINITY);
            let (mut bx1, mut by1) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
            for (cx, cy) in [(bbox[0], bbox[1]), (bbox[2], bbox[1]), (bbox[0], bbox[3]), (bbox[2], bbox[3])] {
                let px = m[0] * cx + m[2] * cy + m[4];
                let py = m[1] * cx + m[3] * cy + m[5];
                bx0 = bx0.min(px);
                by0 = by0.min(py);
                bx1 = bx1.max(px);
                by1 = by1.max(py);
            }
            let (rw, rh) = ((r[2] - r[0]).abs(), (r[3] - r[1]).abs());
            let bw = bx1 - bx0;
            let bh = by1 - by0;
            if bw.abs() < 1e-6 || bh.abs() < 1e-6 {
                continue;
            }
            let (sx, sy) = (rw / bw, rh / bh);
            let rx = r[0].min(r[2]);
            let ry = r[1].min(r[3]);
            let fit = [sx, 0.0, 0.0, sy, rx - bx0 * sx, ry - by0 * sy];
            let ctm = mul(&fit, m);
            let data = pdf.decode_stream(&stream).unwrap_or_default();
            let own = stream.dict.get("Resources").and_then(|o| deref_dict(pdf, o));
            let mut merged = page_res.clone();
            if let Some(own) = own {
                for (k, v) in own.entries() {
                    merged.set(k, v.clone());
                }
            }
            walk(pdf, &data, Some(&merged), ctm, 1, &mut out);
        }
    }
    
    let mut unique: Vec<(Oid, [f32; 6])> = Vec::new();
    for (id, m) in out {
        if !unique.iter().any(|(u, _)| *u == id) {
            unique.push((id, m));
        }
    }
    unique
}

fn walk(
    pdf: &Pdf,
    content: &[u8],
    res: Option<&Dict>,
    base: [f32; 6],
    depth: u32,
    out: &mut Vec<(Oid, [f32; 6])>,
) {
    let mut ctm = base;
    let mut stack_q: Vec<[f32; 6]> = Vec::new();
    let mut operands: Vec<Tok> = Vec::new();
    for tok in tokenize(content) {
        let op = match tok {
            Tok::Op(op) => op,
            other => {
                operands.push(other);
                continue;
            }
        };
        match op.as_str() {
            "q" => stack_q.push(ctm),
            "Q" => {
                if let Some(c) = stack_q.pop() {
                    ctm = c;
                }
            }
            "cm" if operands.len() >= 6 => {
                let n = operands.len();
                let mut m = [0.0f32; 6];
                let mut ok = true;
                for k in 0..6 {
                    match operands[n - 6 + k] {
                        Tok::Num(v) => m[k] = v,
                        _ => ok = false,
                    }
                }
                if ok {
                    ctm = mul(&m, ctm);
                }
            }
            "Do" => {
                if let (Some(Tok::Name(nm)), Some(res)) = (operands.last(), res) {
                    let xobjs = res.get("XObject").and_then(|o| deref_dict(pdf, o));
                    let id = xobjs.as_ref().and_then(|d| d.get(nm.as_str())).and_then(|o| match o {
                        Obj::Ref(n, g) => Some((*n, *g)),
                        _ => { sigha_base::law!(catchall); None },
                    });
                    if let Some(id) = id
                        && let Some(Obj::Stream(stream)) = pdf.object(id.0, id.1).ok().flatten() {
                            match stream.dict.name("Subtype") {
                                Some("Image") => out.push((id, ctm)),
                                Some("Form") if depth < 8 => {
                                    let data = pdf.decode_stream(&stream).unwrap_or_default();
                                    let m = floats::<6>(&stream.dict, "Matrix").unwrap_or(IDENTITY);
                                    let own = stream.dict.get("Resources").and_then(|o| deref_dict(pdf, o));
                                    let mut merged = res.clone();
                                    if let Some(own) = own {
                                        for (k, v) in own.entries() {
                                            merged.set(k, v.clone());
                                        }
                                    }
                                    walk(pdf, &data, Some(&merged), mul(&m, ctm), depth + 1, out);
                                }
                                _ => {}
                            }
                        }
                }
            }
            _ => {}
        }
        operands.clear();
    }
}

pub(crate) fn deref(pdf: &Pdf, o: &Obj) -> Obj {
    pdf.resolve(o).unwrap_or(Obj::Null)
}

pub(crate) fn float_of(o: &Obj) -> Option<f32> {
    match o {
        Obj::Int(i) => Some(*i as f32),
        Obj::Real(f) => Some(*f as f32),
        _ => { sigha_base::law!(catchall); None },
    }
}

pub(crate) fn int_of(o: &Obj) -> Option<i64> {
    match o {
        Obj::Int(i) => Some(*i),
        _ => { sigha_base::law!(catchall); None },
    }
}

fn deref_dict(pdf: &Pdf, o: &Obj) -> Option<Dict> {
    match deref(pdf, o) {
        Obj::Dict(d) => Some(d),
        _ => { sigha_base::law!(catchall); None },
    }
}

fn floats<const N: usize>(dict: &Dict, key: &str) -> Option<[f32; N]> {
    let Obj::Array(a) = dict.get(key)? else { return None };
    if a.len() != N {
        return None;
    }
    let mut out = [0.0f32; N];
    for (k, v) in a.iter().enumerate() {
        out[k] = match v {
            Obj::Int(i) => *i as f32,
            Obj::Real(f) => *f as f32,
            _ => return None,
        };
    }
    Some(out)
}
