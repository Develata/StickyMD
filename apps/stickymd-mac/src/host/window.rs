//! The native window: visibility, z-order, opacity and frame.
//!
//! plan_ref: docs/plan/09_windows_shell.md#macos-adapter-mapping

use std::sync::Arc;

use stickymd_app::flow::window::geometry::PhysicalRect;
use stickymd_app::ports::{
    FailureKind, FrameFact, HostFailure, TopmostFact, Visibility, WindowHost,
};
use winit::window::Window;

use super::monitor_source::{DisplayArea, area_of};
use super::{MacHost, failed};
use crate::platform::macos::desktop_space::UNITS_PER_POINT;
use crate::platform::macos::window::{
    ABOVE_MENU_BAR_LEVEL, FLOATING_LEVEL, NORMAL_LEVEL, frame as native_frame, level, set_alpha,
    set_frame, set_level, use_regular_activation_policy,
};

fn visibility_of(window: &Window) -> Visibility {
    Visibility {
        visible: window.is_visible(),
        minimized: window.is_minimized(),
    }
}

/// Whether `frame` rises into the bar at the top of a display, where it has to be above the menu
/// bar to be seen: a top-docked strip and the animation to and from it.
///
/// Such a frame keeps between the sides of its display's work area, and part of it is below the
/// screen's upper edge. Every display is asked, not the one the window is on: the frame can be for
/// another one, and most of a strip is outside its own.
fn over_the_menu_bar(frame: PhysicalRect, displays: impl IntoIterator<Item = DisplayArea>) -> bool {
    displays.into_iter().any(|DisplayArea { top, work }| {
        frame.x >= work.x
            && frame.right() <= work.right()
            && frame.y < work.y
            && frame.bottom() > i64::from(top)
    })
}

impl MacHost {
    fn existing_window(&self) -> Result<&Arc<Window>, FailureKind> {
        self.window.as_ref().ok_or(FailureKind::Unavailable)
    }

    fn apply_level(&self, window: &Window) {
        let wanted = if self.over_menu_bar {
            ABOVE_MENU_BAR_LEVEL
        } else if self.wants_topmost {
            FLOATING_LEVEL
        } else {
            NORMAL_LEVEL
        };
        if level(window) != Some(wanted) {
            set_level(window, wanted);
        }
    }
}

impl WindowHost for MacHost {
    fn show(&mut self) -> Result<Visibility, FailureKind> {
        let window = self.existing_window()?;
        window.set_visible(true);
        window.set_minimized(false);
        Ok(visibility_of(window))
    }

    fn hide(&mut self) -> Result<(), FailureKind> {
        let window = self.existing_window()?;
        window.set_visible(false);
        match window.is_visible() {
            Some(false) => Ok(()),
            Some(true) => Err(FailureKind::Failed),
            None => Err(FailureKind::Unsupported),
        }
    }

    fn focus(&mut self) -> Result<Visibility, FailureKind> {
        let window = self.existing_window()?;
        window.set_minimized(false);
        window.focus_window();
        Ok(visibility_of(window))
    }

    fn visibility(&self) -> Result<Visibility, FailureKind> {
        self.existing_window().map(|window| visibility_of(window))
    }

    fn set_topmost(&mut self, on: bool) -> Result<TopmostFact, HostFailure> {
        self.wants_topmost = on;
        let Some(window) = self.window.clone() else {
            return Ok(TopmostFact { topmost: None });
        };
        self.apply_level(&window);
        // Over the menu bar the level says nothing about the choice, which still stands.
        let topmost = if self.over_menu_bar {
            on
        } else {
            level(&window).is_some_and(|level| level != NORMAL_LEVEL)
        };
        Ok(TopmostFact {
            topmost: Some(topmost),
        })
    }

    fn set_opacity(&mut self, percent: u8) -> Result<(), HostFailure> {
        if let Some(window) = &self.window
            && !set_alpha(window, percent)
        {
            return Err(failed("the window has no native handle"));
        }
        Ok(())
    }

    fn apply_frame(&mut self, target: PhysicalRect) -> Result<(), FailureKind> {
        if let Some(window) = self.window.clone() {
            self.over_menu_bar =
                over_the_menu_bar(target, window.available_monitors().map(|m| area_of(&m)));
            self.apply_level(&window);
            if !set_frame(&window, target) {
                return Err(FailureKind::Unavailable);
            }
        }
        Ok(())
    }

    fn observe_frame(&self) -> Result<FrameFact, FailureKind> {
        let window = self.existing_window()?;
        // AppKit places a window's origin on whole points (plan 04 #window-action-receipts).
        native_frame(window)
            .map(|outer| FrameFact::on_grid(outer, UNITS_PER_POINT))
            .ok_or(FailureKind::Unsupported)
    }

    fn restore_ordinary_entry(&mut self) {
        use_regular_activation_policy();
    }
}

#[cfg(test)]
mod tests {
    use stickymd_app::flow::window::geometry::{
        MonitorGeometry, MonitorIdentity, WindowPlacement, collapsed_frame, expanded_frame,
    };
    use stickymd_app::flow::window::state::DockEdge;

    use super::*;

    const MENU_BAR: i32 = 66;

    /// A display of 3000 x 2000 with a menu bar.
    fn display(x: i32, y: i32) -> DisplayArea {
        DisplayArea {
            top: y,
            work: PhysicalRect::new(x, y + MENU_BAR, 3000, 2000 - MENU_BAR as u32),
        }
    }

    /// The frames of a window on `area`, out and folded, docked to `edge`.
    fn frames(area: DisplayArea, edge: Option<DockEdge>) -> (PhysicalRect, PhysicalRect) {
        let monitor = MonitorGeometry::new(MonitorIdentity::new("d"), area.work, 2.0, true)
            .with_top_sensor_edge(area.top);
        let placement = WindowPlacement::new(500.0, 600.0, None, 0.5, 0.5, 0.0);
        let out = expanded_frame(&placement, edge, &monitor);
        (
            out,
            edge.map_or(out, |edge| collapsed_frame(out, edge, &monitor)),
        )
    }

    /// Plan 09, macOS "Top 收起": above the menu bar while folded at the top edge and on the way,
    /// and nowhere else, on every display of every arrangement. The display the window comes from
    /// does not matter: a window sent to the display above used to stay above everything.
    #[test]
    fn only_a_top_strip_rises_over_the_menu_bar_of_any_display() {
        let main = display(0, 0);
        for other in [
            display(0, -2000),
            display(0, 2000),
            display(3000, -700),
            display(3000, 900),
            display(-3000, 900),
        ] {
            let displays = [main, other];
            for area in displays {
                for edge in [None, Some(DockEdge::Left), Some(DockEdge::Right)] {
                    let (out, folded) = frames(area, edge);
                    for frame in [out, folded] {
                        assert!(
                            !over_the_menu_bar(frame, displays),
                            "{edge:?} {frame:?} {displays:?}"
                        );
                    }
                }
                let (out, folded) = frames(area, Some(DockEdge::Top));
                assert!(!over_the_menu_bar(out, displays), "{out:?} {displays:?}");
                for y in [out.y - 1, (out.y + folded.y) / 2, folded.y] {
                    let frame = PhysicalRect { y, ..out };
                    assert!(over_the_menu_bar(frame, displays), "{frame:?} {displays:?}");
                }
            }
        }
    }

    /// While every display sleeps none is listed.
    #[test]
    fn without_displays_nothing_is_over_the_menu_bar() {
        assert!(!over_the_menu_bar(PhysicalRect::new(0, -10, 100, 100), []));
    }
}
