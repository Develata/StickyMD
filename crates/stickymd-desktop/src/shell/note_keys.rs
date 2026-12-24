//! What the note does with a key that is its own: editing, the caret, the clipboard and undo. Who
//! gets a key is decided before, in `input.rs`.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor
//! plan_ref: docs/plan/07_editor_and_ime.md#common-editing

use stickymd_core::{EditKind, Generation, Selection};
use winit::keyboard::KeyCode;

use super::DesktopShell;
use crate::host::Host;
use crate::input::{ClipboardAlias, KeyCommand};
use crate::scroll::{ScrollPane, page_pixels};
use stickymd_app::instruction::{AppIntent, INDENT, LineShift};

impl<H: Host> DesktopShell<H> {
    pub(super) fn handle_note_key(
        &mut self,
        code: Option<KeyCode>,
        command: Option<KeyCommand>,
        shortcut: bool,
        key_text: Option<&str>,
    ) {
        let (generation, text_len) = {
            let view = self.app.coordinator().view();
            (view.generation, view.text.len())
        };
        let timestamp_ms = self.timestamp_ms();
        let shift = self.modifiers.shift_key();
        if let Some(command) = self.clipboard_command(code, shortcut, shift) {
            self.dispatch_clipboard(command, generation, timestamp_ms);
            return;
        }

        match command {
            Some(KeyCommand::Undo) => {
                self.undo_or_cancel(true);
                return;
            }
            Some(KeyCommand::Redo) => {
                self.undo_or_cancel(false);
                return;
            }
            Some(KeyCommand::DocumentBoundary { end }) => {
                self.app.editor.move_document_boundary(text_len, end, shift);
                self.after_presentation_change();
                return;
            }
            Some(KeyCommand::LineBoundary { end }) => {
                let (editor, text) = self.app.editor_over_text();
                editor.move_line_boundary(text, end, shift);
                self.after_presentation_change();
                return;
            }
            Some(KeyCommand::Word { forward }) => {
                let (editor, text) = self.app.editor_over_text();
                editor.move_word(text, forward, shift);
                self.after_presentation_change();
                return;
            }
            Some(KeyCommand::DeleteWord { forward }) => {
                let intent = self.app.editor.delete_word(
                    self.app.coordinator().view().text,
                    forward,
                    generation,
                    timestamp_ms,
                );
                if let Some(intent) = intent {
                    self.dispatch(intent);
                }
                return;
            }
            _ => {}
        }

        if shortcut && code == Some(KeyCode::KeyA) {
            self.app.editor.select(Selection::new(0, text_len));
            self.after_presentation_change();
            return;
        }

        match code {
            Some(KeyCode::Backspace) => {
                let intent = self.app.editor.backspace(
                    self.app.coordinator().view().text,
                    generation,
                    timestamp_ms,
                );
                if let Some(intent) = intent {
                    self.dispatch(intent);
                }
                return;
            }
            Some(KeyCode::Delete) => {
                let intent = self.app.editor.delete_forward(
                    self.app.coordinator().view().text,
                    generation,
                    timestamp_ms,
                );
                if let Some(intent) = intent {
                    self.dispatch(intent);
                }
                return;
            }
            Some(KeyCode::ArrowLeft) | Some(KeyCode::ArrowRight) => {
                let direction = if code == Some(KeyCode::ArrowLeft) {
                    -1
                } else {
                    1
                };
                let (editor, text) = self.app.editor_over_text();
                editor.move_horizontal(text, direction, shift);
                self.after_presentation_change();
                return;
            }
            Some(KeyCode::ArrowUp) | Some(KeyCode::ArrowDown) => {
                let direction = if code == Some(KeyCode::ArrowUp) {
                    -1
                } else {
                    1
                };
                self.move_vertical(direction, shift);
                return;
            }
            Some(KeyCode::PageUp | KeyCode::PageDown) => {
                self.move_page(code == Some(KeyCode::PageDown), shift);
                return;
            }
            Some(KeyCode::Home) | Some(KeyCode::End) => {
                let (editor, text) = self.app.editor_over_text();
                editor.move_line_boundary(text, code == Some(KeyCode::End), shift);
                self.after_presentation_change();
                return;
            }
            Some(KeyCode::Enter) | Some(KeyCode::NumpadEnter) => {
                if !self.app.editor.is_composing() {
                    self.dispatch(AppIntent::InsertNewline {
                        expected_generation: generation,
                        selection: self.app.editor.selection,
                        timestamp_ms,
                    });
                }
                return;
            }
            Some(KeyCode::Tab) => {
                if !self.app.editor.is_composing() {
                    let selection = self.app.editor.selection;
                    self.dispatch(if shift || selection.anchor != selection.active {
                        AppIntent::ShiftLines {
                            expected_generation: generation,
                            selection,
                            shift: if shift {
                                LineShift::Outdent
                            } else {
                                LineShift::Indent
                            },
                            timestamp_ms,
                        }
                    } else {
                        // Not typing: Tab is an undo step of its own.
                        self.app
                            .editor
                            .insert(generation, INDENT, EditKind::Other, timestamp_ms)
                    });
                }
                return;
            }
            _ => {}
        }

        if !shortcut
            && !self.modifiers.super_key()
            && let Some(text) = key_text
            && !text.chars().any(char::is_control)
            && let Some(intent) =
                self.app
                    .editor
                    .handle_keyboard_text(text, generation, timestamp_ms)
        {
            self.dispatch(intent);
        }
    }

