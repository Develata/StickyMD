//! Selection drags through the real pointer handlers of the windowless shell, on a clock the test
//! moves: the active end follows a pointer outside its pane, a pointer past the top or bottom edge
//! scrolls the pane on ticks even while it stays still, and the drag ends on release, blur, view
//! switch, resize or a window that takes no edits.
//!
//! plan_ref: docs/plan/09_windows_shell.md#drag-selection-autoscroll

use std::time::{Duration, Instant};

use stickymd_app::config::ViewMode;
use stickymd_app::instruction::PreviewIntent;
use stickymd_render::preview::{PreviewPipeline, PreviewTheme};
use stickymd_render::source::SourceProjection;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton};

use crate::geometry::PaneRect;
use crate::scroll::{ScrollPane, autoscroll_pixels, overshoot};
use crate::shell::headless_tests::{HeadlessApp, TestClock, clocked_fixture_with};

const VIEW: PhysicalSize<u32> = PhysicalSize::new(800, 300);
const PANES: [ScrollPane; 2] = [ScrollPane::Source, ScrollPane::Preview];

fn long_note() -> String {
    "paragraph with content\n\n".repeat(150)
}

/// A Split view over a long note at DPI 1, with sync off, a Source projection and a current
/// Preview frame, on a clock at 0.
fn split() -> (HeadlessApp, TestClock) {
    let (mut app, clock) = clocked_fixture_with(&long_note());
    app.app
        .config
        .update(|config| {
            config.view_mode = ViewMode::Split;
            config.split_scroll_sync = false;
        })
        .unwrap();
    app.headless_view = Some((VIEW, 1.0));
    app.sync_control_layout();
    app.pointer_inside_window = true;
    let geometry = app.view_geometry().unwrap();
    let source = geometry.source.unwrap();
    app.projection = Some(SourceProjection::new(
        &app.app.coordinator.snapshot(),
        source.width,
        source.height,
        1.0,
    ));
    show_frame(&mut app);
    (app, clock)
}

/// The Preview frame for the current offset arrives and is shown, as a worker receipt would be.
fn show_frame(app: &mut HeadlessApp) {
    let pane = app.view_geometry().unwrap().preview.unwrap();
    let frame = PreviewPipeline::new()
        .build(
            &app.app.coordinator.snapshot(),
            pane.width,
            pane.height,
            1.0,
            app.preview_scroll_y,
            app.preview_selection,
            PreviewTheme::Light,
        )
        .unwrap();
    app.preview_frame = Some(frame);
    app.preview_frame_viewport = app.preview_viewport();
    assert!(app.preview_hit_geometry_is_current());
}

fn rect(app: &HeadlessApp, pane: ScrollPane) -> PaneRect {
    let geometry = app.view_geometry().unwrap();
    match pane {
        ScrollPane::Source => geometry.source,
        ScrollPane::Preview => geometry.preview,
    }
    .unwrap()
}

fn at(rect: PaneRect, dx: f64, y: f64) -> PhysicalPosition<f64> {
    PhysicalPosition::new(f64::from(rect.x) + dx, y)
}

fn press(app: &mut HeadlessApp, position: PhysicalPosition<f64>) {
    app.handle_cursor_moved(position);
    app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
}

fn dragging(app: &HeadlessApp, pane: ScrollPane) -> bool {
    match pane {
        ScrollPane::Source => app.app.editor.dragging_selection,
        ScrollPane::Preview => app.preview_dragging,
    }
}

/// The selection's (anchor, active) in the pane.
fn selection(app: &HeadlessApp, pane: ScrollPane) -> (usize, usize) {
    match pane {
        ScrollPane::Source => (
            app.app.editor.selection.anchor.byte,
            app.app.editor.selection.active.byte,
        ),
        ScrollPane::Preview => (app.preview_selection.anchor, app.preview_selection.active),
    }
}

/// The pane's offset: the Source scroll fraction, or the Preview offset in pixels.
fn offset(app: &mut HeadlessApp, pane: ScrollPane) -> f64 {
    match pane {
        ScrollPane::Source => app.projection.as_mut().unwrap().scroll_metrics().fraction,
        ScrollPane::Preview => f64::from(app.preview_scroll_y),
    }
}

/// One pass of the event loop at session time `now_ms`; a Preview drag then receives the frame
/// for the offset it scrolled to. Returns the native wake the pass asks for.
fn pass(
    app: &mut HeadlessApp,
    clock: &TestClock,
    pane: ScrollPane,
    now_ms: u64,
) -> Option<Instant> {
    clock.set(now_ms);
    let wake = app.advance_and_next_wake(Instant::now());
    if pane == ScrollPane::Preview {
        show_frame(app);
    }
    wake
}

