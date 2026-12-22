//! Non-authoritative Source find/replace interaction session.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-find-replace

use stickymd_core::{Generation, Selection};

use super::navigation::{next_grapheme_boundary, previous_grapheme_boundary};
use crate::instruction::LiteralSearchOptions;
use crate::source_search::{LiteralMatch, find_literal_matches};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchField {
    Query,
    Replacement,
}

#[derive(Debug, Clone)]
pub struct SearchSession {
    pub open: bool,
    pub replace_visible: bool,
    pub focused: SearchField,
    pub query: String,
    pub replacement: String,
    pub case_sensitive: bool,
    pub preedit: String,
    /// A press on the note or Preview gave the keyboard to them while the panel stays open.
    yielded: bool,
    preedit_cursor: Option<(usize, usize)>,
    generation: Option<Generation>,
    matches: Vec<LiteralMatch>,
    active: Option<usize>,
    /// Where the match for an edited query is looked for: the selection the panel opened on, then
    /// each match navigated to or replaced. A place in the note, not a match.
    origin: usize,
    /// The text `origin` is a place in. Unlike `generation` it survives parking.
    origin_generation: Option<Generation>,
    /// The focused field's whole text is marked: what is typed next replaces it. Not a selection;
    /// it is all of the text or nothing.
    marked: bool,
    query_cursor: usize,
    replacement_cursor: usize,
    truncated: bool,
}

/// An open Search taken off the screen while the view has no Source pane (plan 07). It owns the
/// whole session but has no method of its own, so nothing can type into it, navigate it or
/// rescan it; [`SearchSession::resume`] is the only way back.
#[derive(Debug)]
pub struct ParkedSearch(SearchSession);

impl Default for SearchSession {
    fn default() -> Self {
        Self {
            open: false,
            replace_visible: false,
            focused: SearchField::Query,
            query: String::new(),
            replacement: String::new(),
            case_sensitive: false,
            preedit: String::new(),
            yielded: false,
            preedit_cursor: None,
            generation: None,
            matches: Vec::new(),
            active: None,
            origin: 0,
            origin_generation: None,
            marked: false,
            query_cursor: 0,
            replacement_cursor: 0,
            truncated: false,
        }
    }
}

impl SearchSession {
    pub fn open(
        &mut self,
        replace: bool,
        selected: Option<&str>,
        text: &str,
        generation: Generation,
    ) {
        self.open = true;
        self.yielded = false;
        self.replace_visible = replace;
        self.focused = if replace {
            SearchField::Replacement
        } else {
            SearchField::Query
        };
        if let Some(selected) = selected.filter(|value| !value.contains(['\r', '\n'])) {
            self.query.clear();
            self.query.push_str(selected);
            self.query_cursor = self.query.len();
        }
        self.refresh(text, generation);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.generation = None;
        // Match ranges are a potentially large document projection. Keep the
        // user's small query/replacement strings for the next invocation, but
        // release the derived index as soon as the overlay closes.
        self.matches = Vec::new();
        self.active = None;
        self.truncated = false;
        self.marked = false;
        self.preedit.clear();
        self.preedit_cursor = None;
    }

    /// Parks an open Search and leaves this session closed and empty; a closed one is not
    /// parked. The parked Search keeps its fields, cursors, focus, replacement row, case option
    /// and the active match's place, and drops the match projection, which it would otherwise
    /// hold while observing no edits. The caller refuses to park a composing Search; were it
    /// asked to, the preedit (a projection, never field text) is dropped rather than leaving an
    /// undrawn Search open.
    pub fn park(&mut self) -> Option<ParkedSearch> {
        if !self.open {
            return None;
        }
        // `take` moves the strings and the match vector out without copying them.
        let mut parked = std::mem::take(self);
        parked.generation = None;
        parked.matches = Vec::new();
        parked.truncated = false;
        parked.marked = false;
        parked.preedit.clear();
        parked.preedit_cursor = None;
        Some(ParkedSearch(parked))
    }

