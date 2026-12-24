//! Lines and boundaries around the paragraph separators other than LF.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-separators

use std::sync::Arc;

use stickymd_core::{
    CursorSnapshot, DocumentState, EditKind, EditMeta, EditRequest, LineEnding, Selection,
};
use unicode_segmentation::UnicodeSegmentation;

use super::*;
use crate::source::{SourceTheme, UiTextSpec};

/// Every character cosmic-text ends a paragraph at, LF aside.
const SEPARATORS: [char; 6] = ['\r', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2029}'];

fn snapshot(text: &str) -> DocumentSnapshot {
    DocumentSnapshot {
        text: Arc::from(text),
        generation: Generation::initial(),
        line_ending: LineEnding::Lf,
    }
}

fn edit(
    document: &mut DocumentState,
    projection: &mut SourceProjection,
    range: std::ops::Range<usize>,
    inserted: &str,
) {
    let after = range.start + inserted.len();
    let outcome = document
        .edit(EditRequest::new(
            document.generation(),
            range.clone(),
            inserted,
            CursorSnapshot::caret(range.start),
            CursorSnapshot::caret(after),
            EditMeta::new(EditKind::Paste, 10),
        ))
        .unwrap();
    if let Some(delta) = outcome.delta.as_ref() {
        projection
            .apply_delta(document.generation(), delta)
            .unwrap();
    }
}

#[test]
fn a_click_on_the_second_line_stays_on_it_after_a_separator() {
    for separator in SEPARATORS {
        let text = format!("中{separator}b\ncd");
        let projection = SourceProjection::new(&snapshot(&text), 600, 400, 1.0);
        assert_eq!(projection.buffer.lines.len(), 2, "{text:?}");
        let cd = text.find("cd").unwrap();
        let second = projection.caret_rect(cd).unwrap();
        let first = projection.caret_rect(0).unwrap();
        assert_eq!(
            projection.caret_rect(text.find('b').unwrap()).unwrap().y,
            first.y,
            "b stays on the first row"
        );
        assert!(second.y > first.y);
        assert_eq!(
            projection.hit_test(second.x, second.y + second.height * 0.5),
            cd,
            "{text:?}"
        );
    }
}

#[test]
fn an_edit_below_a_separator_and_accented_text_survives() {
    for separator in SEPARATORS {
        let text = format!("a{separator}éé\nxx");
        let mut document = DocumentState::loaded(&text, LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 600, 400, 1.0);
        let at = document.text().len() - 1;
        edit(&mut document, &mut projection, at..at, "y");
        assert_eq!(projection.projected_text(), document.text());
        assert_eq!(projection.buffer.lines[1].text(), "xyx", "{text:?}");
    }
}

#[test]
fn pasting_a_separator_before_right_to_left_text_survives() {
    for separator in SEPARATORS {
        let mut document = DocumentState::loaded("x", LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 600, 400, 1.0);
        let inserted = format!("a{separator}\u{5d0}\u{5d1}");
        edit(&mut document, &mut projection, 1..1, &inserted);
        assert_eq!(projection.projected_text(), document.text());
        assert_eq!(projection.buffer.lines.len(), 1);
    }
}

#[test]
fn a_separator_is_one_blank_caret_stop_that_can_be_selected() {
    for separator in SEPARATORS {
        // A combining mark after it stays a character of its own.
        for tail in ["b", "\u{301}b"] {
            let text = format!("a{separator}{tail}");
            let mut projection = SourceProjection::new(&snapshot(&text), 600, 400, 1.0);
            let after = 1 + separator.len_utf8();
            let [left, right] = [1, after].map(|byte| projection.caret_rect(byte).unwrap());
            assert!(right.x > left.x, "{text:?} takes room");
            assert_eq!(right.y, left.y);
            let y = left.y + left.height * 0.5;
            assert_eq!(projection.hit_test(left.x + 0.1, y), 1, "{text:?}");
            if tail == "b" {
                assert_eq!(projection.hit_test(right.x - 0.1, y), after, "{text:?}");
            }
            assert_eq!(
                projection.character_under(1, left.x + 0.1, y),
                1,
                "{text:?}"
            );
            let mut pixmap = tiny_skia::Pixmap::new(600, 400).unwrap();
            let mut paint = |selection| {
                projection
                    .paint(&mut pixmap, selection, false, false, SourceTheme::Light)
                    .unwrap();
                pixmap.data().to_vec()
            };
            assert_ne!(
                paint(Selection::new(1, after)),
                paint(Selection::caret(0)),
                "{text:?} shows its selection"
            );
        }
    }
}

