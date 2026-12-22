//! Read-only Preview keyboard, selection, and activation interaction.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#native-preview-layout
//! plan_ref: docs/plan/06_markdown_math_rendering.md#preview-link-safety
//! plan_ref: docs/plan/06_markdown_math_rendering.md#preview-copy-semantics

use stickymd_render::preview::{PreviewRect, PreviewSelection};
use winit::dpi::PhysicalPosition;
use winit::keyboard::KeyCode;
use winit::window::CursorIcon;

use super::DesktopShell;
use crate::host::Host;
use crate::preview::{pane_local, view_cursor};
use stickymd_app::flow::notice::Notice;
use stickymd_app::instruction::{AppIntent, PersistenceIntent, PreviewIntent, SaveReason};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewCommand {
    None,
    SelectAll,
    Copy,
    Save,
}

impl<H: Host> DesktopShell<H> {
    pub(super) fn cursor_icon_for_position(&self, position: PhysicalPosition<f64>) -> CursorIcon {
        let Some(geometry) = self.view_geometry() else {
            return CursorIcon::Default;
        };
        view_cursor(geometry, position, || {
            self.preview_frame
                .as_ref()
                .filter(|_| self.preview_hit_geometry_is_current())
        })
    }

    pub(super) fn handle_preview_key(
        &mut self,
        code: Option<KeyCode>,
        shortcut: bool,
        shift: bool,
    ) {
        match preview_command(code, shortcut, shift) {
            PreviewCommand::None => {}
            PreviewCommand::SelectAll => {
                if let Some(frame) = &self.preview_frame {
                    self.preview_selection = frame.select_all();
                    self.request_preview_paint();
                }
            }
            PreviewCommand::Copy => {
                // The shown frame's own snapshot, even while it lags the document (plan 06
                // #preview-copy-semantics rule 4).
                let copied = self
                    .preview_frame
                    .as_ref()
                    .map(|frame| frame.copy_text(self.preview_selection));
                match copied {
                    Some(Ok(text)) => self.dispatch(AppIntent::WriteClipboard { text }),
                    Some(Err(_)) => self.notify(Notice::CopyUnmapped),
                    None => {}
                }
            }
            PreviewCommand::Save => {
                self.dispatch_persistence_intent(PersistenceIntent::SaveNow(SaveReason::Manual));
            }
        }
    }

    pub(super) fn preview_at_cursor(&self) -> Option<(f32, f32)> {
        pane_local(self.view_geometry()?.preview?, self.cursor_position)
    }

    /// The formula error under the pointer and its formula's place in the window, read from the
    /// current Preview frame. Derived on demand rather than cached, so a frame, layout, mode or
    /// document change cannot leave a stale error in the title or beside the formula.
    pub(super) fn formula_error_under_pointer(&self) -> Option<(&str, PreviewRect)> {
        if !self.pointer_inside_window || !self.preview_hit_geometry_is_current() {
            return None;
        }
        // An open opacity popup is painted over the Preview; what it covers is not hovered.
        if self.controls.opacity_popup_open
            && self
                .control_layout
                .as_ref()
                .is_some_and(|layout| layout.opacity_popup.contains(self.cursor_position))
        {
            return None;
        }
        let pane = self.view_geometry()?.preview?;
        let (x, y) = pane_local(pane, self.cursor_position)?;
        let frame = self.preview_frame.as_ref()?;
        let (reason, formula) = frame.tooltip_at(x, y + frame.scroll_y())?;
        // The notice bar is drawn over the pane and takes the pointer.
        self.notice_bar_cursor().is_none().then_some((
            reason,
            PreviewRect {
                x: formula.x + pane.x as f32,
                y: formula.y - frame.scroll_y() + pane.y as f32,
                ..formula
            },
        ))
    }

    /// The formula whose error the window shows beside it: the one under the pointer, unless a
    /// selection drag runs over it.
    pub(super) fn formula_hint(&self) -> Option<(&str, PreviewRect)> {
        if self.preview_dragging || self.app.editor.dragging_selection {
            return None;
        }
        self.formula_error_under_pointer()
    }

    /// Asks for one redraw when the formula to explain is not the one the last frame explained.
    pub(super) fn refresh_formula_hint(&mut self) {
        if self.formula_hint().map(|(_, formula)| formula) != self.formula_hint_shown {
            self.request_redraw();
        }
    }