    /// The clipboard command of a key: the desktop's own key for it, or the shortcut.
    pub(super) fn clipboard_command(
        &self,
        code: Option<KeyCode>,
        shortcut: bool,
        shift: bool,
    ) -> Option<ClipboardAlias> {
        (self.host.keymap().clipboard_alias)(code, shortcut, shift).or(match code {
            Some(KeyCode::KeyC) if shortcut => Some(ClipboardAlias::Copy),
            Some(KeyCode::KeyX) if shortcut => Some(ClipboardAlias::Cut),
            Some(KeyCode::KeyV) if shortcut => Some(ClipboardAlias::Paste),
            _ => None,
        })
    }

    fn dispatch_clipboard(
        &mut self,
        command: ClipboardAlias,
        generation: Generation,
        timestamp_ms: u64,
    ) {
        match command {
            ClipboardAlias::Copy => self.dispatch(AppIntent::CopySelection {
                expected_generation: generation,
                selection: self.app.editor.selection,
            }),
            ClipboardAlias::Cut => {
                self.app.editor.cancel_preedit();
                self.dispatch(AppIntent::CutSelection {
                    expected_generation: generation,
                    selection: self.app.editor.selection,
                    timestamp_ms,
                });
            }
            ClipboardAlias::Paste => {
                self.app.editor.cancel_preedit();
                self.dispatch(AppIntent::PasteClipboard {
                    expected_generation: generation,
                    selection: self.app.editor.selection,
                    timestamp_ms,
                });
            }
        }
    }

    fn undo_or_cancel(&mut self, undo: bool) {
        if self.app.editor.is_composing() {
            self.app.editor.cancel_preedit();
            self.after_presentation_change();
        } else {
            self.dispatch(if undo {
                AppIntent::Undo
            } else {
                AppIntent::Redo
            });
        }
    }

    /// PageUp/PageDown: the viewport pages through the shared scroll path, Split sync included, and
    /// the caret keeps its place in it. With no page left to turn the caret goes to the end of the
    /// document on that side (plan 07 #common-editing).
    fn move_page(&mut self, down: bool, extend: bool) {
        if self.app.editor.is_composing() {
            return;
        }
        let Some(pane) = self.view_geometry().and_then(|geometry| geometry.source) else {
            return;
        };
        let active = self.app.editor.selection.active.byte;
        let caret_rect = |shell: &Self| shell.projection.as_ref()?.caret_rect(active);
        if caret_rect(self).is_none() {
            self.reveal_source_caret(active);
        }
        let Some(caret) = caret_rect(self) else {
            return;
        };
        let preferred_x = self.app.editor.preferred_x().unwrap_or(caret.x);
        let direction = if down { 1.0 } else { -1.0 };
        self.scroll_pane_by(ScrollPane::Source, page_pixels(direction, pane.height));
        let Some(projection) = &self.projection else {
            return;
        };
        let paged = projection.hit_test_visible(preferred_x, caret.y + caret.height * 0.5);
        let target = match down {
            true if paged > active => paged,
            true => self.app.coordinator().view().text.len(),
            false if paged < active => paged,
            false => 0,
        };
        self.app.editor.move_to_column(target, preferred_x, extend);
        self.after_presentation_change();
    }

    fn move_vertical(&mut self, direction: i32, extend: bool) {
        if self.app.editor.is_composing() {
            return;
        }
        let Some(projection) = &self.projection else {
            return;
        };
        let active = self.app.editor.selection.active.byte;
        let preferred_x = self
            .app
            .editor
            .preferred_x()
            .or_else(|| projection.caret_rect(active).map(|rect| rect.x))
            .unwrap_or(0.0);
        let target = projection.vertical_neighbor(active, direction, preferred_x);
        self.app.editor.move_to_column(target, preferred_x, extend);
        self.after_presentation_change();
    }
}