    /// Puts a parked Search back as it was and rescans it against the current document, so the
    /// active match keeps its place when the document did not change.
    pub fn resume(&mut self, parked: ParkedSearch, text: &str, generation: Generation) {
        debug_assert!(
            !self.open,
            "a parked Search exists only while the live one is closed"
        );
        *self = parked.0;
        self.refresh(text, generation);
    }

    /// Whether keys and the IME go to the panel's field. An open panel shares the window with the
    /// note: exactly one of them has the keyboard (plan 07 #source-find-replace).
    pub fn has_keyboard(&self) -> bool {
        self.open && !self.yielded
    }

    /// Whether `field` is the one that takes keys, shown with the caret and the focus colour.
    pub fn field_has_keyboard(&self, field: SearchField) -> bool {
        self.has_keyboard() && self.focused == field
    }

    /// The keyboard goes to the panel; what is typed, matched and active does not change.
    pub fn take_keyboard(&mut self) {
        self.yielded = false;
    }

    /// The keyboard goes to the pane that was pressed. The shell drops presses while the field
    /// composes, so no composition is ever left without its field.
    pub fn yield_keyboard(&mut self) {
        debug_assert!(!self.is_composing(), "a composing field keeps the keyboard");
        self.marked = false;
        self.yielded = true;
    }

    pub fn options(&self) -> LiteralSearchOptions {
        LiteralSearchOptions {
            case_sensitive: self.case_sensitive,
        }
    }

    pub fn refresh(&mut self, text: &str, generation: Generation) {
        // Closed search is not an observer of canonical edits. Besides saving
        // an O(n) scan per keystroke, this prevents a dismissed overlay from
        // retaining up to the bounded maximum match projection indefinitely.
        if !self.open {
            return;
        }
        let result = find_literal_matches(text, &self.query, self.options());
        self.generation = Some(generation);
        let note_changed = self.origin_generation.replace(generation) != Some(generation);
        self.matches = result.ranges;
        self.truncated = result.truncated;
        self.active = match (self.active, self.matches.is_empty()) {
            (_, true) => None,
            (Some(active), false) => Some(active.min(self.matches.len() - 1)),
            (None, false) => Some(0),
        };
        if note_changed {
            // The old place means nothing in the new text.
            self.origin = self.active_range().map_or(0, |range| range.start);
        }
    }

    pub fn is_current(&self, generation: Generation) -> bool {
        self.generation == Some(generation)
    }

    pub fn active_range(&self) -> Option<std::ops::Range<usize>> {
        self.active
            .and_then(|active| self.matches.get(active))
            .copied()
            .map(LiteralMatch::range)
    }

    pub fn match_summary(&self) -> (usize, usize, bool) {
        (
            self.active.map_or(0, |active| active + 1),
            self.matches.len(),
            self.truncated,
        )
    }

    pub fn next(&mut self, reverse: bool) -> Option<Selection> {
        if self.matches.is_empty() {
            self.active = None;
            return None;
        }
        let next = match (self.active, reverse) {
            (Some(0), true) | (None, true) => self.matches.len() - 1,
            (Some(active), true) => active - 1,
            (Some(active), false) => (active + 1) % self.matches.len(),
            (None, false) => 0,
        };
        self.active = Some(next);
        self.marked = false;
        self.origin = self.active_range().map_or(self.origin, |range| range.start);
        self.active_range()
            .map(|range| Selection::new(range.start, range.end))
    }

    /// Makes the first match that starts at or after `byte` active, wrapping to the first match
    /// as navigation does; no match leaves none active. An edited query is looked for from there
    /// too. Matches are ascending and disjoint, so this is a binary search, O(log matches).
    pub fn activate_from(&mut self, byte: usize) {
        self.origin = byte;
        let next = self
            .matches
            .partition_point(|found| found.range().start < byte);
        self.active = match (next < self.matches.len(), self.matches.is_empty()) {
            (_, true) => None,
            (true, false) => Some(next),
            (false, false) => Some(0),
        };
    }

