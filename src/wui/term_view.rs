// The terminal's view: a grid of fixed cells, drawn with the mono face. One
// glyph quad per cell, which is what the text engine already does per glyph, so
// nothing new is needed in the renderer.
//
// The grid itself lives in crate::vt; this file only reads it. That split is
// what lets the proof run the same grid through the same painting code with no
// window at all.

use std::cell::RefCell;
use std::rc::Rc;

use super::draw::Cmd;
use super::text::TextEngine;
use super::theme;
use super::tree::{Constraints, Ctx, Node, Size, Widget};
use crate::vt::{Cell, Grid, DEFAULT_BG, DEFAULT_FG, FLAG_BOLD, FLAG_HIDDEN, FLAG_REVERSE, FLAG_STRIKE, FLAG_UNDERLINE, WIDE_TAIL};

/// The size the grid is measured at. Small enough to fit a lot of columns,
/// large enough that a descender is not a smudge.
pub const TERM_PX: f32 = 14.0;

/// The face the grid draws with, as TextEngine indexes it.
const MONO_FACE: u8 = 2;

pub struct TermView {
    pub grid: Rc<RefCell<Grid>>,
    pub id: u64,
    pub focused: bool,
    /// Solid while the terminal has focus; the blink is a later item because it
    /// needs a timer and the loop repaints only when something changes.
    pub cursor_on: bool,
    /// Rows scrolled back from the live screen. Zero is the bottom, where the
    /// cursor is; anything above it shows what the terminal kept.
    pub scroll: usize,
    /// Where the grid was last drawn and how big a cell is: origin x, origin y,
    /// width, height, advance, line. A pointer arrives in window coordinates, so
    /// the event path needs the rectangle the paint used rather than a second
    /// guess at the layout.
    pub rect: Rc<std::cell::Cell<(f32, f32, f32, f32, f32, f32)>>,
    /// The selection, in the grid's own coordinates. The paint marks the cells
    /// it covers and a copy reads the same cells through the same map, so the
    /// highlight cannot name one set of cells and the clipboard another.
    pub sel: Rc<RefCell<Option<crate::wui::term_sel::Sel>>>,
}

impl TermView {
    /// How many columns and rows fit in a rectangle at the current text size.
    pub fn fit(engine: &TextEngine, w: f32, h: f32) -> Option<(usize, usize)> {
        let (adv, line) = engine.mono_cell(TERM_PX)?;
        if adv <= 0.0 || line <= 0.0 {
            return None;
        }
        Some((
            (w / adv).floor().max(1.0) as usize,
            (h / line).floor().max(1.0) as usize,
        ))
    }
}

