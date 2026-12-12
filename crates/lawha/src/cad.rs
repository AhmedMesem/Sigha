//! The pane that puts a drawing on the screen.
//!
//! A drawing is not a picture: it is geometry in a unit, on layers, at a scale
//! somebody chose. So the pane holds the drawing itself and a [`View`] that says
//! which part of it the window is looking at, and it paints the view's quads as
//! two triangles each, because the window's command set has no stroked segment.
//!
//! Nothing here decides what a drawing means. The reader decides what the file
//! holds, the view decides where a point lands, and this file decides only that a
//! quad is two triangles and that the background is painted under them.
//!
//! Colours are resolved through the layer, at the moment of painting, against the
//! background the pane is drawn on: index 7 is black on a light background and
//! white on a dark one, which is the one colour in the index that depends on the
//! page it is drawn on.

use std::sync::{Arc, Mutex};

use sigha_raster::draw::Cmd;
use super::tree::{Constraints, Ctx, Node, Size, Widget};
use fileconv::draw::{Drawing, aci::Background, view::View};

/// The margin a fitted view leaves around the drawing, in device pixels.
pub const MARGIN_PX: f64 = 24.0;

/// A drawing, the view onto it, and the page it is drawn on.
pub struct CadPane {
    /// The drawing itself. Shared rather than copied: a frame must not clone a
    /// drawing of ten thousand entities to paint it.
    pub drawing: Arc<Drawing>,
    /// The centre and the zoom. The width and height are the pane's, not this
    /// field's, because the pane is measured at layout time and this is not.
    pub view: View,
    /// The background, as the command set wants it: premultiplied-free RGBA.
    pub page: [f32; 4],
    /// The same background as the palette needs it, because index 7 depends on it.
    pub background: Background,
    /// How wide a line is on screen, in device pixels. This is the width the view
    /// offsets each segment by, and it is a screen quantity: a hairline stays a
    /// hairline when the drawing is zoomed.
    pub line_px: f64,
    /// What the last pass could not do exactly, if anything, for the window's own
    /// status line. The paint takes `&self`, so it is written through a shared
    /// handle rather than back into the pane: a note the drawing produced belongs
    /// on screen, not in a comment.
    pub note: Arc<Mutex<Option<String>>>,
}

impl CadPane {
    /// A pane showing the whole drawing, fitted to the size it is given.
    pub fn new(drawing: Arc<Drawing>, width: f64, height: f64, page: [f32; 4], background: Background) -> CadPane {
        CadPane::new_noting(drawing, width, height, page, background, Arc::new(Mutex::new(None)))
    }

    /// The same pane, writing its note into a handle the caller already holds.
    pub fn new_noting(
        drawing: Arc<Drawing>,
        width: f64,
        height: f64,
        page: [f32; 4],
        background: Background,
        note: Arc<Mutex<Option<String>>>,
    ) -> CadPane {
        // The drawn bound, not the definitions' bound: a block placed away from its
        // definition would otherwise be fitted to a rectangle it does not occupy.
        // Measured with the face, so a title that runs past the last stroke is
        // inside the canvas rather than cut off at its right edge.
        let face = crate::draw_export::text_face().map(|t| &t.font);
        let extents = drawing
            .drawn_extents_with_face(face)
            .or(drawing.extents)
            .unwrap_or(([0.0, 0.0], [1.0, 1.0]));
        let view = View::fit(extents, width.max(1.0), height.max(1.0), MARGIN_PX);
        CadPane { drawing, view, page, background, line_px: 1.0, note }
    }

    /// The stored view measured against the size the pane actually got.
    ///
    /// A pane is measured at layout time and painted at frame time, and the paint
    /// takes `&self`, so the size is applied here rather than written back: the
    /// centre and the zoom are the state, and the window is what it is this frame.
    pub fn view_at(&self, size: Size) -> View {
        View { width: size.w.max(1.0) as f64, height: size.h.max(1.0) as f64, ..self.view }
    }

    /// How many quads this pane draws at a size: the number a person sees as
    /// segments, and the number to quote when asking whether a frame is fast.
    pub fn quads_at(&self, size: Size) -> usize {
        self.view_at(size).strokes_weighted(&self.drawing, self.line_px).len()
    }

