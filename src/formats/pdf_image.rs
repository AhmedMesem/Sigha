









use crate::formats::Error;
use crate::formats::crc::crc32;
use crate::formats::deflate;
use crate::formats::images::{ImageBudget, ImageLimits};
use crate::formats::pdf::{Dict, Obj, Pdf, Stream};
use crate::base::model::ImageData;


#[derive(Debug)]
pub struct Found {
    
    pub page: usize,
    pub data: ImageData,
}


#[derive(Debug)]
pub struct Skipped {
    pub page: usize,
    pub reason: String,
}





pub fn extract(bytes: &[u8], limits: ImageLimits) -> Result<(Vec<Found>, Vec<Skipped>), Error> {
    let pdf = Pdf::open(bytes)?;
    let mut budget = ImageBudget::new(limits);
    let mut found: Vec<Found> = Vec::new();
    let mut skipped: Vec<Skipped> = Vec::new();
    for page in pdf.pages()? {
        let Some(Obj::Dict(xobjects)) = page.resources.get("XObject").map(|o| pdf.resolve(o).unwrap_or(Obj::Null)) else {
            continue;
        };
        for (_, value) in xobjects.entries() {
            let Ok(Obj::Stream(stream)) = pdf.resolve(value) else { continue };
            if stream.dict.name("Subtype") != Some("Image") {
                continue;
            }
            match picture(&pdf, &stream, &mut budget) {
                Ok(Some(data)) => found.push(Found { page: page.index, data }),
                Ok(None) => {}
                Err(e @ Error::ImageLimit { .. }) => return Err(e),
                Err(e) => skipped.push(Skipped { page: page.index, reason: e.to_string() }),
            }
        }
    }
    Ok((found, skipped))
}


fn picture(pdf: &Pdf<'_>, stream: &Stream, budget: &mut ImageBudget) -> Result<Option<ImageData>, Error> {
    let dict = &stream.dict;
    
    if dict.get("ImageMask").is_some_and(|o| matches!(pdf.resolve(o), Ok(Obj::Bool(true)))) {
        return Ok(None);
    }
    budget.admit(stream.raw.len() as u64)?;
    let filters = filters(pdf, dict);
    let last = filters.last().map(String::as_str).unwrap_or("");
    let bytes = pdf.decode_stream(stream)?;
    let data = match last {
        "DCTDecode" => {
            if !bytes.starts_with(&[0xFF, 0xD8]) {
                return Err(Error::Pdf("a DCT picture that does not start with a JPEG header".to_string()));
            }
            ImageData { media_type: "image/jpeg".to_string(), bytes, width_emu: None, height_emu: None }
        }
        "" | "FlateDecode" | "ASCIIHexDecode" | "RunLengthDecode" | "LZWDecode" => samples_to_png(pdf, dict, bytes)?,
        "JPXDecode" => {
            return Err(Error::Pdf("a JPEG 2000 picture is not carried yet".to_string()));
        }
        "CCITTFaxDecode" => {
            return Err(Error::Pdf("a fax-coded picture is not carried yet".to_string()));
        }
        "JBIG2Decode" => {
            return Err(Error::Pdf("a JBIG2 picture is not carried yet".to_string()));
        }
        other => {
            return Err(Error::Pdf(format!("a picture filtered with /{other}")));
        }
    };
    budget.charge(data.bytes.len() as u64)?;
    Ok(Some(data))
}