impl Widget for TermView {
    fn layout<'w>(&'w self, _ctx: &mut Ctx, c: Constraints) -> Node<'w> {
        Node {
            widget: self,
            size: Size { w: c.max_w, h: c.max_h },
            children: Vec::new(),
        }
    }

    fn paint(&self, ctx: &mut Ctx, node: &Node, origin: (f32, f32), out: &mut Vec<Cmd>) {
        ctx.hit(self.id, (origin.0, origin.1, node.size.w, node.size.h));
        let bg = theme::BG_SUNKEN;
        out.push(Cmd::Rect {
            x: origin.0,
            y: origin.1,
            w: node.size.w,
            h: node.size.h,
            color: rgb4(bg),
        });
        let grid = self.grid.borrow();
        let Some((adv, line)) = ctx.engine.mono_cell(TERM_PX) else {
            // No face that can hold a grid: the app says so before it opens a
            // terminal, so an empty surface here is the honest floor.
            return;
        };
        let Some(ascent) = ctx.engine.mono_ascent(TERM_PX) else { return };
        self.rect.set((origin.0, origin.1, node.size.w, node.size.h, adv, line));
        let fg_default = rgb4(theme::TEXT_PRIMARY);
        let bg_default = rgb4(bg);
        let sel_bg = rgb4(theme::BG_SELECTED);
        let sel = self.sel.borrow();
        let (rows_visible, cols_visible) = (
            (node.size.h / line).floor().max(0.0) as usize,
            (node.size.w / adv).floor().max(0.0) as usize,
        );
        // Everything kept, not only the live screen: with a scroll offset the
        // view starts that many rows above the bottom.
        let top = grid.kept_rows().saturating_sub(rows_visible + self.scroll);
        for row in 0..rows_visible {
            let Some(cells) = grid.kept_line(top + row) else { break };
            // Shape the row as a run and draw one glyph per cell: the joining
            // forms are decided by the neighbours, which a cell cannot see on
            // its own. shape_run_cells keeps one character per cell, so the
            // column index still names the glyph.
            let row_text: String = cells.iter().map(|c| c.ch).collect();
            let shaped: Vec<char> = crate::shape::shape_run_cells(&row_text).chars().collect();
            // Visual cell v holds the logical column drawn there. A right-to-left
            // run is laid right to left, which is the only place the order of the
            // cells changes: the grid, the cursor and the wrap stay logical.
            let order = crate::shape::visual_columns(&row_text);
            let y = origin.1 + row as f32 * line;
            for vis in 0..cols_visible.min(cells.len()) {
                let Some(&(col, rtl)) = order.get(vis) else { continue };
                let Some(&cell) = cells.get(col) else { continue };
                if cell.ch == WIDE_TAIL {
                    continue;
                }
                let x = origin.0 + vis as f32 * adv;
                let wide = crate::vt::char_width(cell.ch) == 2;
                let cell_w = if wide { adv * 2.0 } else { adv };
                let (fg, cell_bg) = self.colours(cell, fg_default, bg_default);
                if cell_bg != bg_default {
                    out.push(Cmd::Rect { x, y, w: adv, h: line, color: cell_bg });
                }
                // The selection is marked after the cell's own background, so it
                // is visible on a cell a program painted itself, and before the
                // glyph, so the character sits on the highlight.
                if let Some(s) = sel.as_ref() {
                    // A click that did not move is not a selection: marking one
                    // cell after every click would leave a highlight nobody
                    // asked for, and the next click would look like a change.
                    if !s.is_empty() && s.has(top + row, col) {
                        out.push(Cmd::Rect { x, y, w: cell_w, h: line, color: sel_bg });
                    }
                }
                if cell.attrs.flags & FLAG_HIDDEN != 0 {
                    continue;
                }
                let mut ch = shaped.get(col).copied().unwrap_or(cell.ch);
                if rtl {
                    ch = crate::base::bidi::mirror(ch).unwrap_or(ch);
                }
                if ch != ' ' {
                    draw_glyph(ctx, out, ch, x, y + ascent, fg, cell.attrs.flags);
                }
                if let Some(mark) = cell.mark {
                    draw_glyph(ctx, out, mark, x, y + ascent, fg, cell.attrs.flags);
                }
                if cell.attrs.flags & FLAG_UNDERLINE != 0 {
                    out.push(Cmd::Rect {
                        x,
                        y: y + line - 1.5,
                        w: cell_w,
                        h: 1.0,
                        color: fg,
                    });
                }
                if cell.attrs.flags & FLAG_STRIKE != 0 {
                    out.push(Cmd::Rect {
                        x,
                        y: y + ascent * 0.65,
                        w: cell_w,
                        h: 1.0,
                        color: fg,
                    });
                }
            }
        }
        // The cursor is a filled cell with the character redrawn in the
        // background colour, which is what a block cursor looks like.
        if self.focused && self.cursor_on && self.scroll == 0 {
            let (r, c) = (grid.cursor_row, grid.cursor_col);
            if r < rows_visible && c < cols_visible {
                // The cursor sits on a logical cell, so it is drawn wherever that
                // cell was put: a reordered line must not move the cursor off the
                // character it is on.
                let cursor_row: String = grid
                    .line(r)
                    .map(|cells| cells.iter().map(|c| c.ch).collect())
                    .unwrap_or_default();
                let order = crate::shape::visual_columns(&cursor_row);
                let vis = crate::shape::visual_cell_of(&order, c);
                let x = origin.0 + vis as f32 * adv;
                let y = origin.1 + r as f32 * line;
                out.push(Cmd::Rect { x, y, w: adv, h: line, color: fg_default });
                if let Some(cells) = grid.line(r) {
                    if let Some(cell) = cells.get(c) {
                        if cell.ch != ' ' && cell.ch != WIDE_TAIL {
                            let shaped: Vec<char> =
                                crate::shape::shape_run_cells(&cursor_row).chars().collect();
                            let ch = shaped.get(c).copied().unwrap_or(cell.ch);
                            draw_glyph(ctx, out, ch, x, y + ascent, bg_default, 0);
                        }
                    }
                }
            }
        }
    }
}

impl TermView {
    fn colours(&self, cell: Cell, fg_default: [f32; 4], bg_default: [f32; 4]) -> ([f32; 4], [f32; 4]) {
        let mut fg = colour_of(cell.attrs.fg, fg_default);
        let mut bg = colour_of(cell.attrs.bg, bg_default);
        if cell.attrs.flags & FLAG_REVERSE != 0 {
            std::mem::swap(&mut fg, &mut bg);
        }
        (fg, bg)
    }
}