    /// Everything this pane draws, in draw order: the page, then two triangles
    /// per quad.
    ///
    /// Separate from [`Widget::paint`] because it needs no context, no glyph atlas
    /// and no clip: what lands on the screen is a function of the drawing, the view
    /// and the pane's size, and a test can hold all three.
    pub fn commands(&self, size: Size) -> Vec<Cmd> {
        let mut notes = Vec::new();
        let cmds = page_commands_noting(
            &self.drawing,
            &self.view_at(size),
            size,
            self.page,
            self.background,
            self.line_px,
            &mut notes,
        );
        if let Ok(mut slot) = self.note.lock() {
            *slot = notes.into_iter().next();
        }
        cmds
    }
}

/// The commands a drawing becomes on a page of a given size.
///
/// Free of the widget so that an export can produce the same page the window
/// shows: a drawing exported by a second path is a drawing that will disagree
/// with the one on screen, and the disagreement will be found by a user.
pub fn page_commands(
    drawing: &Drawing,
    view: &View,
    size: Size,
    page: [f32; 4],
    background: Background,
    line_px: f64,
) -> Vec<Cmd> {
    page_commands_noting(drawing, view, size, page, background, line_px, &mut Vec::new())
}

/// The same commands, and a note in `notes` for what the pass could not do
/// exactly: the dash walk's piece budget, when a drawing asks for more dashes than
/// one pass may cut.
pub fn page_commands_noting(
    drawing: &Drawing,
    view: &View,
    size: Size,
    page: [f32; 4],
    background: Background,
    line_px: f64,
    notes: &mut Vec<String>,
) -> Vec<Cmd> {
    let face = crate::draw_export::text_face().map(|t| &t.font);
    // Each span at the width the drawing states, floored at one device pixel.
    let strokes = view.strokes_weighted_noting(drawing, line_px, notes);
    let rects = view.text_rects(drawing, face);
    let mut out = Vec::with_capacity(1 + strokes.len() + rects.len());
    out.push(Cmd::Rect { x: 0.0, y: 0.0, w: size.w, h: size.h, color: page });
    for (layer, color, quad) in strokes {
        let [r, g, b] = drawing.ink(layer, color, background);
        let ink = [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0];
        let p = [
            (quad[0][0] as f32, quad[0][1] as f32),
            (quad[1][0] as f32, quad[1][1] as f32),
            (quad[2][0] as f32, quad[2][1] as f32),
            (quad[3][0] as f32, quad[3][1] as f32),
        ];
        // One primitive per span. Two triangles are composited over each other
        // rather than accumulated, so a stroke one pixel wide reads 0.75 in the
        // column it crosses instead of 1.0: a quad has no shared edge to double.
        out.push(Cmd::Quad { p, color: ink });
    }
    // Text last, so a label sits over the line it annotates.
    for (layer, color, r) in rects {
        let [red, g, b] = drawing.ink(layer, color, background);
        out.push(Cmd::Rect {
            x: r[0] as f32,
            y: r[1] as f32,
            w: r[2] as f32,
            h: r[3] as f32,
            color: [red as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0],
        });
    }
    out
}

impl Widget for CadPane {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node { widget: self, size: Size { w: c.max_w, h: c.max_h }, children: Vec::new() }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        if ctx.clipped_out((origin.0, origin.1, node.size.w, node.size.h)) {
            return;
        }
        // The commands are in the pane's own coordinates, so the origin is applied
        // by translating what the pane produced rather than by moving the drawing.
        for cmd in self.commands(node.size) {
            out.push(match cmd {
                Cmd::Rect { x, y, w, h, color } => {
                    Cmd::Rect { x: x + origin.0, y: y + origin.1, w, h, color }
                }
                Cmd::Tri { p, color } => Cmd::Tri {
                    p: [
                        (p[0].0 + origin.0, p[0].1 + origin.1),
                        (p[1].0 + origin.0, p[1].1 + origin.1),
                        (p[2].0 + origin.0, p[2].1 + origin.1),
                    ],
                    color,
                },
                Cmd::Quad { p, color } => Cmd::Quad {
                    p: [
                        (p[0].0 + origin.0, p[0].1 + origin.1),
                        (p[1].0 + origin.0, p[1].1 + origin.1),
                        (p[2].0 + origin.0, p[2].1 + origin.1),
                        (p[3].0 + origin.0, p[3].1 + origin.1),
                    ],
                    color,
                },
                other => other,
            });
        }
    }
}
