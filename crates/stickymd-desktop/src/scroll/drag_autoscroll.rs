//! How far a selection drag scrolls its pane on one tick while the pointer is past the pane's top
//! or bottom edge. Pure, so the shell only applies the result.
//!
//! plan_ref: docs/plan/09_windows_shell.md#drag-selection-autoscroll

use crate::geometry::PaneRect;

/// Milliseconds between ticks while the pointer is past an edge: a still pointer sends no events.
pub const AUTOSCROLL_TICK_MS: u64 = 16;
/// The longest interval one tick moves for, so a late wake does not jump.
pub const AUTOSCROLL_MAX_ELAPSED_MS: u64 = 100;
/// Window DIP per second for each DIP the pointer is past the edge.
const SPEED_PER_DIP: f64 = 10.0;
const MIN_SPEED_DIP: f64 = 50.0;
const MAX_SPEED_DIP: f64 = 2000.0;

/// When an edge autoscroll last moved its pane and when its next tick is due, in session-clock
/// milliseconds. Invariant: `last_ms <= wake_ms`; a tick is due only from `wake_ms` on, so events
/// arriving between ticks (redraws, worker receipts) move nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoscrollClock {
    last_ms: u64,
    wake_ms: u64,
}

impl AutoscrollClock {
    /// Ticks start when the pointer first goes past an edge at `now_ms`.
    pub fn start(now_ms: u64) -> Self {
        Self {
            last_ms: now_ms,
            wake_ms: now_ms.saturating_add(AUTOSCROLL_TICK_MS),
        }
    }

    pub fn wake_ms(self) -> u64 {
        self.wake_ms
    }

    /// The time to scroll for at `now_ms`, since the pane last moved; `None` before the tick is
    /// due. `autoscroll_pixels` caps it.
    pub fn due(self, now_ms: u64) -> Option<u64> {
        (now_ms >= self.wake_ms).then(|| now_ms - self.last_ms)
    }

    /// The pane moved at `now_ms`; the next tick is a period later.
    pub fn moved(&mut self, now_ms: u64) {
        *self = Self::start(now_ms);
    }

    /// The tick at `now_ms` could not move yet (its last scroll is not shown): it waits a period
    /// and keeps the time since the last move, so the next move catches up to the cap.
    pub fn deferred(&mut self, now_ms: u64) {
        self.wake_ms = now_ms.saturating_add(AUTOSCROLL_TICK_MS);
    }
}

/// The signed distance in physical pixels by which `y` is past `pane`'s vertical extent: negative
/// above its top, positive below its bottom, 0 inside. The pane covers `[top, top + height)`, so
/// the first pixel row below it is 1 past and the last row above it is -1 past.
pub fn overshoot(pane: PaneRect, y: f64) -> f64 {
    let top = f64::from(pane.y);
    let bottom = top + f64::from(pane.height);
    if y < top {
        y - top
    } else if y >= bottom {
        y - bottom + 1.0
    } else {
        0.0
    }
}

/// The scroll, in physical pixels (positive is down), for a pointer `overshoot` physical pixels
/// past an edge at `dpi` over `elapsed_ms`. The speed is linear in the overshoot in window DIP and
/// held within `MIN_SPEED_DIP..=MAX_SPEED_DIP`; the interval is capped at
/// `AUTOSCROLL_MAX_ELAPSED_MS`. 0 inside the pane, for a non-finite input, or for no time.
pub fn autoscroll_pixels(overshoot: f64, dpi: f64, elapsed_ms: u64) -> f32 {
    if overshoot == 0.0 || !overshoot.is_finite() || !dpi.is_finite() || dpi <= 0.0 {
        return 0.0;
    }
    let speed_dip = (overshoot.abs() / dpi * SPEED_PER_DIP).clamp(MIN_SPEED_DIP, MAX_SPEED_DIP);
    let seconds = elapsed_ms.min(AUTOSCROLL_MAX_ELAPSED_MS) as f64 / 1000.0;
    (overshoot.signum() * speed_dip * dpi * seconds) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE: PaneRect = PaneRect {
        x: 0,
        y: 40,
        width: 300,
        height: 200,
    };

    #[test]
    fn overshoot_is_zero_inside_and_signed_by_the_edge_crossed() {
        assert_eq!(overshoot(PANE, 40.0), 0.0, "the top row is inside");
        assert_eq!(overshoot(PANE, 239.5), 0.0, "the bottom row is inside");
        assert_eq!(overshoot(PANE, 39.0), -1.0);
        assert_eq!(overshoot(PANE, 240.0), 1.0);
        assert_eq!(
            overshoot(PANE, -60.0),
            -100.0,
            "above the window still counts"
        );
        assert_eq!(
            overshoot(PANE, 339.0),
            100.0,
            "below the window still counts"
        );
    }

    #[test]
    fn speed_is_linear_in_dip_and_held_within_its_bounds() {
        // 100 DIP past the bottom: 1000 DIP/s, so 16 ms moves 16 DIP.
        assert!((autoscroll_pixels(100.0, 1.0, 16) - 16.0).abs() < 1e-4);
        // The same DIP distance at 2x DPI is twice the pixels both ways.
        assert!((autoscroll_pixels(200.0, 2.0, 16) - 32.0).abs() < 1e-4);
        // Above the top it scrolls up by the same amount.
        assert!((autoscroll_pixels(-100.0, 1.0, 16) + 16.0).abs() < 1e-4);
        // One pixel past is the floor of 50 DIP/s; far past is the cap of 2000 DIP/s.
        assert!((autoscroll_pixels(1.0, 1.0, 100) - 5.0).abs() < 1e-4);
        assert!((autoscroll_pixels(-0.5, 1.0, 100) + 5.0).abs() < 1e-4);
        assert!((autoscroll_pixels(5000.0, 1.0, 100) - 200.0).abs() < 1e-3);
        assert!((autoscroll_pixels(5000.0, 1.5, 100) - 300.0).abs() < 1e-3);
    }

    #[test]
    fn a_late_tick_moves_at_most_the_capped_interval() {
        assert_eq!(
            autoscroll_pixels(100.0, 1.0, 5000),
            autoscroll_pixels(100.0, 1.0, AUTOSCROLL_MAX_ELAPSED_MS)
        );
    }

    #[test]
    fn a_tick_is_due_only_a_period_after_the_last_move_or_deferral() {
        let mut clock = AutoscrollClock::start(100);
        assert_eq!(clock.wake_ms(), 116);
        for early in [100, 101, 108, 115] {
            assert_eq!(clock.due(early), None, "{early}");
        }
        assert_eq!(clock.due(116), Some(16));
        assert_eq!(clock.due(140), Some(40));
        // A deferred tick keeps the time since the last move and waits another period.
        clock.deferred(116);
        assert_eq!(clock.due(120), None);
        assert_eq!(clock.due(132), Some(32));
        clock.moved(132);
        assert_eq!(clock.wake_ms(), 148);
        assert_eq!(clock.due(148), Some(16));
    }

    #[test]
    fn nothing_moves_inside_without_time_or_for_bad_input() {
        assert_eq!(autoscroll_pixels(0.0, 1.0, 16), 0.0);
        assert_eq!(autoscroll_pixels(100.0, 1.0, 0), 0.0);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(autoscroll_pixels(bad, 1.0, 16), 0.0);
            assert_eq!(autoscroll_pixels(100.0, bad, 16), 0.0);
        }
        assert_eq!(autoscroll_pixels(100.0, 0.0, 16), 0.0);
    }
}
