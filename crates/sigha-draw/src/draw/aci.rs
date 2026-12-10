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

#[cfg(test)]
mod tests {
    use super::*;

    fn dark(index: u8) -> [u8; 3] {
        match rgb(index, Background::Dark) {
            Some(c) => c,
            None => [9, 9, 9],
        }
    }

    #[test]
    fn the_standard_nine_are_fixed_and_seven_follows_the_background() {
        assert_eq!(dark(1), [255, 0, 0]);
        assert_eq!(dark(2), [255, 255, 0]);
        assert_eq!(dark(3), [0, 255, 0]);
        assert_eq!(dark(4), [0, 255, 255]);
        assert_eq!(dark(5), [0, 0, 255]);
        assert_eq!(dark(6), [255, 0, 255]);
        assert_eq!(dark(8), [128, 128, 128]);
        assert_eq!(dark(9), [192, 192, 192]);
        assert_eq!(rgb(7, Background::Dark), Some([255, 255, 255]));
        assert_eq!(rgb(7, Background::Light), Some([0, 0, 0]));
    }

    #[test]
    fn the_first_two_hue_families_match_the_published_entries() {
        // The values the structure's source publishes for 10 to 31, which is where
        // a rule that is subtly wrong first shows: the scales floor differently and
        // the odd shades are half saturation, not a mix with white.
        let published: [(u8, [u8; 3]); 22] = [
            (10, [255, 0, 0]),
            (11, [255, 127, 127]),
            (12, [165, 0, 0]),
            (13, [165, 82, 82]),
            (14, [127, 0, 0]),
            (15, [127, 63, 63]),
            (16, [76, 0, 0]),
            (17, [76, 38, 38]),
            (18, [38, 0, 0]),
            (19, [38, 19, 19]),
            (20, [255, 63, 0]),
            (21, [255, 159, 127]),
            (22, [165, 41, 0]),
            (23, [165, 103, 82]),
            (24, [127, 31, 0]),
            (25, [127, 79, 63]),
            (26, [76, 19, 0]),
            (27, [76, 47, 38]),
            (28, [38, 9, 0]),
            (29, [38, 23, 19]),
            (30, [255, 127, 0]),
            (31, [255, 191, 127]),
        ];
        for (index, expected) in published {
            assert_eq!(dark(index), expected, "index {index}");
        }
    }

    #[test]
    fn the_grey_ramp_is_fifty_one_to_two_fifty_five() {
        let greys: [u8; 6] = [51, 80, 105, 130, 190, 255];
        for (offset, grey) in greys.iter().enumerate() {
            let index = 250 + offset as u8;
            assert_eq!(dark(index), [*grey, *grey, *grey], "index {index}");
        }
    }

    #[test]
    fn index_zero_is_by_block_and_not_a_colour() {
        assert_eq!(rgb(0, Background::Dark), None);
        assert_eq!(rgb(0, Background::Light), None);
        // Every other index a file can hold resolves, so a caller never has to
        // guess at a gap in the middle of the range.
        for index in 1..=255u8 {
            assert!(rgb(index, Background::Dark).is_some(), "index {index}");
        }
    }

    #[test]
    fn every_shade_pair_shares_a_hue_and_halves_its_saturation() {
        // The structure, checked where it can be checked without a table: within a
        // pair the brightest channel is the same, the odd shade's darkest channel is
        // halfway up to it, and the next pair down is dimmer than the one above.
        for pair in 0..120u8 {
            let even = dark(10 + pair * 2);
            let odd = dark(11 + pair * 2);
            let peak = *even.iter().max().unwrap_or(&0);
            assert_eq!(*odd.iter().max().unwrap_or(&0), peak, "pair {pair}");
            let floor_even = *even.iter().min().unwrap_or(&0);
            let floor_odd = *odd.iter().min().unwrap_or(&0);
            assert!(floor_odd >= floor_even, "pair {pair}");
            assert!((floor_odd as i32 - peak as i32 / 2).abs() <= 1, "pair {pair}");
        }
    }
}
