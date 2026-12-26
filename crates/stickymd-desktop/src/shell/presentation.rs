//! Window presentation and source-surface projection helpers.
//!
//! plan_ref: docs/plan/03_system_architecture.md#interaction-shell

use std::time::Instant;
use stickymd_app::flow::notice::Notice;

use winit::dpi::{PhysicalPosition, PhysicalSize};

use super::{CARET_BLINK, DesktopShell};
use crate::controls::ControlLayout;
use crate::host::Host;
use crate::search::search_field_display;
use stickymd_app::config::ViewMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PendingRedraw {
    None,
    CaretOnly,
    Full,
}

impl<H: Host> DesktopShell<H> {
    pub(super) fn request_redraw(&mut self) {
        self.pending_redraw = PendingRedraw::Full;
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn reset_caret_blink(&mut self) {
        self.app.editor.caret_visible = true;
        self.next_blink = Instant::now() + CARET_BLINK;
    }

    /// Whether the source caret is both meaningful and visible enough to
    /// justify a periodic redraw. A collapsed edge sensor may retain native
    /// keyboard focus, but it is not an editable source surface.
    pub(super) fn caret_animation_active(&self) -> bool {
        self.app.editor.focused
            && !self.preview_focused
            && !self.app.search.has_keyboard()
            && !self.app.editor.is_composing()
            && self.app.window_accepts_mutation()
    }

    /// The projection shows the note's composition as it is now. One that went is still on screen,
    /// so the whole frame is drawn again, whatever ended it.
    pub(super) fn sync_preedit(&mut self) {
        let Some(projection) = &mut self.projection else {
            return;
        };
        let shown = projection.preedit().is_some();
        projection.set_preedit(self.app.editor.preedit_visual());
        if shown && projection.preedit().is_none() {
            self.request_redraw();
        }
    }

    pub(super) fn update_ime_area(&mut self) {
        let Some(window) = self.window.as_ref().cloned() else {
            return;
        };
        if self.app.search.has_keyboard()
            && let Some(layout) = self.search_layout()
        {
            let scale = window.scale_factor() as f32;
            let focused = self.app.search.focused;
            let (display, cursor) = search_field_display(&self.app.search, focused);
            let spec = layout.field_spec(focused, scale);
            if let Some(caret) = self
                .projection
                .as_mut()
                .and_then(|projection| projection.ui_text_field_caret(&display, cursor, spec))
            {
                window.set_ime_cursor_area(
                    PhysicalPosition::new(caret.x.round() as i32, caret.y.round() as i32),
                    PhysicalSize::new(
                        caret.width.max(1.0).round() as u32,
                        caret.height.max(1.0).round() as u32,
                    ),
                );
            }
            return;
        }
        let origin = self
            .view_geometry()
            .and_then(|geometry| geometry.source)
            .map_or((0, 0), |pane| (pane.x, pane.y));
        let Some(projection) = &mut self.projection else {
            return;
        };
        if let Some(caret) = projection.ime_caret_rect(self.app.editor.selection.active.byte) {
            window.set_ime_cursor_area(
                PhysicalPosition::new(
                    origin.0 as i32 + caret.x.round() as i32,
                    origin.1 as i32 + caret.y.round() as i32,
                ),
                PhysicalSize::new(
                    caret.width.max(1.0).round() as u32,
                    caret.height.max(1.0).round() as u32,
                ),
            );
        }
    }

    pub(super) fn after_presentation_change(&mut self) {
        if self.app.config().current().view_mode != ViewMode::Preview
            && let Some(projection) = &mut self.projection
        {
            let before = projection.scroll();
            let _ = projection.ensure_caret_visible(self.app.editor.selection.active.byte);
            if projection.scroll() != before {
                self.reading_positions = Default::default();
            }
        }
        self.after_caret_move();
    }

    /// What follows a caret or selection change that leaves the viewport where it is: a selection
    /// drag's end is on screen by construction (plan 09 #drag-selection-autoscroll).
    pub(super) fn after_caret_move(&mut self) {
        self.sync_preedit();
        self.reset_caret_blink();
        self.update_ime_area();
        self.request_redraw();
    }

    /// Lays the shell out for the window's size and DPI and the view. Runs when any of them
    /// changes: the window's creation, every resize (a DPI change comes through `resize` too) and a
    /// view change. A surface that failed to resize keeps showing the old frame, so the layout
    /// stays with it and a press lands on what is on screen.
    pub(super) fn sync_control_layout(&mut self) {
        let mode = self.app.config().current().view_mode;
        self.control_layout = self
            .shell_view()
            .map(|(size, dpi)| ControlLayout::new(mode, size, dpi));
    }

    pub(super) fn resize(&mut self, size: PhysicalSize<u32>) {
        // Any viewport size change ends a selection drag, a minimize (zero size) included.
        self.end_selection_drags();
        self.write_held_composition();
        // Presses are counted by physical distance, and a DPI change comes through here.
        self.source_clicks.reset();
        if size.width == 0 || size.height == 0 {
            self.update_reading_layout();
            return;
        }
        self.cancel_scrollbar_drag();
        // Released storage stays released; the show rebuilds it at the size it reads then.
        if !self.frames_released
            && let Some(surface) = &mut self.surface
            && let Err(error) = surface.resize(size.width, size.height)
        {
            self.app.notify(Notice::RenderFailed(error.to_string()));
        } else {
            self.sync_control_layout();
        }
        // Resize events are projection facts. Phase 8 commits durable geometry
        // once at the stable user move/resize boundary, never once per frame.
        self.configure_viewports();
        self.request_preview_relayout();
        self.update_ime_area();
        self.request_redraw();
    }
}