#[test]
fn a_separator_draws_no_ink() {
    let ink = |text: &str| {
        let mut projection = SourceProjection::new(&snapshot(text), 300, 100, 1.0);
        let mut pixmap = tiny_skia::Pixmap::new(300, 100).unwrap();
        projection
            .paint(
                &mut pixmap,
                Selection::caret(0),
                false,
                false,
                SourceTheme::Light,
            )
            .unwrap();
        let background = pixmap.data()[..4].to_vec();
        pixmap
            .data()
            .chunks(4)
            .filter(|pixel| *pixel != background)
            .count()
    };
    for separator in SEPARATORS {
        assert_eq!(ink(&separator.to_string()), 0, "{separator:?}");
    }
}

#[test]
fn a_composition_or_field_with_a_separator_and_right_to_left_text_survives() {
    let spec = crate::source::UiTextSpec {
        x: 0.0,
        y: 0.0,
        width: 200.0,
        scale: 1.0,
    };
    for separator in SEPARATORS {
        let text = format!("a{separator}\u{5d0}\u{5d1}");
        let mut projection = SourceProjection::new(&snapshot("x"), 500, 300, 1.0);
        projection.set_preedit(Some(PreeditVisual {
            text: text.clone(),
            cursor: Some(1..text.len()),
            replacement: Selection::caret(1),
        }));
        assert!(projection.ime_caret_rect(1).is_some());
        assert!(projection.preedit_rect().is_some());
        let mut pixmap = tiny_skia::Pixmap::new(500, 300).unwrap();
        projection
            .paint(
                &mut pixmap,
                Selection::caret(1),
                true,
                true,
                SourceTheme::Light,
            )
            .unwrap();

        for cursor in text
            .char_indices()
            .map(|(byte, _)| byte)
            .chain([text.len()])
        {
            assert!(
                projection
                    .ui_text_field_caret(&text, cursor, spec)
                    .is_some(),
                "{text:?} {cursor}"
            );
        }
        for x in (0..200).step_by(3) {
            let x = x as f32;
            let hit = projection.ui_text_field_hit(&text, 0, spec, x).unwrap();
            assert!(text.is_char_boundary(hit));
            assert!(projection.ui_text_hit(&text, spec, x).is_some());
        }
        projection.ui_text_block(&text, 200.0, 1.0, 3);
    }
}

/// A composition or a shell field is one line of the screen: an LF in it is a blank there, with
/// the caret stops after it where the text goes on.
#[test]
fn a_line_feed_in_a_single_line_text_is_a_blank() {
    let mut projection = SourceProjection::new(&snapshot(""), 480, 240, 1.0);
    let spec = UiTextSpec {
        x: 0.0,
        y: 0.0,
        width: 400.0,
        scale: 1.0,
    };
    let text = "ab\ncd";
    let carets = (0..=text.len())
        .map(|cursor| {
            let caret = projection.ui_text_field_caret(text, cursor, spec);
            caret.unwrap_or_else(|| panic!("no caret at {cursor}")).x
        })
        .collect::<Vec<_>>();
    assert!(
        carets.windows(2).all(|pair| pair[0] < pair[1]),
        "{carets:?}"
    );
    for (cursor, x) in carets.iter().enumerate() {
        assert_eq!(projection.ui_text_hit(text, spec, *x), Some(cursor));
    }
    // A wrapped box is not a single line: the LF still ends one there.
    assert_eq!(projection.ui_text_block(text, 400.0, 1.0, 3).height, 40.0);
}

/// A fixed-seed linear congruential generator; the test needs spread, not quality.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % bound
    }

    fn text(&mut self, longest: usize) -> String {
        const ALPHABET: [&str; 22] = [
            "a", "b", " ", ".", "\t", "\n", "\n", "\r", "\u{1c}", "\u{1d}", "\u{1e}", "\u{85}",
            "\u{2029}", "中", "文", "é", "\u{301}", "\u{200d}", "\u{5d0}", "\u{627}", "\u{600}",
            "\u{200b}",
        ];
        (0..self.below(longest + 1))
            .map(|_| ALPHABET[self.below(ALPHABET.len())])
            .collect()
    }
}

/// Caret stops of a line of the note: its grapheme boundaries.
fn boundaries(line: &str) -> Vec<usize> {
    line.grapheme_indices(true)
        .map(|(byte, _)| byte)
        .chain([line.len()])
        .collect()
}

