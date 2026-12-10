//! The report panel: what a mesh is, what the chosen target cannot carry, and
//! what was adopted because the file did not say, as sentences a person reads.
//!
//! The paint list is not built here. It comes from the preview seam, which owns
//! the geometry, and this file owns the words: the two are separate because a
//! report and a picture are read by different people for different reasons.

use crate::scene::mesh::{Mesh, Report};
use crate::mesh_preview::{paint_counted, View};
#[cfg(test)]
use sigha_raster::draw::Cmd;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::mesh::{writer_convention_note, Convention, Format, UpAxis, Units};

    fn triangle(winding: [u32; 3], z: f64) -> Mesh {
        let mut m = Mesh::new(Convention::of(Format::Obj));
        m.positions = vec![[-1.0, -1.0, z], [1.0, -1.0, z], [0.0, 1.0, z]];
        m.triangles = vec![winding];
        m
    }

    fn points(cmd: &Cmd) -> [(f32, f32); 3] {
        match cmd {
            Cmd::Tri { p, .. } => *p,
            _ => [(0.0, 0.0); 3],
        }
    }

    #[test]
    fn a_triangle_facing_the_camera_draws_one_command_inside_the_view() {
        let mesh = triangle([0, 1, 2], 0.0);
        let view = View::default();
        let (cmds, stats) = paint_counted(&mesh, &view);
        assert_eq!(stats.drawn, 1);
        assert_eq!(stats.back_faces, 0);
        assert_eq!(cmds.len(), 1);
        for (x, y) in points(&cmds[0]) {
            assert!(x >= 0.0 && x <= view.width, "x {} is inside the view", x);
            assert!(y >= 0.0 && y <= view.height, "y {} is inside the view", y);
        }
    }

    #[test]
    fn a_triangle_facing_away_is_culled_and_counted() {
        let mesh = triangle([0, 2, 1], 0.0);
        let (cmds, stats) = paint_counted(&mesh, &View::default());
        assert_eq!(stats.back_faces, 1);
        assert_eq!(stats.drawn, 0);
        assert!(cmds.is_empty());
    }

    #[test]
    fn turning_culling_off_draws_the_back_face_too() {
        let mesh = triangle([0, 2, 1], 0.0);
        let view = View { cull: false, ..View::default() };
        let (cmds, stats) = paint_counted(&mesh, &view);
        assert_eq!(stats.drawn, 1);
        assert_eq!(cmds.len(), 1);
    }


    #[test]
    fn an_empty_mesh_draws_nothing() {
        let mesh = Mesh::new(Convention::of(Format::Obj));
        let (cmds, stats) = paint_counted(&mesh, &View::default());
        assert!(cmds.is_empty());
        assert_eq!(stats.triangles, 0);
    }

    fn two_parts() -> Mesh {
        let mut m = triangle([0, 1, 2], 0.0);
        m.parts = vec![
            crate::scene::mesh::Part { name: "lid".into(), first_triangle: 0, triangle_count: 1 },
            crate::scene::mesh::Part { name: "body".into(), first_triangle: 0, triangle_count: 1 },
        ];
        m
    }

    #[test]
    fn the_panel_says_what_the_mesh_is() {
        let mesh = two_parts();
        let report = Report::new(mesh.convention);
        let p = panel(&mesh, &report, None, "obj", "obj");
        assert!(p.facts.iter().any(|l| l.contains("1 triangle")), "triangles: {:?}", p.facts);
        assert!(p.facts.iter().any(|l| l.contains("2 parts: lid, body")), "parts: {:?}", p.facts);
        assert!(p.facts.iter().any(|l| l.contains("no normals")), "normals: {:?}", p.facts);
    }

    #[test]
    fn the_panel_names_what_the_target_cannot_carry() {
        let mesh = two_parts();
        let report = Report::new(mesh.convention);
        let p = panel(&mesh, &report, None, "obj", "stl");
        assert!(
            p.predicted.iter().any(|l| l.contains("part names")),
            "STL cannot carry part names: {:?}",
            p.predicted
        );
        let obj = panel(&mesh, &report, None, "obj", "obj");
        assert!(
            obj.predicted.iter().all(|l| !l.contains("part names")),
            "OBJ carries part names, so the panel must not claim otherwise: {:?}",
            obj.predicted
        );
    }

    /// The one test this whole type exists for: an assumption is not a loss and
    /// the two must not arrive in the same list, because a list a person reads
    /// as warnings cannot contain a value that was adopted.
    #[test]
    fn an_assumption_and_a_loss_arrive_in_different_lists() {
        let mesh = triangle([0, 1, 2], 0.0);
        let mut report = Report::new(Convention::of(Format::Gltf));
        writer_convention_note(
            &mut report,
            Convention { units: Units::Unspecified, up_axis: UpAxis::Unspecified, source: Format::Obj },
            Format::Gltf,
        );
        assert!(
            report.notes.iter().any(|n| n.code == "convention.assumed"),
            "the fixture has to have made an assumption"
        );
        let p = panel(&mesh, &report, None, "obj", "gltf");
        assert_eq!(p.assumptions.len(), 1, "one assumption, in its own list: {:?}", p.assumptions);
        assert!(
            p.assumptions[0].contains("assumption"),
            "the sentence has to say it is an assumption: {:?}",
            p.assumptions[0]
        );
        assert!(
            p.losses.iter().chain(p.predicted.iter()).all(|l| !l.contains("assumption")),
            "no assumption may appear in either loss list: {:?} {:?}",
            p.losses,
            p.predicted
        );
        assert!(
            !p.lines().iter().any(|l| l.contains("units were lost")),
            "nothing may claim units were lost: {:?}",
            p.lines()
        );
        // The assumption is the last of the file's own lines and comes before
        // any loss, so a long loss list cannot push it off the screen.
        let lines = p.lines();
        let at_assumption = lines.iter().position(|l| l.contains("assumption")).expect("the assumption is there");
        if let Some(at_loss) = lines.iter().position(|l| p.losses.contains(l) || p.predicted.contains(l)) {
            assert!(at_assumption < at_loss, "the assumption comes before the losses: {lines:?}");
        }
    }

    /// The conversion line calls this with both reports, so an assumption made
    /// on the way out lands in the same list as one made on the way in, and a
    /// conversion that assumed nothing has an empty list rather than a line
    /// saying so.
    #[test]
    fn an_assumption_made_by_the_writer_joins_the_same_list() {
        let mesh = triangle([0, 1, 2], 0.0);
        let read = Report::new(Convention::of(Format::Obj));
        let mut written = Report::new(Convention::of(Format::Gltf));
        writer_convention_note(
            &mut written,
            Convention { units: Units::Unspecified, up_axis: UpAxis::Unspecified, source: Format::Obj },
            Format::Gltf,
        );
        let p = panel(&mesh, &read, Some(&written), "obj", "gltf");
        assert_eq!(p.assumptions.len(), 1, "one assumption: {:?}", p.assumptions);
        assert!(p.assumptions[0].contains("assumption"));

        let quiet = panel(&mesh, &read, Some(&Report::new(Convention::of(Format::Obj))), "obj", "obj");
        assert!(quiet.assumptions.is_empty(), "nothing was assumed: {:?}", quiet.assumptions);
    }

    /// A loss the conversion already made is a report, and a row from the table
    /// is a prediction. The conversion line prints the first and assembles the
    /// second itself, so a panel that put them in one list would either lose one
    /// or print the other twice.
    #[test]
    fn a_loss_that_happened_is_reported_apart_from_the_prediction() {
        let mesh = triangle([0, 1, 2], 0.0);
        let read = Report::new(Convention::of(Format::Gltf));

        // The rule, first half: the label really changes hands, glTF says metres
        // and binary STL has no place to say it, so a loss is recorded and the
        // panel reports it beside the table's prediction rather than instead of it.
        let mut relabelled = Report::new(Convention::of(Format::StlBinary));
        writer_convention_note(&mut relabelled, Convention::of(Format::Gltf), Format::StlBinary);
        assert!(
            relabelled.has("convention"),
            "the label changed, so the loss is recorded"
        );
        let p = panel(&mesh, &read, Some(&relabelled), "gltf", "stl");
        assert_eq!(p.losses.len(), 1, "one loss happened: {:?}", p.losses);
        assert!(p.assumptions.is_empty(), "nothing was assumed: {:?}", p.assumptions);
        assert!(!p.predicted.is_empty(), "the table still predicts what STL drops");

        // The rule, second half: the same label on both sides is not a loss, and
        // the panel must not invent a line for it. This half is the one that was
        // missing, and it is why the old assertion could pass on a phrase.
        let mut unchanged = Report::new(Convention::of(Format::Obj));
        writer_convention_note(&mut unchanged, Convention::of(Format::Obj), Format::Obj);
        assert!(
            !unchanged.has("convention"),
            "nothing changed hands, so there is no loss"
        );
        let q = panel(&mesh, &read, Some(&unchanged), "obj", "obj");
        assert!(q.losses.is_empty(), "no loss, so no line: {:?}", q.losses);
    }

    /// The count in facts has to be the seam's number for the view the caller
    /// passed, and there must be no count at all when there is no view: a number
    /// produced against a default view is the answer for a camera nobody is
    /// looking through, and it would be believed about the wrong thing.
    #[test]
    fn the_facing_away_count_is_the_callers_view_or_absent() {
        let mut mesh = Mesh::new(Convention::of(Format::Obj));
        mesh.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        mesh.triangles = vec![[0, 1, 2]];
        let report = Report::new(Convention::of(Format::Obj));
        let view = View::default();
        let (_, stats) = paint_counted(&mesh, &view);
        let with = panel_in_view(&mesh, &report, None, "obj", "obj", Some(&view));
        let line = with
            .facts
            .iter()
            .find(|f| f.contains("facing away"))
            .expect("a view was given, so the count is there");
        assert!(
            line.contains(&stats.back_faces.to_string()),
            "the panel has to report the seam's number, got {line:?} for {}",
            stats.back_faces
        );
        let without = panel_in_view(&mesh, &report, None, "obj", "obj", None);
        assert!(
            !without.facts.iter().any(|f| f.contains("facing away")),
            "no view, so no count: {:?}",
            without.facts
        );
    }
}
