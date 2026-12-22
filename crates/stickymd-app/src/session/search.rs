//! Search as the session keeps it: opening it, where it is when the view changes, the note's
//! selection following its active match, and replacing matches. The shell draws it and places the
//! IME over its field.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-find-replace

use crate::flow::notice::Notice;
use stickymd_core::{Generation, Selection};

use crate::config::ViewMode;
use crate::instruction::AppIntent;
use crate::interaction::SearchSession;
use crate::interaction::rules::{
    ReplaceCurrentAction, SearchOpenAction, SearchPlace, replace_current_action,
    replacement_allowed, replacement_end, search_open_action,
};

use super::turns::Turn;
use super::{AppSession, ShellEffect, ShellEffects};

/// What opening Search leaves to the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchOpenStep {
    Done,
    /// The shortcut closes the open Search (`close_search` in the shell, as every close).
    Close,
    /// Search needs a Source pane: change the view to Source, then `open_search_in_source_view`.
    SourceViewFirst,
}

impl AppSession {
    /// Ctrl+F (`replace` false) or Ctrl+H. It opens a closed Search on the selected text; an open
    /// one takes the keyboard back, closes if it already had it, or shows its replacement row. A
    /// composition in the note or in Search refuses it.
    pub fn open_search(&mut self, replace: bool, out: &mut ShellEffects) -> SearchOpenStep {
        if self.search.open && self.search.is_composing() {
            self.show_notice(Notice::ImeComposingInSearch, out);
            return SearchOpenStep::Done;
        }
        let action = search_open_action(self.search.open, self.search.has_keyboard(), replace);
        if action == SearchOpenAction::Close {
            return SearchOpenStep::Close;
        }
        // Everything else gives Search the keyboard, which a composition in the note keeps.
        if self.editor.is_composing() {
            self.show_notice(Notice::ImeComposingBeforeSearch, out);
            return SearchOpenStep::Done;
        }
        let replace = match action {
            SearchOpenAction::Close => return SearchOpenStep::Close,
            SearchOpenAction::TakeKeyboard => {
                self.focus_search(out);
                self.search.mark_field();
                return SearchOpenStep::Done;
            }
            SearchOpenAction::ExpandReplace => {
                self.search.show_replace();
                self.focus_search(out);
                self.search.mark_field();
                return SearchOpenStep::Done;
            }
            SearchOpenAction::Open { replace } => replace,
        };
        if self.config.current().view_mode == ViewMode::Preview {
            return SearchOpenStep::SourceViewFirst;
        }
        self.open_search_on_selection(replace, out);
        SearchOpenStep::Done
    }

    /// Opening Search from Preview, once the shell asked for the Source view.
    pub fn open_search_in_source_view(&mut self, replace: bool, out: &mut ShellEffects) {
        if self.config.current().view_mode == ViewMode::Preview {
            // The view did not change (its diagnostic is shown), and Search needs a Source pane.
            return;
        }
        if self.search.open {
            // The Search that Preview parked came back as it was; opening it again would
            // reset its row and focus and replace its query with the selected match.
            if replace {
                self.search.show_replace();
            }
            self.focus_search(out);
            self.search.mark_field();
            return;
        }
        self.open_search_on_selection(replace, out);
    }

    /// Gives the open panel the keyboard; its query, its active match and the note's selection
    /// stay as they are. The caller has refused while the note composes.
    pub fn focus_search(&mut self, out: &mut ShellEffects) {
        if !self.search.has_keyboard() {
            self.search.take_keyboard();
            // The note's selection is the user's own by now; an edited query looks on from there.
            self.search.start_from(self.editor.selection.start());
            // Closing the panel then returns the keyboard to the note, as after opening it.
            out.push(ShellEffect::SourceFocused);
            out.push(ShellEffect::KeyboardOwnerChanged);
        }
        out.push(ShellEffect::ImeAreaChanged);
        out.push(ShellEffect::RedrawNeeded);
    }

    /// Opens Search with the note's selected text as its query, and the keyboard goes to it.
    fn open_search_on_selection(&mut self, replace: bool, out: &mut ShellEffects) {
        out.push(ShellEffect::SourceFocused);
        let view = self.coordinator.view();
        let selected = view
            .text
            .get(self.editor.selection.normalized_range())
            .filter(|_| !self.editor.selection.is_collapsed())
            .map(str::to_owned);
        self.search
            .open(replace, selected.as_deref(), view.text, view.generation);
        // The match in hand, or the first after the caret, rather than the first of the note.
        self.search.activate_at(self.editor.selection.start());
        self.search.mark_field();
        self.select_active_match(out);
        out.push(ShellEffect::KeyboardOwnerChanged);
        out.push(ShellEffect::ImeAreaChanged);
        out.push(ShellEffect::RedrawNeeded);
    }

    /// Where Search is, as a view change reads it.
    pub fn search_place(&self) -> SearchPlace {
        debug_assert!(
            !(self.search.open && self.parked_search.is_some()),
            "a parked Search exists only while the live one is closed"
        );
        if self.parked_search.is_some() {
            SearchPlace::Parked
        } else if self.search.open {
            SearchPlace::Open {
                composing: self.search.is_composing(),
            }
        } else {
            SearchPlace::Closed
        }
    }