    pub(super) fn press_preview_selection(&mut self) {
        if !self.preview_hit_geometry_is_current() {
            return;
        }
        let Some((x, y)) = self.preview_at_cursor() else {
            return;
        };
        let Some(frame) = &self.preview_frame else {
            return;
        };
        let document_y = y + frame.scroll_y();
        let hit = frame.try_hit_test(x, document_y);
        self.preview_selection = if self.modifiers.shift_key() {
            // Shift over nothing selectable keeps the end, as a drag there does.
            PreviewSelection {
                anchor: self.preview_selection.anchor,
                active: hit.unwrap_or(self.preview_selection.active),
            }
        } else {
            PreviewSelection::caret(hit.unwrap_or(0))
        };
        self.preview_press_action = frame.action_at(x, document_y).cloned();
        self.preview_press_position = Some(self.cursor_position);
        self.preview_dragging = true;
        self.preview_drag_moved = self.modifiers.shift_key();
        self.request_preview_paint();
    }

    pub(super) fn extend_preview_selection(&mut self, position: PhysicalPosition<f64>) {
        if !self.preview_hit_geometry_is_current() {
            return;
        }
        let Some(pane) = self.view_geometry().and_then(|geometry| geometry.preview) else {
            return;
        };
        let Some(frame) = &self.preview_frame else {
            return;
        };
        let x = (position.x as f32 - pane.x as f32).clamp(0.0, pane.width as f32);
        let y =
            (position.y as f32 - pane.y as f32).clamp(0.0, pane.height as f32) + frame.scroll_y();
        // Where the frame shows nothing selectable (a screen of thematic breaks), the end stays
        // put rather than jumping to the document start (plan 09 #drag-selection-autoscroll).
        let Some(active) = frame.try_hit_test(x, y) else {
            return;
        };
        if active != self.preview_selection.active {
            self.preview_selection.active = active;
            self.request_preview_paint();
        }
    }

    /// Clears the Preview selection (plan 09 Esc row 5).
    pub(super) fn clear_preview_selection(&mut self) {
        self.preview_selection = PreviewSelection::default();
        self.request_preview_paint();
    }

    pub(super) fn release_preview_selection(&mut self) {
        self.preview_dragging = false;
        self.preview_press_position = None;
        // The drag took the formula's reason away; the pointer may still be on the formula.
        self.refresh_formula_hint();
        let action = self.preview_press_action.take();
        if self.preview_drag_moved || !self.preview_hit_geometry_is_current() {
            return;
        }
        if let Some(action) = action {
            self.dispatch_preview_intent(PreviewIntent::Activate(action));
        }
    }
}

fn preview_command(code: Option<KeyCode>, shortcut: bool, shift: bool) -> PreviewCommand {
    match (shortcut, shift, code) {
        (true, _, Some(KeyCode::KeyA)) => PreviewCommand::SelectAll,
        (true, _, Some(KeyCode::KeyC | KeyCode::Insert)) => PreviewCommand::Copy,
        (true, _, Some(KeyCode::KeyS)) => PreviewCommand::Save,
        _ => PreviewCommand::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_shortcuts_are_read_only_and_reserve_copy_select_all_and_save() {
        assert_eq!(
            preview_command(Some(KeyCode::KeyA), true, false),
            PreviewCommand::SelectAll
        );
        assert_eq!(
            preview_command(Some(KeyCode::KeyC), true, false),
            PreviewCommand::Copy
        );
        assert_eq!(
            preview_command(Some(KeyCode::KeyS), true, false),
            PreviewCommand::Save
        );
        for blocked in [KeyCode::KeyX, KeyCode::KeyV, KeyCode::Backspace] {
            assert_eq!(
                preview_command(Some(blocked), true, false),
                PreviewCommand::None
            );
        }
        assert_eq!(
            preview_command(Some(KeyCode::Insert), true, false),
            PreviewCommand::Copy
        );
        assert_eq!(
            preview_command(Some(KeyCode::Delete), false, true),
            PreviewCommand::None
        );
        assert_eq!(
            preview_command(Some(KeyCode::Insert), false, true),
            PreviewCommand::None
        );
    }
}
