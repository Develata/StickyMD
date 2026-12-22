//! A point below the visible rows hits the last visible row, not the end of its wrapped line.
//! plan_ref: docs/plan/09_windows_shell.md#drag-selection-autoscroll

use super::*;
use stickymd_core::{DocumentState, LineEnding};

const WIDTH: u32 = 240;
const HEIGHT: u32 = 200;

fn projection(text: &str) -> SourceProjection {
    let document = DocumentState::loaded(text, LineEnding::Lf, None);
    SourceProjection::new(&document.snapshot(), WIDTH, HEIGHT, 1.0)
}

/// One paragraph wrapped over many screens: below the pane, the plain hit is the paragraph's end
/// (the defect a drag past the edge exposed), and the visible hit stays on the last visible row.
#[test]
fn below_a_wrapped_paragraph_the_hit_stays_on_the_visible_rows() {
    let text = "word ".repeat(3000);
    let projection = projection(&text);
    let below = HEIGHT as f32 + 400.0;
    assert_eq!(
        projection.hit_test(40.0, below),
        text.len(),
        "the plain hit answers the end of the whole logical line"
    );
    let visible = projection.hit_test_visible(40.0, below);
    assert!(
        visible < text.len() / 20,
        "the visible hit {visible} is not on the first screen"
    );
    // At the pane's bottom edge it equals the hit just inside the last visible row.
    let edge = projection.hit_test_visible(40.0, HEIGHT as f32);
    assert_eq!(edge, visible);
    assert!(edge > projection.hit_test_visible(40.0, HEIGHT as f32 / 2.0));
    // Inside the rows nothing changes.
    for y in [0.0, 30.0, 90.0] {
        assert_eq!(
            projection.hit_test_visible(40.0, y),
            projection.hit_test(40.0, y)
        );
    }
}

/// Scrolled so the row above the first visible one has its glyphs above the top but its line box
/// still inside: cosmic-text skips that row, the first visible row starts below the top, and the
/// plain hit at the top is byte 0 of the whole paragraph. The visible hit is the first row's.
#[test]
fn above_a_wrapped_paragraph_the_hit_stays_on_the_visible_rows() {
    let text = "word ".repeat(3000);
    let mut projection = projection(&text);
    let row = projection.buffer.layout_runs().next().unwrap().line_height;
    projection.scroll_by(row * 20.0 - 1.0);
    let first = projection.buffer.layout_runs().next().unwrap();
    assert!(
        first.line_top > 0.0,
        "the setup needs a first row below the top"
    );
    let first_start = first.glyphs.iter().map(|glyph| glyph.start).min().unwrap();
    assert!(first_start > 0);
    let padding = projection.padding();
    assert_eq!(
        projection.hit_test(40.0, padding),
        0,
        "the plain hit answers the start of the whole logical line"
    );
    for y in [-400.0, 0.0, padding] {
        let visible = projection.hit_test_visible(40.0, y);
        assert!(
            visible >= first_start && visible < first_start + 80,
            "{y}: {visible} is not on the first visible row from {first_start}"
        );
    }
}

/// A last visible row that ends its line keeps the plain answer: below a short note, the end.
#[test]
fn below_a_row_that_ends_its_line_the_hit_is_that_end() {
    for text in ["short note", "one\ntwo\nthree", ""] {
        let projection = projection(text);
        assert_eq!(
            projection.hit_test_visible(40.0, HEIGHT as f32 + 400.0),
            projection.hit_test(40.0, HEIGHT as f32 + 400.0),
            "{text:?}"
        );
        assert_eq!(
            projection.hit_test_visible(40.0, HEIGHT as f32 + 400.0),
            text.len()
        );
    }
}

/// The character under the pointer is the same over both its halves, on a wrapped row's last
/// character too, and there is none past a line's end.
#[test]
fn the_character_under_the_pointer_covers_both_its_halves() {
    let text = format!("ab 中文🙂 e\u{301}x\n{}", "word ".repeat(40));
    let projection = projection(&text);
    let first_end = text.find('\n').unwrap();
    // The window point of a laid out one, from the first caret.
    let origin = projection.caret_rect(0).unwrap();
    let mut checked = 0;
    for run in projection.buffer.layout_runs() {
        let line = if run.line_i == 0 { 0 } else { first_end + 1 };
        for glyph in run.glyphs {
            // A wrapped row's trailing blank may hang past the pane.
            if &run.text[glyph.start..glyph.end] == " " {
                continue;
            }
            for part in [0.2, 0.8] {
                let x = origin.x + glyph.x + glyph.w * part;
                let y = origin.y + run.line_top + 4.0;
                let hit = projection.hit_test(x, y);
                let under = projection.character_under(hit, x, y);
                assert_eq!(under, line + glyph.start, "{part} of {glyph:?}");
                checked += 1;
            }
        }
    }
    assert!(checked > 100, "{checked}");
    // Above the first row the pointer is over no character: the boundary stays.
    let above = projection.hit_test_visible(origin.x + 30.0, 0.0);
    assert!(above > 0);
    assert_eq!(
        projection.character_under(above, origin.x + 30.0, 0.0),
        above
    );
    let past = (WIDTH as f32 - 2.0, origin.y + 4.0);
    let hit = projection.hit_test(past.0, past.1);
    assert_eq!(hit, first_end);
    assert_eq!(projection.character_under(hit, past.0, past.1), first_end);
}

/// In right-to-left text the character's trailing half is its left one.
#[test]
fn the_character_under_the_pointer_follows_right_to_left_text() {
    let text = "אב גד abc דה";
    let projection = projection(text);
    let padding = projection.padding();
    let run = projection.buffer.layout_runs().next().unwrap();
    assert!(run.glyphs.iter().any(|glyph| glyph.level.is_rtl()));
    assert!(run.glyphs.iter().any(|glyph| !glyph.level.is_rtl()));
    for glyph in run.glyphs {
        for part in [0.2, 0.8] {
            let (x, y) = (padding + glyph.x + glyph.w * part, padding + 4.0);
            let hit = projection.hit_test(x, y);
            let under = projection.character_under(hit, x, y);
            assert_eq!(under, glyph.start, "{part} of {glyph:?}");
        }
    }
}

#[test]
fn the_character_under_each_part_of_a_lam_alef_ligature() {
    let projection = projection("لا");
    let run = projection.buffer.layout_runs().next().unwrap();
    let Some(glyph) = run
        .glyphs
        .iter()
        .find(|glyph| glyph.start == 0 && glyph.end == "لا".len())
    else {
        // The visual-slot test below also runs on systems without a lam-alef ligature.
        return;
    };
    let padding = projection.padding();
    for (part, expected) in [(0.125, 2), (0.375, 2), (0.625, 0), (0.875, 0)] {
        let (x, y) = (padding + glyph.x + glyph.w * part, padding + 4.0);
        assert_eq!(
            projection.character_under(projection.hit_test(x, y), x, y),
            expected,
            "{part}"
        );
    }
}

#[test]
fn visual_slots_in_a_ligature_follow_its_direction() {
    for (fraction, ltr, rtl) in [(0.0, 0, 4), (0.45, 3, 3), (0.9, 4, 0)] {
        assert_eq!(cluster_character("e\u{301}xy", fraction, false), ltr);
        assert_eq!(cluster_character("e\u{301}xy", fraction, true), rtl);
    }
}
