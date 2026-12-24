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
//! A composition keeps the selection a Source drag would extend, so the drag rests until the event
//! pass after it ended: the input method ends it with an empty preedit before it commits, and the
//! commit replaces the selection.
//!
//! plan_ref: docs/plan/09_windows_shell.md#drag-selection-autoscroll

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

    /// The Source drag in progress, if any, reaches `position`.
    pub(super) fn follow_source_drag(&mut self, position: PhysicalPosition<f64>) {
        if self.app.editor.dragging_selection
            && self.source_drag_rest.is_none()
            && !self.press_still_settles(position)
        {
            self.extend_source_selection(position);
            self.track_drag_autoscroll();
        }
    }

    /// A composition began or went on: the Source drag selects, scrolls and wakes nothing.
    pub(super) fn rest_source_drag(&mut self) {
        if self.app.editor.dragging_selection && self.source_drag_rest.is_none() {
            self.source_drag_rest = Some(self.cursor_position);
            self.drag_autoscroll = None;
        }
    }

    /// The drag goes on from now, so the rest counts for no step. It takes up the move it missed;
    /// a pointer that kept still missed none, and following it would select the new text.
    fn resume_source_drag(&mut self, rested_at: PhysicalPosition<f64>) {
        self.source_drag_rest = None;
        if self.cursor_position != rested_at {
            self.follow_source_drag(self.cursor_position);
        } else {
            self.track_drag_autoscroll();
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
    /// pane's edge and never past it. The end is already on screen, so no caret reveal moves the
    /// viewport: only the autoscroll does, through the shared scroll path and its Split sync.
    pub(super) fn extend_source_selection(&mut self, position: PhysicalPosition<f64>) {
        let Some(pane) = self.view_geometry().and_then(|geometry| geometry.source) else {
            return;
        };
        let Some(projection) = &self.projection else {
            return;
        };
        let (x, y) = clamped_local(pane, position);
        let hit = projection.hit_test_visible(x, y);
        let under = projection.character_under(hit, x, y);
        let (editor, text) = self.app.editor_over_text();
        editor.drag_selection(text, (hit, under));
        self.after_caret_move();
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

    /// Whether the admitted Preview frame sits at the pane's offset: the last scroll's frame is in.
    /// Admission writes the frame's own offset back (a layout may clamp it below the request), so
    /// this holds once it lands and no stale receipt makes it hold early.
    fn preview_scroll_shown(&self) -> bool {
        self.preview_frame
            .as_ref()
            .is_some_and(|frame| frame.scroll_y() == self.preview_scroll_y)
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
        if let Some(rested_at) = self.source_drag_rest {
            if !self.window_accepts_editor_mutation() {
                self.end_selection_drags();
            } else if !self.app.editor.is_composing() {
                self.resume_source_drag(rested_at);
            }
            return;
        }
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
        if pane == ScrollPane::Preview && !self.preview_scroll_shown() {
            if let Some(clock) = &mut self.drag_autoscroll {
                clock.deferred(now_ms);
            }
            return;
        }
        // Either pane may move (Split sync). Compared after the hit as well, so a tick whose
        // scroll is undone or clamped away counts as no move: a tick that moves nothing is at an
        // end of the document.
        let state = |shell: &Self| {
            (
                shell.projection.as_ref().map(|p| p.scroll()),
                shell.preview_scroll_y,
                shell.drag_active(pane),
            )
        };
        let before = state(self);
        let dpi = self.shell_dpi().unwrap_or(1.0);
        self.scroll_selection_drag(pane, autoscroll_pixels(overshoot, dpi, elapsed));
        let position = self.cursor_position;
        match pane {
            ScrollPane::Source => self.extend_source_selection(position),
            ScrollPane::Preview => {
                // A press whose view scrolled under it is a drag, not a link click.
                self.preview_drag_moved |= self.preview_scroll_y != before.1;
                self.extend_preview_selection(position);
            }
        }
        if state(self) != before {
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
        self.end_settling_press();
        self.preview_dragging = false;
        self.preview_press_position = None;
        self.preview_press_action = None;
        self.drag_autoscroll = None;
        self.source_drag_rest = None;
        self.refresh_formula_hint();
    }
}

#[cfg(test)]
mod tests;
