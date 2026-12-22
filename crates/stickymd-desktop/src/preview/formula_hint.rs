//! The box that says why the formula under the pointer failed. The window has no title bar, so
//! the reason is painted beside the formula. It takes no part in the Preview layout, its text
//! index or hit testing.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#math-error-hint

use stickymd_render::preview::PreviewRect;
use stickymd_render::source::SourceProjection;
use tiny_skia::{Paint, Pixmap, Rect, Transform};

/// Wrapped lines the box shows at most; the rest of a long reason is cut.
const MAX_LINES: usize = 3;
const MAX_WIDTH_DIP: f32 = 360.0;
const PADDING_DIP: f32 = 6.0;
const GAP_DIP: f32 = 4.0;
const BORDER_DIP: f32 = 1.0;

/// The part of the Preview pane the box may cover, in window pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HintBounds {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Where a box of `width` × `height` goes: below `formula`, above it where there is no room, and
/// always inside `bounds`. Pre: the box is no larger than `bounds`.
pub fn hint_origin(
    formula: PreviewRect,
    (width, height): (f32, f32),
    bounds: HintBounds,
    gap: f32,
) -> (f32, f32) {
    let below = formula.y + formula.height + gap;
    let y = if below + height <= bounds.bottom {
        below
    } else {
        formula.y - gap - height
    };
    (
        formula.x.min(bounds.right - width).max(bounds.left),
        y.min(bounds.bottom - height).max(bounds.top),
    )
}

/// Paints `reason` beside `formula`, both in window pixels. A pane too small for one line shows
/// no box.
pub fn paint_formula_hint(
    pixmap: &mut Pixmap,
    projection: &mut SourceProjection,
    reason: &str,
    formula: PreviewRect,
    bounds: HintBounds,
    scale: f32,
    dark: bool,
) {
    let scale = scale.max(0.5);
    let padding = PADDING_DIP * scale;
    let room = (bounds.right - bounds.left).min(MAX_WIDTH_DIP * scale) - 2.0 * padding;
    if room <= 0.0 {
        return;
    }
    let mut text = projection.ui_text_block(reason, room, scale, MAX_LINES);
    let size = (text.width + 2.0 * padding, text.height + 2.0 * padding);
    if size.1 > bounds.bottom - bounds.top {
        return;
    }
    let (x, y) = hint_origin(formula, size, bounds, GAP_DIP * scale);
    let (x, y) = (x.round(), y.round());
    let (border, background, ink) = if dark {
        ((140, 84, 76), (52, 42, 40), (244, 218, 210))
    } else {
        ((196, 128, 116), (255, 246, 243), (96, 34, 24))
    };
    let line = (BORDER_DIP * scale).max(1.0);
    fill(pixmap, (x, y, size.0, size.1), border);
    fill(
        pixmap,
        (x + line, y + line, size.0 - 2.0 * line, size.1 - 2.0 * line),
        background,
    );
    projection.paint_ui_text_block(pixmap, &mut text, x + padding, y + padding, ink);
}

fn fill(pixmap: &mut Pixmap, (x, y, width, height): (f32, f32, f32, f32), (r, g, b): (u8, u8, u8)) {
    let Some(rect) = Rect::from_xywh(x, y, width, height) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, 255);
    pixmap.fill_rect(rect, &paint, Transform::identity(), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: HintBounds = HintBounds {
        left: 100.0,
        top: 40.0,
        right: 400.0,
        bottom: 300.0,
    };

    fn formula(x: f32, y: f32) -> PreviewRect {
        PreviewRect {
            x,
            y,
            width: 60.0,
            height: 20.0,
        }
    }

    /// A long reason wraps in a box no wider than the pane and at most three lines high.
    #[test]
    fn a_long_reason_stays_in_the_pane_and_in_three_lines() {
        let snapshot =
            stickymd_core::DocumentState::loaded("", stickymd_core::LineEnding::Lf, None)
                .snapshot();
        let mut projection = SourceProjection::new(&snapshot, 500, 340, 1.0);
        let mut painted = |reason: &str| {
            let mut pixmap = Pixmap::new(500, 340).unwrap();
            paint_formula_hint(
                &mut pixmap,
                &mut projection,
                reason,
                formula(150.0, 100.0),
                BOUNDS,
                1.0,
                false,
            );
            let mut rows = std::collections::BTreeSet::new();
            for (at, pixel) in pixmap.pixels().iter().enumerate() {
                if pixel.alpha() > 0 {
                    let (x, y) = ((at % 500) as f32, (at / 500) as f32);
                    assert!((BOUNDS.left..BOUNDS.right).contains(&x), "{x}");
                    assert!((BOUNDS.top..BOUNDS.bottom).contains(&y), "{y}");
                    rows.insert(at / 500);
                }
            }
            rows.len() as f32
        };
        let one = painted("reason");
        let many = painted(&"a reason that goes on ".repeat(40));
        let line = one - 2.0 * PADDING_DIP;
        assert!(line > 8.0);
        assert!((many - one - 2.0 * line).abs() < 3.0, "{one} then {many}");
    }

    /// Below the formula where it fits, else above, and never outside the pane.
    #[test]
    fn the_box_sits_beside_its_formula_and_inside_the_pane() {
        let size = (120.0, 32.0);
        assert_eq!(
            hint_origin(formula(150.0, 100.0), size, BOUNDS, 4.0),
            (150.0, 124.0)
        );
        assert_eq!(
            hint_origin(formula(150.0, 270.0), size, BOUNDS, 4.0),
            (150.0, 234.0)
        );
        assert_eq!(
            hint_origin(formula(380.0, 100.0), size, BOUNDS, 4.0),
            (280.0, 124.0)
        );
        // Scrolled partly out on the left and top, or taller than the pane.
        for at in [
            formula(-500.0, 100.0),
            formula(150.0, -30.0),
            PreviewRect {
                height: 900.0,
                ..formula(150.0, -50.0)
            },
        ] {
            let (x, y) = hint_origin(at, size, BOUNDS, 4.0);
            assert!(x >= BOUNDS.left && x + size.0 <= BOUNDS.right, "{at:?}");
            assert!(y >= BOUNDS.top && y + size.1 <= BOUNDS.bottom, "{at:?}");
        }
    }
}