/// A drag past the bottom: the active end reaches the pane's last row as soon as the pointer
/// leaves the window, and every tick of a still pointer scrolls by the overshoot's speed and
/// extends the selection, without touching the document.
#[test]
fn a_drag_past_the_bottom_follows_the_pointer_and_scrolls_on_ticks() {
    for pane in PANES {
        let (mut app, clock) = split();
        let canonical = app.app.coordinator.snapshot();
        let rect = rect(&app, pane);
        press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
        assert!(dragging(&app, pane), "{pane:?}");
        let (anchor, pressed) = selection(&app, pane);
        let below = at(rect, 40.0, f64::from(VIEW.height) + 60.0);
        app.handle_cursor_moved(below);
        let (kept, edge) = selection(&app, pane);
        assert_eq!(kept, anchor, "{pane:?}: the anchor stays");
        assert!(
            edge > pressed,
            "{pane:?}: a pointer below the window leaves the active end at {edge}, not past {pressed}"
        );
        // Source may already reveal the partly shown last row around the caret; ticks add to it.
        let moved = offset(&mut app, pane);
        if pane == ScrollPane::Preview {
            assert_eq!(moved, 0.0, "{pane:?}: no scroll before a tick");
        }
        assert_eq!(app.drag_autoscroll_wake_ms(), Some(16), "{pane:?}");

        let step = f64::from(autoscroll_pixels(overshoot(rect, below.y), 1.0, 16));
        assert!(step > 0.0);
        let mut previous = (moved, edge);
        for tick in 1..=6 {
            let now = tick * 16;
            let wake = pass(&mut app, &clock, pane, now).unwrap();
            assert!(
                wake <= app.clock_origin + Duration::from_millis(now + 16),
                "{pane:?}: the loop wakes for the next tick"
            );
            let scrolled = offset(&mut app, pane);
            assert!(scrolled > previous.0, "{pane:?} tick {tick}: no scroll");
            if pane == ScrollPane::Preview {
                assert!(
                    (scrolled - step * tick as f64).abs() < 0.01,
                    "{pane:?} tick {tick}: {scrolled} for steps of {step}"
                );
            }
            // A tick may move less than a row; the active end never moves back.
            let (kept, active) = selection(&app, pane);
            assert_eq!(kept, anchor);
            assert!(active >= previous.1, "{pane:?} tick {tick}: moved back");
            previous = (scrolled, active);
        }
        // Preview hits the shown frame, so it trails the scroll by the frame still to arrive.
        assert!(
            previous.1 > edge,
            "{pane:?}: six ticks of a still pointer left the active end at {edge}"
        );
        assert_eq!(app.app.coordinator.snapshot(), canonical, "{pane:?}");
    }
}

/// A drag above the top: the pane scrolls up from the middle and the selection grows upward.
#[test]
fn a_drag_past_the_top_scrolls_up_and_extends_upward() {
    for pane in PANES {
        let (mut app, clock) = split();
        app.scroll_pane_by(pane, 2000.0);
        show_frame(&mut app);
        let canonical = app.app.coordinator.snapshot();
        let start = offset(&mut app, pane);
        assert!(start > 0.0);
        let rect = rect(&app, pane);
        press(
            &mut app,
            at(rect, 20.0, f64::from(rect.y + rect.height / 2)),
        );
        let (anchor, pressed) = selection(&app, pane);
        // Into the toolbar, still inside the window.
        let above = at(rect, 40.0, f64::from(rect.y) - 30.0);
        app.handle_cursor_moved(above);
        let (_, edge) = selection(&app, pane);
        assert!(
            edge < pressed,
            "{pane:?}: the active end reaches the first row"
        );
        let mut previous = (offset(&mut app, pane), edge);
        assert!(previous.0 <= start);
        for tick in 1..=12 {
            pass(&mut app, &clock, pane, tick * 16);
            let scrolled = offset(&mut app, pane);
            assert!(scrolled < previous.0, "{pane:?} tick {tick}: no scroll up");
            let (kept, active) = selection(&app, pane);
            assert_eq!(kept, anchor);
            assert!(active <= previous.1, "{pane:?} tick {tick}: moved back");
            previous = (scrolled, active);
        }
        assert!(
            previous.1 < edge,
            "{pane:?}: twelve ticks of a still pointer left the active end at {edge}"
        );
        assert_eq!(app.app.coordinator.snapshot(), canonical, "{pane:?}");
    }
}

