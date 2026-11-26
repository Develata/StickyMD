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