    /// Opening on a selection that starts at `byte` (a caret there without one): the match that
    /// holds it is active, or else the first after it, wrapping. O(log matches).
    pub fn activate_at(&mut self, byte: usize) {
        let at = self
            .matches
            .partition_point(|found| found.range().end <= byte);
        let holding = self
            .matches
            .get(at)
            .map_or(byte, |found| found.range().start.min(byte));
        self.activate_from(holding);
    }

    /// The search itself changed, not the note: the active match is looked for again from where
    /// the search started, so refining a query never jumps to the top of the note.
    fn search_again(&mut self, text: &str, generation: Generation) {
        self.refresh(text, generation);
        self.activate_from(self.origin);
    }

    /// The active match was replaced and the text it became ends at `end`: the first match from
    /// there on is active, and an edited query is looked for from it.
    pub fn activate_after_replaced(&mut self, end: usize) {
        self.activate_from(end);
        self.origin = self.active_range().map_or(end, |range| range.start);
    }

    /// An edited query is looked for from `byte` on; the active match stays.
    pub fn start_from(&mut self, byte: usize) {
        self.origin = byte;
    }

    /// Marks the focused field's whole text, if it has any, for what is typed next to replace.
    pub fn mark_field(&mut self) {
        self.marked = !self.field_value_and_cursor(self.focused).0.is_empty();
    }

    /// Whether `field` shows its text marked. Not while a composition stands in for it.
    pub fn field_is_marked(&self, field: SearchField) -> bool {
        self.marked && self.field_has_keyboard(field) && !self.is_composing()
    }

    /// Takes the mark, emptying the field it covered. Whether there was one.
    fn take_marked_text(&mut self) -> bool {
        let marked = std::mem::take(&mut self.marked);
        if marked {
            let (value, cursor) = self.focused_value_mut();
            value.clear();
            *cursor = 0;
        }
        marked
    }

    /// What edits the panel answers whether the search ran again, and with it a new active match
    /// (`AppSession::edit_search`).
    pub fn toggle_case(&mut self, text: &str, generation: Generation) -> bool {
        self.case_sensitive = !self.case_sensitive;
        self.search_again(text, generation);
        true
    }

    /// The focused field's text changed: the search runs again if that is the query.
    fn field_edited(&mut self, text: &str, generation: Generation) -> bool {
        let query = self.focused == SearchField::Query;
        if query {
            self.search_again(text, generation);
        }
        query
    }

    pub fn focus_next(&mut self) {
        self.marked = false;
        if self.replace_visible {
            self.focused = match self.focused {
                SearchField::Query => SearchField::Replacement,
                SearchField::Replacement => SearchField::Query,
            };
        }
    }

    pub fn show_replace(&mut self) {
        self.replace_visible = true;
        self.marked = false;
        self.focused = SearchField::Replacement;
    }

    pub fn set_preedit(&mut self, text: String, cursor: Option<(usize, usize)>) {
        self.preedit = text;
        self.preedit_cursor = cursor;
    }

    pub fn commit_preedit(&mut self, text: &str, source: &str, generation: Generation) -> bool {
        self.preedit.clear();
        self.preedit_cursor = None;
        self.insert(text, source, generation)
    }

    pub fn is_composing(&self) -> bool {
        !self.preedit.is_empty()
    }

    pub fn insert(&mut self, inserted: &str, text: &str, generation: Generation) -> bool {
        if inserted.is_empty() || inserted.chars().any(char::is_control) {
            return false;
        }
        self.take_marked_text();
        let (value, cursor) = self.focused_value_mut();
        value.insert_str(*cursor, inserted);
        *cursor += inserted.len();
        self.field_edited(text, generation)
    }

