//! The window's sizes in points, and the display scale they are read at.
//!
//! Why points and not device pixels: a size written in device pixels is right on
//! the display it was written on and wrong on the next one. Every size here is a
//! number of points, and the one place a point becomes a device pixel is
//! [`Scale::px`] or [`Scale::whole`] at the moment of drawing. This module is not
//! [`crate::unit`]: that one is what a file declares about a document, this one is
//! what a display declares about a window, and the two never convert into each
//! other.
//!
//! The ladder is closed and named. A call site that wants 19 points is a call site
//! that will want 18 next week, so it asks for a step instead, and a step it does
//! not find is a change to this file rather than a number at the call site.
//!
//! Each step is derived from something already in the tree rather than picked:
//!
//! - [`Step::Micro`] 2, half the grid: the thinnest gap that still shows beside a
//!   hairline border.
//! - [`Step::Tight`] 4, the grid itself: the least space at which two strokes do
//!   not read as one.
//! - [`Step::Small`] 8, the gap the tree already uses most: the panel gap and the
//!   menu padding.
//! - [`Step::Base`] 12, where three independent constants meet: the smallest
//!   legible type size, the smallest icon raster the icon tests cover, and the row
//!   radius and edge inset.
//! - [`Step::Medium`] 16, the icon design grid, and the float and page padding.
//! - [`Step::Large`] 24, the largest icon raster the icon tests cover, and one
//!   toolbar row.
//! - [`Step::XLarge`] 32 and [`Step::XXLarge`] 48, two and three times the icon
//!   grid: margin and padding rhythm at the large end.
//!
//! The display scale is a runtime value, not a constant: a window dragged between
//! two monitors changes it, so anything that caches a device-pixel size has to key
//! that cache on [`Scale::generation`], which moves exactly when the ratio moves.

use std::fmt;

/// One of the eight sizes the window draws at, in points.
///
/// Ordered from the smallest to the largest, so a comparison of two steps is a
/// comparison of their sizes and [`Step::ALL`] is the ladder in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    /// 2 points: a gap below the grid, for insets and hairlines.
    Micro,
    /// 4 points: the grid.
    Tight,
    /// 8 points: the usual gap between two panels or menu items.
    Small,
    /// 12 points: the smallest legible type size and the smallest icon raster.
    Base,
    /// 16 points: the icon design grid, and the bar's icon size.
    Medium,
    /// 24 points: the largest icon raster, and one toolbar row.
    Large,
    /// 32 points: two icon grids, for margin rhythm.
    XLarge,
    /// 48 points: three icon grids, the widest padding the window uses.
    XXLarge,
}

impl Step {
    /// Every step, smallest first.
    pub const ALL: [Step; 8] = [
        Step::Micro,
        Step::Tight,
        Step::Small,
        Step::Base,
        Step::Medium,
        Step::Large,
        Step::XLarge,
        Step::XXLarge,
    ];

    /// The size this step names, in points.
    pub const fn points(self) -> f32 {
        match self {
            Step::Micro => 2.0,
            Step::Tight => 4.0,
            Step::Small => 8.0,
            Step::Base => 12.0,
            Step::Medium => 16.0,
            Step::Large => 24.0,
            Step::XLarge => 32.0,
            Step::XXLarge => 48.0,
        }
    }

    /// The step's name, for a log line or a test failure.
    pub const fn name(self) -> &'static str {
        match self {
            Step::Micro => "Micro",
            Step::Tight => "Tight",
            Step::Small => "Small",
            Step::Base => "Base",
            Step::Medium => "Medium",
            Step::Large => "Large",
            Step::XLarge => "XLarge",
            Step::XXLarge => "XXLarge",
        }
    }

    /// The step's place on the ladder, smallest first.
    pub const fn index(self) -> usize {
        match self {
            Step::Micro => 0,
            Step::Tight => 1,
            Step::Small => 2,
            Step::Base => 3,
            Step::Medium => 4,
            Step::Large => 5,
            Step::XLarge => 6,
            Step::XXLarge => 7,
        }
    }

    /// This step's size in device pixels at `scale`, unsnapped.
    pub fn px(self, scale: Scale) -> f32 {
        scale.px(self.points())
    }

    /// This step's size in whole device pixels at `scale`.
    ///
    /// This is what an icon raster and a text size are built from: a fractional
    /// box blurs a glyph and blurs an icon, and no ladder tuning fixes that.
    pub fn whole(self, scale: Scale) -> i32 {
        scale.whole(self.points())
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Device pixels per point for the display a window is on, and the count of how
/// many times it has changed.
///
/// Built from what the platform reports: a DPI over 96, or the display's own
/// scale. [`Scale::new`] refuses a ratio that is not a positive finite number
/// rather than clamping it, because a window drawn at a made-up scale is worse
/// than a window that says its scale is unusable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    ratio: f32,
    generation: u32,
}

impl Scale {
    /// A scale of one device pixel per point, the first generation.
    pub const ONE: Scale = Scale { ratio: 1.0, generation: 0 };

    /// The scale for `ratio` device pixels per point, or `None` when the ratio is
    /// zero, negative, or not a number.
    pub fn new(ratio: f32) -> Option<Scale> {
        if ratio.is_finite() && ratio > 0.0 {
            Some(Scale { ratio, generation: 0 })
        } else {
            None
        }
    }

    /// The same scale moved to `ratio`, carrying the generation forward.
    ///
    /// The generation stays put when the ratio does not move, so a caller that
    /// re-reads the display every frame does not throw its caches away every
    /// frame. `None` for a ratio [`Scale::new`] refuses, and the caller keeps the
    /// scale it had.
    pub fn with_ratio(self, ratio: f32) -> Option<Scale> {
        if !(ratio.is_finite() && ratio > 0.0) {
            return None;
        }
        if ratio == self.ratio {
            return Some(self);
        }
        Some(Scale { ratio, generation: self.generation.wrapping_add(1) })
    }

