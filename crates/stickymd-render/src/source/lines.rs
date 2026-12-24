//! The lines of a source text, and the one mapping between a line of the note and the line the
//! layout shows for it.
//!
//! cosmic-text ends a paragraph at every character of bidi class B; the note ends a line at LF
//! only. So a layout line holds no other such character: each is shown as a blank stand-in.
//!
//! The stand-in is a ZERO WIDTH SPACE given the room of a space. It is a grapheme of its own on
//! both sides, as the separator it stands for is, so the caret stops of the two lines are the
//! same; a real space would take a following combining mark into one character. No invisible
//! character of one byte exists, so the stand-in can be longer than the separator, and offsets
//! go through `to_shown` and `from_shown`.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-separators

use std::borrow::Cow;

use cosmic_text::{Attrs, AttrsList};

const STAND_IN: char = '\u{200b}';
const STAND_IN_LENGTH: usize = STAND_IN.len_utf8();
/// The room of a stand-in, in ems: about a space of the Latin fonts.
const STAND_IN_EMS: f32 = 0.3;

/// The lines of `text`: one more than it has LFs.
pub(super) fn source_lines(text: &str) -> std::str::Split<'_, char> {
    text.split('\n')
}

/// Bidi class B: every character at which the layout ends a paragraph. A line of the note holds
/// no LF, but a composition or a shell field can, and shows it as a blank like the others.
fn is_separator(character: char) -> bool {
    matches!(
        character,
        '\n' | '\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2029}'
    )
}

/// The separators of a text of the note that its lines keep: all but the LFs between them.
pub(super) fn separators(text: &str) -> usize {
    text.chars()
        .filter(|&character| character != '\n' && is_separator(character))
        .count()
}

/// The text the layout gets for `line`; borrowed when there is nothing to stand in for.
pub(super) fn shown(line: &str) -> Cow<'_, str> {
    if line.contains(is_separator) {
        Cow::Owned(line.replace(is_separator, "\u{200b}"))
    } else {
        Cow::Borrowed(line)
    }
}

/// The offset in `shown(line)` of the offset `at` of `line`. Total, as some offsets come from
/// an input method: one that is no boundary of `line` moves with the separators before it.
pub(super) fn to_shown(line: &str, at: usize) -> usize {
    line.match_indices(is_separator)
        .take_while(|(start, separator)| start + separator.len() <= at)
        .fold(at, |shown, (_, separator)| {
            shown.saturating_add(STAND_IN_LENGTH - separator.len())
        })
}

/// The offset in `line` of the boundary `at` of `shown(line)`; inside a stand-in, its start.
pub(super) fn from_shown(line: &str, at: usize) -> usize {
    // How much longer the shown text is up to here.
    let mut longer = 0;
    for (start, separator) in line.match_indices(is_separator) {
        let shown = start + longer;
        if at <= shown {
            break;
        }
        if at < shown + STAND_IN_LENGTH {
            return start;
        }
        longer += STAND_IN_LENGTH - separator.len();
    }
    at - longer
}

/// Gives each stand-in of `shown(line)` in `attrs` the room of a space.
pub(super) fn space_stand_ins(line: &str, attrs: &mut AttrsList, base: &Attrs) {
    let spaced = base.clone().letter_spacing(STAND_IN_EMS);
    let mut longer = 0;
    for (start, separator) in line.match_indices(is_separator) {
        let shown = start + longer;
        attrs.add_span(shown..shown + STAND_IN_LENGTH, &spaced);
        longer += STAND_IN_LENGTH - separator.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_go_there_and_back_around_separators_of_every_length() {
        let line = "a\rb\u{85}\u{2029}中\u{1c}";
        let text = shown(line);
        assert_eq!(text, "a\u{200b}b\u{200b}\u{200b}中\u{200b}");
        for (at, _) in line.char_indices().chain([(line.len(), ' ')]) {
            let there = to_shown(line, at);
            assert!(text.is_char_boundary(there));
            assert_eq!(from_shown(line, there), at);
        }
        assert_eq!(from_shown(line, 2), 1);
        // Inside a character and past the end: no panic.
        assert_eq!(to_shown("中\r", 1), 1);
        assert_eq!(to_shown("\u{85}", 1), 1);
        assert_eq!(to_shown("a\r", 9), 11);
        assert_eq!(to_shown("a\r", usize::MAX), usize::MAX);
        assert!(matches!(shown("plain 中文"), Cow::Borrowed(_)));
    }

    #[test]
    fn the_separators_are_the_paragraph_ends_of_the_layout() {
        for character in (0..=char::MAX as u32).filter_map(char::from_u32) {
            let text = format!("é{character}é");
            let split = cosmic_text::BidiParagraphs::new(&text).count() > 1;
            assert_eq!(split, is_separator(character), "U+{:04X}", character as u32);
        }
    }
}
