//! Words of the source text: what a double click selects and what a word-wise move or delete
//! steps over.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#common-editing

use std::ops::Range;

use stickymd_render::source::is_cjk;
use unicode_segmentation::UnicodeSegmentation;

use super::navigation::{logical_line_end, logical_line_start, previous_grapheme_boundary};

/// Adjacent UAX #29 segments of one class are one word, except that `Single` segments stay as they
/// are: UAX #29 already joined the letters, digits, underscores and apostrophes of each, and an
/// emoji or another symbol stands alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Cjk,
    Single,
    Punctuation,
}

fn class_of(segment: &str) -> Class {
    match segment.chars().next() {
        Some(first) if is_cjk(first) => Class::Cjk,
        Some(first) if is_punctuation(first) => Class::Punctuation,
        _ => Class::Single,
    }
}

/// ASCII, Latin-1, general, CJK and fullwidth punctuation. An underscore joins a word instead.
fn is_punctuation(character: char) -> bool {
    match character {
        '_' => false,
        '\u{a1}'..='\u{bf}'
        | '\u{2010}'..='\u{205e}'
        | '\u{3001}'..='\u{303f}'
        | '\u{fe10}'..='\u{fe6f}'
        | '\u{ff01}'..='\u{ff65}' => !character.is_alphanumeric(),
        _ => character.is_ascii_punctuation(),
    }
}

/// A blank with a combining mark on it is a character the user sees, so it is not blank.
fn is_blank(grapheme: &str) -> bool {
    grapheme.chars().all(char::is_whitespace)
}

/// The word, the run of punctuation or the run of blanks that holds the character at `byte`,
/// within its line. At the line's end it is the last one of the line; an empty line gives an
/// empty range.
///
/// Segments only the blank-delimited piece around `byte`, so the cost follows that piece.
pub fn word_at(text: &str, byte: usize) -> Range<usize> {
    let (line_start, line_end) = (logical_line_start(text, byte), logical_line_end(text, byte));
    if line_start == line_end {
        return line_start..line_start;
    }
    let at = if byte >= line_end {
        previous_grapheme_boundary(text, line_end)
    } else {
        byte
    };
    let on_blank = text[at..line_end]
        .graphemes(true)
        .next()
        .is_some_and(is_blank);
    let ends_piece = |grapheme: &str| is_blank(grapheme) != on_blank;
    let start = text[line_start..at]
        .grapheme_indices(true)
        .rev()
        .find(|(_, grapheme)| ends_piece(grapheme))
        .map_or(line_start, |(index, grapheme)| {
            line_start + index + grapheme.len()
        });
    let end = text[at..line_end]
        .grapheme_indices(true)
        .find(|(_, grapheme)| ends_piece(grapheme))
        .map_or(line_end, |(offset, _)| at + offset);
    if on_blank {
        return start..end;
    }
    let mut word = start..start;
    let mut class = None;
    for (offset, segment) in text[start..end].split_word_bound_indices() {
        let segment_class = class_of(segment);
        if class != Some(segment_class) || segment_class == Class::Single {
            if word.end > at {
                break;
            }
            word.start = start + offset;
        }
        class = Some(segment_class);
        word.end = start + offset + segment.len();
    }
    word
}

/// Where one word-wise step from `byte` lands: forward the end of the next word, backward the
/// start of the previous one, past the blanks between. A step never leaves its line except from
/// the line's edge, where it crosses the line break alone.
pub fn word_step(text: &str, byte: usize, forward: bool) -> usize {
    if forward {
        let line_end = logical_line_end(text, byte);
        if byte >= line_end {
            // The line feed alone: a carriage return before it is text (plan 05).
            return (line_end + 1).min(text.len());
        }
        let next = byte + blanks_len(text[byte..line_end].graphemes(true));
        if next == line_end {
            line_end
        } else {
            word_at(text, next).end
        }
    } else {
        let line_start = logical_line_start(text, byte);
        if byte <= line_start {
            return line_start.saturating_sub(1);
        }
        let before = byte - blanks_len(text[line_start..byte].graphemes(true).rev());
        if before == line_start {
            line_start
        } else {
            word_at(text, previous_grapheme_boundary(text, before)).start
        }
    }
}

/// The bytes of the blanks `graphemes` starts with.
fn blanks_len<'a>(graphemes: impl Iterator<Item = &'a str>) -> usize {
    graphemes
        .take_while(|grapheme| is_blank(grapheme))
        .map(str::len)
        .sum()
}