    /// Device pixels per point.
    pub fn ratio(self) -> f32 {
        self.ratio
    }

    /// How many times this scale has changed since it was first built.
    ///
    /// A cache of anything measured in device pixels stores this beside its
    /// entry and rebuilds when it differs. Without it the window is correct until
    /// it is dragged to the other monitor.
    pub fn generation(self) -> u32 {
        self.generation
    }

    /// `points` in device pixels, unsnapped.
    pub fn px(self, points: f32) -> f32 {
        points * self.ratio
    }

    /// `points` in whole device pixels, rounded to the nearest one.
    pub fn whole(self, points: f32) -> i32 {
        self.px(points).round() as i32
    }

    /// A box given in points, as whole device pixels, snapped by its edges.
    ///
    /// The two edges are rounded and the size comes from them, not the other way
    /// round: rounding a position and a width separately leaves a one pixel gap
    /// or a one pixel overlap wherever two boxes meet.
    pub fn whole_box(self, x: f32, y: f32, w: f32, h: f32) -> [i32; 4] {
        let x0 = self.whole(x);
        let y0 = self.whole(y);
        let x1 = self.whole(x + w);
        let y1 = self.whole(y + h);
        [x0, y0, x1 - x0, y1 - y0]
    }
}

// expect_used and panic are allowed in this module's tests because each one
// carries a message that says what failed; unwrap_used and indexing_slicing are
// not allowed here, and the sites that had them check instead.
#[allow(clippy::expect_used, clippy::panic)]
#[cfg(test)]
mod tests {
    use super::{Scale, Step};

    #[test]
    fn the_ladder_is_these_eight_sizes_in_this_order() {
        let sizes: Vec<f32> = Step::ALL.iter().map(|s| s.points()).collect();
        assert_eq!(sizes, vec![2.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0]);
        for pair in Step::ALL.windows(2) {
            let [a, b] = pair else { continue };
            assert!(a.points() < b.points(), "{a} is not smaller than {b}");
            assert_eq!(a.index() + 1, b.index(), "{b} is not next after {a}");
        }
    }

    #[test]
    fn a_step_is_the_same_size_in_points_at_every_scale() {
        let one = Scale::new(1.0).expect("1 is a usable ratio");
        let two = Scale::new(2.0).expect("2 is a usable ratio");
        assert_eq!(Step::Medium.px(one), 16.0);
        assert_eq!(Step::Medium.px(two), 32.0);
        assert_eq!(Step::Medium.points(), 16.0);
        assert_eq!(Step::Base.whole(two), 24);
    }

    #[test]
    fn the_generation_moves_when_the_ratio_moves_and_not_otherwise() {
        let a = Scale::new(1.0).expect("1 is a usable ratio");
        let same = a.with_ratio(1.0).expect("1 is a usable ratio");
        assert_eq!(same.generation(), a.generation(), "re-reading the same display moved the generation");
        let moved = a.with_ratio(1.25).expect("1.25 is a usable ratio");
        assert_eq!(moved.generation(), a.generation() + 1);
        let back = moved.with_ratio(1.0).expect("1 is a usable ratio");
        assert_eq!(back.generation(), a.generation() + 2, "going back is a change too");
        assert!(Scale::new(0.0).is_none());
        assert!(Scale::new(-1.0).is_none());
        assert!(Scale::new(f32::NAN).is_none());
        assert!(a.with_ratio(f32::INFINITY).is_none());
    }

    #[test]
    fn a_cache_filled_before_the_scale_moved_is_filled_again_after() {
        // The shape every device-pixel cache in the window has: the raster and
        // the generation it was built under.
        struct Raster {
            generation: u32,
            size: i32,
            built: u32,
        }
        impl Raster {
            fn get(&mut self, step: Step, scale: Scale) -> i32 {
                if self.generation != scale.generation() || self.size == 0 {
                    self.built += 1;
                    self.size = step.whole(scale);
                    self.generation = scale.generation();
                }
                self.size
            }
        }
        let mut cache = Raster { generation: 0, size: 0, built: 0 };
        let one = Scale::new(1.0).expect("1 is a usable ratio");
        assert_eq!(cache.get(Step::Medium, one), 16);
        assert_eq!(cache.built, 1);
        assert_eq!(cache.get(Step::Medium, one), 16);
        assert_eq!(cache.built, 1, "the same scale rebuilt a raster it already had");

        // The window is dragged to the other monitor: the entry is already there,
        // at the wrong size, and has to go.
        let two = one.with_ratio(2.0).expect("2 is a usable ratio");
        assert_eq!(cache.get(Step::Medium, two), 32);
        assert_eq!(cache.built, 2, "a raster built at 1.0 survived the move to 2.0");

        let one_and_a_quarter = two.with_ratio(1.25).expect("1.25 is a usable ratio");
        assert_eq!(cache.get(Step::Medium, one_and_a_quarter), 20);
        assert_eq!(cache.built, 3);
    }

    #[test]
    fn a_box_is_snapped_by_its_edges_so_two_neighbours_never_gap() {
        let s = Scale::new(1.25).expect("1.25 is a usable ratio");
        let first = s.whole_box(0.0, 0.0, 12.0, 16.0);
        let second = s.whole_box(12.0, 0.0, 12.0, 16.0);
        assert_eq!(first, [0, 0, 15, 20]);
        assert_eq!(second, [15, 0, 15, 20]);
        let [_, _, w0, _] = first;
        let [x1, _, _, _] = second;
        assert_eq!(w0, x1, "the two boxes do not meet");
    }
}
