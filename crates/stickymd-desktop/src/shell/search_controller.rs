//! Source search/replace event translation and document-flow coordination.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-find-replace

use stickymd_app::flow::notice::Notice;
use winit::event::{ElementState, Ime, MouseButton};
use winit::keyboard::KeyCode;

use super::DesktopShell;
#[cfg(test)]
use super::shell_pins_tests::PressRoute;
use crate::host::Host;
use crate::search::{SearchHit, SearchLayout, search_field_display};
use stickymd_app::config::ViewMode;
use stickymd_app::instruction::PreviewIntent;
use stickymd_app::interaction::rules::replacement_allowed;
use stickymd_app::interaction::{SearchField, SearchSession};
use stickymd_app::session::SearchOpenStep;
use stickymd_core::Generation;

impl<H: Host> DesktopShell<H> {
    pub(super) fn search_layout(&self) -> Option<SearchLayout> {
        let pane = self.view_geometry()?.source?;
        let scale = self.shell_dpi().map_or(1.0, |dpi| dpi as f32);
        Some(SearchLayout::new(
            pane,
            scale,
            self.app.search.replace_visible,
        ))
    }

    pub(super) fn open_search(&mut self, replace: bool) {
        let mut step = SearchOpenStep::Done;
        self.with_session(|app, _, out| step = app.open_search(replace, out));
        match step {
            SearchOpenStep::Done => {}
            SearchOpenStep::Close => self.close_search(),
            SearchOpenStep::SourceViewFirst => {
                self.dispatch_preview_intent(PreviewIntent::SetViewMode(ViewMode::Source));
                self.with_session(|app, _, out| app.open_search_in_source_view(replace, out));
            }
        }
    }

    /// Closes Search and refreshes what its overlay projected; the keyboard, and with it the IME,
    /// goes back to Preview or the note. Every way of closing it (Esc, Ctrl+F, its close button)
    /// comes here.
    pub(super) fn close_search(&mut self) {
        self.app.search.close();
        self.sync_ime_allowed();
        self.update_ime_area();
        self.request_redraw();
    }

    pub(super) fn handle_search_key(
        &mut self,
        key_text: Option<&str>,
        code: Option<KeyCode>,
        shortcut: bool,
        shift: bool,
    ) -> bool {
        if !self.app.search.has_keyboard() {
            return false;
        }
        // An active IME owns keyboard interpretation until commit/cancel.
        // Search shortcuts, navigation and field switching must not create a
        // second transition path while preedit is only a projection.
        if self.app.search.is_composing() {
            return true;
        }
        match code {
            Some(KeyCode::Tab) => self.app.search.focus_next(),
            Some(KeyCode::F3) => self.navigate_search(shift),
            Some(KeyCode::Enter | KeyCode::NumpadEnter)
                if shortcut && shift && replacement_allowed(&self.app.search) =>
            {
                // The caret stays where the edit left it, as after a press on the button: selecting
                // the active match here would select a replacement that holds the query.
                self.replace_all_search();
                self.update_ime_area();
                self.request_redraw();
                return true;
            }
            Some(KeyCode::Enter | KeyCode::NumpadEnter)
                if shortcut && replacement_allowed(&self.app.search) =>
            {
                self.replace_current_search()
            }
            Some(KeyCode::Enter | KeyCode::NumpadEnter) if shortcut => {}
            Some(KeyCode::Enter | KeyCode::NumpadEnter) => self.navigate_search(shift),
            Some(KeyCode::Backspace) => self.edit_search(SearchSession::backspace),
            Some(KeyCode::Delete) => self.edit_search(SearchSession::delete),
            Some(KeyCode::ArrowLeft) => self.app.search.move_cursor(false),
            Some(KeyCode::ArrowRight) => self.app.search.move_cursor(true),
            Some(KeyCode::ArrowUp) => self.navigate_search(true),
            Some(KeyCode::ArrowDown) => self.navigate_search(false),
            Some(KeyCode::KeyC) if self.modifiers.alt_key() => self.toggle_search_case(),
            Some(KeyCode::KeyV) if shortcut => match self.app.read_clipboard_text() {
                Ok(Some(inserted)) => {
                    self.edit_search(|search, text, at| search.insert(&inserted, text, at));
                }
                Ok(None) => {}
                Err(error) => self.app.notify(Notice::editor_failure(&error)),
            },
            _ if !shortcut
                && !self.modifiers.alt_key()
                && !self.modifiers.super_key()
                && key_text.is_some_and(|value| {
                    !value.is_empty() && !value.chars().any(char::is_control)
                }) =>
            {
                if let Some(inserted) = key_text {
                    self.edit_search(|search, text, at| search.insert(inserted, text, at));
                }
            }
            _ => return true,
        }
        self.update_ime_area();
        self.request_redraw();
        true
    }

