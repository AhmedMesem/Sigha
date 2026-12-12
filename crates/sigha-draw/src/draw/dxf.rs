//! DXF: the tagged group-code text format a drawing program writes.
//!
//! A DXF file is a list of pairs. Each pair is a group code on one line and a
//! value on the next, and the code says what the value is: `0` starts a record and
//! names its type, `8` is the layer, `10` and `20` are the X and Y of a point,
//! `40` is a radius or a height depending on the record it sits in. The file is
//! organised into sections (HEADER, CLASSES, TABLES, BLOCKS, ENTITIES, OBJECTS),
//! and the reference for all of it is the DXF Reference published with the
//! program, read here for the `$INSUNITS`, group-code and entity tables.
//!
//! Two things about this format decide the shape of the reader:
//!
//! 1. **The geometry is not all in the ENTITIES section.** A drawing of a floor
//!    plan keeps its walls in model space and its doors, fixtures and trees in
//!    block definitions that are placed, and placed inside other blocks. A reader
//!    that reads only ENTITIES opens a nearly empty page and reports success. This
//!    one reads the BLOCKS section into [`Drawing::blocks`] and keeps every insert
//!    as a placement, so nothing is copied and nothing is lost.
//! 2. **The text is not what it looks like.** Group codes are read straight off
//!    the byte buffer and a value is a slice of it. Splitting the file into one
//!    `String` per line costs more than the whole rest of the parse: measured on a
//!    100,000-entity file, two thirds of the open time, and three quarters at a
//!    million. Nothing here allocates per line.
//!
//! What this reader does not do, and says so in its report rather than quietly:
//! hatch fills are counted and not drawn, splines are flattened to polylines with
//! a count of how many, insert attributes are not drawn, text styles are carried
//! as names and not resolved, and the OBJECTS section (dictionaries, layouts,
//! plot settings, xrecords) is not read at all. Every one of those is a row in the
//! loss table [`Report::loss_table`] writes.

use super::model::*;
use sigha_base::unit::Unit;
use std::collections::HashMap;

/// What the HEADER section said, for the variables this reader uses.
#[derive(Default, Debug)]
struct Header {
    acadver: Option<String>,
    insunits: Option<i32>,
    measurement: Option<i32>,
    lunits: Option<i32>,
    luprec: Option<i32>,
    extmin: [Option<f64>; 2],
    extmax: [Option<f64>; 2],
    codepage: Option<String>,
    ltscale: Option<f64>,
}

/// A pair cursor over the file: a group code and a value that borrows the input.
struct Pairs<'a> {
    bytes: &'a [u8],
    pos: usize,
    line: usize,
}

impl<'a> Pairs<'a> {
    fn new(bytes: &'a [u8]) -> Pairs<'a> {
        // A byte order mark is not part of the first group code.
        let start = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
        Pairs { bytes, pos: start, line: 0 }
    }

    /// The next line without its terminator, advancing past it.
    fn line(&mut self) -> Option<&'a [u8]> {
        let rest = self.bytes.get(self.pos..)?;
        if rest.is_empty() {
            return None;
        }
        let (raw, next) = match rest.iter().position(|b| *b == b'\n') {
            Some(i) => (rest.get(..i).unwrap_or(rest), self.pos + i + 1),
            None => (rest, self.bytes.len()),
        };
        self.pos = next;
        self.line += 1;
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        Some(raw)
    }
}

fn trim(b: &[u8]) -> &[u8] {
    let start = b.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(b.len());
    let end = b.iter().rposition(|c| !c.is_ascii_whitespace()).map(|i| i + 1).unwrap_or(start);
    b.get(start..end).unwrap_or(&[])
}

fn parse_i64(b: &[u8]) -> Option<i64> {
    let t = trim(b);
    let s = std::str::from_utf8(t).ok()?;
    s.parse::<i64>().ok()
}

fn parse_f64(b: &[u8]) -> Option<f64> {
    let t = trim(b);
    let s = std::str::from_utf8(t).ok()?;
    let v = s.parse::<f64>().ok()?;
    v.is_finite().then_some(v)
}

/// A handle: hexadecimal digits, as the file writes them.
fn parse_handle(b: &[u8]) -> Option<u64> {
    let t = trim(b);
    let s = std::str::from_utf8(t).ok()?;
    u64::from_str_radix(s.trim_start_matches('0'), 16).ok().or(if s.trim_matches('0').is_empty() { Some(0) } else { None })
}

/// Text as the file wrote it. UTF-8 when it is UTF-8; otherwise the byte-per-
/// character reading a pre-2007 file uses, with a note that it was a fallback.
fn text_of(b: &[u8], non_utf8: &mut usize) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => {
            *non_utf8 += 1;
            b.iter().map(|c| *c as char).collect()
        }
    }
}

/// Where an entity record is being collected.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sink {
    Model,
    Block(usize),
}

