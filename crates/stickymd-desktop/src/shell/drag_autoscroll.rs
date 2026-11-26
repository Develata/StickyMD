//! Selection drags in Source and Preview: the active end follows the pointer clamped to its pane,
//! and a pointer past the pane's top or bottom edge scrolls that pane on event-loop ticks, since a
//! still pointer sends no events. The drag ends on release, blur, view switch, resize, or once the
//! window takes no edits, so no drag outlives its button and keeps ticking.
//!
//! Each tick costs one scroll through the shared scroll path and one hit test of the visible rows.
//! Preview scrolls one request at a time: a frame is admitted only for the whole current viewport,
//! so a tick waits until the frame for the last one is shown rather than outrunning a slow frame.
//! Ticks stop at the document's start or end, when a tick moves neither the pane nor the end.
//!
//! plan_ref: docs/plan/09_windows_shell.md#drag-selection-autoscroll

use stickymd_core::Selection;
use winit::dpi::PhysicalPosition;

use super::DesktopShell;
use crate::geometry::PaneRect;
use crate::host::Host;
use crate::scroll::{AutoscrollClock, ScrollPane, autoscroll_pixels, overshoot};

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

    /// Moves the Source selection's active end to `position`, clamped into the Source pane and
    /// onto its visible rows, so a pointer outside the pane or the window selects up to the
    /// pane's edge and never past it.
    pub(super) fn extend_source_selection(&mut self, position: PhysicalPosition<f64>) {
        let Some(pane) = self.view_geometry().and_then(|geometry| geometry.source) else {
            return;
        };
        let Some(projection) = &self.projection else {
            return;
        };
        let (x, y) = clamped_local(pane, position);
        let active = projection.hit_test_visible(x, y);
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
            self.drag_autoscroll = None;
        } else if self.drag_autoscroll.is_none() {
            self.drag_autoscroll = Some(AutoscrollClock::start(self.timestamp_ms()));
        }
    }

    /// Whether the shown Preview frame was built for the current viewport: no request is pending.
    fn preview_request_shown(&self) -> bool {
        self.preview_frame_viewport.is_some()
            && self.preview_frame_viewport == self.preview_viewport()
    }

    /// The active end of the drag's selection.
    fn drag_active(&self, pane: ScrollPane) -> usize {
        match pane {
            ScrollPane::Source => self.app.editor.selection.active.byte,
            ScrollPane::Preview => self.preview_selection.active,
        }
    }

    /// One tick at session time `now_ms`, when one is due: scrolls the drag's pane for the time
    /// since it last moved and moves the active end to the pointer again.
    pub(super) fn tick_drag_autoscroll(&mut self, now_ms: u64) {
        let Some(elapsed) = self.drag_autoscroll.and_then(|clock| clock.due(now_ms)) else {
            return;
        };
        if !self.window_accepts_editor_mutation() {
            self.end_selection_drags();
            return;
        }
        let Some((pane, overshoot)) = self.drag_overshoot().filter(|(_, o)| *o != 0.0) else {
            self.drag_autoscroll = None;
            return;
        };
        if pane == ScrollPane::Preview && !self.preview_request_shown() {
            if let Some(clock) = &mut self.drag_autoscroll {
                clock.deferred(now_ms);
            }
            return;
        }
        // Either pane may move (Split sync); a tick that moves neither is at an end.
        let source_scroll = |shell: &Self| shell.projection.as_ref().map(|p| p.scroll());
        let before = (source_scroll(self), self.preview_scroll_y);
        let before_active = self.drag_active(pane);
        let dpi = self.shell_dpi().unwrap_or(1.0);
        self.scroll_pane_by(pane, autoscroll_pixels(overshoot, dpi, elapsed));
        let scrolled = (source_scroll(self), self.preview_scroll_y) != before;
        let position = self.cursor_position;
        match pane {
            ScrollPane::Source => self.extend_source_selection(position),
            ScrollPane::Preview => {
                // A press whose view scrolled under it is a drag, not a link click.
                self.preview_drag_moved |= scrolled;
                self.extend_preview_selection(position);
            }
        }
        if scrolled || self.drag_active(pane) != before_active {
            if let Some(clock) = &mut self.drag_autoscroll {
                clock.moved(now_ms);
            }
        } else {
            // At the start or end of the document: no more ticks until the pointer moves.
            self.drag_autoscroll = None;
        }
    }

    /// The session time of the next tick, while one is due.
    pub(super) fn drag_autoscroll_wake_ms(&self) -> Option<u64> {
        self.drag_autoscroll.map(AutoscrollClock::wake_ms)
    }

    /// Ends both selection drags and their ticks, keeping both selections. A Preview press that
    /// ends this way activates no link: only a release can.
    pub(super) fn end_selection_drags(&mut self) {
        self.app.editor.dragging_selection = false;
        self.preview_dragging = false;
        self.preview_press_position = None;
        self.preview_press_action = None;
        self.drag_autoscroll = None;
    }
}

#[cfg(test)]
mod tests;