    pub fn backspace(&mut self, text: &str, generation: Generation) -> bool {
        self.erase(text, generation, |value, cursor| {
            previous_grapheme_boundary(value, cursor)..cursor
        })
    }

    pub fn delete(&mut self, text: &str, generation: Generation) -> bool {
        self.erase(text, generation, |value, cursor| {
            cursor..next_grapheme_boundary(value, cursor)
        })
    }

    /// Erases the marked text, or what `beside` finds next to the cursor. With nothing to erase
    /// the search does not run again.
    fn erase(
        &mut self,
        text: &str,
        generation: Generation,
        beside: impl FnOnce(&str, usize) -> std::ops::Range<usize>,
    ) -> bool {
        if !self.take_marked_text() {
            let (value, cursor) = self.focused_value_mut();
            let range = beside(value, *cursor);
            if range.is_empty() {
                return false;
            }
            *cursor = range.start;
            value.replace_range(range, "");
        }
        self.field_edited(text, generation)
    }

    pub fn move_cursor(&mut self, right: bool) {
        let marked = std::mem::take(&mut self.marked);
        let (value, cursor) = self.focused_value_mut();
        if marked {
            *cursor = if right { value.len() } else { 0 };
            return;
        }
        *cursor = if right {
            next_grapheme_boundary(value, *cursor)
        } else {
            previous_grapheme_boundary(value, *cursor)
        };
    }

    pub fn composed_field(&self, field: SearchField) -> (String, usize) {
        let (value, committed_cursor) = self.field_value_and_cursor(field);
        let mut display = value.to_owned();
        if self.focused != field || self.preedit.is_empty() {
            return (display, committed_cursor);
        }
        let mut committed_cursor = committed_cursor;
        if self.marked {
            // The commit replaces the marked text, so the composition stands in its place.
            display.clear();
            committed_cursor = 0;
        }
        display.insert_str(committed_cursor, &self.preedit);
        let mut preedit_cursor = self
            .preedit_cursor
            .map_or(self.preedit.len(), |(_, end)| end.min(self.preedit.len()));
        while preedit_cursor > 0 && !self.preedit.is_char_boundary(preedit_cursor) {
            preedit_cursor -= 1;
        }
        (display, committed_cursor + preedit_cursor)
    }

    /// A press on `field`, its cursor at `cursor` when the pointer named a place in the text.
    pub fn press_field(&mut self, field: SearchField, cursor: Option<usize>) {
        self.marked = false;
        self.focused = field;
        if let Some(cursor) = cursor {
            let committed = self.field_value_and_cursor(field).0.len();
            self.set_focused_cursor(cursor.min(committed));
        }
    }

    pub fn set_focused_cursor(&mut self, cursor: usize) -> bool {
        if self.is_composing() {
            return false;
        }
        self.marked = false;
        let (value, current) = self.focused_value_mut();
        if cursor > value.len() || !value.is_char_boundary(cursor) {
            return false;
        }
        *current = cursor;
        true
    }

    fn field_value_and_cursor(&self, field: SearchField) -> (&str, usize) {
        match field {
            SearchField::Query => (&self.query, self.query_cursor),
            SearchField::Replacement => (&self.replacement, self.replacement_cursor),
        }
    }