fn assert_same(incremental: &SourceProjection, rebuilt: &SourceProjection, context: &str) {
    assert_eq!(incremental.canonical, rebuilt.canonical, "{context}");
    assert_eq!(incremental.line_starts, rebuilt.line_starts, "{context}");
    assert_eq!(
        incremental.buffer.lines.len(),
        rebuilt.buffer.lines.len(),
        "{context}"
    );
    for (left, right) in incremental.buffer.lines.iter().zip(&rebuilt.buffer.lines) {
        assert_eq!(left.text(), right.text(), "{context}");
        assert_eq!(left.ending(), right.ending(), "{context}");
        assert_eq!(left.align(), right.align(), "{context}");
        assert_eq!(left.attrs_list(), right.attrs_list(), "{context}");
    }
}

/// Buffer lines are the note's LF lines, and every caret stop goes there and back.
fn assert_round_trip(projection: &mut SourceProjection, context: &str) {
    let text = projection.canonical.clone();
    let lines = text.split('\n').collect::<Vec<_>>();
    assert_eq!(projection.buffer.lines.len(), lines.len(), "{context}");
    let mut start = 0;
    for (index, line) in lines.iter().enumerate() {
        assert_eq!(projection.line_starts[index], start, "{context}");
        let shown = projection.buffer.lines[index].text().to_owned();
        let stops = boundaries(line)
            .into_iter()
            .map(|local| {
                let byte = start + local;
                let cursor = projection.cursor_for_global(byte).unwrap();
                assert_eq!(cursor.line, index, "{context}");
                assert_eq!(projection.global_byte(cursor), byte, "{context}");
                assert_eq!(projection.nearest_grapheme_boundary(byte), byte);
                projection.ensure_caret_visible(byte).unwrap();
                assert!(projection.caret_rect(byte).is_some(), "{context} {byte}");
                cursor.index
            })
            .collect::<Vec<_>>();
        // The layout stops where the note stops, so a mark never joins a separator's blank.
        assert_eq!(stops, boundaries(&shown), "{context} {line:?}");
        start += line.len() + 1;
    }
}

fn highlights(projection: &SourceProjection, needle: &str) -> Vec<(usize, i32, i32)> {
    let mut rects = Vec::new();
    for (start, found) in projection.canonical.match_indices(needle) {
        let from = projection.cursor_for_global(start).unwrap();
        let to = projection.cursor_for_global(start + found.len()).unwrap();
        for run in projection.buffer.layout_runs() {
            if (from.line..=to.line).contains(&run.line_i) {
                rects.extend(
                    run.highlight(from, to)
                        .map(|(x, width)| (run.line_i, x.round() as i32, width.round() as i32)),
                );
            }
        }
    }
    rects
}

#[test]
fn any_edit_matches_a_full_rebuild() {
    let mut random = Random(0x5EED);
    let mut incremental = SourceProjection::new(&snapshot(""), 260, 2000, 1.0);
    let mut rebuilt = SourceProjection::new(&snapshot(""), 260, 2000, 1.0);
    for note in 0..60 {
        let mut document = DocumentState::loaded(&random.text(24), LineEnding::Lf, None);
        // A new note restarts the generations, which `resync` refuses to go back through.
        incremental.generation = Generation::initial();
        rebuilt.generation = Generation::initial();
        incremental.resync(&document.snapshot()).unwrap();
        for step in 0..8 {
            let text = document.text().to_owned();
            let edges = text
                .char_indices()
                .map(|(byte, _)| byte)
                .chain([text.len()])
                .collect::<Vec<_>>();
            let start = random.below(edges.len());
            let end = (start + random.below(4)).min(edges.len() - 1);
            let inserted = random.text(5);
            let context = format!(
                "note {note} step {step}: {text:?} {}..{} <- {inserted:?}",
                edges[start], edges[end]
            );
            edit(
                &mut document,
                &mut incremental,
                edges[start]..edges[end],
                &inserted,
            );
            rebuilt.resync(&document.snapshot()).unwrap();
            assert_same(&incremental, &rebuilt, &context);
            assert_round_trip(&mut incremental, &context);
            incremental.restore_scroll(0, 0.0, 0.0);
            for needle in ["a", "中", "\u{2029}", "\r", "\u{5d0}"] {
                assert_eq!(
                    highlights(&incremental, needle),
                    highlights(&rebuilt, needle),
                    "{context}"
                );
            }
        }
    }
}
