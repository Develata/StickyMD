//! Consecutive presses in one place: the window library reports each press alone.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#common-editing

use stickymd_app::interaction::SelectionUnit;
use winit::dpi::PhysicalPosition;

const MAX_INTERVAL_MS: u64 = 500;
const MAX_DISTANCE_DIP: f64 = 3.0;

#[derive(Debug, Clone, Copy)]
struct Press {
    at_ms: u64,
    position: PhysicalPosition<f64>,
    unit: SelectionUnit,
}

/// Counts presses up to three; a fourth starts over.
#[derive(Debug, Default)]
pub struct ClickCounter {
    last: Option<Press>,
}

impl ClickCounter {
    /// What this press selects. It follows on the previous one when it comes soon enough and close
    /// enough to it, on both axes.
    pub fn press(
        &mut self,
        at_ms: u64,
        position: PhysicalPosition<f64>,
        scale: f64,
    ) -> SelectionUnit {
        let reach = MAX_DISTANCE_DIP * scale.max(0.5);
        let unit = match self.last {
            Some(last)
                if at_ms.saturating_sub(last.at_ms) <= MAX_INTERVAL_MS
                    && (position.x - last.position.x).abs() <= reach
                    && (position.y - last.position.y).abs() <= reach =>
            {
                match last.unit {
                    SelectionUnit::Character => SelectionUnit::Word,
                    SelectionUnit::Word => SelectionUnit::Line,
                    SelectionUnit::Line => SelectionUnit::Character,
                }
            }
            _ => SelectionUnit::Character,
        };
        self.last = Some(Press {
            at_ms,
            position,
            unit,
        });
        unit
    }

    /// The next press starts over.
    pub fn reset(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_count_to_three_while_they_are_quick_and_near() {
        use SelectionUnit::{Character, Line, Word};
        let at = PhysicalPosition::new;
        let mut clicks = ClickCounter::default();
        assert_eq!(clicks.press(0, at(10.0, 10.0), 2.0), Character);
        assert_eq!(clicks.press(500, at(16.0, 4.0), 2.0), Word);
        assert_eq!(clicks.press(900, at(16.0, 4.0), 2.0), Line);
        assert_eq!(clicks.press(1_000, at(16.0, 4.0), 2.0), Character);
        assert_eq!(clicks.press(1_501, at(16.0, 4.0), 2.0), Character);
        assert_eq!(clicks.press(1_600, at(22.1, 4.0), 2.0), Character);
        assert_eq!(clicks.press(1_600, at(22.1, 10.1), 2.0), Character);
        clicks.reset();
        assert_eq!(clicks.press(1_601, at(22.1, 4.0), 2.0), Character);
    }
}
