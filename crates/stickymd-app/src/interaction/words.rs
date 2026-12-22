//! Words of the source text: what a double click selects and what a word-wise move or delete
//! steps over.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#common-editing

use std::ops::Range;

use stickymd_core::Selection;
use stickymd_render::source::is_cjk;
use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use super::navigation::{
    floor_char_boundary, logical_line_end, logical_line_start, previous_grapheme_boundary,
};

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
    let mut chars = segment.chars();
    let first = chars.next().expect("word segments are nonempty");
    if is_punctuation(first) && chars.all(is_punctuation) {
        Class::Punctuation
    } else if first.is_alphanumeric() && is_cjk(first) {
        Class::Cjk
    } else {
        Class::Single
    }
}

/// ASCII, Latin-1, general, CJK and fullwidth punctuation. An underscore, fullwidth too, joins a
/// word instead.
fn is_punctuation(character: char) -> bool {
    match character {
        '_' => false,
        '\u{a1}'
        | '\u{a7}'
        | '\u{ab}'
        | '\u{b6}'..='\u{b7}'
        | '\u{bb}'
        | '\u{bf}'
        | '\u{2010}'..='\u{2027}'
        | '\u{2030}'..='\u{2043}'
        | '\u{2045}'..='\u{2051}'
        | '\u{2053}'..='\u{205e}'
        | '\u{3001}'..='\u{3003}'
        | '\u{3008}'..='\u{3011}'
        | '\u{3014}'..='\u{301f}'
        | '\u{3030}'
        | '\u{303d}'
        | '\u{fe10}'..='\u{fe19}'
        | '\u{fe30}'..='\u{fe52}'
        | '\u{fe54}'..='\u{fe61}'
        | '\u{fe63}'
        | '\u{fe68}'
        | '\u{fe6a}'..='\u{fe6b}'
        | '\u{ff01}'..='\u{ff03}'
        | '\u{ff05}'..='\u{ff0a}'
        | '\u{ff0c}'..='\u{ff0f}'
        | '\u{ff1a}'..='\u{ff1b}'
        | '\u{ff1f}'..='\u{ff20}'
        | '\u{ff3b}'..='\u{ff3d}'
        | '\u{ff5b}'
        | '\u{ff5d}'
        | '\u{ff5f}'..='\u{ff65}' => true,
        _ => character.is_ascii_punctuation(),
    }
}

/// A blank with a combining mark on it is a character the user sees, so it is not blank.
fn is_blank(grapheme: &str) -> bool {
    grapheme.chars().all(char::is_whitespace)
}

fn at_line_start(text: &str, byte: usize) -> bool {
    byte == 0 || text.as_bytes()[byte - 1] == b'\n'
}

fn at_line_end(text: &str, byte: usize) -> bool {
    byte == text.len() || text.as_bytes()[byte] == b'\n'
}

fn grapheme_interior(text: &str, byte: usize) -> Option<Range<usize>> {
    let cursor = || GraphemeCursor::new(byte, text.len(), true);
    // LF is a line edge of its own, even after a literal CR.
    if at_line_end(text, byte) || cursor().is_boundary(text, 0).expect("full text") {
        return None;
    }
    let start = cursor().prev_boundary(text, 0).expect("full text")?;
    let end = cursor().next_boundary(text, 0).expect("full text")?;
    Some(start..end)
}

fn piece_start(text: &str, at: usize, blank: bool) -> usize {
    text[..at]
        .grapheme_indices(true)
        .rev()
        .find(|(_, grapheme)| grapheme.ends_with('\n') || is_blank(grapheme) != blank)
        .map_or(0, |(index, grapheme)| index + grapheme.len())
}

fn piece_end(text: &str, at: usize, blank: bool) -> usize {
    for (offset, grapheme) in text[at..].grapheme_indices(true) {
        if let Some(before_lf) = grapheme.strip_suffix('\n') {
            return at + offset + if blank { before_lf.len() } else { 0 };
        }
        if is_blank(grapheme) != blank {
            return at + offset;
        }
    }
    text.len()
}