/// Inside the pane, even on its last row, nothing scrolls and no tick is awaited.
#[test]
fn a_drag_inside_the_pane_does_not_scroll() {
    for pane in PANES {
        let (mut app, clock) = split();
        let rect = rect(&app, pane);
        press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
        let (_, pressed) = selection(&app, pane);
        app.handle_cursor_moved(at(rect, 40.0, f64::from(rect.y + rect.height) - 0.5));
        let (_, active) = selection(&app, pane);
        assert!(active > pressed, "{pane:?}: the drag inside still selects");
        assert_eq!(app.drag_autoscroll_wake_ms(), None, "{pane:?}");
        // Source may reveal the caret's partly shown row on the move itself; ticks add nothing.
        let moved = offset(&mut app, pane);
        for tick in 1..=3 {
            pass(&mut app, &clock, pane, tick * 16);
        }
        assert_eq!(offset(&mut app, pane), moved, "{pane:?}");
        assert_eq!(selection(&app, pane).1, active, "{pane:?}");
    }
}

/// The pointer coming back inside stops the ticks; leaving again starts them anew.
#[test]
fn returning_inside_stops_the_ticks() {
    for pane in PANES {
        let (mut app, clock) = split();
        let rect = rect(&app, pane);
        press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
        app.handle_cursor_moved(at(rect, 40.0, f64::from(VIEW.height) + 20.0));
        pass(&mut app, &clock, pane, 16);
        let scrolled = offset(&mut app, pane);
        assert!(scrolled > 0.0, "{pane:?}");
        app.handle_cursor_moved(at(rect, 40.0, f64::from(rect.y) + 30.0));
        assert_eq!(app.drag_autoscroll_wake_ms(), None, "{pane:?}");
        // Source may reveal the caret's row on the move itself; a later pass scrolls nothing.
        let inside = offset(&mut app, pane);
        pass(&mut app, &clock, pane, 200);
        assert_eq!(offset(&mut app, pane), inside, "{pane:?}");
        clock.set(300);
        app.handle_cursor_moved(at(rect, 40.0, f64::from(VIEW.height) + 20.0));
        assert_eq!(app.drag_autoscroll_wake_ms(), Some(316), "{pane:?}");
    }
}

/// Release, blur, a view switch, a resize, and a window that stops taking edits (at the next tick,
/// release or move) each end the drag and its ticks; a later tick or move changes neither the
/// offset nor the selection.
#[test]
fn the_drag_and_its_ticks_end_on_release_blur_view_switch_resize_and_disabled_input() {
    for pane in PANES {
        for end in [
            "release",
            "blur",
            "view-switch",
            "resize",
            "input-disabled",
            "release-while-disabled",
            "move-while-disabled",
        ] {
            let (mut app, clock) = split();
            let canonical = app.app.coordinator.snapshot();
            let rect = rect(&app, pane);
            press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
            let below = at(rect, 40.0, f64::from(VIEW.height) + 60.0);
            app.handle_cursor_moved(below);
            pass(&mut app, &clock, pane, 16);
            assert!(offset(&mut app, pane) > 0.0, "{pane:?} {end}");
            match end {
                "release" => app.handle_mouse_button(ElementState::Released, MouseButton::Left),
                "blur" => app.apply_focus_change(false),
                "view-switch" => app.dispatch_preview_intent(PreviewIntent::SetViewMode(
                    if pane == ScrollPane::Source {
                        ViewMode::Preview
                    } else {
                        ViewMode::Source
                    },
                )),
                "resize" => app.resize(PhysicalSize::new(820, 400)),
                "input-disabled" => {
                    app.shell_input_enabled = false;
                    clock.set(32);
                    app.advance_and_next_wake(Instant::now());
                }
                "release-while-disabled" => {
                    app.shell_input_enabled = false;
                    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
                }
                "move-while-disabled" => {
                    app.shell_input_enabled = false;
                    app.handle_cursor_moved(at(rect, 40.0, f64::from(rect.y) + 30.0));
                }
                _ => unreachable!(),
            }
            assert!(!app.app.editor.dragging_selection, "{pane:?} {end}");
            assert!(!app.preview_dragging, "{pane:?} {end}");
            assert_eq!(app.drag_autoscroll_wake_ms(), None, "{pane:?} {end}");
            app.shell_input_enabled = true;
            let settled = (app.app.editor.selection, app.preview_selection);
            let scrolled = (
                app.projection.as_mut().unwrap().scroll_metrics().fraction,
                app.preview_scroll_y,
            );
            clock.set(500);
            app.advance_and_next_wake(Instant::now());
            app.handle_cursor_moved(at(rect, 60.0, f64::from(VIEW.height) + 90.0));
            clock.set(600);
            app.advance_and_next_wake(Instant::now());
            assert_eq!(
                (app.app.editor.selection, app.preview_selection),
                settled,
                "{pane:?} {end}: the selection moved after the drag ended"
            );
            assert_eq!(
                (
                    app.projection.as_mut().unwrap().scroll_metrics().fraction,
                    app.preview_scroll_y,
                ),
                scrolled,
                "{pane:?} {end}: the pane scrolled after the drag ended"
            );
            assert_eq!(app.app.coordinator.snapshot(), canonical, "{pane:?} {end}");
        }
    }
}
