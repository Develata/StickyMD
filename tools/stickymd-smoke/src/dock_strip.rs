//! Platform-neutral geometry for the manual, runtime and G4 dock strip checks.
//! plan_ref: docs/plan/09_windows_shell.md#dock-auto-hide

/// The sensor strip a collapsed window keeps (plan 09 #dock-auto-hide, "保留 2 DIP 感应条"),
/// the same on every host since 0.2.0. The probe judged 3 DIP until the M5 freeze, so a
/// collapsed window was never seen as collapsed (v0.2.0 candidate record).
pub(crate) const COLLAPSED_STRIP_DIP: f64 = 2.0;

/// A rectangle in physical pixels: the window or a monitor's work area.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Area {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

impl Area {
    pub(crate) fn right(self) -> i64 {
        i64::from(self.x) + i64::from(self.width)
    }

    pub(crate) fn bottom(self) -> i64 {
        i64::from(self.y) + i64::from(self.height)
    }

    pub(crate) fn intersection_area(self, other: Self) -> u64 {
        let width = self.right().min(other.right()) - i64::from(self.x.max(other.x));
        let height = self.bottom().min(other.bottom()) - i64::from(self.y.max(other.y));
        width.max(0) as u64 * height.max(0) as u64
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PrimaryDockEdge {
    Left,
    Right,
    Top,
}

impl PrimaryDockEdge {
    pub(crate) const ALL: [Self; 3] = [Self::Left, Self::Right, Self::Top];
}

/// The primary-edge check tolerates a 1–16 px strip and can be applied to any work area.
/// The window must also overlap the edge along its length, so matching coordinates alone
/// do not suffice on a staggered monitor.
pub(crate) fn primary_edge_collapsed(window: Area, work: Area, edge: PrimaryDockEdge) -> bool {
    let vertical = i64::from(window.y.max(work.y)) < window.bottom().min(work.bottom());
    let horizontal = i64::from(window.x.max(work.x)) < window.right().min(work.right());
    let sensor = 1..=16;
    match edge {
        PrimaryDockEdge::Left => {
            vertical && window.x < work.x && sensor.contains(&(window.right() - i64::from(work.x)))
        }
        PrimaryDockEdge::Right => {
            vertical
                && window.right() > work.right()
                && sensor.contains(&(work.right() - i64::from(window.x)))
        }
        PrimaryDockEdge::Top => {
            horizontal
                && window.y < work.y
                && sensor.contains(&(window.bottom() - i64::from(work.y)))
        }
    }
}

/// The strip in physical pixels at `dpi` (96 is 100%), rounded as the probe's DIP conversion
/// rounds.
pub(crate) fn strip_pixels(dpi: u32) -> i64 {
    (COLLAPSED_STRIP_DIP * f64::from(dpi) / 96.0).round() as i64
}

/// Whether `window` is collapsed against the left, right or top edge of one of `works`, leaving
/// exactly `strip` pixels inside it and lying within that work area along the other axis.
pub(crate) fn collapsed_on(window: Area, works: &[Area], strip: i64) -> bool {
    let right = window.right();
    let bottom = window.bottom();
    works.iter().any(|w| {
        let wr = w.right();
        let wb = w.bottom();
        let vertical = window.y >= w.y && bottom <= wb;
        let horizontal = window.x >= w.x && right <= wr;
        (vertical && window.x < w.x && right - i64::from(w.x) == strip)
            || (vertical && right > wr && wr - i64::from(window.x) == strip)
            || (horizontal && window.y < w.y && bottom - i64::from(w.y) == strip)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Area = Area {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };

    /// A 300×200 window collapsed so that `inside` pixels of it stay on screen at `edge`.
    fn collapsed(edge: &str, inside: i32) -> Area {
        match edge {
            "left" => Area {
                x: inside - 300,
                y: 100,
                width: 300,
                height: 200,
            },
            "right" => Area {
                x: 1920 - inside,
                y: 100,
                width: 300,
                height: 200,
            },
            _ => Area {
                x: 100,
                y: inside - 200,
                width: 300,
                height: 200,
            },
        }
    }

    /// The product's 2 DIP strip is what the recorder sees as collapsed, at 100%, 125% and 200%:
    /// the probe's former 3 DIP refused every one of these (M5 freeze, v0.2.0's deferred fix).
    #[test]
    fn the_products_two_dip_strip_reads_as_collapsed() {
        for (dpi, inside) in [(96, 2), (120, 3), (192, 4)] {
            assert_eq!(strip_pixels(dpi), i64::from(inside));
            for edge in ["left", "right", "top"] {
                assert!(
                    collapsed_on(collapsed(edge, inside), &[WORK], strip_pixels(dpi)),
                    "{edge} at {dpi} DPI"
                );
            }
        }
        // One pixel more or less is not the strip; a window wholly inside is not collapsed.
        for edge in ["left", "right", "top"] {
            assert!(!collapsed_on(collapsed(edge, 3), &[WORK], strip_pixels(96)));
            assert!(!collapsed_on(collapsed(edge, 1), &[WORK], strip_pixels(96)));
        }
        let inside = Area {
            x: 10,
            y: 10,
            width: 300,
            height: 200,
        };
        assert!(!collapsed_on(inside, &[WORK], strip_pixels(96)));
    }

    #[test]
    fn primary_collapse_requires_a_strip_in_range_and_overlap_along_the_edge() {
        for (name, edge) in ["left", "right", "top"]
            .into_iter()
            .zip(PrimaryDockEdge::ALL)
        {
            for (pixels, expected) in [(0, false), (1, true), (16, true), (17, false)] {
                assert_eq!(
                    primary_edge_collapsed(collapsed(name, pixels), WORK, edge),
                    expected
                );
            }
            let mut past_end = collapsed(name, 10);
            match edge {
                PrimaryDockEdge::Left | PrimaryDockEdge::Right => {
                    past_end.y = WORK.height as i32 - 1
                }
                PrimaryDockEdge::Top => past_end.x = WORK.width as i32 - 1,
            }
            assert!(primary_edge_collapsed(past_end, WORK, edge));
            match edge {
                PrimaryDockEdge::Left | PrimaryDockEdge::Right => past_end.y += 1,
                PrimaryDockEdge::Top => past_end.x += 1,
            }
            assert!(!primary_edge_collapsed(past_end, WORK, edge));
        }
    }
}
