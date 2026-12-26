//! One coordinate system for every display.
//!
//! winit gives each display, and the window, a position in points times its *own* backing scale.
//! With a 2x and a 1x display side by side those spaces overlap, so a place on one reads as a place
//! on the other. AppKit's points are one space for all displays; the window domain gets them in
//! half points, whatever the backing scale. That is a physical pixel on every 2x display, and fine
//! enough for the integers of the domain.
//!
//! plan_ref: docs/plan/09_windows_shell.md#macos-adapter-mapping

use objc2_foundation::{NSPoint, NSRect, NSSize};
use stickymd_app::flow::window::geometry::PhysicalRect;

/// What a DIP, which is a point here, measures in this space: the scale of every display in it.
pub const UNITS_PER_POINT: u32 = 2;

fn units(points: f64) -> i32 {
    (points * f64::from(UNITS_PER_POINT)).round() as i32
}

/// A rectangle whose y already grows downward from the primary screen's top.
pub fn from_points(x: f64, y: f64, width: f64, height: f64) -> PhysicalRect {
    PhysicalRect::new(
        units(x),
        units(y),
        units(width).max(0) as u32,
        units(height).max(0) as u32,
    )
}

/// AppKit's y grows upward from the primary screen's bottom.
pub fn from_appkit(frame: NSRect, primary_height: f64) -> PhysicalRect {
    from_points(
        frame.origin.x,
        primary_height - frame.origin.y - frame.size.height,
        frame.size.width,
        frame.size.height,
    )
}

pub fn to_appkit(frame: PhysicalRect, primary_height: f64) -> NSRect {
    let points = |units: f64| units / f64::from(UNITS_PER_POINT);
    let height = points(f64::from(frame.height));
    NSRect::new(
        NSPoint::new(
            points(f64::from(frame.x)),
            primary_height - points(f64::from(frame.y)) - height,
        ),
        NSSize::new(points(f64::from(frame.width)), height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2x display of 1512 x 982 points with a 1x display of 1920 x 1080 points to its right: a
    /// frame on the second one stays there on the way to AppKit and back.
    #[test]
    fn displays_of_different_scales_do_not_overlap() {
        const PRIMARY_HEIGHT: f64 = 982.0;
        let first = from_points(0.0, 0.0, 1512.0, 982.0);
        let second = from_points(1512.0, 0.0, 1920.0, 1080.0);
        assert_eq!(first.right(), i64::from(second.x));

        let frame = PhysicalRect::new(second.x + 200, second.y + 60, 800, 600);
        let native = to_appkit(frame, PRIMARY_HEIGHT);
        assert_eq!((native.origin.x, native.origin.y), (1612.0, 652.0));
        assert_eq!((native.size.width, native.size.height), (400.0, 300.0));
        assert_eq!(from_appkit(native, PRIMARY_HEIGHT), frame);
    }

    /// Above and to the left of the primary display.
    #[test]
    fn negative_places_go_there_and_back() {
        let frame = PhysicalRect::new(-2401, -1203, 641, 481);
        assert_eq!(from_appkit(to_appkit(frame, 982.0), 982.0), frame);
    }
}