/// The word, the run of punctuation or the run of blanks that holds the character at `byte`,
/// within its line. At the line's end it is the last one of the line; an empty line gives an
/// empty range.
///
/// Segments only the blank-delimited piece around `byte`, so the cost follows that piece.
pub fn word_at(text: &str, byte: usize) -> Range<usize> {
    let byte = floor_char_boundary(text, byte);
    let at = if at_line_end(text, byte) {
        if at_line_start(text, byte) {
            return byte..byte;
        }
        previous_grapheme_boundary(text, byte)
    } else {
        grapheme_interior(text, byte).map_or(byte, |range| range.start)
    };
    let on_blank = text[at..].graphemes(true).next().is_some_and(is_blank);
    let start = piece_start(text, at, on_blank);
    let end = piece_end(text, at, on_blank);
    if on_blank {
        return start..end;
    }

    let piece = &text[start..end];
    let mut grapheme_ends = piece
        .grapheme_indices(true)
        .skip(1)
        .map(|(offset, _)| offset)
        .chain([piece.len()])
        .peekable();
    let mut segment_start = 0;
    let mut word = start..start;
    let mut class = None;
    for (offset, segment) in piece.split_word_bound_indices() {
        let segment_end = offset + segment.len();
        while grapheme_ends.peek().is_some_and(|&edge| edge < segment_end) {
            grapheme_ends.next();
        }
        // UAX word and grapheme boundaries can disagree on regional indicators.
        if grapheme_ends.peek() != Some(&segment_end) {
            continue;
        }
        let segment_class = class_of(&piece[segment_start..segment_end]);
        if class != Some(segment_class) || segment_class == Class::Single {
            if word.end > at {
                break;
            }
            word.start = start + segment_start;
        }
        class = Some(segment_class);
        word.end = start + segment_end;
        segment_start = segment_end;
    }
    word
}

/// The span traversed by a word step, with the destination as its active end.
/// Inside a grapheme, movement stops at its directional edge and deletion takes it whole.
pub(super) fn word_step(text: &str, byte: usize, forward: bool) -> Selection {
    let byte = floor_char_boundary(text, byte);
    if let Some(grapheme) = grapheme_interior(text, byte) {
        return if forward {
            Selection::new(grapheme.start, grapheme.end)
        } else {
            Selection::new(grapheme.end, grapheme.start)
        };
    }
    let target = if forward && at_line_end(text, byte) {
        (byte + 1).min(text.len())
    } else if !forward && at_line_start(text, byte) {
        byte.saturating_sub(1)
    } else if forward {
        let next = piece_end(text, byte, true);
        if at_line_end(text, next) {
            next
        } else {
            word_at(text, next).end
        }
    } else {
        let before = piece_start(text, byte, true);
        if at_line_start(text, before) {
            before
        } else {
            word_at(text, previous_grapheme_boundary(text, before)).start
        }
    };
    Selection::new(byte, target)
}

