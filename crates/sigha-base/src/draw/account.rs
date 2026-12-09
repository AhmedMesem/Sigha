//! The loss table as a partition: every record in the file, in exactly one bucket.
//!
//! An exception list is not an account. A table that prints only what went wrong
//! leaves a reader to supply the rest by subtraction, and the subtraction they
//! make is "everything else drew fine", which is a claim the table never checked.
//! On a real plan that difference was 1,559 records: 3,605 in the file, 357 named
//! as unreachable, so a careful reader concluded 3,248 reached the page when 1,689
//! did.
//!
//! So this counts the file the other way round. Every record is reached or it is
//! not; if it is reached it is drawn, drawn as something else, or not drawn for a
//! named reason; and the buckets must sum to the file's own record count, which is
//! printed at the top. If they do not sum, nothing is printed but the failure,
//! because an account that is wrong in a way only its author could catch is worse
//! than no account.
//!
//! Closing is necessary and not sufficient. It proves every record landed
//! somewhere; it says nothing about whether it landed in the right bucket, and a
//! wrong bucket is invisible to the check that closes the column. So there is a
//! second check, and it costs nothing: for each kind, the four buckets that kind
//! appears in must sum to the count the reader's own census already gives for that
//! kind. Every row of that grid is checked against a number that existed before
//! this account did, so a record in two buckets or in none shows up as a row that
//! disagrees, not as a column that still adds up.
//!
//! One record, one bucket, and a bucket is named for what happened to the record.
//! A dimension record is drawn as another kind, because what a page shows for it
//! is the lines of its block; those lines are counted once, by their own kind, so
//! a person checking the arithmetic can add the column up and get the total.

use super::model::{Drawing, Geometry, Report};

/// Which question a bucket answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    /// In the file, reached from model space, drawn as the thing it is.
    Drawn,
    /// Reached and drawn, but as a different kind of thing.
    DrawnAsOther,
    /// Reached and not drawn, for the reason beside it.
    ReachedNotDrawn,
    /// In the file and never reachable from model space: no page could show it.
    NotReached,
}

impl Family {
    pub fn label(self) -> &'static str {
        match self {
            Family::Drawn => "drawn as itself",
            Family::DrawnAsOther => "drawn as another kind",
            Family::ReachedNotDrawn => "reached, not drawn",
            Family::NotReached => "not reached from model space",
        }
    }
}

/// One line of the account.
#[derive(Clone, Debug, PartialEq)]
pub struct Bucket {
    pub family: Family,
    /// What the bucket counts, named the way the file names it.
    pub name: &'static str,
    pub count: usize,
    /// Why, for the two families that need a why.
    pub reason: &'static str,
}

/// One kind's row in the second check: the four buckets that kind appears in,
/// against the count the reader's census gives for it.
#[derive(Clone, Debug, PartialEq)]
pub struct KindRow {
    pub kind: &'static str,
    pub drawn: usize,
    pub as_other: usize,
    pub not_drawn: usize,
    pub not_reached: usize,
    /// What the census says the file holds of this kind. This number was counted
    /// before the account existed, which is what makes the row a check.
    pub census: usize,
}

impl KindRow {
    pub fn row_total(&self) -> usize {
        self.drawn + self.as_other + self.not_drawn + self.not_reached
    }

    pub fn agrees(&self) -> bool {
        self.row_total() == self.census
    }
}

