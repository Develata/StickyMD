//! Selection drags in Source and Preview: the active end follows the pointer clamped to its pane,
//! and a pointer past the pane's top or bottom edge scrolls that pane on event-loop ticks, since a
//! still pointer sends no events. The drag ends on release, blur, view switch, resize, or once the
//! window takes no edits, so no drag outlives its button and keeps ticking.
//!
//! plan_ref: docs/plan/09_windows_shell.md#drag-selection-autoscroll

use stickymd_core::Selection;
use winit::dpi::PhysicalPosition;

use super::DesktopShell;
use crate::geometry::PaneRect;
use crate::host::Host;
use crate::scroll::{AUTOSCROLL_TICK_MS, ScrollPane, autoscroll_pixels, overshoot};

/// `position` relative to `pane`, clamped into it on both axes.
fn clamped_local(pane: PaneRect, position: PhysicalPosition<f64>) -> (f32, f32) {
    (
        (position.x as f32 - pane.x as f32).clamp(0.0, pane.width as f32),
        (position.y as f32 - pane.y as f32).clamp(0.0, pane.height as f32),
    )
}

impl<H: Host> DesktopShell<H> {
    /// The pane of the selection drag in progress. Only one can be: a press starts at most one.
    fn selection_drag_pane(&self) -> Option<ScrollPane> {
        if self.app.editor.dragging_selection {
            Some(ScrollPane::Source)
        } else if self.preview_dragging {
            Some(ScrollPane::Preview)
        } else {
            None
        }
    }

    /// The drag's pane and how far the pointer is past its top (negative) or bottom (positive).
    fn drag_overshoot(&self) -> Option<(ScrollPane, f64)> {
        let pane = self.selection_drag_pane()?;
        let geometry = self.view_geometry()?;
        let rect = match pane {
            ScrollPane::Source => geometry.source,
            ScrollPane::Preview => geometry.preview,
        }?;
        Some((pane, overshoot(rect, self.cursor_position.y)))
    }

    /// Moves the Source selection's active end to `position`, clamped into the Source pane, so a
    /// pointer outside the pane or the window still selects up to the pane's edge.
    pub(super) fn extend_source_selection(&mut self, position: PhysicalPosition<f64>) {
        let Some(pane) = self.view_geometry().and_then(|geometry| geometry.source) else {
            return;
        };
        let Some(projection) = &self.projection else {
            return;
        };
        let (x, y) = clamped_local(pane, position);
        let active = projection.hit_test(x, y);
        self.app.editor.selection = Selection::new(self.app.editor.selection.anchor.byte, active);
        self.after_presentation_change();
    }

    /// After a pointer move in a selection drag: ticks start when the pointer goes past an edge
    /// and stop when it is back inside.
    pub(super) fn track_drag_autoscroll(&mut self) {
        let past_edge = self
            .drag_overshoot()
            .is_some_and(|(_, overshoot)| overshoot != 0.0);
        if !past_edge {
            self.drag_autoscroll_at = None;
        } else if self.drag_autoscroll_at.is_none() {
            self.drag_autoscroll_at = Some(self.timestamp_ms());
        }
    }

    /// One tick at session time `now_ms`: scrolls the drag's pane for the time since the last
    /// tick and moves the active end to the pointer again. Nothing happens while no tick is due.
    pub(super) fn tick_drag_autoscroll(&mut self, now_ms: u64) {
        let Some(last) = self.drag_autoscroll_at else {
            return;
        };
        if !self.window_accepts_editor_mutation() {
            self.end_selection_drags();
            return;
        }
        let Some((pane, overshoot)) = self.drag_overshoot().filter(|(_, o)| *o != 0.0) else {
            self.drag_autoscroll_at = None;
            return;
        };
        let elapsed = now_ms.saturating_sub(last);
        if elapsed == 0 {
            return;
        }
        self.drag_autoscroll_at = Some(now_ms);
        let dpi = self.shell_dpi().unwrap_or(1.0);
        self.scroll_pane_by(pane, autoscroll_pixels(overshoot, dpi, elapsed));
        let position = self.cursor_position;
        match pane {
            ScrollPane::Source => self.extend_source_selection(position),
            ScrollPane::Preview => self.extend_preview_selection(position),
        }
    }

    /// The session time of the next tick, while one is due.
    pub(super) fn drag_autoscroll_wake_ms(&self) -> Option<u64> {
        self.drag_autoscroll_at
            .map(|at| at.saturating_add(AUTOSCROLL_TICK_MS))
    }

    /// Ends both selection drags and their ticks, keeping both selections. A Preview press that
    /// ends this way activates no link: only a release can.
    pub(super) fn end_selection_drags(&mut self) {
        self.app.editor.dragging_selection = false;
        self.preview_dragging = false;
        self.preview_press_position = None;
        self.preview_press_action = None;
        self.drag_autoscroll_at = None;
    }
}

#[cfg(test)]
mod tests;