    pub(super) fn handle_search_ime(&mut self, event: &Ime) -> bool {
        if !self.app.search.has_keyboard() {
            return false;
        }
        match event {
            Ime::Preedit(preedit, cursor) => self.app.search.set_preedit(preedit.clone(), *cursor),
            Ime::Commit(commit) => {
                self.edit_search(|search, text, at| search.commit_preedit(commit, text, at));
            }
            Ime::Disabled => self.app.search.set_preedit(String::new(), None),
            Ime::Enabled => {}
        }
        self.update_ime_area();
        self.request_redraw();
        true
    }

    pub(super) fn handle_search_mouse_button(
        &mut self,
        state: ElementState,
        button: MouseButton,
    ) -> bool {
        // Input is off while the window hides or quits: like the toolbar, the panel takes no press.
        if !self.app.search.open
            || !self.shell_input_enabled
            || state != ElementState::Pressed
            || button != MouseButton::Left
        {
            return false;
        }
        if self.app.search.is_composing() {
            return true;
        }
        let Some(layout) = self.search_layout() else {
            return false;
        };
        let Some(hit) = layout.hit(self.cursor_position, self.app.search.replace_visible) else {
            return false;
        };
        press_probe!(self, PressRoute::Search(hit), true);
        // The panel takes the keyboard with the press, which a composition in the note keeps.
        if hit != SearchHit::Close && self.app.editor.is_composing() {
            self.notify(Notice::ImeComposingBeforeSearch);
            return true;
        }
        match hit {
            SearchHit::Query => self.focus_search_field_at_pointer(SearchField::Query, layout),
            SearchHit::Replacement => {
                self.focus_search_field_at_pointer(SearchField::Replacement, layout)
            }
            SearchHit::ToggleCase => self.toggle_search_case(),
            SearchHit::Previous => self.navigate_search(true),
            SearchHit::Next => self.navigate_search(false),
            SearchHit::Close => self.close_search(),
            SearchHit::Replace => self.replace_current_search(),
            SearchHit::ReplaceAll => self.replace_all_search(),
        }
        if self.app.search.open {
            self.with_session(|app, _, out| app.focus_search(out));
        }
        true
    }

    /// The keyboard goes from an open panel to the pane under the press; the panel stays.
    pub(super) fn yield_search_keyboard(&mut self) {
        if self.app.search.has_keyboard() {
            self.app.search.yield_keyboard();
            self.request_redraw();
        }
    }

    pub(super) fn navigate_search(&mut self, reverse: bool) {
        self.with_session(|app, _, out| app.navigate_search(reverse, out));
    }

    fn edit_search(&mut self, edit: impl FnOnce(&mut SearchSession, &str, Generation) -> bool) {
        self.with_session(|app, _, out| app.edit_search(edit, out));
    }

    fn toggle_search_case(&mut self) {
        self.with_session(|app, _, out| app.toggle_search_case(out));
    }

    fn focus_search_field_at_pointer(&mut self, field: SearchField, layout: SearchLayout) {
        // The press lands on the field as it was painted before it: from the start when it was
        // not focused, scrolled to its cursor when it was.
        let was_focused = self.app.search.field_has_keyboard(field);
        let (display, cursor) = search_field_display(&self.app.search, field);
        let scale = self
            .window
            .as_ref()
            .map_or(1.0, |window| window.scale_factor() as f32);
        let spec = layout.field_spec(field, scale);
        let x = self.cursor_position.x as f32;
        let hit = self.projection.as_mut().and_then(|projection| {
            if was_focused {
                projection.ui_text_field_hit(&display, cursor, spec, x)
            } else {
                projection.ui_text_hit(&display, spec, x)
            }
        });
        self.app.search.press_field(field, hit);
    }

    fn replace_current_search(&mut self) {
        self.with_session(|app, _, out| app.replace_current_match(out));
    }

    fn replace_all_search(&mut self) {
        self.with_session(|app, _, out| app.replace_all_matches(out));
    }
}

#[cfg(test)]
mod tests {
    use winit::dpi::PhysicalSize;

    use super::*;
    use crate::geometry::geometry;

    /// `search_on_view_change` keys on the view having no Source pane: only Preview.
    #[test]
    fn only_preview_has_no_source_pane() {
        for (mode, has_source_pane) in [
            (ViewMode::Source, true),
            (ViewMode::Split, true),
            (ViewMode::Preview, false),
        ] {
            let pane = geometry(mode, PhysicalSize::new(900, 680), 1.0).source;
            assert_eq!(pane.is_some(), has_source_pane, "{mode:?}");
        }
    }
}