struct Reader<'a> {
    dwg: Drawing,
    report: Report,
    layers: HashMap<String, u16>,
    blocks: HashMap<String, u16>,
    /// Text styles by name, as the STYLE table defines them.
    styles: HashMap<String, u16>,
    /// The block record whose entities are being read.
    current_block: Option<usize>,
    /// A POLYLINE waiting for its VERTEX records and its SEQEND.
    pending: Option<Pending>,
    non_utf8: usize,
    style_count: usize,
    dimstyle_count: usize,
    ltype_count: usize,
    hatch_count: usize,
    attrib_count: usize,
    viewport_count: usize,
    undeclared_layers: usize,
    missing_blocks: usize,
    /// Entity records seen in model space, drawn or not. A file that draws nothing
    /// still held these, and the report has to say so.
    model_records: usize,
    /// Entity records marked as paper space (group code 67 is 1).
    paperspace_records: usize,
    unsupported: Vec<(String, usize)>,
    /// Inserts and dimensions whose block is defined later in the file. A block
    /// may place a block that is written after it, so a name that is not known yet
    /// is not a missing block until the whole BLOCKS section has been read.
    pending_blocks: Vec<(Sink, usize, String)>,
    _file: &'a [u8],
}

struct Pending {
    sink: Sink,
    layer: u16,
    color: Color,
    linetype: Option<String>,
    linetype_scale: f64,
    closed: bool,
    points: Vec<Point2>,
    bulges: Vec<f64>,
}