/// A cell's colour: the theme's own for the two defaults, the bytes themselves
/// for a direct colour, and the palette for an index.
fn colour_of(v: u32, default: [f32; 4]) -> [f32; 4] {
    if v == DEFAULT_FG || v == DEFAULT_BG {
        return default;
    }
    if crate::vt::is_rgb(v) {
        return [
            ((v >> 16) & 0xff) as f32 / 255.0,
            ((v >> 8) & 0xff) as f32 / 255.0,
            (v & 0xff) as f32 / 255.0,
            1.0,
        ];
    }
    palette_rgba(v)
}

fn draw_glyph(
    ctx: &mut Ctx,
    out: &mut Vec<Cmd>,
    c: char,
    x: f32,
    baseline: f32,
    color: [f32; 4],
    flags: u8,
) {
    let Some(gid) = ctx.engine.mono_gid(c).or_else(|| ctx.engine.mono_gid('\u{FFFD}')) else {
        return;
    };
    let raster = ctx.engine.glyph_raster(MONO_FACE, gid, TERM_PX, ctx.scale);
    if raster.w == 0 || raster.h == 0 {
        return;
    }
    let key = TextEngine::glyph_key(MONO_FACE, gid, TERM_PX, ctx.scale);
    let (tex, uv, uploaded) = ctx.sink.upload_glyph(key, &raster);
    if uploaded {
        ctx.uploads += 1;
    }
    let inv = 1.0 / ctx.scale;
    let gx = x + raster.x_off * inv;
    let gy = baseline + raster.y_off * inv;
    let w = raster.w as f32 * inv;
    let h = raster.h as f32 * inv;
    out.push(Cmd::Image { tex, src: uv, x: gx, y: gy, w, h, color });
    if flags & FLAG_BOLD != 0 {
        // No bold face is promised on every machine, so bold is the same glyph
        // drawn once more, a hair to the right. A terminal that refused to show
        // bold at all would lose the only weight most prompts use.
        out.push(Cmd::Image { tex, src: uv, x: gx + 0.6, y: gy, w, h, color });
    }
}

fn rgb4(c: [u8; 4]) -> [f32; 4] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        c[3] as f32 / 255.0,
    ]
}

/// The 256-colour palette: sixteen chosen to sit with the theme, the 6x6x6 cube
/// and the greys generated from the index. Generated rather than written out,
/// because a table of 240 rows is a table of 240 chances to be wrong.
pub fn palette(i: u32) -> [u8; 3] {
    const BASE: [[u8; 3]; 16] = [
        [0x1B, 0x1B, 0x22],
        [0xD9, 0x53, 0x4F],
        [0x8E, 0xC0, 0x5A],
        [0xD8, 0xB0, 0x4E],
        [0x5A, 0x9B, 0xD8],
        [0xB2, 0x7C, 0xD8],
        [0x4E, 0xB6, 0xC0],
        [0xC8, 0xC8, 0xD0],
        [0x6C, 0x70, 0x86],
        [0xF0, 0x7A, 0x76],
        [0xAE, 0xE0, 0x7A],
        [0xF0, 0xCE, 0x6E],
        [0x7A, 0xBB, 0xF8],
        [0xD2, 0x9C, 0xF8],
        [0x6E, 0xD6, 0xE0],
        [0xF4, 0xF4, 0xF8],
    ];
    match i {
        0..=15 => BASE[i as usize],
        16..=231 => {
            let n = i - 16;
            [cube(n / 36), cube((n % 36) / 6), cube(n % 6)]
        }
        232..=255 => {
            let v = 8 + (i - 232) * 10;
            [v as u8, v as u8, v as u8]
        }
        _ => [0, 0, 0],
    }
}

fn cube(v: u32) -> u8 {
    if v == 0 { 0 } else { (55 + v * 40) as u8 }
}

fn palette_rgba(i: u32) -> [f32; 4] {
    let c = palette(i);
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0]
}

#[cfg(test)]
mod tests {
    use super::palette;

    #[test]
    fn the_palette_covers_the_cube_and_the_greys() {
        assert_eq!(palette(0), [0x1B, 0x1B, 0x22]);
        assert_eq!(palette(16), [0, 0, 0]);
        assert_eq!(palette(231), [255, 255, 255]);
        assert_eq!(palette(232), [8, 8, 8]);
        assert_eq!(palette(255), [238, 238, 238]);
        assert_eq!(palette(196), [255, 0, 0]);
    }
}