/// The account of one file.
#[derive(Clone, Debug)]
pub struct Account {
    /// Records in model space.
    pub model_records: usize,
    /// Records inside block definitions.
    pub block_records: usize,
    /// Records the reader counted and did not keep as entities: attribute
    /// definitions, leaders, hatch fills.
    pub unsupported_records: usize,
    /// `model_records + block_records + unsupported_records`, and the number the
    /// buckets have to add up to.
    pub total: usize,
    pub buckets: Vec<Bucket>,
    /// Block definitions nothing reaches, largest first.
    pub unreached_blocks: Vec<(String, usize)>,
    /// The unreachable records broken down by kind, largest first.
    pub unreached_by_kind: Vec<(&'static str, usize)>,
    /// Every kind in the file, with its four buckets and its census count.
    pub kinds: Vec<KindRow>,
    /// How many of the unreachable blocks are external references, and the records
    /// they hold between them.
    ///
    /// Two numbers and not one: a person reads both, "two referenced drawings" and
    /// "1,110 records from them never arrived", and a total cannot be assembled from
    /// a first count plus a phrase about the others.
    pub xref_blocks: usize,
    pub xref_records: usize,
    /// The font names the file asks for that the face is standing in for, sorted and
    /// deduplicated. Empty when no face was substituted, because then nothing was.
    pub substituted_fonts: Vec<String>,
}

impl Account {
    /// Whether every record in the file is in exactly one bucket.
    pub fn is_closed(&self) -> bool {
        self.buckets.iter().map(|b| b.count).sum::<usize>() == self.total
    }

    /// Whether every kind's four buckets add up to the census count for it.
    pub fn is_consistent(&self) -> bool {
        self.kinds.iter().all(|k| k.agrees())
    }

    /// The number the buckets add up to.
    pub fn counted(&self) -> usize {
        self.buckets.iter().map(|b| b.count).sum()
    }

    pub fn count(&self, family: Family, name: &str) -> usize {
        self.buckets
            .iter()
            .filter(|b| b.family == family && b.name == name)
            .map(|b| b.count)
            .sum()
    }

