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
use super::pointer::WHEEL_LINE_PIXELS;
use crate::host::Host;
use crate::input::{ClipboardAlias, KeyCommand};
use crate::preview::{pane_local, view_cursor};
use crate::scroll::{ScrollPane, page_pixels};
use stickymd_app::flow::notice::Notice;
use stickymd_app::instruction::{AppIntent, PersistenceIntent, PreviewIntent, SaveReason};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewCommand {
    None,
    SelectAll,
    Copy,
    Save,
    Scroll(KeyScroll),
}

/// A keyboard scroll of the Preview (plan 06 #preview-keyboard-scroll).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyScroll {
    Line { down: bool },
    Page { down: bool },
    Edge { end: bool },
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
        command: Option<KeyCommand>,
        shortcut: bool,
        shift: bool,
    ) {
        // While Preview is pressed it holds the note's composition, which these end as in the note.
        if self.app.editor.holds_composition()
            && (matches!(command, Some(KeyCommand::Undo | KeyCommand::Redo))
                || matches!(
                    self.clipboard_command(code, shortcut, shift),
                    Some(ClipboardAlias::Cut | ClipboardAlias::Paste)
                ))
        {
            self.drop_composition();
            self.after_caret_move();
            return;
        }
        let chorded = shortcut || self.modifiers.alt_key() || self.modifiers.super_key();
        match preview_command(code, command, shortcut, chorded, shift) {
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
            PreviewCommand::Scroll(scroll) => self.scroll_preview_by_key(scroll),
        }
    }

    /// Goes through the shared scroll path, so the document's end and Split sync are the wheel's.
    fn scroll_preview_by_key(&mut self, scroll: KeyScroll) {
        let sign = |down: bool| if down { 1.0 } else { -1.0 };
        match scroll {
            KeyScroll::Line { down } => {
                self.scroll_pane_by(ScrollPane::Preview, sign(down) * WHEEL_LINE_PIXELS)
            }
            KeyScroll::Page { down } => {
                let Some(pane) = self.view_geometry().and_then(|geometry| geometry.preview) else {
                    return;
                };
                self.scroll_pane_by(ScrollPane::Preview, page_pixels(sign(down), pane.height));
            }
            KeyScroll::Edge { end } => {
                self.scroll_pane_to_fraction(ScrollPane::Preview, if end { 1.0 } else { 0.0 })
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

/// `chorded`: the shortcut modifier or any other but Shift is held, so a bare scroll key is not
/// what was pressed.
fn preview_command(
    code: Option<KeyCode>,
    command: Option<KeyCommand>,
    shortcut: bool,
    chorded: bool,
    shift: bool,
) -> PreviewCommand {
    if let Some(KeyCommand::DocumentBoundary { end }) = command {
        return PreviewCommand::Scroll(KeyScroll::Edge { end });
    }
    if !chorded {
        let scroll = match code {
            Some(KeyCode::ArrowUp) => KeyScroll::Line { down: false },
            Some(KeyCode::ArrowDown) => KeyScroll::Line { down: true },
            Some(KeyCode::PageUp) => KeyScroll::Page { down: false },
            Some(KeyCode::PageDown) => KeyScroll::Page { down: true },
            Some(KeyCode::Space) => KeyScroll::Page { down: !shift },
            Some(KeyCode::Home) => KeyScroll::Edge { end: false },
            Some(KeyCode::End) => KeyScroll::Edge { end: true },
            _ => return PreviewCommand::None,
        };
        return PreviewCommand::Scroll(scroll);
    }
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
            preview_command(Some(KeyCode::KeyA), None, true, true, false),
            PreviewCommand::SelectAll
        );
        assert_eq!(
            preview_command(Some(KeyCode::KeyC), None, true, true, false),
            PreviewCommand::Copy
        );
        assert_eq!(
            preview_command(Some(KeyCode::KeyS), None, true, true, false),
            PreviewCommand::Save
        );
        for blocked in [KeyCode::KeyX, KeyCode::KeyV, KeyCode::Backspace] {
            assert_eq!(
                preview_command(Some(blocked), None, true, true, false),
                PreviewCommand::None
            );
        }
        assert_eq!(
            preview_command(Some(KeyCode::Insert), None, true, true, false),
            PreviewCommand::Copy
        );
        assert_eq!(
            preview_command(Some(KeyCode::Delete), None, false, false, true),
            PreviewCommand::None
        );
        assert_eq!(
            preview_command(Some(KeyCode::Insert), None, false, false, true),
            PreviewCommand::None
        );
    }

    #[test]
    fn bare_scroll_keys_scroll_and_chords_do_not() {
        let bare = |code, shift| preview_command(Some(code), None, false, false, shift);
        for (code, shift, scroll) in [
            (KeyCode::ArrowUp, false, KeyScroll::Line { down: false }),
            (KeyCode::ArrowDown, false, KeyScroll::Line { down: true }),
            (KeyCode::PageUp, false, KeyScroll::Page { down: false }),
            (KeyCode::PageDown, false, KeyScroll::Page { down: true }),
            (KeyCode::Space, false, KeyScroll::Page { down: true }),
            (KeyCode::Space, true, KeyScroll::Page { down: false }),
            (KeyCode::Home, false, KeyScroll::Edge { end: false }),
            (KeyCode::End, false, KeyScroll::Edge { end: true }),
        ] {
            assert_eq!(bare(code, shift), PreviewCommand::Scroll(scroll));
            assert_eq!(
                preview_command(Some(code), None, false, true, shift),
                PreviewCommand::None,
                "{code:?} with another modifier"
            );
        }
        assert_eq!(bare(KeyCode::KeyA, false), PreviewCommand::None);
        // The desktop's own document-edge chord, Ctrl+End or Cmd+Down.
        assert_eq!(
            preview_command(
                Some(KeyCode::ArrowDown),
                Some(KeyCommand::DocumentBoundary { end: true }),
                true,
                true,
                false
            ),
            PreviewCommand::Scroll(KeyScroll::Edge { end: true })
        );
    }
}