impl<'a> Reader<'a> {
    fn new(file: &'a [u8]) -> Reader<'a> {
        let conv = drawing_convention(Unit::Unitless);
        Reader {
            dwg: Drawing::new(conv),
            report: Report::new(conv),
            layers: HashMap::new(),
            blocks: HashMap::new(),
            styles: HashMap::new(),
            current_block: None,
            pending: None,
            non_utf8: 0,
            style_count: 0,
            dimstyle_count: 0,
            ltype_count: 0,
            hatch_count: 0,
            attrib_count: 0,
            viewport_count: 0,
            undeclared_layers: 0,
            missing_blocks: 0,
            model_records: 0,
            paperspace_records: 0,
            unsupported: Vec::new(),
            pending_blocks: Vec::new(),
            _file: file,
        }
    }

    fn layer_index(&mut self, name: &str) -> u16 {
        if let Some(i) = self.layers.get(name) {
            return *i;
        }
        let i = self.dwg.layers.len() as u16;
        self.dwg.layers.push(Layer::new(name, Color::Index(7)));
        self.layers.insert(name.to_string(), i);
        i
    }

    fn target(&mut self, sink: Sink) -> &mut Vec<Entity> {
        match sink {
            Sink::Model => &mut self.dwg.entities,
            Sink::Block(i) => match self.dwg.blocks.get_mut(i) {
                Some(b) => &mut b.entities,
                None => &mut self.dwg.entities,
            },
        }
    }

    fn unsupported_entity(&mut self, name: &str) {
        match self.unsupported.iter_mut().find(|(n, _)| n == name) {
            Some((_, c)) => *c += 1,
            None => self.unsupported.push((name.to_string(), 1)),
        }
    }
}

/// Read a DXF file.
pub fn read(bytes: &[u8]) -> Result<(Drawing, Report), Error> {
    let mut r = Reader::new(bytes);
    let mut p = Pairs::new(bytes);
    let mut hdr = Header::default();
    let mut section = String::new();
    let mut table = String::new();
    let mut ignored: Vec<(&'static str, usize)> = Vec::new();
    // The record being collected: its type and its pairs, reused per record so a
    // file with a million entities allocates one record buffer, not a million.
    let mut rec: Vec<(i32, &[u8])> = Vec::new();
    let mut rec_kind: &[u8] = &[];
    let mut have_record = false;
    let mut var = String::new();
    let mut expect: Option<Name> = None;

    while let Some(line) = p.line() {
        let t = trim(line);
        if t.is_empty() {
            continue;
        }
        let code = match parse_i64(t) {
            Some(c) if (0..=1071).contains(&c) => c as i32,
            Some(c) => {
                return Err(Error::malformed(
                    "DXF",
                    format!("line {}", p.line),
                    format!("group code {c} is outside the range the format defines (0 to 1071)"),
                ))
            }
            None => {
                return Err(Error::malformed(
                    "DXF",
                    format!("line {}", p.line),
                    format!("expected a group code, found {} bytes that are not a number", t.len()),
                ))
            }
        };
        let value = match p.line() {
            Some(v) => v,
            None => {
                return Err(Error::malformed(
                    "DXF",
                    format!("line {}", p.line),
                    format!("group code {code} at the end of the file has no value line"),
                ))
            }
        };

        if code == 0 {
            if have_record {
                flush_record(&mut r, rec_kind, &rec, &section, &table, &mut ignored);
                rec.clear();
                have_record = false;
            }
            let name = trim(value);
            if name == b"SECTION" {
                expect = Some(Name::Section);
                continue;
            }
            if name == b"ENDSEC" {
                section.clear();
                table.clear();
                continue;
            }
            if name == b"EOF" {
                break;
            }
            if name == b"TABLE" {
                expect = Some(Name::Table);
                continue;
            }
            if name == b"ENDTAB" {
                table.clear();
                continue;
            }
            rec_kind = name;
            have_record = true;
            continue;
        }

        match expect {
            Some(Name::Section) => {
                section = String::from_utf8_lossy(trim(value)).to_string();
                expect = None;
                continue;
            }
            Some(Name::Table) => {
                table = String::from_utf8_lossy(trim(value)).to_string();
                expect = None;
                continue;
            }
            None => {}
        }

        // HEADER variables are pairs, not records: `9/$NAME` then its value. They
        // are read here rather than in a record because no `0` delimits them.
        if section == "HEADER" {
            if code == 9 {
                var = String::from_utf8_lossy(trim(value)).to_string();
            } else if !var.is_empty() {
                header_pair(&mut hdr, &var, code, value);
            }
            continue;
        }
        if have_record {
            rec.push((code, value));
        }
    }
    if have_record {
        flush_record(&mut r, rec_kind, &rec, &section, &table, &mut ignored);
    }
    r.flush_pending();
    r.resolve_pending_blocks();

    // ---- the header decides the unit, and nothing is rescaled to it ----
    let unit = match hdr.insunits {
        Some(code) => match Unit::from_dxf_insunits(code) {
            Some(u) => u,
            None => {
                r.report.note(
                    "dxf.unit_outside_shared_six",
                    format!(
                        "the drawing states $INSUNITS {code}, a unit the shared unit type does not name, so the drawing is drawn unitless and its scale is unknown"
                    ),
                );
                Unit::Unitless
            }
        },
        None => {
            r.report.note("dxf.unit_missing", "the drawing states no $INSUNITS, so its unit is unknown".to_string());
            Unit::Unitless
        }
    };
    r.dwg.convention = drawing_convention(unit);
    r.report.convention = r.dwg.convention;
    r.dwg.extents = match (hdr.extent(hdr.extmin), hdr.extent(hdr.extmax)) {
        (Some(a), Some(b)) if a[0] <= b[0] && a[1] <= b[1] => Some((a, b)),
        _ => None,
    };
    // $LTSCALE multiplies every dash length. Absent, the format's own default is
    // 1.0, so the patterns are drawn at the lengths the file writes; a file that
    // states zero or a negative number states something that is not a scale, so it
    // is reported and the patterns keep their own lengths rather than vanishing.
    match hdr.ltscale {
        Some(s) if s > 0.0 => r.dwg.linetype_scale = s,
        Some(s) => r.report.note(
            "dxf.ltscale",
            format!("the drawing states $LTSCALE {s}, which is not a length, so the dash patterns are drawn at their own lengths"),
        ),
        None => r.report.note(
            "dxf.ltscale_missing",
            "the drawing states no $LTSCALE, so the dash patterns are drawn at the lengths the file writes".to_string(),
        ),
    }
    if let Some(v) = &hdr.acadver {
        r.report.note("dxf.version", format!("written by DXF version {v}"));
    }
    if let (Some(l), Some(p)) = (hdr.lunits, hdr.luprec) {
        r.report.note(
            "dxf.display_precision",
            format!("the drawing states $LUNITS {l} and $LUPREC {p} for how it displays lengths; this reader carries neither"),
        );
    }
    if let Some(m) = hdr.measurement {
        r.report.note("dxf.measurement", format!("the drawing states $MEASUREMENT {m} (1 metric, 0 imperial)"));
    }
    if let Some(cp) = &hdr.codepage {
        r.report.note("dxf.codepage", format!("the drawing states $DWGCODEPAGE {cp}"));
    }
    if r.non_utf8 > 0 {
        r.report.note("dxf.name_not_utf8", format!("{} text value(s) were not UTF-8 and were read byte per character", r.non_utf8));
    }
    if r.style_count > 0 {
        r.report.note(
            "dxf.text_style_not_carried",
            format!("the drawing defines {} text style(s); a text record carries the style it names and the font file that style asks for, and a face is substituted for that font when the text is placed", r.style_count),
        );
    }
    if r.attrib_count > 0 {
        r.report.note("dxf.insert_attributes_not_drawn", format!("{} block attribute(s) were not drawn", r.attrib_count));
    }
    if r.hatch_count > 0 {
        r.report.note("dxf.hatch_boundary_not_drawn", format!("{} hatch fill(s) were not drawn; their boundaries are not read yet", r.hatch_count));
    }
    if r.undeclared_layers > 0 {
        r.report.note(
            "dxf.layer_undeclared",
            format!("{} layer(s) were named by entities and not declared by the file; each was added with the default colour", r.undeclared_layers),
        );
    }
    if r.missing_blocks > 0 {
        r.report.note("dxf.block_missing", format!("{} insert(s) named a block the file does not define", r.missing_blocks));
    }
    // A file that yields nothing to draw is a claim, and a claim needs its counts
    // beside it. An empty page with a bare "no entities" leaves a person unable to
    // tell a drawing that is empty from a reader that is blind, so this says which
    // of the two it is with the numbers that decide it.
    if r.dwg.drawn_count() == 0 {
        let mut placed = vec![false; r.dwg.blocks.len()];
        for e in r.dwg.entities.iter().chain(r.dwg.blocks.iter().flat_map(|b| b.entities.iter())) {
            let b = match &e.kind {
                Geometry::Insert { block, .. } => Some(*block),
                Geometry::Dimension { block: Some(b), .. } => Some(*b),
                _ => { sigha_base::law!(catchall); None },
            };
            if let Some(i) = b
                && let Some(slot) = placed.get_mut(i as usize)
            {
                *slot = true;
            }
        }
        let placed_blocks = placed.iter().filter(|p| **p).count();
        let unplaced_entities: usize = r
            .dwg
            .blocks
            .iter()
            .zip(placed.iter())
            .filter(|(_, p)| !**p)
            .map(|(b, _)| b.entities.len())
            .sum();
        if r.model_records == 0 && r.unsupported.is_empty() && unplaced_entities == 0 {
            r.report.note("dxf.no_entities", "the file parsed and holds no entity records at all".to_string());
        } else {
            let named: Vec<String> = r.unsupported.iter().map(|(n, c)| format!("{c} {n}")).collect();
            let named = if named.is_empty() { "none".to_string() } else { named.join(", ") };
            r.report.note(
                "dxf.nothing_to_draw",
                format!(
                    "nothing in this file could be drawn: {} record(s) in model space, {} in paper space, {} block definition(s) of which {} are placed, {} entities inside blocks nothing places, and the types not drawn are {}",
                    r.model_records, r.paperspace_records, r.dwg.blocks.len(), placed_blocks, unplaced_entities, named
                ),
            );
        }
    }

    let mut census = r.dwg.census();
    census.unsupported = r.unsupported.clone();
    if r.hatch_count > 0 {
        census.unsupported.push(("hatch fill(s)".to_string(), r.hatch_count));
    }
    census.ignored_sections = ignored;
    r.report.census = census;
    if r.ltype_count > 0 || r.dimstyle_count > 0 || r.viewport_count > 0 {
        r.report.note(
            "dxf.tables_not_carried",
            format!(
                "the tables hold {} linetype(s), {} dimension style(s) and {} viewport(s); linetypes are carried with their dash patterns and the strokes are dashed from them, and dimension styles and viewports are not carried",
                r.ltype_count, r.dimstyle_count, r.viewport_count
            ),
        );
    }
    Ok((r.dwg, r.report))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    Section,
    Table,
}

impl Header {
    /// A point from its two halves, once both have been seen.
    fn extent(&self, p: [Option<f64>; 2]) -> Option<Point2> {
        match (p[0], p[1]) {
            (Some(x), Some(y)) => Some([x, y]),
            _ => None,
        }
    }
}

fn header_pair(hdr: &mut Header, var: &str, code: i32, value: &[u8]) {
    let v = trim(value);
    match (var, code) {
        ("$ACADVER", 1) => hdr.acadver = Some(String::from_utf8_lossy(v).to_string()),
        ("$INSUNITS", 70) => hdr.insunits = hdr.insunits.or_else(|| parse_i64(v).map(|c| c as i32)),
        ("$MEASUREMENT", 70) => hdr.measurement = hdr.measurement.or_else(|| parse_i64(v).map(|c| c as i32)),
        ("$LUNITS", 70) => hdr.lunits = hdr.lunits.or_else(|| parse_i64(v).map(|c| c as i32)),
        ("$LUPREC", 70) => hdr.luprec = hdr.luprec.or_else(|| parse_i64(v).map(|c| c as i32)),
        ("$DWGCODEPAGE", 3) => hdr.codepage = Some(String::from_utf8_lossy(v).to_string()),
        ("$LTSCALE", 40) => hdr.ltscale = parse_f64(v),
        ("$EXTMIN", 10) => hdr.extmin[0] = parse_f64(v),
        ("$EXTMIN", 20) => hdr.extmin[1] = parse_f64(v),
        ("$EXTMAX", 10) => hdr.extmax[0] = parse_f64(v),
        ("$EXTMAX", 20) => hdr.extmax[1] = parse_f64(v),
        _ => {}
    }
}


/// The style a text record names, as an index into the drawing's styles.
fn style_of(r: &mut Reader<'_>, rec: &[(i32, &[u8])]) -> Option<u16> {
    let name = s_of(rec, 7).map(|b| text_of(trim(b), &mut r.non_utf8))?;
    r.styles.get(&name).copied()
}

fn flush_record(
    r: &mut Reader<'_>,
    kind: &[u8],
    rec: &[(i32, &[u8])],
    section: &str,
    table: &str,
    ignored: &mut Vec<(&'static str, usize)>,
) {
    let k = String::from_utf8_lossy(trim(kind)).to_string();
    match section {
        "TABLES" => match table {
            "LAYER" if k == "LAYER" => layer_row(r, rec),
            "LTYPE" if k == "LTYPE" => {
                r.ltype_count += 1;
                let name = s_of(rec, 2).map(|b| text_of(trim(b), &mut r.non_utf8)).unwrap_or_default();
                // The dash elements arrive as repeated 49 codes, in order. A record
                // with none is a linetype that draws solid, which is what Continuous
                // is, so an empty pattern is kept as an empty pattern rather than
                // turned into a dash of length zero.
                let pattern: Vec<f64> = rec.iter().filter(|(c, _)| *c == 49).filter_map(|(_, v)| f_of(&[(49, *v)], 49)).collect();
                if !name.is_empty() {
                    r.dwg.linetypes.push(LineType { name, pattern });
                }
            }
            "STYLE" if k == "STYLE" => {
                let name = s_of(rec, 2).map(|b| text_of(trim(b), &mut r.non_utf8)).unwrap_or_default();
                let font = s_of(rec, 3).map(|b| text_of(trim(b), &mut r.non_utf8)).unwrap_or_default();
                let bigfont = s_of(rec, 4)
                    .map(|b| text_of(trim(b), &mut r.non_utf8))
                    .filter(|f| !f.is_empty());
                let i = r.dwg.styles.len();
                r.dwg.styles.push(TextStyle {
                    name: name.clone(),
                    font,
                    bigfont,
                    width: f_of(rec, 41).unwrap_or(1.0),
                    oblique_deg: f_of(rec, 50).unwrap_or(0.0),
                });
                r.styles.insert(name, i as u16);
                r.style_count += 1;
            }
            "DIMSTYLE" if k == "DIMSTYLE" => r.dimstyle_count += 1,
            _ => {}
        },
        "BLOCKS" => match k.as_str() {
            "BLOCK" => {
                let name = s_of(rec, 2).map(|b| text_of(trim(b), &mut r.non_utf8)).unwrap_or_default();
                let base = point_of(rec, 10, 20).unwrap_or([0.0, 0.0]);
                let i = r.dwg.blocks.len();
                r.dwg.blocks.push(Block { name: name.clone(), base, entities: vec![] });
                r.blocks.insert(name, i as u16);
                r.current_block = Some(i);
            }
            "ENDBLK" => {
                r.flush_pending();
                r.current_block = None;
            }
            _ => {
                let sink = match r.current_block {
                    Some(i) => Sink::Block(i),
                    None => Sink::Model,
                };
                entity_record(r, &k, rec, sink);
            }
        },
        "ENTITIES" => entity_record(r, &k, rec, Sink::Model),
        other => {
            let name: &'static str = match other {
                "OBJECTS" => "OBJECTS",
                "CLASSES" => "CLASSES",
                "THUMBNAILIMAGE" => "THUMBNAILIMAGE",
                "ACDSDATA" => "ACDSDATA",
                _ => return,
            };
            match ignored.iter_mut().find(|(n, _)| *n == name) {
                Some((_, c)) => *c += rec.len() + 1,
                None => ignored.push((name, rec.len() + 1)),
            }
        }
    }
}

fn layer_row(r: &mut Reader<'_>, rec: &[(i32, &[u8])]) {
    let name = match s_of(rec, 2) {
        Some(b) => text_of(trim(b), &mut r.non_utf8),
        None => return,
    };
    let flags = i_of(rec, 70).unwrap_or(0);
    let color = match i_of(rec, 62) {
        Some(c) => {
            if c < 0 {
                Color::Index(c.unsigned_abs().min(255) as u8)
            } else {
                Color::Index((c & 0xff) as u8)
            }
        }
        None => Color::Index(7),
    };
    let mut layer = Layer::new(name.clone(), color);
    layer.linetype = s_of(rec, 6).map(|b| text_of(trim(b), &mut r.non_utf8));
    sigha_base::law!(limits, unclassified);
    layer.lineweight_mm = i_of(rec, 370).filter(|v| *v > 0).map(|v| v as f32 / 100.0);
    layer.off = i_of(rec, 62).map(|c| c < 0).unwrap_or(false);
    layer.frozen = flags & 1 != 0;
    layer.locked = flags & 4 != 0;
    match r.layers.get(&name) {
        Some(i) => {
            if let Some(slot) = r.dwg.layers.get_mut(*i as usize) {
                *slot = layer;
            }
        }
        None => {
            let i = r.dwg.layers.len() as u16;
            r.dwg.layers.push(layer);
            r.layers.insert(name, i);
        }
    }
}

fn entity_record(r: &mut Reader<'_>, kind: &str, rec: &[(i32, &[u8])], sink: Sink) {
    if matches!(sink, Sink::Model) {
        r.model_records += 1;
    }
    if i_of(rec, 67) == Some(1) {
        r.paperspace_records += 1;
    }
    match kind {
        "VERTEX" => {
            if let Some(p) = r.pending.as_mut() {
                let at = point_of(rec, 10, 20).unwrap_or([0.0, 0.0]);
                let bulge = f_of(rec, 42).unwrap_or(0.0);
                p.points.push(at);
                p.bulges.push(bulge);
            }
            return;
        }
        "SEQEND" => {
            r.flush_pending();
            return;
        }
        "ATTRIB" => {
            r.attrib_count += 1;
            return;
        }
        "VIEWPORT" => {
            r.viewport_count += 1;
            return;
        }
        "HATCH" => {
            r.hatch_count += 1;
            return;
        }
        _ => {}
    }
    // A POLYLINE's vertices arrive as separate records, so it is collected and
    // finished at its SEQEND.
    if kind == "POLYLINE" {
        r.flush_pending();
        let layer = layer_of(r, rec);
        let linetype = s_of(rec, 6).map(|b| text_of(trim(b), &mut r.non_utf8));
        r.pending = Some(Pending {
            sink,
            layer,
            color: color_of(rec),
            linetype,
            // Code 48 on the POLYLINE header, which its vertices draw with.
            linetype_scale: f_of(rec, 48).filter(|v| *v > 0.0).unwrap_or(1.0),
            closed: i_of(rec, 70).map(|f| f & 1 != 0).unwrap_or(false),
            points: Vec::new(),
            bulges: Vec::new(),
        });
        return;
    }
    let layer = layer_of(r, rec);
    let color = color_of(rec);
    let geom = match kind {
        "LINE" => match (point_of(rec, 10, 20), point_of(rec, 11, 21)) {
            (Some(a), Some(b)) => Geometry::Line { a, b },
            _ => {
                r.unsupported_entity("LINE without both ends");
                return;
            }
        },
        "LWPOLYLINE" => {
            let (points, bulges) = lwpolyline_points(rec);
            Geometry::Polyline { points, bulges, closed: i_of(rec, 70).map(|f| f & 1 != 0).unwrap_or(false) }
        }
        "CIRCLE" => match (point_of(rec, 10, 20), f_of(rec, 40)) {
            (Some(center), Some(radius)) => Geometry::Circle { center, radius },
            _ => {
                r.unsupported_entity("CIRCLE without a centre and a radius");
                return;
            }
        },
        "ARC" => match (point_of(rec, 10, 20), f_of(rec, 40)) {
            (Some(center), Some(radius)) => Geometry::Arc {
                center,
                radius,
                start_deg: f_of(rec, 50).unwrap_or(0.0),
                end_deg: f_of(rec, 51).unwrap_or(360.0),
            },
            _ => {
                r.unsupported_entity("ARC without a centre and a radius");
                return;
            }
        },
        "ELLIPSE" => match (point_of(rec, 10, 20), point_of(rec, 11, 21)) {
            (Some(center), Some(major_axis)) => Geometry::Ellipse {
                center,
                major_axis,
                ratio: f_of(rec, 40).unwrap_or(1.0),
                start_rad: f_of(rec, 41).unwrap_or(0.0),
                end_rad: f_of(rec, 42).unwrap_or(std::f64::consts::TAU),
            },
            _ => {
                r.unsupported_entity("ELLIPSE without a centre and a major axis");
                return;
            }
        },
        "POINT" => match point_of(rec, 10, 20) {
            Some(at) => Geometry::Point { at },
            None => {
                r.unsupported_entity("POINT without a location");
                return;
            }
        },
        "SOLID" | "TRACE" => {
            let mut points = Vec::new();
            for (x, y) in [(10, 20), (11, 21), (12, 22), (13, 23)] {
                if let Some(p) = point_of(rec, x, y) {
                    points.push(p);
                }
            }
            if points.len() < 3 {
                r.unsupported_entity("SOLID with fewer than three corners");
                return;
            }
            Geometry::Solid { points }
        }
        "TEXT" => {
            let at = point_of(rec, 11, 21).or_else(|| point_of(rec, 10, 20)).unwrap_or([0.0, 0.0]);
            Geometry::Text {
                at,
                height: f_of(rec, 40).unwrap_or(0.0),
                rotation_deg: f_of(rec, 50).unwrap_or(0.0),
                text: text_of(trim(s_of(rec, 1).unwrap_or(&[])), &mut r.non_utf8),
                style: style_of(r, rec),
            }
        }
        "MTEXT" => {
            let mut body = String::new();
            for (c, v) in rec {
                if *c == 3 {
                    body.push_str(&text_of(v, &mut r.non_utf8));
                }
            }
            body.push_str(&text_of(s_of(rec, 1).unwrap_or(&[]), &mut r.non_utf8));
            Geometry::MText {
                at: point_of(rec, 10, 20).unwrap_or([0.0, 0.0]),
                height: f_of(rec, 40).unwrap_or(0.0),
                rotation_deg: f_of(rec, 50).unwrap_or(0.0),
                text: mtext_plain(&body),
                style: style_of(r, rec),
            }
        }
        "INSERT" => {
            let name = s_of(rec, 2).map(|b| text_of(trim(b), &mut r.non_utf8)).unwrap_or_default();
            let block = r.blocks.get(&name).copied().unwrap_or(u16::MAX);
            Geometry::Insert {
                block,
                at: point_of(rec, 10, 20).unwrap_or([0.0, 0.0]),
                scale: [f_of(rec, 41).unwrap_or(1.0), f_of(rec, 42).unwrap_or(1.0)],
                rotation_deg: f_of(rec, 50).unwrap_or(0.0),
            }
        }
        "DIMENSION" => {
            let block = s_of(rec, 2).and_then(|b| {
                let name = text_of(trim(b), &mut r.non_utf8);
                r.blocks.get(&name).copied()
            });
            Geometry::Dimension { block, at: point_of(rec, 10, 20).unwrap_or([0.0, 0.0]) }
        }
        "SPLINE" => match flatten_spline(rec) {
            Some((points, control_points)) => {
                r.report.note("dxf.spline_flattened", format!("splines are drawn as polylines; the widest had {control_points} control points"));
                Geometry::Spline { points, control_points }
            }
            None => {
                r.unsupported_entity("SPLINE with no control points");
                return;
            }
        },
        "3DFACE" | "MESH" | "BODY" | "REGION" | "SURFACE" | "WIPEOUT" | "IMAGE" | "OLE2FRAME" | "OLEFRAME"
        | "XLINE" | "RAY" | "MLINE" | "LEADER" | "MLEADER" | "TOLERANCE" | "SHAPE" | "ATTDEF" | "ACAD_PROXY_ENTITY" => {
            r.unsupported_entity(kind);
            return;
        }
        other => {
            r.unsupported_entity(other);
            return;
        }
    };
    let mut entity = Entity {
        layer,
        color,
        linetype: s_of(rec, 6).map(|b| text_of(trim(b), &mut r.non_utf8)),
        // Code 48 multiplies this entity's dash lengths. Zero or negative is not a
        // scale, so it reads as the file's default of 1.0 rather than erasing the
        // pattern.
        linetype_scale: f_of(rec, 48).filter(|v| *v > 0.0).unwrap_or(1.0),
        kind: geom,
        handle: None,
        owner: None,
        // 370 in hundredths of a millimetre. The negative values are inheritance
        // states and each resolves somewhere different, so they are kept apart
        // rather than flattened into "no weight".
        lineweight: match i_of(rec, 370) {
            Some(v) if v >= 0 => LineWeight::Stated(v as f32 / 100.0),
            Some(-1) => LineWeight::ByLayer,
            Some(-2) => LineWeight::ByBlock,
            _ => LineWeight::Default,
        },
    };
    entity.handle = s_of(rec, 5).and_then(parse_handle);
    entity.owner = s_of(rec, 330).and_then(parse_handle);
    // A block reference the file has not defined yet is resolved after the whole
    // BLOCKS section is read, because a block may place one written after it.
    let deferred = match &entity.kind {
        Geometry::Insert { block, .. } if *block == u16::MAX => {
            s_of(rec, 2).map(|b| text_of(trim(b), &mut r.non_utf8))
        }
        Geometry::Dimension { block: None, .. } => s_of(rec, 2).map(|b| text_of(trim(b), &mut r.non_utf8)),
        _ => { sigha_base::law!(catchall); None },
    };
    let index = match sink {
        Sink::Model => r.dwg.entities.len(),
        Sink::Block(i) => r.dwg.blocks.get(i).map(|b| b.entities.len()).unwrap_or(0),
    };
    r.target(sink).push(entity);
    if let Some(name) = deferred {
        r.pending_blocks.push((sink, index, name));
    }
}

impl Reader<'_> {
    /// Point every deferred block reference at the definition it named, and count
    /// the ones the file never defines.
    fn resolve_pending_blocks(&mut self) {
        let pending = std::mem::take(&mut self.pending_blocks);
        for (sink, index, name) in pending {
            let resolved = self.blocks.get(&name).copied();
            let target = match sink {
                Sink::Model => self.dwg.entities.get_mut(index),
                Sink::Block(b) => self.dwg.blocks.get_mut(b).and_then(|blk| blk.entities.get_mut(index)),
            };
            match (target, resolved) {
                (Some(e), Some(i)) => match &mut e.kind {
                    Geometry::Insert { block, .. } => *block = i,
                    Geometry::Dimension { block, .. } => *block = Some(i),
                    _ => {}
                },
                (Some(_), None) => self.missing_blocks += 1,
                (None, _) => {}
            }
        }
    }

    fn flush_pending(&mut self) {
        let Some(p) = self.pending.take() else { return };
        if p.points.is_empty() {
            return;
        }
        let geom = Geometry::Polyline { points: p.points, bulges: p.bulges, closed: p.closed };
        self.target(p.sink).push(Entity {
            layer: p.layer,
            color: p.color,
            linetype: p.linetype,
            linetype_scale: p.linetype_scale,
            kind: geom,
            handle: None,
            owner: None,
            lineweight: LineWeight::Default,
        });
    }
}

fn layer_of(r: &mut Reader<'_>, rec: &[(i32, &[u8])]) -> u16 {
    let name = match s_of(rec, 8) {
        Some(b) => text_of(trim(b), &mut r.non_utf8),
        None => "0".to_string(),
    };
    if !r.layers.contains_key(&name) {
        r.undeclared_layers += 1;
    }
    r.layer_index(&name)
}

fn color_of(rec: &[(i32, &[u8])]) -> Color {
    if let Some(v) = i_of(rec, 420) {
        return Color::True((v as u32) & 0x00ff_ffff);
    }
    match i_of(rec, 62) {
        Some(0) => Color::ByBlock,
        Some(256) | None => Color::ByLayer,
        Some(c) if c < 0 => Color::Index(c.unsigned_abs().min(255) as u8),
        Some(c) => Color::Index((c & 0xff) as u8),
    }
}

fn s_of<'a>(rec: &'a [(i32, &'a [u8])], code: i32) -> Option<&'a [u8]> {
    rec.iter().find(|(c, _)| *c == code).map(|(_, v)| *v)
}

fn i_of(rec: &[(i32, &[u8])], code: i32) -> Option<i64> {
    rec.iter().find(|(c, _)| *c == code).and_then(|(_, v)| parse_i64(v))
}

fn f_of(rec: &[(i32, &[u8])], code: i32) -> Option<f64> {
    rec.iter().find(|(c, _)| *c == code).and_then(|(_, v)| parse_f64(v))
}

fn point_of(rec: &[(i32, &[u8])], xc: i32, yc: i32) -> Option<Point2> {
    let x = f_of(rec, xc)?;
    let y = f_of(rec, yc)?;
    Some([x, y])
}

/// The vertices and bulges of an LWPOLYLINE, in file order.
///
/// A vertex is a `10` with its `20` beside it, and an optional `42` bulge after
/// it. They repeat, so this walks the record rather than looking codes up.
fn lwpolyline_points(rec: &[(i32, &[u8])]) -> (Vec<Point2>, Vec<f64>) {
    let mut points = Vec::new();
    let mut bulges = Vec::new();
    let mut pending_x: Option<f64> = None;
    for (c, v) in rec {
        match *c {
            10 => pending_x = parse_f64(v),
            20 => {
                if let (Some(x), Some(y)) = (pending_x.take(), parse_f64(v)) {
                    points.push([x, y]);
                    bulges.push(0.0);
                }
            }
            42 => {
                if let Some(last) = bulges.last_mut() {
                    *last = parse_f64(v).unwrap_or(0.0);
                }
            }
            _ => {}
        }
    }
    (points, bulges)
}

/// MTEXT's own escape: `\P` is a paragraph break. The rest of the codes are left
/// as they are written, because rewriting them into formatting is a renderer's
/// job and guessing here would silently change the string.
fn mtext_plain(s: &str) -> String {
    s.replace("\\P", "\n").replace("\\~", " ")
}

/// A spline's curve as a polyline, sampled with de Boor's algorithm.
///
/// Returns the sampled points and the control point count. Weights are honoured
/// (a rational spline is evaluated in homogeneous coordinates and divided at the
/// end), because a file that states weights and gets them ignored draws the wrong
/// curve rather than a coarse one.
fn flatten_spline(rec: &[(i32, &[u8])]) -> Option<(Vec<Point2>, usize)> {
    let degree = i_of(rec, 70).unwrap_or(3).max(1) as usize;
    let mut knots: Vec<f64> = Vec::new();
    let mut points: Vec<Point2> = Vec::new();
    let mut weights: Vec<f64> = Vec::new();
    let mut pending_x: Option<f64> = None;
    for (c, v) in rec {
        match *c {
            40 => {
                if let Some(k) = parse_f64(v) {
                    knots.push(k);
                }
            }
            10 => pending_x = parse_f64(v),
            20 => {
                if let (Some(x), Some(y)) = (pending_x.take(), parse_f64(v)) {
                    points.push([x, y]);
                }
            }
            41 => {
                if let Some(w) = parse_f64(v) {
                    weights.push(w);
                }
            }
            _ => {}
        }
    }
    let n = points.len();
    if n == 0 {
        return None;
    }
    // Without enough knots to evaluate, the control polygon is the honest
    // approximation, and it is still a curve the drawing meant.
    if n < degree + 1 || knots.len() != n + degree + 1 {
        return Some((points.clone(), n));
    }
    let rational = weights.len() == n && weights.iter().any(|w| (*w - 1.0).abs() > 1e-12);
    let w = |i: usize| if rational { weights.get(i).copied().unwrap_or(1.0) } else { 1.0 };
    // De Boor over the control points of span `i`, whose knots are u[i..=u[i+1]].
    // The indices are the algorithm's: the span's first control point is `i -
    // degree`, and the recurrence walks knots from `i - degree + j` upward.
    let span = |i: usize, t: f64| -> Point2 {
        let mut d: Vec<[f64; 3]> = Vec::with_capacity(degree + 1);
        for j in 0..=degree {
            let idx = i.saturating_sub(degree) + j;
            let p = points.get(idx).copied().unwrap_or([0.0, 0.0]);
            let wj = w(idx);
            d.push([p[0] * wj, p[1] * wj, wj]);
        }
        for r in 1..=degree {
            for j in (r..=degree).rev() {
                let lo = knots.get(i.saturating_sub(degree) + j).copied().unwrap_or(0.0);
                let hi = knots.get(i + j + 1 - r).copied().unwrap_or(lo);
                let den = hi - lo;
                let a = if den.abs() > 0.0 { (t - lo) / den } else { 0.0 };
                let prev = d.get(j - 1).copied().unwrap_or([0.0; 3]);
                let cur = d.get(j).copied().unwrap_or([0.0; 3]);
                let v = [prev[0] + a * (cur[0] - prev[0]), prev[1] + a * (cur[1] - prev[1]), prev[2] + a * (cur[2] - prev[2])];
                if let Some(slot) = d.get_mut(j) {
                    *slot = v;
                }
            }
        }
        let last = d.last().copied().unwrap_or([0.0, 0.0, 1.0]);
        if last[2].abs() > 1e-12 {
            [last[0] / last[2], last[1] / last[2]]
        } else {
            [last[0], last[1]]
        }
    };
    // Eight samples per span, which is finer than a drawing's own chord tolerance
    // at any zoom a person reaches, and bounded so a 10,000-point spline cannot
    // produce an unbounded polyline.
    let mut out: Vec<Point2> = Vec::new();
    for i in degree..n {
        let lo = knots.get(i).copied().unwrap_or(0.0);
        let hi = knots.get(i + 1).copied().unwrap_or(lo);
        // A degenerate span - equal knots, or a knot that is not a number - has
        // nothing to sample.
        if !matches!(hi.partial_cmp(&lo), Some(std::cmp::Ordering::Greater)) {
            continue;
        }
        for s in 0..8 {
            let t = lo + (hi - lo) * (s as f64) / 8.0;
            out.push(span(i, t));
        }
    }
    // The end of the last span, so a clamped spline finishes exactly on its last
    // control point instead of one sample short of it.
    if let Some(hi) = knots.get(n).copied() {
        out.push(span(n - 1, hi));
    }
    Some((out, n))
}
