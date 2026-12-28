//! The displays macOS reports, in the identity the config stores.
//!
//! plan_ref: docs/plan/09_windows_shell.md#macos-adapter-mapping

use stickymd_app::flow::window::geometry::{MonitorGeometry, MonitorIdentity, PhysicalRect};
use stickymd_app::ports::{FailureKind, MonitorSnapshot, MonitorSource};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::monitor::MonitorHandle;

use super::MacHost;
use crate::platform::macos::desktop_space::{self, UNITS_PER_POINT};
use crate::platform::macos::monitor::{DisplayInsets, display_insets, stable_identity};

impl MonitorSource for MacHost {
    fn snapshot(&self) -> Result<MonitorSnapshot, FailureKind> {
        let window = self.window.as_ref().ok_or(FailureKind::Unavailable)?;
        let primary = window.primary_monitor();
        let current = window
            .current_monitor()
            .map(|monitor| identity_of(&monitor));
        let displays: Vec<_> = window
            .available_monitors()
            .map(|monitor| {
                let is_primary = primary.as_ref() == Some(&monitor);
                geometry_of(&monitor, is_primary)
            })
            .collect();
        // Every display asleep reads as no displays at all. That is not a layout to recover to:
        // the window stays where it is until they wake and the change is reported again.
        if displays.is_empty() {
            return Err(FailureKind::Unavailable);
        }
        Ok(MonitorSnapshot { displays, current })
    }
}

fn identity_of(monitor: &MonitorHandle) -> MonitorIdentity {
    MonitorIdentity::new(
        stable_identity(monitor).unwrap_or_else(|| format!("display:{:?}", monitor.name())),
    )
}

/// The whole display, in points; its y grows downward from the primary screen's top.
fn bounds_in_points(monitor: &MonitorHandle) -> (LogicalPosition<f64>, LogicalSize<f64>) {
    let scale = monitor.scale_factor();
    (
        monitor.position().to_logical(scale),
        monitor.size().to_logical(scale),
    )
}

/// A display as a docked window meets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct DisplayArea {
    /// The whole screen; its upper edge is under the menu bar.
    pub screen: PhysicalRect,
    /// What the menu bar and the Dock leave.
    pub work: PhysicalRect,
}

pub(super) fn area_of(monitor: &MonitorHandle) -> DisplayArea {
    let (position, size) = bounds_in_points(monitor);
    DisplayArea {
        screen: desktop_space::from_points(position.x, position.y, size.width, size.height),
        work: work_area(monitor),
    }
}

/// What the menu bar and the Dock leave of the display.
fn work_area(monitor: &MonitorHandle) -> PhysicalRect {
    let (position, size) = bounds_in_points(monitor);
    let insets = display_insets(monitor).unwrap_or(DisplayInsets {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    });
    desktop_space::from_points(
        position.x + insets.left,
        position.y + insets.top,
        (size.width - insets.left - insets.right).max(1.0),
        (size.height - insets.top - insets.bottom).max(1.0),
    )
}

fn geometry_of(monitor: &MonitorHandle, primary: bool) -> MonitorGeometry {
    let area = area_of(monitor);
    // The pointer stops at the screen's edge, not under the menu bar (plan 09).
    MonitorGeometry::new(
        identity_of(monitor),
        area.work,
        f64::from(UNITS_PER_POINT),
        primary,
    )
    .with_top_sensor_edge(area.screen.y)
}