/// The logical line that holds `byte`, its line break included.
pub fn line_at(text: &str, byte: usize) -> Range<usize> {
    let end = logical_line_end(text, byte);
    logical_line_start(text, byte)..(end + 1).min(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word<'a>(text: &'a str, before: &str) -> &'a str {
        assert!(text.starts_with(before));
        &text[word_at(text, before.len())]
    }

    #[test]
    fn a_word_is_a_run_of_one_kind_within_its_line() {
        let text = "使用 Rust语言，don't snake_case **粗体** 3.14\n下一行";
        for (before, expected) in [
            ("", "使用"),
            ("使", "使用"),
            ("使用", " "),
            ("使用 Ru", "Rust"),
            ("使用 Rust", "语言"),
            ("使用 Rust语言", "，"),
            ("使用 Rust语言，don'", "don't"),
            ("使用 Rust语言，don't snake", "snake_case"),
            ("使用 Rust语言，don't snake_case *", "**"),
            ("使用 Rust语言，don't snake_case **粗", "粗体"),
            ("使用 Rust语言，don't snake_case **粗体** 3", "3.14"),
            // The end of a line answers its last word, never the next line's first.
            ("使用 Rust语言，don't snake_case **粗体** 3.14", "3.14"),
        ] {
            assert_eq!(word(text, before), expected, "{before:?}");
        }
        assert_eq!(word_at("a\n\nb", 2), 2..2, "an empty line has no word");
        assert_eq!(word_at("", 0), 0..0);
        assert_eq!(word("a \t b", "a "), " \t ");
        assert_eq!(word("한국어 text", "한"), "한국어");
        assert_eq!(word("👨‍👩‍👧‍👦 x", ""), "👨‍👩‍👧‍👦");
        // A symbol is no punctuation: it stands alone.
        assert_eq!(word("🙂!? x", ""), "🙂");
        assert_eq!(word("🙂!? x", "🙂"), "!?");
        // A blank that carries a mark is one visible character, never split from its mark.
        assert_eq!(word("a \u{301}b", "a"), " \u{301}");
        assert_eq!(word("a  \u{301}b", "a"), " ");
    }

    #[test]
    fn steps_visit_word_edges_and_cross_a_line_break_alone() {
        let text = "你好，  world_1!\n  end";
        let mut forward = vec![0];
        while *forward.last().unwrap() < text.len() {
            forward.push(word_step(text, *forward.last().unwrap(), true));
        }
        let stops: Vec<&str> = forward.windows(2).map(|w| &text[w[0]..w[1]]).collect();
        assert_eq!(stops, ["你好", "，", "  world_1", "!", "\n", "  end"]);

        let mut backward = vec![text.len()];
        while *backward.last().unwrap() > 0 {
            backward.push(word_step(text, *backward.last().unwrap(), false));
        }
        let stops: Vec<&str> = backward.windows(2).map(|w| &text[w[1]..w[0]]).collect();
        assert_eq!(stops, ["end", "  ", "\n", "!", "world_1", "，  ", "你好"]);

        assert_eq!(word_step(text, text.len(), true), text.len());
        assert_eq!(word_step(text, 0, false), 0);
        // From inside a word a step ends at that word's own edge.
        assert_eq!(word_step("don't go", 3, true), 5);
        assert_eq!(word_step("don't go", 4, false), 0);
        // A lone carriage return is text: the step over the break beside it takes only the break.
        assert_eq!(word_step("a\r\nb", 3, false), 2);
        assert_eq!(word_step("a\r\nb", 2, true), 3);
        assert_eq!(word_step("a \u{301}b", 1, true), 4);
        assert_eq!(word_step("a \u{301}b", 4, false), 1);
    }

    #[test]
    fn a_line_includes_its_break() {
        assert_eq!(line_at("ab\ncd", 1), 0..3);
        assert_eq!(line_at("ab\ncd", 2), 0..3);
        assert_eq!(line_at("ab\ncd", 4), 3..5);
        assert_eq!(line_at("", 0), 0..0);
    }

    #[test]
    fn every_result_is_a_grapheme_boundary() {
        let text = "a \u{301}b\u{3000}全角 e\u{301}é🇨🇳🇨🇳，。\t\n\u{301}x";
        let boundaries: Vec<usize> = text
            .grapheme_indices(true)
            .map(|(start, _)| start)
            .chain([text.len()])
            .collect();
        for &byte in &boundaries {
            let word = word_at(text, byte);
            assert!(boundaries.contains(&word.start), "{byte}: {word:?}");
            assert!(boundaries.contains(&word.end), "{byte}: {word:?}");
            for forward in [false, true] {
                let stop = word_step(text, byte, forward);
                assert!(boundaries.contains(&stop), "{byte}: {stop}");
            }
        }
    }
}
