//! The AutoCAD Color Index, as a rule rather than a table.
//!
//! A drawing states a colour as an index between 1 and 255, and something has to
//! turn that index into the three numbers a screen needs. Three published charts
//! disagree about those numbers, and they disagree because they are renderings of
//! one structure at different generations rather than statements of it: one puts
//! index 8 at 41,41,41 where the structure's fixed colour is 128,128,128, and
//! another's grey ramp runs 84 to 221 where the structure's runs 51 to 255.
//!
//! So this module carries the structure and computes the entry:
//!
//! - 1 to 9 are fixed: red, yellow, green, cyan, blue, magenta, white, dark grey
//!   at 128,128,128, light grey at 192,192,192. Index 7 is white on a dark
//!   background and black on a light one, which the file cannot state, so the
//!   caller passes the background it is drawing on.
//! - 10 to 249 are 24 hues fifteen degrees apart, ten shades each. Shades come in
//!   pairs: the even one is the hue at full saturation, the odd one the same hue at
//!   half saturation, and the pair is scaled by 1, 0.65, 0.5, 0.3 and 0.15 in turn,
//!   floored.
//! - 250 to 255 are a grey ramp: 51, 80, 105, 130, 190, 255.
//!
//! Where that came from, so it can be checked rather than taken: the structure and
//! the note that a published table departs from it in 26 entries (digit slips in
//! the darkest shades and an older grey ramp) are stated in `opendwg`'s
//! `bits/color.rs` above its `ACI_RGB` table, and the same rule is stated as a
//! generator in that crate's `scripts/gen-aci-palette.py`; the tier structure is
//! also stated in `jflib-dxf`'s `aci_rgb` documentation. All three read
//! 2026-12-08. This module's rule was checked against the published entries 10 to
//! 31, which it reproduces exactly, and against a chart of 248 entries read the
//! same day, where 243 agree within one least significant bit and the five that do
//! not are the grey ramp, which is the departure the structure predicts.
//!
//! Index 0 is not a colour: it means "take the colour of the block reference this
//! entity is inside", so it resolves before this module is reached and `rgb`
//! returns `None` for it. The same is true of the layer case, and neither of them
//! appears as an index because a file's colour field is one byte. If that field
//! ever widens, 256 means ByLayer and must not become a colour here either.

/// The background a drawing is being shown on. The file does not state it, so the
/// caller does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Background {
    Dark,
    Light,
}

/// The RGB an AutoCAD Color Index resolves to, or `None` for index 0.
///
/// `None` is not "draw it black": index 0 is ByBlock, and the caller resolves it
/// from the block reference the entity is inside before asking for a colour. A
/// caller that painted `None` as black would paint a block's contents wrongly.
pub fn rgb(index: u8, background: Background) -> Option<[u8; 3]> {
    match index {
        0 => None,
        1 => Some([255, 0, 0]),
        2 => Some([255, 255, 0]),
        3 => Some([0, 255, 0]),
        4 => Some([0, 255, 255]),
        5 => Some([0, 0, 255]),
        6 => Some([255, 0, 255]),
        7 => Some(match background {
            Background::Dark => [255, 255, 255],
            Background::Light => [0, 0, 0],
        }),
        8 => Some([128, 128, 128]),
        9 => Some([192, 192, 192]),
        10..=249 => Some(hue_shade(index - 10)),
        250..=255 => {
            let grey = GREYS.get((index - 250) as usize).copied().unwrap_or(255);
            Some([grey, grey, grey])
        }
    }
}

/// The grey ramp, 250 to 255.
const GREYS: [u8; 6] = [51, 80, 105, 130, 190, 255];

/// The value scale of each shade pair, as a fraction of 255: 1, 13/20, 1/2, 3/10,
/// 3/20. Kept as numerator and denominator so the arithmetic stays integer and the
/// floors are the floors the rule states.
const SCALES: [(u32, u32); 5] = [(1, 1), (13, 20), (1, 2), (3, 10), (3, 20)];

/// One entry of the 240-hue grid, from its offset from index 10.
fn hue_shade(offset: u8) -> [u8; 3] {
    let hue = u32::from(offset / 10) * 15;
    let shade = offset % 10;
    let (v_num, v_den) = SCALES.get((shade / 2) as usize).copied().unwrap_or((1, 1));
    let half = shade % 2 == 1;
    // Each channel as a fraction of 60: one is 60, one is 0, one is the sector's
    // remainder. Half saturation moves the low channels halfway to the high one,
    // which is what the odd shades are.
    let (r, g, b) = sector(hue);
    let c = |num: u32| -> u8 {
        let num = if half { 60 + num } else { num };
        let den = if half { 120 } else { 60 };
        ((255 * v_num * num) / (v_den * den)) as u8
    };
    [c(r), c(g), c(b)]
}

/// The three channels of a fully saturated, fully bright hue, in sixtieths.
fn sector(hue: u32) -> (u32, u32, u32) {
    let sector = hue / 60;
    let frac = hue % 60;
    match sector {
        0 => (60, frac, 0),
        1 => (60 - frac, 60, 0),
        2 => (0, 60, frac),
        3 => (0, 60 - frac, 60),
        4 => (frac, 0, 60),
        _ => (60, 0, 60 - frac),
    }
}