    /// The account as text.
    ///
    /// Refuses to print an account that does not close: the failure and the two
    /// numbers, and nothing that looks like a loss table.
    pub fn text(&self) -> String {
        if !self.is_closed() {
            return format!(
                "this account does not close: the buckets add up to {} and the file holds {} records. \
                 No loss table is printed, because an account that does not add up is a claim rather than a report.\n",
                self.counted(),
                self.total
            );
        }
        let wrong: Vec<&KindRow> = self.kinds.iter().filter(|k| !k.agrees()).collect();
        if !wrong.is_empty() {
            let mut out = String::from(
                "this account closes but does not agree with the census by kind, so a record is in two buckets or in none. No loss table is printed.\n",
            );
            for k in wrong {
                out.push_str(&format!(
                    "  {}: the buckets add up to {} and the census says {}\n",
                    k.kind,
                    k.row_total(),
                    k.census
                ));
            }
            return out;
        }
        let mut out = String::new();
        out.push_str(&format!(
            "file: {} records - {} in model space, {} in block definitions, {} counted by the reader and not kept as entities\n",
            self.total, self.model_records, self.block_records, self.unsupported_records
        ));
        // An unplaced xref is not an unused block: it is a fact about what the
        // person gave us, and it belongs above everything else in the account.
        if let Some((name, count)) = self.unreached_blocks.iter().find(|(n, _)| n.to_ascii_lowercase().starts_with("xref")) {
            let others = self.unreached_blocks.iter().filter(|(n, _)| n.to_ascii_lowercase().starts_with("xref")).count() - 1;
            out.push_str(&format!(
                "external reference: the block {} holds {} records and nothing places it - this drawing references another drawing that was not included{}\n",
                name,
                count,
                if others > 0 { format!(" (and {others} other xref block(s) like it)") } else { String::new() }
            ));
        }
        for family in [Family::Drawn, Family::DrawnAsOther, Family::ReachedNotDrawn, Family::NotReached] {
            let rows: Vec<&Bucket> = self.buckets.iter().filter(|b| b.family == family).collect();
            if rows.is_empty() {
                continue;
            }
            out.push_str(&format!("{}:\n", family.label()));
            for b in rows {
                if b.reason.is_empty() {
                    out.push_str(&format!("  {:>6}  {}\n", b.count, b.name));
                } else {
                    out.push_str(&format!("  {:>6}  {} - {}\n", b.count, b.name, b.reason));
                }
            }
        }
        if !self.unreached_blocks.is_empty() {
            let named: Vec<String> = self
                .unreached_blocks
                .iter()
                .take(4)
                .map(|(n, c)| format!("{n} ({c})"))
                .collect();
            out.push_str(&format!(
                "the largest of them: {}\n",
                named.join(", ")
            ));
        }
        out.push_str(&format!(
            "closed: {} of {} records accounted for, one bucket each\n",
            self.counted(),
            self.total
        ));
        if !self.unreached_by_kind.is_empty() {
            let parts: Vec<String> = self
                .unreached_by_kind
                .iter()
                .filter(|(_, c)| *c > 0)
                .map(|(n, c)| format!("{n} {c}"))
                .collect();
            out.push_str(&format!("  of which: {}\n", parts.join(", ")));
        }
        out.push_str("by kind, the four buckets that kind appears in, against the census:\n");
        out.push_str(&format!("  {:<10} {:>7} {:>8} {:>8} {:>9} {:>7} {:>8}\n", "kind", "drawn", "as other", "not drawn", "not reached", "row", "census"));
        for k in &self.kinds {
            out.push_str(&format!(
                "  {:<10} {:>7} {:>8} {:>8} {:>9} {:>7} {:>8}\n",
                k.kind,
                k.drawn,
                k.as_other,
                k.not_drawn,
                k.not_reached,
                k.row_total(),
                k.census
            ));
        }
        out.push_str(
            "not covered here: what a page looks like. This counts records and says what happened to each one; \
             a stroke's width, a spline's flattening and the number of quads a curve becomes are the view's \
             choices, not the file's records.\n",
        );
        out
    }
}

/// Count the file into buckets, with text drawn using the named face.
///
/// A face is a fact about the run, not about the file: the same drawing is drawn
/// with text by a program that has one and without text by a program that does
/// not. So the account takes the face label it was drawn with, and names it in the
/// bucket, rather than deciding on its own that text was drawn.
pub fn account_with_face(drawing: &Drawing, report: &Report, face: Option<&'static str>) -> Account {
    account_inner(drawing, report, face)
}

/// Count the file into buckets, as a program with no face would.
pub fn account(drawing: &Drawing, report: &Report) -> Account {
    account_inner(drawing, report, None)
}

fn account_inner(drawing: &Drawing, report: &Report, face: Option<&'static str>) -> Account {
    // The bucket names what was asked for as well as what was used. "Substituted"
    // on its own tells a person the label is not the one the file wanted; naming
    // both tells them which font to install.
    // The names the file asks for, once: the reason string and the value a
    // click-through lists are the same list, and two computations of it are one edit
    // from disagreeing about which fonts were replaced.
    let mut asked_names: Vec<String> = drawing
        .styles
        .iter()
        .map(|s| s.font.clone())
        .filter(|f| !f.is_empty())
        .collect();
    asked_names.sort_unstable();
    asked_names.dedup();
    let text_reason: Option<&'static str> = face.map(|label| {
        let asked = if asked_names.is_empty() {
            "the font the style names".to_string()
        } else {
            asked_names.join(", ")
        };
        let why = format!("placed with {label} substituted for {asked}, which the file does not carry");
        &*Box::leak(why.into_boxed_str())
    });
    let model_records = drawing.entities.len();
    let block_records: usize = drawing.blocks.iter().map(|b| b.entities.len()).sum();
    let unsupported: Vec<(String, usize)> = report.census.unsupported.clone();
    let unsupported_records: usize = unsupported.iter().map(|(_, c)| *c).sum();
    let total = model_records + block_records + unsupported_records;

    // Who references each block, from model space or from inside another block.
    let mut by_insert = vec![false; drawing.blocks.len()];
    let mut by_dimension = vec![false; drawing.blocks.len()];
    let note = |kind: &Geometry, by_insert: &mut Vec<bool>, by_dimension: &mut Vec<bool>| match kind {
        Geometry::Insert { block, .. } => {
            if let Some(slot) = by_insert.get_mut(*block as usize) {
                *slot = true;
            }
        }
        Geometry::Dimension { block: Some(b), .. } => {
            if let Some(slot) = by_dimension.get_mut(*b as usize) {
                *slot = true;
            }
        }
        _ => {}
    };
    for e in &drawing.entities {
        note(&e.kind, &mut by_insert, &mut by_dimension);
    }
    for b in &drawing.blocks {
        for e in &b.entities {
            note(&e.kind, &mut by_insert, &mut by_dimension);
        }
    }

    // Reachability from model space, and how each reached block was reached.
    #[derive(Clone, Copy, PartialEq)]
    enum Via {
        Insert,
        Dimension,
    }
    let mut reached: Vec<Option<Via>> = vec![None; drawing.blocks.len()];
    let mut stack: Vec<(u16, Via)> = Vec::new();
    for e in &drawing.entities {
        match &e.kind {
            Geometry::Insert { block, .. } => stack.push((*block, Via::Insert)),
            Geometry::Dimension { block: Some(b), .. } => stack.push((*b, Via::Dimension)),
            _ => {}
        }
    }
    while let Some((b, via)) = stack.pop() {
        let Some(slot) = reached.get_mut(b as usize) else { continue };
        if slot.is_some() {
            continue;
        }
        *slot = Some(via);
        if let Some(def) = drawing.block(b) {
            for e in &def.entities {
                match &e.kind {
                    Geometry::Insert { block, .. } => stack.push((*block, Via::Insert)),
                    Geometry::Dimension { block: Some(b2), .. } => stack.push((*b2, Via::Dimension)),
                    _ => {}
                }
            }
        }
    }

    // family_ix returns 0..4 and the array it indexes has four entries.
    #[allow(clippy::indexing_slicing)]
    fn family_ix(f: Family) -> usize {
        match f {
            Family::Drawn => 0,
            Family::DrawnAsOther => 1,
            Family::ReachedNotDrawn => 2,
            Family::NotReached => 3,
        }
    }

    let mut buckets: Vec<Bucket> = Vec::new();
    let mut by_kind: std::collections::BTreeMap<&'static str, [usize; 4]> = std::collections::BTreeMap::new();
    let mut add = |family: Family, name: &'static str, count: usize, reason: &'static str| {
        if count == 0 {
            return;
        }
        // family_ix returns 0..4 and the bucket holds four entries, so the get_mut
        // below always lands; it is written this way so the compiler, not the
        // reader, carries that fact.
        if let Some(slot) = by_kind.entry(name).or_insert([0; 4]).get_mut(family_ix(family)) {
            *slot += count;
        }
        match buckets.iter_mut().find(|b| b.family == family && b.name == name) {
            Some(b) => b.count += count,
            None => buckets.push(Bucket { family, name, count, reason }),
        }
    };

    let place = |kind: &Geometry| -> (Family, &'static str, &'static str) {
        match kind {
            Geometry::Insert { .. } => (
                Family::DrawnAsOther,
                "insert",
                "a placement draws the block it names; that block's records are counted where they live",
            ),
            Geometry::Dimension { .. } => (
                Family::DrawnAsOther,
                "dimension",
                "the lines of its block are drawn and counted by their own kind; the measurement value is not read",
            ),
            Geometry::Text { .. } => match text_reason {
                Some(reason) => (Family::DrawnAsOther, "text", reason),
                None => (
                    Family::ReachedNotDrawn,
                    "text",
                    "the file names a text style and carries no font, so no glyph is placed",
                ),
            },
            Geometry::MText { .. } => match text_reason {
                Some(reason) => (Family::DrawnAsOther, "mtext", reason),
                None => (
                    Family::ReachedNotDrawn,
                    "mtext",
                    "the file names a text style and carries no font, so no glyph is placed",
                ),
            },
            Geometry::Point { .. } => (
                Family::ReachedNotDrawn,
                "point",
                "a point carries no size and the file names no marker, so nothing is placed",
            ),
            Geometry::Spline { .. } => (Family::DrawnAsOther, "spline", "flattened to a polyline by the reader"),
            other => (Family::Drawn, other.kind(), ""),
        }
    };

    // Model space: every record is reached by definition.
    for e in &drawing.entities {
        let (family, name, reason) = place(&e.kind);
        add(family, name, 1, reason);
    }

    // Block definitions: a reached one is counted by what it holds, whether an
    // insert or a dimension reached it.
    let mut unreached: Vec<(String, usize)> = Vec::new();
    for (i, b) in drawing.blocks.iter().enumerate() {
        match reached.get(i).copied().flatten() {
            None => {
                if !b.entities.is_empty() {
                    unreached.push((b.name.clone(), b.entities.len()));
                }
            }
            // A block a dimension points at holds the lines the dimension is drawn
            // as, so its records are classified by their own kind: the strokes are
            // painted, the text in it is not.
            Some(Via::Dimension) | Some(Via::Insert) => {
                for e in &b.entities {
                    let (family, name, reason) = place(&e.kind);
                    add(family, name, 1, reason);
                }
            }
        }
    }
    let unreached_total: usize = unreached.iter().map(|(_, c)| *c).sum();
    if unreached_total > 0 {
        // One row in the table, because a person adding the column needs one
        // number; broken down by kind underneath, because the second check does.
        add(
            Family::NotReached,
            "records in block definitions nothing in model space reaches",
            unreached_total,
            "no page could have shown them; an unplaced xref means the drawing references another drawing",
        );
    }
    let mut unreached_by_kind: std::collections::BTreeMap<&'static str, usize> = std::collections::BTreeMap::new();
    for (i, b) in drawing.blocks.iter().enumerate() {
        if reached.get(i).copied().flatten().is_none() && !b.entities.is_empty() {
            for e in &b.entities {
                let (_, name, _) = place(&e.kind);
                *unreached_by_kind.entry(name).or_insert(0) += 1;
            }
        }
    }
    let mut unreached_by_kind: Vec<(&'static str, usize)> = unreached_by_kind.into_iter().collect();
    unreached_by_kind.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    unreached.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    // What the reader counted and did not keep: it saw these records in the file.
    for (name, count) in &unsupported {
        let (label, reason): (&'static str, &'static str) = match name.as_str() {
            "ATTDEF" => ("attdef", "a block attribute definition is not drawn"),
            "LEADER" => ("leader", "the kind has no reader"),
            "hatch fill(s)" => ("hatch fill", "a fill needs its boundary, and boundaries are not read yet"),
            _ => ("other", "counted by the reader and not carried"),
        };
        add(Family::ReachedNotDrawn, label, *count, reason);
    }

    drop(add);

    // A kind the file contains prints a number even when its bucket is zero, and a
    // kind the file does not contain prints nothing: a zero in a table reads as a
    // guarantee, an absent row reads as a question.
    for (kind, _) in &report.census.by_kind {
        let name: &'static str = match *kind {
            "line" => "line",
            "polyline" => "polyline",
            "circle" => "circle",
            "arc" => "arc",
            "ellipse" => "ellipse",
            "solid" => "solid",
            "text" => "text",
            "mtext" => "mtext",
            "point" => "point",
            "dimension" => "dimension",
            "spline" => "spline",
            "insert" => "insert",
            _ => continue,
        };
        if !buckets.iter().any(|b| b.name == name) {
            buckets.push(Bucket { family: Family::Drawn, name, count: 0, reason: "" });
        }
    }

    buckets.sort_by(|a, b| a.family.cmp(&b.family).then(b.count.cmp(&a.count)));

    // The unreachable records are one row in the table and a column of the grid:
    // they are still records of their kind, just out of reach.
    for (name, count) in &unreached_by_kind {
        by_kind.entry(name).or_insert([0; 4])[3] += *count;
    }

    // The second check, built from the census the reader already produced. A kind
    // the reader dropped before it became an entity has no row in by_kind, so its
    // census count is the unsupported count for it.
    let mut kinds: Vec<KindRow> = Vec::new();
    let mut names: Vec<&'static str> = report
        .census
        .by_kind
        .iter()
        .map(|(k, _)| *k)
        .filter(|k| !k.contains(' '))
        .collect();
    for (n, _) in &unreached_by_kind {
        if !names.contains(n) {
            names.push(n);
        }
    }
    names.retain(|n| !n.contains(' '));
    for name in ["attdef", "leader", "hatch fill"] {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let census_unsupported = |label: &str| -> usize {
        let key = match label {
            "attdef" => "ATTDEF",
            "leader" => "LEADER",
            "hatch fill" => "hatch fill(s)",
            _ => return 0,
        };
        report.census.unsupported.iter().filter(|(n, _)| n == key).map(|(_, c)| *c).sum()
    };
    for name in names {
        let row = by_kind.get(name).copied().unwrap_or([0; 4]);
        let census = report
            .census
            .by_kind
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, c)| *c)
            .unwrap_or_else(|| census_unsupported(name));
        kinds.push(KindRow {
            kind: name,
            drawn: row[0],
            as_other: row[1],
            not_drawn: row[2],
            not_reached: row[3],
            census,
        });
    }
    kinds.sort_by(|a, b| b.census.cmp(&a.census).then(a.kind.cmp(b.kind)));

    let xref_blocks = unreached.iter().filter(|(n, _)| n.to_ascii_lowercase().starts_with("xref")).count();
    let xref_records: usize = unreached
        .iter()
        .filter(|(n, _)| n.to_ascii_lowercase().starts_with("xref"))
        .map(|(_, c)| *c)
        .sum();
    Account {
        model_records,
        block_records,
        unsupported_records,
        total,
        buckets,
        unreached_blocks: unreached,
        unreached_by_kind,
        xref_blocks,
        xref_records,
        substituted_fonts: if face.is_some() { asked_names } else { Vec::new() },
        kinds,
    }
}

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used, clippy::panic)]
#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::dxf;
    use crate::draw::{Block, Color, Entity, Layer, drawing_convention};
    use crate::unit::Unit;

    fn floorplan() -> (Drawing, Report) {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/draw/floorplan.dxf");
        let bytes = std::fs::read(path).expect("the fixture is in the tree");
        dxf::read(&bytes).expect("the fixture reads")
    }

    fn ent(kind: Geometry) -> Entity {
        Entity { layer: 0, color: Color::ByLayer, linetype: None, kind, handle: None, owner: None, linetype_scale: 1.0, lineweight: crate::draw::LineWeight::Default }
    }

    fn drawing() -> (Drawing, Report) {
        let convention = drawing_convention(Unit::Millimetre);
        let mut d = Drawing::new(convention);
        d.layers.push(Layer::new("0", Color::Index(7)));
        (d, Report::new(convention))
    }

    #[test]
    fn the_xref_and_the_substituted_fonts_are_values_and_not_sentences() {
        // The floorplan references two drawings, not one: 885 records in
        // xref-Bishop-Overland-08 and 2 in the other, which the prose line at the top
        // of the account could only count as "1 other xref block(s) like it". A
        // headline that prints the total cannot be assembled from that sentence.
        let (d, r) = floorplan();
        let a = account_with_face(&d, &r, Some("LiberationSans-Regular"));
        assert_eq!(a.xref_blocks, 2);
        assert_eq!(a.xref_records, 887);
        assert_eq!(
            a.substituted_fonts,
            vec!["AMGDT", "arial.ttf", "genltshp.shx", "isocp.shx", "ltypeshp.shx"],
            "the five names the file asks for, sorted and deduplicated"
        );
        // With no face there is no substitution, so there are no names to list: an
        // empty list here means nothing was replaced, not that the names were lost.
        let b = account(&d, &r);
        assert!(b.substituted_fonts.is_empty());
    }

    #[test]
    fn a_real_plan_closes_and_names_the_block_nothing_reaches() {
        let (d, r) = floorplan();
        let a = account(&d, &r);
        assert!(a.is_closed(), "{}", a.text());
        assert_eq!(a.counted(), a.total);
        let t = a.text();
        assert!(t.contains("closed:"), "{t}");
        assert!(t.contains("not reached from model space"), "{t}");
        // The xref block is the single most important sentence about this file.
        let biggest = a.unreached_blocks.first().expect("a block nothing reaches");
        assert!(biggest.0.contains("xref") && biggest.1 > 500, "{biggest:?}");
    }

    #[test]
    fn a_kind_whose_buckets_do_not_match_the_census_prints_no_table() {
        // The first cut of this table closed and was still wrong: 629 painted
        // lines sat in a dimension bucket. The column added up; the kind did not.
        let a = Account {
            model_records: 1,
            block_records: 0,
            unsupported_records: 0,
            total: 1,
            buckets: vec![Bucket { family: Family::Drawn, name: "line", count: 1, reason: "" }],
            unreached_blocks: vec![],
            unreached_by_kind: vec![],
            xref_blocks: 0,
            xref_records: 0,
            substituted_fonts: vec![],
            kinds: vec![KindRow {
                kind: "line",
                drawn: 1,
                as_other: 0,
                not_drawn: 0,
                not_reached: 0,
                census: 2,
            }],
        };
        assert!(a.is_closed());
        assert!(!a.is_consistent());
        let t = a.text();
        assert!(t.contains("closes but does not agree with the census by kind"), "{t}");
        assert!(!t.contains("drawn as itself"), "{t}");
        assert!(t.contains("line: the buckets add up to 1 and the census says 2"), "{t}");
    }

    #[test]
    fn a_block_nothing_places_is_counted_as_not_reached_and_not_lost() {
        let (mut d, r) = drawing();
        d.entities.push(ent(Geometry::Line { a: [0.0, 0.0], b: [1.0, 0.0] }));
        d.blocks.push(Block {
            name: "ORPHAN".into(),
            base: [0.0, 0.0],
            entities: vec![
                ent(Geometry::Line { a: [0.0, 0.0], b: [1.0, 0.0] }),
                ent(Geometry::Line { a: [1.0, 0.0], b: [2.0, 0.0] }),
            ],
        });
        let a = account(&d, &r);
        assert!(a.is_closed(), "{}", a.text());
        assert_eq!(a.count(Family::Drawn, "line"), 1);
        assert_eq!(
            a.count(Family::NotReached, "records in block definitions nothing in model space reaches"),
            2
        );
    }

    #[test]
    fn a_dimensions_records_are_counted_once_and_not_also_as_strokes() {
        let (mut d, r) = drawing();
        d.blocks.push(Block {
            name: "*D1".into(),
            base: [0.0, 0.0],
            entities: vec![
                ent(Geometry::Line { a: [0.0, 0.0], b: [1.0, 0.0] }),
                ent(Geometry::Line { a: [1.0, 0.0], b: [1.0, 1.0] }),
                ent(Geometry::Text { at: [0.5, 0.2], height: 2.0, rotation_deg: 0.0, text: "3".into(), style: None }),
            ],
        });
        d.entities.push(ent(Geometry::Dimension { block: Some(0), at: [0.0, 0.0] }));
        let a = account(&d, &r);
        assert!(a.is_closed(), "{}", a.text());
        // The dimension record itself is drawn as other: its block's lines are what
        // the page shows, and the measurement is not read. Those lines are counted
        // once, by their own kind, and the text in the block is not placed at all.
        assert_eq!(a.count(Family::DrawnAsOther, "dimension"), 1);
        assert_eq!(a.count(Family::Drawn, "line"), 2);
        assert_eq!(a.count(Family::ReachedNotDrawn, "text"), 1);
        assert_eq!(a.total, 4);
    }
}
