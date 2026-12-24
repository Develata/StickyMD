//! Unicode-grapheme navigation helpers.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor

use unicode_segmentation::UnicodeSegmentation;

pub fn previous_grapheme_boundary(text: &str, byte: usize) -> usize {
    let byte = floor_char_boundary(text, byte);
    // UAX #29 joins CR and LF, but here LF ends the line and a CR before it is text of the line,
    // with a stop of its own (plan 07 #source-separators).
    if text[..byte].ends_with("\r\n") {
        return byte - 1;
    }
    text[..byte]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(index, _)| index)
}

pub fn next_grapheme_boundary(text: &str, byte: usize) -> usize {
    let byte = floor_char_boundary(text, byte);
    if byte >= text.len() {
        return text.len();
    }
    let suffix = &text[byte..];
    if suffix.starts_with("\r\n") {
        return byte + 1;
    }
    suffix
        .graphemes(true)
        .next()
        .map_or(text.len(), |grapheme| byte + grapheme.len())
}

pub fn logical_line_start(text: &str, byte: usize) -> usize {
    let byte = floor_char_boundary(text, byte);
    text[..byte].rfind('\n').map_or(0, |index| index + 1)
}

pub fn logical_line_end(text: &str, byte: usize) -> usize {
    let byte = floor_char_boundary(text, byte);
    text[byte..]
        .find('\n')
        .map_or(text.len(), |offset| byte + offset)
}

pub(super) fn floor_char_boundary(text: &str, byte: usize) -> usize {
    let mut byte = byte.min(text.len());
    while !text.is_char_boundary(byte) {
        byte -= 1;
    }
    byte
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrows_step_over_complete_graphemes() {
        for grapheme in ["a", "中", "é", "e\u{301}", "🙂", "👨‍👩‍👧‍👦", "🇨🇳"]
        {
            assert_eq!(next_grapheme_boundary(grapheme, 0), grapheme.len());
            assert_eq!(previous_grapheme_boundary(grapheme, grapheme.len()), 0);
        }
    }

    #[test]
    fn a_cr_before_the_line_end_is_a_stop_of_its_own() {
        let text = "a\r\nb";
        assert_eq!(next_grapheme_boundary(text, 1), 2);
        assert_eq!(next_grapheme_boundary(text, 2), 3);
        assert_eq!(previous_grapheme_boundary(text, 3), 2);
        assert_eq!(previous_grapheme_boundary(text, 2), 1);
    }

    #[test]
    fn every_other_separator_is_a_stop_of_its_own_even_before_a_mark() {
        for separator in ['\r', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2029}'] {
            let text = format!("a{separator}\u{301}");
            let after = 1 + separator.len_utf8();
            assert_eq!(next_grapheme_boundary(&text, 1), after);
            assert_eq!(previous_grapheme_boundary(&text, after), 1);
        }
    }

    #[test]
    fn logical_line_bounds_exclude_newline() {
        let text = "first\n第二行\nlast";
        let position = text.find('行').unwrap();
        assert_eq!(
            &text[logical_line_start(text, position)..logical_line_end(text, position)],
            "第二行"
        );
    }

    #[test]
    fn invalid_mid_codepoint_positions_are_clamped_without_panicking() {
        let text = "a中b";
        assert_eq!(previous_grapheme_boundary(text, 2), 0);
        assert_eq!(next_grapheme_boundary(text, 2), 4);
        assert_eq!(logical_line_start(text, 2), 0);
        assert_eq!(logical_line_end(text, 2), text.len());
    }
}
