use sigha_formats::pdf::{Dict, Obj, Pdf, Stream};

pub(crate) use crate::pdf_page_images::Oid;

pub(crate) fn object(pdf: &Pdf, id: Oid) -> Option<Obj> {
    pdf.object(id.0, id.1).ok().flatten()
}

pub(crate) fn dict_at(pdf: &Pdf, id: Oid) -> Option<Dict> {
    match object(pdf, id)? {
        Obj::Dict(d) => Some(d),
        _ => { sigha_base::law!(catchall); None },
    }
}

pub(crate) fn stream_at(pdf: &Pdf, id: Oid) -> Option<Stream> {
    match object(pdf, id)? {
        Obj::Stream(s) => Some(s),
        _ => { sigha_base::law!(catchall); None },
    }
}

pub(crate) fn data_or_raw(pdf: &Pdf, s: &Stream) -> Vec<u8> {
    pdf.decode_stream(s).unwrap_or_else(|_| s.raw.clone())
}

pub(crate) fn oid(o: &Obj) -> Option<Oid> {
    match o {
        Obj::Ref(n, g) => Some((*n, *g)),
        _ => { sigha_base::law!(catchall); None },
    }
}

pub(crate) fn num(o: &Obj) -> Option<f32> {
    match o {
        Obj::Int(i) => Some(*i as f32),
        Obj::Real(r) => Some(*r as f32),
        _ => { sigha_base::law!(catchall); None },
    }
}

pub(crate) fn deref(pdf: &Pdf, o: &Obj) -> Obj {
    match o {
        Obj::Ref(..) => pdf.resolve(o).unwrap_or(Obj::Null),
        other => other.clone(),
    }
}

pub(crate) fn deref_dict(pdf: &Pdf, o: &Obj) -> Option<Dict> {
    match deref(pdf, o) {
        Obj::Dict(d) => Some(d),
        _ => { sigha_base::law!(catchall); None },
    }
}

pub(crate) fn name_str(o: &Obj) -> Option<&str> {
    match o {
        Obj::Name(n) => Some(n.as_str()),
        _ => { sigha_base::law!(catchall); None },
    }
}

pub(crate) fn int_or(o: &Obj, or: i64) -> i64 {
    match o {
        Obj::Int(i) => *i,
        _ => or,
    }
}

pub(crate) fn open_error(path: &str, err: sigha_formats::Error) -> String {
    const PREFIX: &str = "no page tree could be found: ";
    if let sigha_formats::Error::Pdf(message) = &err
        && let Some(why) = message.strip_prefix(PREFIX) {
            return format!("{path}: no pages could be read, the file is damaged: {why}");
        }
    format!("{path}: {err}")
}

pub(crate) fn unreachable_pages(pdf: &Pdf, pages: &[sigha_formats::pdf::Page]) -> Option<String> {
    if !pages.is_empty() || !pdf.rebuilt {
        return None;
    }
    let tree = pdf
        .catalog()
        .ok()
        .flatten()
        .and_then(|c| c.get("Pages").cloned())
        .and_then(|p| pdf.resolve(&p).ok())
        .and_then(|p| p.as_dict().cloned());
    if tree.is_some() {
        
        return None;
    }
    let why = pdf.warnings.first().map(String::as_str).unwrap_or("the page tree is missing");
    Some(format!("no pages could be read, the file is damaged: {why}"))
}
