//! The reason beside a failed formula, through the real pointer handlers and the real frame: it
//! shows while the pointer is on the formula, asks for a redraw only on entering and leaving, and
//! never over something that covers the formula.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#math-error-hint

use stickymd_app::flow::notice::Notice;
use stickymd_render::source::SourceProjection;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton};

use super::headless_tests::HeadlessApp;
use super::presentation::PendingRedraw;
use super::preview_copy_rail_tests::shown;

/// A failed formula after `lines` paragraphs, and a point on it in the window at or below `top`.
fn failed_formula_after(lines: usize, top: f64) -> Option<(HeadlessApp, PhysicalPosition<f64>)> {
    let mut app = shown(&format!(
        "{}bad $\\frac{{a$ here\n\nlast line\n",
        "line\n\n".repeat(lines)
    ));
    let snapshot = app.app.coordinator().snapshot();
    app.projection = Some(SourceProjection::new(&snapshot, 500, 340, 1.0));
    app.preview_frame_viewport = app.preview_viewport();
    let pane = app.view_geometry().unwrap().preview.unwrap();
    let on = (0..pane.height)
        .flat_map(|y| (0..pane.width).step_by(4).map(move |x| (x, y)))
        .map(|(x, y)| {
            PhysicalPosition::new(f64::from(pane.x + x) + 0.5, f64::from(pane.y + y) + 0.5)
        })
        .filter(|at| at.y >= top)
        .find(|at| {
            app.cursor_position = *at;
            app.formula_hint().is_some()
        });
    app.cursor_position = PhysicalPosition::new(0.0, 0.0);
    on.map(|on| (app, on))
}

fn painted(app: &mut HeadlessApp) -> Vec<u8> {
    app.pending_redraw = PendingRedraw::Full;
    assert!(app.draw_frame(None));
    app.surface.as_mut().unwrap().pixmap().data().to_vec()
}

#[test]
fn a_failed_formula_shows_its_reason_while_the_pointer_is_on_it() {
    let (mut app, on) = failed_formula_after(1, 0.0).expect("the frame shows the formula");
    let off = PhysicalPosition::new(on.x, 390.0);
    app.handle_cursor_moved(off);
    let plain = painted(&mut app);

    app.pending_redraw = PendingRedraw::None;
    app.handle_cursor_moved(on);
    assert_eq!(app.pending_redraw, PendingRedraw::Full);
    let hinted = painted(&mut app);
    assert_ne!(plain, hinted, "the box is painted");
    // Nothing above the formula's end changes: the box is under it.
    let (_, formula) = app.formula_hint().unwrap();
    let end = (formula.y + formula.height) as usize * 520 * 4;
    assert_eq!(plain[..end], hinted[..end]);

    app.pending_redraw = PendingRedraw::None;
    app.handle_cursor_moved(PhysicalPosition::new(on.x + 1.0, on.y));
    assert_eq!(
        app.pending_redraw,
        PendingRedraw::None,
        "moving on the same formula repaints nothing"
    );
    app.handle_cursor_moved(off);
    assert_eq!(app.pending_redraw, PendingRedraw::Full);
    assert_eq!(painted(&mut app), plain, "leaving takes the box away");
}

#[test]
fn a_selection_drag_shows_no_reason() {
    let (mut app, on) = failed_formula_after(1, 0.0).expect("the frame shows the formula");
    app.handle_cursor_moved(on);
    assert!(app.formula_hint().is_some());
    app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
    assert!(app.preview_dragging);
    assert!(app.formula_hint().is_none());
    painted(&mut app);
    app.pending_redraw = PendingRedraw::None;
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
    assert!(app.formula_hint().is_some());
    assert_eq!(
        app.pending_redraw,
        PendingRedraw::Full,
        "the release brings the box back without a move"
    );
}

/// The notice bar is drawn over the pane's bottom: a formula under it is not hovered.
#[test]
fn a_formula_under_the_notice_bar_shows_no_reason() {
    let (mut app, on) = (4..20)
        .find_map(|lines| failed_formula_after(lines, 375.0))
        .expect("some length puts the formula at the bottom");
    app.handle_cursor_moved(on);
    assert!(app.formula_hint().is_some());
    app.app.notify(Notice::Saved);
    assert!(app.notice_bar_cursor().is_some());
    assert!(app.formula_hint().is_none());
}