    fn focused_value_mut(&mut self) -> (&mut String, &mut usize) {
        match self.focused {
            SearchField::Query => (&mut self.query, &mut self.query_cursor),
            SearchField::Replacement => (&mut self.replacement, &mut self.replacement_cursor),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_session_invalidates_generation_and_wraps_navigation() {
        let mut session = SearchSession::default();
        session.open(false, Some("a"), "a b a", Generation::initial());
        assert_eq!(session.match_summary(), (1, 2, false));
        assert_eq!(session.next(false), Some(Selection::new(4, 5)));
        assert_eq!(session.next(false), Some(Selection::new(0, 1)));
        let next = Generation::initial().checked_next().unwrap();
        assert!(!session.is_current(next));
        session.refresh("a", next);
        assert!(session.is_current(next));
        assert_eq!(session.active_range(), Some(0..1));
    }

    #[test]
    fn query_edits_are_grapheme_safe_and_replacement_is_independent() {
        let mut session = SearchSession::default();
        session.open(false, None, "🙂a🙂", Generation::initial());
        session.insert("🙂", "🙂a🙂", Generation::initial());
        assert_eq!(session.match_summary().1, 2);
        session.backspace("🙂a🙂", Generation::initial());
        assert!(session.query.is_empty());
        session.show_replace();
        session.insert("中", "🙂a🙂", Generation::initial());
        assert_eq!(session.replacement, "中");
        assert!(session.query.is_empty());
    }

    #[test]
    fn search_session_defaults_to_case_insensitive_matching() {
        let mut session = SearchSession::default();
        session.open(false, Some("rust"), "Rust rust", Generation::initial());
        assert!(!session.case_sensitive);
        assert_eq!(session.match_summary(), (1, 2, false));
    }

    #[test]
    fn closed_search_releases_match_projection_and_ignores_document_refreshes() {
        let mut session = SearchSession::default();
        let source = "a".repeat(100_000);
        session.open(false, Some("a"), &source, Generation::initial());
        assert_eq!(session.match_summary(), (1, 100_000, false));
        assert!(session.matches.capacity() >= 100_000);

        session.close();
        assert_eq!(session.match_summary(), (0, 0, false));
        assert_eq!(session.matches.capacity(), 0);
        assert!(!session.is_current(Generation::initial()));

        let next = Generation::initial().checked_next().unwrap();
        session.refresh(&source, next);
        assert_eq!(session.match_summary(), (0, 0, false));
        assert!(!session.is_current(next));
        assert_eq!(session.query, "a", "closing retains only cheap user input");
    }

    #[test]
    fn preedit_is_projected_at_the_field_cursor_without_mutating_committed_text() {
        let mut session = SearchSession::default();
        session.open(false, None, "ab", Generation::initial());
        session.insert("ab", "ab", Generation::initial());
        session.move_cursor(false);
        session.set_preedit("中文".into(), Some((0, "中".len())));

        let (display, cursor) = session.composed_field(SearchField::Query);

        assert_eq!(display, "a中文b");
        assert_eq!(cursor, "a中".len());
        assert_eq!(session.query, "ab");
        assert!(
            !session.set_focused_cursor(0),
            "mouse cannot steal an active IME composition"
        );
    }

    #[test]
    fn replace_expansion_reuses_the_same_query_and_match_projection() {
        let mut session = SearchSession::default();
        session.open(false, Some("a"), "a b a", Generation::initial());
        let before = session.match_summary();

        session.show_replace();

        assert!(session.open && session.replace_visible);
        assert_eq!(session.focused, SearchField::Replacement);
        assert_eq!(session.query, "a");
        assert_eq!(session.match_summary(), before);
    }

    #[test]
    fn a_parked_search_comes_back_as_it_was_without_holding_matches() {
        let text = "a b A b a";
        let generation = Generation::initial();
        let mut session = SearchSession::default();
        session.open(true, Some("a"), text, generation);
        session.toggle_case(text, generation);
        session.replacement.push_str("xy");
        session.replacement_cursor = 1;
        session.query_cursor = 0;
        session.next(false);
        let before = session.clone();
        // Case-sensitive, so `A` is not a match and the second `a` is active.
        assert!(before.case_sensitive);
        assert_eq!(before.match_summary(), (2, 2, false));

        let parked = session.park().unwrap();
        // The live session is closed and empty, so nothing that reads it finds a Search.
        assert!(!session.open);
        assert!(session.query.is_empty() && session.matches.is_empty());
        assert_eq!(session.active_range(), None);
        // The parked one holds no match projection.
        assert!(parked.0.matches.is_empty() && parked.0.generation.is_none());

        session.resume(parked, text, generation);
        assert!(session.open && session.replace_visible);
        assert_eq!(session.focused, SearchField::Replacement);
        assert_eq!(session.query, before.query);
        assert_eq!(session.replacement, before.replacement);
        assert_eq!(session.case_sensitive, before.case_sensitive);
        assert_eq!(session.query_cursor, before.query_cursor);
        assert_eq!(session.replacement_cursor, before.replacement_cursor);
        assert_eq!(session.matches, before.matches);
        assert_eq!(session.match_summary(), before.match_summary());
        assert_eq!(session.active_range(), before.active_range());
        assert!(session.is_current(generation));
    }

    #[test]
    fn a_resumed_search_rescans_the_current_document() {
        let mut session = SearchSession::default();
        session.open(false, Some("a"), "a a a", Generation::initial());
        session.next(false);
        session.next(false);
        let parked = session.park().unwrap();

        let changed = Generation::initial().checked_next().unwrap();
        session.resume(parked, "b a", changed);
        assert!(session.is_current(changed));
        // The active match keeps its place where it still exists, else the last one.
        assert_eq!(session.match_summary(), (1, 1, false));
        assert_eq!(session.active_range(), Some(2..3));

        let parked = session.park().unwrap();
        let emptied = changed.checked_next().unwrap();
        session.resume(parked, "b", emptied);
        assert!(session.open);
        assert_eq!(session.match_summary(), (0, 0, false));
        assert_eq!(session.active_range(), None);
    }

    #[test]
    fn only_an_open_search_is_parked_and_a_preedit_does_not_survive_it() {
        let mut session = SearchSession::default();
        session.query.push_str("kept");
        assert!(session.park().is_none());
        assert_eq!(session.query, "kept");

        session.open(false, None, "kept", Generation::initial());
        session.set_preedit("中".into(), Some((0, "中".len())));
        let parked = session.park().unwrap();
        session.resume(parked, "kept", Generation::initial());
        assert!(!session.is_composing());
        assert_eq!(session.query, "kept");
    }

    #[test]
    fn a_visit_to_preview_keeps_the_place_only_while_the_text_is_the_same() {
        let text = "ab cd ab";
        let opened = || {
            let mut session = SearchSession::default();
            session.open(false, Some("ab"), text, Generation::initial());
            session.next(false);
            session.insert("z", text, Generation::initial());
            assert_eq!(session.active_range(), None, "abz is nowhere");
            session.park().unwrap()
        };
        for (generation, expected) in [
            (Generation::initial(), 6..8),
            (Generation::initial().checked_next().unwrap(), 0..2),
        ] {
            let mut session = SearchSession::default();
            session.resume(opened(), text, generation);
            session.backspace(text, generation);
            assert_eq!(session.query, "ab");
            assert_eq!(session.active_range(), Some(expected));
        }
    }

    #[test]
    fn the_match_after_a_position_becomes_active_and_wraps_to_the_first() {
        let generation = Generation::initial();
        let mut session = SearchSession::default();
        // `a b a` after its first `a` became `aa`: the inserted text ends at byte 2.
        session.open(false, Some("a"), "aa b a", generation);
        assert_eq!(session.match_summary(), (1, 3, false));
        session.activate_from(2);
        assert_eq!(session.active_range(), Some(5..6));
        // A match starting exactly there is the next one.
        session.activate_from(5);
        assert_eq!(session.active_range(), Some(5..6));
        // Past the last match, the first one is next.
        session.activate_from(6);
        assert_eq!(session.active_range(), Some(0..1));
        session.activate_from(0);
        assert_eq!(session.active_range(), Some(0..1));

        session.refresh("b", generation.checked_next().unwrap());
        session.activate_from(0);
        assert_eq!(session.active_range(), None);
    }
}