/// The logical line that holds `byte`, its line break included.
pub fn line_at(text: &str, byte: usize) -> Range<usize> {
    let end = logical_line_end(text, byte);
    logical_line_start(text, byte)..(end + 1).min(text.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step segments only the blank-delimited piece around it: in the middle of a megabyte of
    /// ordinary text it costs what it costs in a kilobyte, and in one piece without a blank it
    /// grows no faster than the piece (16 times the text, at most twice 16 times the time). Every
    /// pair is measured alternately in one run, so the host's speed and its stalls cancel; 100 ms
    /// for 100 KiB without a blank is only a bound on fluency (plan 10 allows 25, here it takes 5).
    #[test]
    #[ignore = "Release-only word steps over long lines"]
    fn phase19_word_steps_stay_linear() {
        const RUNS: usize = 15;
        let medians = |unit: &str, sizes: [usize; 2], repeat: usize| {
            let texts = sizes.map(|size| unit.repeat(size / unit.len()));
            let mut times = [Vec::new(), Vec::new()];
            for run in 0..=RUNS {
                for (text, times) in texts.iter().zip(&mut times) {
                    let middle = text.len() / 2 / unit.len() * unit.len();
                    let start = std::time::Instant::now();
                    for _ in 0..repeat {
                        for forward in [false, true] {
                            std::hint::black_box(word_step(text, middle, forward));
                        }
                    }
                    // The first run warms the caches up.
                    if run > 0 {
                        times.push(start.elapsed().as_secs_f64() * 1e3);
                    }
                }
            }
            times.map(|mut times| {
                times.sort_by(f64::total_cmp);
                times[RUNS / 2]
            })
        };
        for unit in ["\u{6c49}", "a", "\u{6c49}\u{5b57}abc,"] {
            let [short, long] = medians(unit, [100 << 10, 1600 << 10], 1);
            eprintln!(
                "phase19 word_step {unit}: 100 KiB {short:.3} ms, 16 times that {long:.3} ms"
            );
            assert!(long <= short * 32.0, "{unit}: {long} over {short}");
            assert!(short < 100.0, "{unit}: {short}");
        }
        let [small, large] = medians("one two ", [1 << 10, 1 << 20], 1_000);
        eprintln!(
            "phase19 word_step with blanks, 1000 times: 1 KiB {small:.3} ms, 1 MiB {large:.3} ms"
        );
        assert!(large <= small * 4.0, "{large} over {small}");
    }

    fn stop(text: &str, byte: usize, forward: bool) -> usize {
        word_step(text, byte, forward).active.byte
    }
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
            forward.push(stop(text, *forward.last().unwrap(), true));
        }
        let stops: Vec<&str> = forward.windows(2).map(|w| &text[w[0]..w[1]]).collect();
        assert_eq!(stops, ["你好", "，", "  world_1", "!", "\n", "  end"]);

        let mut backward = vec![text.len()];
        while *backward.last().unwrap() > 0 {
            backward.push(stop(text, *backward.last().unwrap(), false));
        }
        let stops: Vec<&str> = backward.windows(2).map(|w| &text[w[1]..w[0]]).collect();
        assert_eq!(stops, ["end", "  ", "\n", "!", "world_1", "，  ", "你好"]);

        assert_eq!(stop(text, text.len(), true), text.len());
        assert_eq!(stop(text, 0, false), 0);
        // From inside a word a step ends at that word's own edge.
        assert_eq!(stop("don't go", 3, true), 5);
        assert_eq!(stop("don't go", 4, false), 0);
        // A lone carriage return is text: the step over the break beside it takes only the break.
        assert_eq!(stop("a\r\nb", 3, false), 2);
        assert_eq!(stop("a\r\nb", 2, true), 3);
        assert_eq!(stop("a \u{301}b", 1, true), 4);
        assert_eq!(stop("a \u{301}b", 4, false), 1);
    }

    #[test]
    fn a_line_includes_its_break() {
        assert_eq!(line_at("ab\ncd", 1), 0..3);
        assert_eq!(line_at("ab\ncd", 2), 0..3);
        assert_eq!(line_at("ab\ncd", 4), 3..5);
        assert_eq!(line_at("", 0), 0..0);
    }

    #[test]
    fn kana_and_hangul_run_together_as_ideographs_do() {
        assert_eq!(word("漢字かなカナ です", ""), "漢字かなカナ");
        assert_eq!(word("한글문장 뒤", ""), "한글문장");
    }

    #[test]
    fn punctuation_runs_exclude_other_symbols() {
        for run in ["**", "~~", "```", "$$", "¡«»¿…※。、〰〽︐﹅﹟！＠｡"] {
            assert_eq!(word(&format!("{run}a"), ""), run);
        }
        for segment in ["©", "±", "〶", "﹢", "＋"] {
            assert_eq!(word(&format!("{segment}!"), ""), segment);
        }
        assert_eq!(word("⽊⽔", ""), "⽊");
    }

    #[test]
    fn a_keycap_keeps_its_word_segment() {
        assert_eq!(word("#\u{fe0f}\u{20e3}!", ""), "#\u{fe0f}\u{20e3}");
    }

    #[test]
    fn word_boundaries_inside_regional_indicator_pairs_are_discarded() {
        let cluster = "\u{1f1e6}\u{200d}\u{1f1e7}\u{1f1e8}";
        let text = format!("a{cluster}b");
        assert_eq!(stop(&text, 1, true), 1 + cluster.len());
        assert_eq!(stop(&text, 1 + cluster.len(), false), 1);
    }

    #[test]
    fn every_result_is_a_grapheme_boundary() {
        let text = "a \u{301}b\u{3000}全角 e\u{301}é🇨🇳🇨🇳，。\t\r\n\u{301}x\n👩‍🔬#️⃣क्ष";
        let boundaries: Vec<usize> = text
            .split_inclusive('\n')
            .scan(0, |offset, line| {
                let start = *offset;
                *offset += line.len();
                let line = line.strip_suffix('\n').unwrap_or(line);
                Some(
                    line.grapheme_indices(true)
                        .map(move |(byte, _)| start + byte)
                        .chain([start + line.len()]),
                )
            })
            .flatten()
            .collect();
        for byte in text
            .char_indices()
            .map(|(byte, _)| byte)
            .chain([text.len()])
        {
            let word = word_at(text, byte);
            assert!(boundaries.contains(&word.start), "{byte}: {word:?}");
            assert!(boundaries.contains(&word.end), "{byte}: {word:?}");
            for forward in [false, true] {
                let step = word_step(text, byte, forward);
                assert!(boundaries.contains(&step.anchor.byte), "{byte}: {step:?}");
                assert!(boundaries.contains(&step.active.byte), "{byte}: {step:?}");
            }
        }
    }

    #[test]
    fn steps_inside_a_grapheme_cover_only_that_grapheme() {
        let text = "a \u{301}b";
        assert_eq!(word_step(text, 2, false), Selection::new(4, 1));
        assert_eq!(word_step(text, 2, true), Selection::new(1, 4));
    }
}
