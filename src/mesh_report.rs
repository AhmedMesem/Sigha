//! The report panel: what a mesh is, what the chosen target cannot carry, and
//! what was adopted because the file did not say, as sentences a person reads.
//!
//! The paint list is not built here. It comes from the preview seam, which owns
//! the geometry, and this file owns the words: the two are separate because a
//! report and a picture are read by different people for different reasons.

use crate::scene::mesh::{Mesh, Report};
use crate::mesh_preview::{paint_counted, View};

/// What the panel beside the picture says, in separate lists that are never
/// merged into one string.
///
/// The split is the point. A loss says something the target cannot carry. An
/// assumption says a value was adopted because the file did not state one,
/// which is not a loss and must not sit in the same list as one: reading "your
/// units were lost" when the file never had units teaches a person to skip the
/// list. Facts are the third list, because what the mesh is and what the file
/// says about its numbers are neither lost nor adopted.
///
/// `losses` is what the conversion that already happened dropped, read from the
/// reports. `predicted` is what the loss table says this pair of formats will
/// drop, which is what a preview shows before anything is converted. They are
/// kept apart because a caller that already prints the table must not print it
/// twice, and because a claim about the future and a report of the past are
/// different sentences.
///
/// Everything here comes from a source that already owns it: the counts and the
/// parts from the mesh, the convention from the reports, the prediction from the
/// loss table. Nothing is computed a second time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel {
    /// What the mesh is, one line each.
    pub facts: Vec<String>,
    /// What was adopted because the file did not say, one line each, built from
    /// the notes. Never mixed into a loss list.
    pub assumptions: Vec<String>,
    /// What the conversion dropped, one line each, built from the reports.
    pub losses: Vec<String>,
    /// What the table says this pair of formats cannot carry, one line each.
    pub predicted: Vec<String>,
}

impl Panel {
    /// The whole panel as lines, in the order a reader wants them: what this
    /// file is, what was assumed about it, what it already lost, and last what
    /// the conversion will drop.
    ///
    /// The assumption comes before the losses because a fact and an assumption
    /// are both about the file in front of you, and a loss is about what you are
    /// about to give up. It also puts the line that matters most where a long
    /// list cannot bury it: the panel's last section is the one next to the
    /// action, and the units a file did not state are the difference between a
    /// model that is the right size and one that is not.
    pub fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        out.extend(self.facts.iter().cloned());
        out.extend(self.assumptions.iter().cloned());
        out.extend(self.losses.iter().cloned());
        out.extend(self.predicted.iter().cloned());
        out
    }

    pub fn is_empty(&self) -> bool {
        self.facts.is_empty() && self.assumptions.is_empty() && self.losses.is_empty() && self.predicted.is_empty()
    }
}

/// The panel for a mesh read from one extension and destined for another.
///
/// `report` is the report the read produced and `written` the report a write
/// produced, when one has happened. The reports are arguments because the notes
/// live there: the convention a file stated, an assumption made by the reader or
/// the writer, and the loss a writer recorded cannot be recovered from the mesh
/// alone.
pub fn panel(
    mesh: &Mesh,
    report: &Report,
    written: Option<&Report>,
    from_ext: &str,
    to_ext: &str,
) -> Panel {
    panel_in_view(mesh, report, written, from_ext, to_ext, None)
}

/// The same panel, for a caller that has a camera.
///
/// The facing-away count is a fact about a view, not about a mesh, so it appears
/// only here: a caller without a view gets the panel without that number rather
/// than a number computed against a default camera.
pub fn panel_in_view(
    mesh: &Mesh,
    report: &Report,
    written: Option<&Report>,
    from_ext: &str,
    to_ext: &str,
    view: Option<&View>,
) -> Panel {
    let mut panel = Panel::default();

    // The seam owns the paint list and the counts that come with it, so the panel
    // asks it rather than counting triangles twice. The view is the caller's: a
    // count against a default view is the answer for a camera nobody is looking
    // through, so when there is no view there is no count rather than a number
    // that would be believed about the wrong thing.
    if let Some(view) = view {
        let (_, stats) = paint_counted(mesh, view);
        panel.facts.push(format!(
            "{} triangles, {} drawn, {} facing away",
            stats.triangles, stats.drawn, stats.back_faces
        ));
    }

    let triangles = mesh.triangles.len();
    let vertices = mesh.positions.len();
    panel.facts.push(format!(
        "{triangles} triangle{}, {vertices} vertic{}",
        if triangles == 1 { "" } else { "es" },
        if vertices == 1 { "ex" } else { "es" }
    ));

    if mesh.parts.len() > 1 {
        let names: Vec<&str> = mesh.parts.iter().map(|p| p.name.as_str()).collect();
        panel.facts.push(format!("{} parts: {}", names.len(), names.join(", ")));
    } else if mesh.parts.len() == 1 && !mesh.parts[0].name.is_empty() {
        panel.facts.push(format!("one part: {}", mesh.parts[0].name));
    }

    panel.facts.push(match mesh.corner_normals {
        Some(_) => "a normal at every corner".to_string(),
        None => "no normals in the file".to_string(),
    });

    // What the file said about its numbers, if it said anything. A file that
    // said nothing gets no line: there is nothing to report and a line about
    // nothing is a line that teaches people to stop reading.
    if let Some(note) = report.notes.iter().find(|n| n.code == "convention.stated") {
        panel.facts.push(note.text.clone());
    }

    // The notes that are not losses and the notes that are, from both reports,
    // in the order they were made. The read report says what was assumed on the
    // way in and the write report what a conversion had to assume on the way
    // out; both belong in the same list, because they are the same sentence.
    for report in std::iter::once(report).chain(written) {
        for note in &report.notes {
            if note.code == "convention.assumed" {
                panel.assumptions.push(note.text.clone());
            } else if note.code == "convention" {
                panel.losses.push(note.text.clone());
            }
        }
    }

    for (side, row) in crate::scene::mesh::loss::rows(from_ext, to_ext) {
        if row.is_silent() {
            panel.predicted.push(format!("{}: {} (not announced by the format)", side.name(), row.what));
        } else {
            panel.predicted.push(format!("{}: {}", side.name(), row.what));
        }
    }

    panel
}