    /// An edit of the panel: `edit` changes a field or an option and answers whether the search ran
    /// again. Only then does the note's selection follow the active match; what stays inside the
    /// panel (a cursor move, a composition, the replacement text) leaves the note alone.
    pub fn edit_search(
        &mut self,
        edit: impl FnOnce(&mut SearchSession, &str, Generation) -> bool,
        out: &mut ShellEffects,
    ) {
        let view = self.coordinator.view();
        if edit(&mut self.search, view.text, view.generation) {
            self.select_active_match(out);
        }
    }

    /// The case option, from its key or its button. The keyboard goes to the panel first: the
    /// search then looks on from the user's selection, not from where it last was.
    pub fn toggle_search_case(&mut self, out: &mut ShellEffects) {
        self.refresh_stale_search();
        self.focus_search(out);
        self.edit_search(SearchSession::toggle_case, out);
    }

    /// To the next or the previous match, which the note then shows selected. Matches made stale
    /// by an edit are rescanned first.
    pub fn navigate_search(&mut self, reverse: bool, out: &mut ShellEffects) {
        self.refresh_stale_search();
        if self.search.next(reverse).is_some() {
            self.select_active_match(out);
        }
    }

    fn refresh_stale_search(&mut self) {
        let view = self.coordinator.view();
        if !self.search.is_current(view.generation) {
            self.search.refresh(view.text, view.generation);
        }
    }

    /// Selects the active match in the note, so what is selected is what Replace Current
    /// replaces.
    fn select_active_match(&mut self, out: &mut ShellEffects) {
        if let Some(range) = self.search.active_range() {
            self.editor.select(Selection::new(range.start, range.end));
            out.push(ShellEffect::PresentationChanged);
        }
    }

    /// Replace Current: the active match is replaced only while the note shows it selected; a
    /// first press with the selection elsewhere selects it instead (`replace_current_action`).
    /// Matches made stale by an edit are rescanned first.
    pub fn replace_current_match(&mut self, out: &mut ShellEffects) {
        // It goes to the coordinator itself, so it asks what `dispatch` asks.
        if !replacement_allowed(&self.search) || !self.takes_edits() {
            return;
        }
        self.refresh_stale_search();
        let generation = self.coordinator.view().generation;
        let action = replace_current_action(
            self.search.active_range(),
            self.editor.selection.normalized_range(),
        );
        let range = match action {
            ReplaceCurrentAction::Nothing => return,
            ReplaceCurrentAction::Select => {
                self.select_active_match(out);
                return;
            }
            ReplaceCurrentAction::Replace(range) => range,
        };
        let result = self.coordinator.dispatch(AppIntent::ReplaceLiteralMatch {
            expected_generation: generation,
            range: range.clone(),
            query: self.search.query.clone(),
            replacement: self.search.replacement.clone(),
            options: self.search.options(),
            timestamp_ms: self.now_ms(),
        });
        match result {
            Ok(effect) => {
                let end = replacement_end(&effect, &range);
                // Applying the change rescans Search against the new text, in its own turn; the
                // next match is looked for once that rescan is done (`Turn::MatchReplaced`).
                self.apply_app_effect(effect, out);
                out.turn(Turn::MatchReplaced { end });
            }
            Err(error) => {
                self.show_notice(Notice::editor_failure(&error), out);
                // The active match is selected for the keyboard and the Replace button alike.
                self.select_active_match(out);
            }
        }
    }

    /// After Replace Current's change and its rescan: the next match is searched for after the
    /// inserted text, so while a later match exists a replacement that contains the query is not
    /// replaced again in place. It is selected, so each further press replaces one match.
    pub(super) fn after_match_replaced(&mut self, end: usize, out: &mut ShellEffects) {
        self.search.activate_after_replaced(end);
        self.select_active_match(out);
    }

    /// Replace All, for a non-empty query while replacing is allowed.
    pub fn replace_all_matches(&mut self, out: &mut ShellEffects) {
        if !replacement_allowed(&self.search) || self.search.query.is_empty() {
            return;
        }
        self.dispatch(
            AppIntent::ReplaceAllLiteral {
                expected_generation: self.coordinator.view().generation,
                selection: self.editor.selection,
                query: self.search.query.clone(),
                replacement: self.search.replacement.clone(),
                options: self.search.options(),
                timestamp_ms: self.now_ms(),
            },
            out,
        );
    }

    /// Takes the open Search off the screen once the view has no Source pane: the live session is
    /// left closed, so no key, IME event, press, Esc or auto-collapse guard finds it, and it holds
    /// no matches until `resume_search` puts it back.
    pub(super) fn park_search(&mut self, out: &mut ShellEffects) {
        self.parked_search = self.search.park();
        out.push(ShellEffect::ImeAreaChanged);
        out.push(ShellEffect::RedrawNeeded);
    }

    /// Puts the parked Search back as it was once the view has a Source pane again, rescanned
    /// against the current document. While Search has the keyboard the note's selection follows the
    /// active match, as it does on opening and navigating, so what is selected is what Replace
    /// Current replaces even when the document changed while Search was parked; while the note has
    /// it, the selection is the user's own and stays.
    pub(super) fn resume_search(&mut self, out: &mut ShellEffects) {
        let Some(parked) = self.parked_search.take() else {
            return;
        };
        let view = self.coordinator.view();
        self.search.resume(parked, view.text, view.generation);
        if self.search.has_keyboard()
            && let Some(range) = self.search.active_range()
        {
            self.editor.select(Selection::new(range.start, range.end));
            out.push(ShellEffect::SelectionChanged);
        }
        out.push(ShellEffect::ImeAreaChanged);
        out.push(ShellEffect::RedrawNeeded);
    }
}