fn filters(pdf: &Pdf<'_>, dict: &Dict) -> Vec<String> {
    match dict.get("Filter").map(|o| pdf.resolve(o).unwrap_or(Obj::Null)) {
        Some(Obj::Name(name)) => vec![name],
        Some(Obj::Array(list)) => list
            .into_iter()
            .filter_map(|o| match pdf.resolve(&o) {
                Ok(Obj::Name(name)) => Some(name),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}


fn samples_to_png(pdf: &Pdf<'_>, dict: &Dict, samples: Vec<u8>) -> Result<ImageData, Error> {
    let width = dict.int("Width").unwrap_or(0);
    let height = dict.int("Height").unwrap_or(0);
    if width <= 0 || height <= 0 || width > 1 << 16 || height > 1 << 16 {
        return Err(Error::Pdf(format!("a picture sized {width} by {height}")));
    }
    let bits = dict.int("BitsPerComponent").unwrap_or(8);
    if bits != 8 {
        return Err(Error::Pdf(format!("a picture at {bits} bits per component")));
    }
    let (colour, channels, palette) = match colour_space(pdf, dict)? {
        Colour::Gray => (0u8, 1usize, None),
        Colour::Rgb => (2, 3, None),
        Colour::Indexed { lookup, base } => {
            let entries = lookup.len() / 3;
            let _ = base;
            (3, 1, Some(lookup.get(..entries * 3).unwrap_or(&lookup).to_vec()))
        }
    };
    let expected = width as usize * height as usize * channels;
    if samples.len() < expected {
        return Err(Error::Pdf(format!("a picture with {} bytes for {expected} of samples", samples.len())));
    }
    let bytes = png(width as u32, height as u32, colour, palette.as_deref(), samples.get(..expected).unwrap_or(&samples), channels);
    Ok(ImageData { media_type: "image/png".to_string(), bytes, width_emu: None, height_emu: None })
}

enum Colour {
    Gray,
    Rgb,
    Indexed { lookup: Vec<u8>, base: usize },
}

fn colour_space(pdf: &Pdf<'_>, dict: &Dict) -> Result<Colour, Error> {
    let Some(space) = dict.get("ColorSpace") else {
        return Err(Error::Pdf("a picture with no colour space".to_string()));
    };
    match pdf.resolve(space)? {
        Obj::Name(name) => match name.as_str() {
            "DeviceGray" | "CalGray" => Ok(Colour::Gray),
            "DeviceRGB" | "CalRGB" => Ok(Colour::Rgb),
            other => Err(Error::Pdf(format!("a picture in colour space /{other}"))),
        },
        Obj::Array(items) => {
            let first = match items.first().map(|o| pdf.resolve(o)) {
                Some(Ok(Obj::Name(name))) => name,
                _ => return Err(Error::Pdf("a picture with an unreadable colour space".to_string())),
            };
            match first.as_str() {
                "ICCBased" => {
                    
                    let components = items
                        .get(1)
                        .and_then(|o| pdf.resolve(o).ok())
                        .and_then(|o| match o {
                            Obj::Stream(s) => s.dict.int("N"),
                            _ => None,
                        })
                        .unwrap_or(0);
                    match components {
                        1 => Ok(Colour::Gray),
                        3 => Ok(Colour::Rgb),
                        other => Err(Error::Pdf(format!("an ICC picture with {other} components"))),
                    }
                }
                "Indexed" => {
                    let base = match items.get(1).map(|o| pdf.resolve(o)) {
                        Some(Ok(Obj::Name(name))) if name == "DeviceGray" => 1,
                        _ => 3,
                    };
                    let lookup = match items.get(3).map(|o| pdf.resolve(o)) {
                        Some(Ok(Obj::Str(bytes))) => bytes,
                        Some(Ok(Obj::Stream(s))) => pdf.decode_stream(&s)?,
                        _ => return Err(Error::Pdf("an indexed picture with no palette".to_string())),
                    };
                    Ok(Colour::Indexed { lookup, base })
                }
                other => Err(Error::Pdf(format!("a picture in colour space /{other}"))),
            }
        }
        _ => Err(Error::Pdf("a picture with an unreadable colour space".to_string())),
    }
}


fn png(width: u32, height: u32, colour: u8, palette: Option<&[u8]>, samples: &[u8], channels: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() / 2 + 128);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, colour, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    if let Some(palette) = palette {
        chunk(&mut out, b"PLTE", palette);
    }
    
    let stride = width as usize * channels;
    let mut raw = Vec::with_capacity(samples.len() + height as usize);
    for line in samples.chunks(stride.max(1)) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut zlib = Vec::with_capacity(raw.len() / 2 + 16);
    zlib.extend_from_slice(&[0x78, 0x9c]);
    zlib.extend_from_slice(&deflate::deflate(&raw));
    zlib.extend_from_slice(&crate::formats::pdf::adler32(&raw).to_be_bytes());
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    let mut data = Vec::with_capacity(4 + body.len());
    data.extend_from_slice(kind);
    data.extend_from_slice(body);
    out.extend_from_slice(&data);
    out.extend_from_slice(&crc32(&data).to_be_bytes());
}
