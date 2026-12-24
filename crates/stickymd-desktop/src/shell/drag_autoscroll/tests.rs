//! Selection drags through the real pointer handlers of the windowless shell, on a clock the test
//! moves: the active end follows a pointer outside its pane, a pointer past the top or bottom edge
//! scrolls the pane on ticks even while it stays still, and the drag ends on release, blur, view
//! switch, resize or a window that takes no edits.
//!
//! plan_ref: docs/plan/09_windows_shell.md#drag-selection-autoscroll

use std::time::{Duration, Instant};

use stickymd_app::config::ViewMode;
use stickymd_app::flow::window::state::WindowEffect;
use stickymd_app::instruction::{AppIntent, PreviewIntent};
use stickymd_app::ports::{PreviewCompletion, PreviewViewport};
use stickymd_render::preview::PreviewPipeline;
use stickymd_render::source::SourceProjection;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton};

use crate::geometry::PaneRect;
use crate::scroll::{ScrollPane, autoscroll_pixels, overshoot};
use crate::shell::headless_tests::{HeadlessApp, TestClock, clocked_fixture_with};
use crate::shell::keyboard_owner_tests::{commit_in_note, compose_in_note};
use crate::testing::HostCall;

const VIEW: PhysicalSize<u32> = PhysicalSize::new(800, 300);
const PANES: [ScrollPane; 2] = [ScrollPane::Source, ScrollPane::Preview];

fn long_note() -> String {
    "paragraph with content\n\n".repeat(150)
}

/// A Split view over a long note at DPI 1, with sync off, a Source projection and a current
/// Preview frame, on a clock at 0.
fn split() -> (HeadlessApp, TestClock) {
    split_over(&long_note())
}

/// `split` over `text`.
fn split_over(text: &str) -> (HeadlessApp, TestClock) {
    let (mut app, clock) = clocked_fixture_with(text);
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

/// The worker's receipt for the current Preview viewport arrives through the real completion
/// entry and is shown.
fn show_frame(app: &mut HeadlessApp) {
    let viewport = app.preview_viewport().unwrap();
    deliver(app, viewport);
    assert!(app.preview_scroll_shown());
    assert!(app.preview_hit_geometry_is_current());
}

/// The worker's receipt for `viewport` arrives through the real completion entry.
fn deliver(app: &mut HeadlessApp, viewport: PreviewViewport) {
    let frame = PreviewPipeline::new()
        .build(
            &app.app.coordinator.snapshot(),
            viewport.width_px,
            viewport.height_px,
            viewport.scale,
            viewport.scroll_y,
            viewport.selection,
            viewport.theme,
        )
        .unwrap();
    let generation = app.app.coordinator.view().generation;
    app.handle_preview_completion(PreviewCompletion {
        generation,
        viewport,
        result: Ok(frame),
    });
}

/// A pointer move; a Preview drag then receives the frame for the selection it changed.
fn move_to(app: &mut HeadlessApp, position: PhysicalPosition<f64>) {
    app.handle_cursor_moved(position);
    if app.preview_dragging {
        show_frame(app);
    }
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
        move_to(&mut app, below);
        let (kept, edge) = selection(&app, pane);
        assert_eq!(kept, anchor, "{pane:?}: the anchor stays");
        assert!(
            edge > pressed,
            "{pane:?}: a pointer below the window leaves the active end at {edge}, not past {pressed}"
        );
        // The move only selects: no caret reveal scrolls the pane before a tick.
        let moved = offset(&mut app, pane);
        assert_eq!(moved, 0.0, "{pane:?}: no scroll before a tick");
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
        move_to(&mut app, above);
        let (_, edge) = selection(&app, pane);
        assert!(
            edge < pressed,
            "{pane:?}: the active end reaches the first row"
        );
        let mut previous = (offset(&mut app, pane), edge);
        assert_eq!(previous.0, start, "{pane:?}: the move scrolled");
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
        // Measured before the press: a partly shown last row must not be revealed by the drag.
        let before = offset(&mut app, pane);
        press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
        let (_, pressed) = selection(&app, pane);
        move_to(
            &mut app,
            at(rect, 40.0, f64::from(rect.y + rect.height) - 0.5),
        );
        let (_, active) = selection(&app, pane);
        assert!(active > pressed, "{pane:?}: the drag inside still selects");
        assert_eq!(app.drag_autoscroll_wake_ms(), None, "{pane:?}");
        for tick in 1..=3 {
            pass(&mut app, &clock, pane, tick * 16);
        }
        assert_eq!(offset(&mut app, pane), before, "{pane:?}");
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
        move_to(&mut app, at(rect, 40.0, f64::from(VIEW.height) + 20.0));
        pass(&mut app, &clock, pane, 16);
        let scrolled = offset(&mut app, pane);
        assert!(scrolled > 0.0, "{pane:?}");
        move_to(&mut app, at(rect, 40.0, f64::from(rect.y) + 30.0));
        assert_eq!(app.drag_autoscroll_wake_ms(), None, "{pane:?}");
        pass(&mut app, &clock, pane, 200);
        assert_eq!(offset(&mut app, pane), scrolled, "{pane:?}");
        clock.set(300);
        move_to(&mut app, at(rect, 40.0, f64::from(VIEW.height) + 20.0));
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
            "input-effect",
            "minimize",
            "release-over-gutter",
        ] {
            let (mut app, clock) = split();
            let canonical = app.app.coordinator.snapshot();
            let rect = rect(&app, pane);
            press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
            let below = at(rect, 40.0, f64::from(VIEW.height) + 60.0);
            move_to(&mut app, below);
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
                // Input goes away and comes back with no pointer event between (a failed hide).
                "input-effect" => {
                    app.apply_window_effect(WindowEffect::SetEditorInputEnabled(false));
                    app.apply_window_effect(WindowEffect::SetEditorInputEnabled(true));
                }
                "minimize" => app.resize(PhysicalSize::new(0, 0)),
                // Over the pane's scrollbar gutter: the scrollbar takes only its own releases.
                "release-over-gutter" => {
                    move_to(
                        &mut app,
                        PhysicalPosition::new(
                            f64::from(rect.x + rect.width + 4),
                            f64::from(rect.y + 40),
                        ),
                    );
                    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
                }
                "move-while-disabled" => {
                    app.shell_input_enabled = false;
                    move_to(&mut app, at(rect, 40.0, f64::from(rect.y) + 30.0));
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
            move_to(&mut app, at(rect, 60.0, f64::from(VIEW.height) + 90.0));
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

/// One paragraph wrapped over many screens in Source: a pointer below the window selects to the
/// last visible row, not to the paragraph's end, and the move scrolls nothing (Codex review 1).
#[test]
fn below_a_wrapped_paragraph_the_source_end_stays_on_screen() {
    let text = "word ".repeat(3000);
    let (mut app, clock) = split_over(&text);
    let pane = ScrollPane::Source;
    let rect = rect(&app, pane);
    let before = offset(&mut app, pane);
    press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
    move_to(&mut app, at(rect, 40.0, f64::from(VIEW.height) + 60.0));
    let (_, edge) = selection(&app, pane);
    assert!(
        edge > 0 && edge < text.len() / 20,
        "the end jumped to {edge}"
    );
    let moved = offset(&mut app, pane);
    assert!(
        moved - before < 0.005,
        "the move scrolled from {before} to {moved}"
    );
    for tick in 1..=6 {
        pass(&mut app, &clock, pane, tick * 16);
    }
    let (_, active) = selection(&app, pane);
    assert!(
        active > edge && active < text.len() / 10,
        "{edge} -> {active}"
    );
}

/// A Preview frame slower than the ticks: a tick whose last scroll is not shown yet waits instead
/// of asking for a newer offset, a stale receipt does not release it, and the shown receipt does,
/// with the time waited scrolled at once up to the cap (Codex review 2).
#[test]
fn preview_ticks_wait_for_the_frame_of_their_last_scroll() {
    let (mut app, clock) = split();
    let pane = ScrollPane::Preview;
    let rect = rect(&app, pane);
    press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
    let below = at(rect, 40.0, f64::from(VIEW.height) + 60.0);
    move_to(&mut app, below);
    let step = f64::from(autoscroll_pixels(overshoot(rect, below.y), 1.0, 16));
    let stale = app.preview_viewport().unwrap();
    clock.set(16);
    app.advance_and_next_wake(Instant::now());
    let first = offset(&mut app, pane);
    assert!((first - step).abs() < 0.01);
    for now in [32, 48] {
        clock.set(now);
        app.advance_and_next_wake(Instant::now());
        assert_eq!(offset(&mut app, pane), first, "{now}: outran the frame");
        assert_eq!(app.drag_autoscroll_wake_ms(), Some(now + 16), "{now}");
    }
    deliver(&mut app, stale);
    clock.set(64);
    app.advance_and_next_wake(Instant::now());
    assert_eq!(
        offset(&mut app, pane),
        first,
        "a stale receipt released the tick"
    );
    show_frame(&mut app);
    let (_, shown) = selection(&app, pane);
    clock.set(80);
    app.advance_and_next_wake(Instant::now());
    let caught_up = f64::from(autoscroll_pixels(overshoot(rect, below.y), 1.0, 64));
    assert!(
        (offset(&mut app, pane) - first - caught_up).abs() < 0.01,
        "the wait was not scrolled"
    );
    assert!(selection(&app, pane).1 >= shown);

    // A receipt for the current request whose layout clamps the offset (a zoom shrinking the
    // document): admission writes the frame's own offset back, and the next tick goes on.
    let requested = app.preview_viewport().unwrap();
    let mut clamped = requested.clone();
    clamped.scroll_y -= 5.0;
    let frame = PreviewPipeline::new()
        .build(
            &app.app.coordinator.snapshot(),
            clamped.width_px,
            clamped.height_px,
            clamped.scale,
            clamped.scroll_y,
            clamped.selection,
            clamped.theme,
        )
        .unwrap();
    let generation = app.app.coordinator.view().generation;
    app.handle_preview_completion(PreviewCompletion {
        generation,
        viewport: requested,
        result: Ok(frame),
    });
    let landed = offset(&mut app, pane);
    assert_eq!(
        landed,
        f64::from(clamped.scroll_y),
        "the frame's offset was not kept"
    );
    clock.set(96);
    app.advance_and_next_wake(Instant::now());
    assert!(
        offset(&mut app, pane) > landed,
        "the clamped receipt left the tick waiting"
    );
}

/// A Preview drag across a screen of thematic breaks never moves its end before the anchor: a
/// frame with nothing selectable keeps the end where it was (Codex review 3).
#[test]
fn a_preview_drag_across_only_rules_keeps_its_end() {
    let text = format!(
        "first paragraph\n\n{}{}",
        "---\n\n".repeat(80),
        "later paragraph\n\n".repeat(60)
    );
    let (mut app, clock) = split_over(&text);
    let pane = ScrollPane::Preview;
    let rect = rect(&app, pane);
    press(&mut app, at(rect, 30.0, f64::from(rect.y) + 20.0));
    let (anchor, _) = selection(&app, pane);
    move_to(&mut app, at(rect, 40.0, f64::from(VIEW.height) + 200.0));
    let mut previous = selection(&app, pane).1;
    for tick in 1..=80 {
        pass(&mut app, &clock, pane, tick * 16);
        let (_, active) = selection(&app, pane);
        assert!(
            active >= previous,
            "tick {tick}: the end went back to {active}"
        );
        previous = active;
    }
    assert!(
        previous > anchor,
        "the drag never reached the later paragraphs"
    );
}

/// Events between ticks move nothing; at the document's end the ticks stop until the pointer
/// moves again (Codex review 4).
#[test]
fn ticks_wait_their_period_and_stop_at_the_end() {
    for pane in PANES {
        let (mut app, clock) = split();
        let rect = rect(&app, pane);
        press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
        move_to(&mut app, at(rect, 40.0, f64::from(VIEW.height) + 60.0));
        let moved = offset(&mut app, pane);
        for early in [1, 8, 15] {
            pass(&mut app, &clock, pane, early);
            assert_eq!(offset(&mut app, pane), moved, "{pane:?} {early}");
            assert_eq!(app.drag_autoscroll_wake_ms(), Some(16), "{pane:?} {early}");
        }
        // Far past the bottom at full speed: 200 px per tick reaches the end of the note.
        move_to(&mut app, at(rect, 40.0, f64::from(VIEW.height) + 1000.0));
        let mut now = 16;
        while app.drag_autoscroll_wake_ms().is_some() {
            assert!(now < 16 * 400, "{pane:?}: the ticks never stopped");
            pass(&mut app, &clock, pane, now);
            now += 16;
        }
        let end = (offset(&mut app, pane), selection(&app, pane));
        pass(&mut app, &clock, pane, now + 100);
        assert_eq!(
            (offset(&mut app, pane), selection(&app, pane)),
            end,
            "{pane:?}"
        );
        assert!(app.preview_dragging || app.app.editor.dragging_selection);
        // Moving again restarts them.
        clock.set(now + 200);
        move_to(&mut app, at(rect, 50.0, f64::from(VIEW.height) + 900.0));
        assert_eq!(app.drag_autoscroll_wake_ms(), Some(now + 216), "{pane:?}");
    }
}

/// A Preview press on a link whose view autoscrolled under it is a drag, not a click: releasing it
/// opens nothing, while the same press released without a scroll opens the link (Codex review 6).
#[test]
fn a_link_press_that_autoscrolled_opens_nothing() {
    for autoscroll in [false, true] {
        let (mut app, clock) = split_over(&"[link](https://example.com/page)\n\n".repeat(150));
        let pane = ScrollPane::Preview;
        let rect = rect(&app, pane);
        app.scroll_pane_by(pane, 2000.0);
        show_frame(&mut app);
        // A point on a link within 2 px of the pane's top: try offsets one pixel apart.
        let x = loop {
            let frame = app.preview_frame.as_ref().unwrap();
            let top = frame.scroll_y() + 1.0;
            if let Some(x) = (0..rect.width / 2)
                .map(|x| x as f32)
                .find(|x| frame.action_at(*x, top).is_some())
            {
                break x;
            }
            assert!(app.preview_scroll_y < 2200.0, "no link at the top");
            app.scroll_pane_by(pane, 1.0);
            show_frame(&mut app);
        };
        let start = at(rect, f64::from(x), f64::from(rect.y) + 1.0);
        press(&mut app, start);
        assert!(app.preview_press_action.is_some(), "the press is on a link");
        // Two pixels up, under the click threshold, into the toolbar.
        move_to(&mut app, at(rect, f64::from(x), f64::from(rect.y) - 1.0));
        app.host.take_calls();
        let pressed_at = offset(&mut app, pane);
        if autoscroll {
            pass(&mut app, &clock, pane, 16);
            assert!(offset(&mut app, pane) < pressed_at);
        }
        app.handle_mouse_button(ElementState::Released, MouseButton::Left);
        let opened = app
            .host
            .take_calls()
            .into_iter()
            .any(|call| matches!(call, HostCall::OpenTarget(..)));
        assert_eq!(opened, !autoscroll, "autoscroll {autoscroll}");
    }
}

/// A Source note that fits its pane: a tick past its bottom moves neither the view nor the end,
/// so the ticks stop at once instead of waking to redraw (Codex review round 2).
#[test]
fn a_note_that_fits_stops_ticking_at_once() {
    let (mut app, clock) = split_over("one short line");
    let pane = ScrollPane::Source;
    let rect = rect(&app, pane);
    press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
    move_to(
        &mut app,
        at(rect, 40.0, f64::from(rect.y + rect.height) + 1.0),
    );
    assert_eq!(app.drag_autoscroll_wake_ms(), Some(16));
    pass(&mut app, &clock, pane, 16);
    assert_eq!(app.drag_autoscroll_wake_ms(), None, "the ticks went on");
    assert_eq!(offset(&mut app, pane), 0.0);
}

/// Shift and a press over a Preview frame with nothing selectable keeps the selection's end
/// instead of moving it to the document start (Codex review round 2).
#[test]
fn a_shift_press_over_only_rules_keeps_the_end() {
    let text = format!(
        "first paragraph\n\n{}{}",
        "---\n\n".repeat(80),
        "later paragraph\n\n".repeat(10)
    );
    let (mut app, _clock) = split_over(&text);
    let pane = ScrollPane::Preview;
    let rect = rect(&app, pane);
    let selected = stickymd_render::preview::PreviewSelection {
        anchor: 2,
        active: 9,
    };
    app.preview_selection = selected;
    app.scroll_pane_by(pane, 600.0);
    show_frame(&mut app);
    let x = f32::from(30u8);
    let y = app.preview_frame.as_ref().unwrap().scroll_y() + 20.0;
    assert_eq!(
        app.preview_frame.as_ref().unwrap().try_hit_test(x, y),
        None,
        "the setup needs a screen of rules"
    );
    app.modifiers = winit::keyboard::ModifiersState::SHIFT;
    press(&mut app, at(rect, f64::from(x), f64::from(rect.y) + 20.0));
    assert_eq!(app.preview_selection, selected);
}

/// With Split sync on, a drag's autoscroll moves the other pane through the shared scroll path,
/// and the ticks still stop at the end of the document.
#[test]
fn split_sync_moves_the_peer_and_the_ticks_still_stop() {
    for pane in PANES {
        let (mut app, clock) = split();
        app.app
            .config
            .update(|config| config.split_scroll_sync = true)
            .unwrap();
        let peer = match pane {
            ScrollPane::Source => ScrollPane::Preview,
            ScrollPane::Preview => ScrollPane::Source,
        };
        let rect = rect(&app, pane);
        press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
        move_to(&mut app, at(rect, 40.0, f64::from(VIEW.height) + 1000.0));
        let peer_start = offset(&mut app, peer);
        let mut now = 16;
        while app.drag_autoscroll_wake_ms().is_some() {
            assert!(now < 16 * 400, "{pane:?}: the ticks never stopped");
            pass(&mut app, &clock, pane, now);
            // A Source drive moves the Preview offset; show its frame as a receipt would.
            show_frame(&mut app);
            now += 16;
        }
        assert!(
            offset(&mut app, peer) > peer_start,
            "{pane:?}: the synced {peer:?} did not move"
        );
        assert!(app.preview_dragging || app.app.editor.dragging_selection);
    }
}

/// A composition over a held Source drag: no tick scrolls either pane or wakes the loop. When it
/// ends the drag goes on, until the release.
#[test]
fn a_source_drag_rests_while_the_note_composes() {
    let (mut app, clock) = split();
    app.app
        .config
        .update(|config| config.split_scroll_sync = true)
        .unwrap();
    let text = app.app.coordinator.view().text.to_owned();
    let rect = rect(&app, ScrollPane::Source);
    press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
    move_to(&mut app, at(rect, 40.0, f64::from(rect.y) + 40.0));
    let selected = selection(&app, ScrollPane::Source);
    assert_ne!(selected.0, selected.1);
    compose(&mut app);
    move_to(&mut app, at(rect, 40.0, f64::from(VIEW.height) + 60.0));
    let shown = PANES.map(|pane| offset(&mut app, pane));
    for tick in 1..=6 {
        pass(&mut app, &clock, ScrollPane::Source, tick * 16);
        assert_eq!(
            PANES.map(|pane| offset(&mut app, pane)),
            shown,
            "tick {tick}"
        );
        assert_eq!(app.drag_autoscroll_wake_ms(), None, "tick {tick}");
    }
    assert_eq!(selection(&app, ScrollPane::Source), selected);
    // The input method cancels it: the still pointer selects and scrolls again.
    app.handle_ime(Ime::Preedit(String::new(), None));
    pass(&mut app, &clock, ScrollPane::Source, 7 * 16);
    assert!(selection(&app, ScrollPane::Source).1 > selected.1);
    assert_eq!(app.drag_autoscroll_wake_ms(), Some(8 * 16));
    pass(&mut app, &clock, ScrollPane::Source, 8 * 16);
    assert!(offset(&mut app, ScrollPane::Source) > shown[0]);
    // The next one is committed, and the release ends the drag.
    compose(&mut app);
    commit_in_note(&mut app, "你");
    assert!(app.app.editor.selection.is_collapsed());
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
    assert!(!dragging(&app, ScrollPane::Source));
    pass(&mut app, &clock, ScrollPane::Source, 9 * 16);
    assert_eq!(app.drag_autoscroll_wake_ms(), None);
    assert!(app.app.editor.selection.is_collapsed());
    app.dispatch(AppIntent::Undo);
    assert_eq!(app.app.coordinator.view().text, text);
}

/// A composition through the shell's own IME entry.
fn compose(app: &mut HeadlessApp) {
    app.handle_ime(Ime::Enabled);
    app.handle_ime(Ime::Preedit("ni".into(), Some((2, 2))));
    assert!(app.app.editor.is_composing());
}

/// A Source drag from the pane's first row to one further down.
fn source_drag() -> (HeadlessApp, TestClock, PaneRect) {
    let (mut app, clock) = split();
    let rect = rect(&app, ScrollPane::Source);
    press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
    move_to(&mut app, at(rect, 40.0, f64::from(rect.y) + 40.0));
    (app, clock, rect)
}

/// The time a drag rested scrolls nothing: its first step afterwards is that of a drag that has
/// just left the pane.
#[test]
fn a_rested_drag_makes_no_step_for_the_rest() {
    let (mut plain, plain_clock, rect) = source_drag();
    let outside = at(rect, 40.0, f64::from(VIEW.height) + 60.0);
    let start = offset(&mut plain, ScrollPane::Source);
    move_to(&mut plain, outside);
    pass(&mut plain, &plain_clock, ScrollPane::Source, 16);
    let step = offset(&mut plain, ScrollPane::Source) - start;
    assert!(step > 0.0);

    for moved_before in [true, false] {
        let (mut app, clock, _) = source_drag();
        if moved_before {
            move_to(&mut app, outside);
        }
        compose(&mut app);
        if !moved_before {
            move_to(&mut app, outside);
        }
        let still = offset(&mut app, ScrollPane::Source);
        pass(&mut app, &clock, ScrollPane::Source, 1_000);
        app.handle_ime(Ime::Preedit(String::new(), None));
        pass(&mut app, &clock, ScrollPane::Source, 1_000);
        assert_eq!(offset(&mut app, ScrollPane::Source), still);
        pass(&mut app, &clock, ScrollPane::Source, 1_016);
        let first = offset(&mut app, ScrollPane::Source) - still;
        assert!((first - step).abs() < step * 0.01, "{first} for {step}");
    }
}

/// A pointer that came back into the pane during the composition and stopped there: the selection
/// reaches it once the composition ends, where a further move would have put it.
#[test]
fn a_rested_drag_reaches_a_pointer_that_stopped_inside() {
    let (mut app, clock, rect) = source_drag();
    move_to(&mut app, at(rect, 40.0, f64::from(VIEW.height) + 60.0));
    let selected = selection(&app, ScrollPane::Source);
    compose(&mut app);
    let inside = at(rect, 60.0, f64::from(rect.y) + 120.0);
    move_to(&mut app, inside);
    pass(&mut app, &clock, ScrollPane::Source, 16);
    assert_eq!(selection(&app, ScrollPane::Source), selected);
    app.handle_ime(Ime::Preedit(String::new(), None));
    pass(&mut app, &clock, ScrollPane::Source, 32);
    let reached = selection(&app, ScrollPane::Source);
    assert_eq!(reached.0, selected.0);
    assert!(reached.1 < selected.1, "{reached:?} from {selected:?}");
    move_to(&mut app, inside);
    assert_eq!(selection(&app, ScrollPane::Source), reached);
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
    assert_eq!(selection(&app, ScrollPane::Source), reached);
}

/// The empty preedit before a commit is not yet the end of the rest: the commit replaces what was
/// selected when the composition began, also when a move comes between the two, and only then does
/// the selection go on from the new text to the pointer.
#[test]
fn a_commit_under_a_held_drag_replaces_what_the_composition_began_over() {
    for move_between in [true, false] {
        let (mut app, clock, rect) = source_drag();
        let text = app.app.coordinator.view().text.to_owned();
        let (anchor, active) = selection(&app, ScrollPane::Source);
        assert!(anchor < active);
        compose(&mut app);
        let inside = at(rect, 60.0, f64::from(rect.y) + 120.0);
        move_to(&mut app, inside);
        pass(&mut app, &clock, ScrollPane::Source, 16);
        app.handle_ime(Ime::Preedit(String::new(), None));
        if move_between {
            move_to(&mut app, at(rect, 61.0, f64::from(rect.y) + 121.0));
        }
        app.handle_ime(Ime::Commit("你".into()));
        let written = format!("{}你{}", &text[..anchor], &text[active..]);
        assert!(
            app.app.coordinator.view().text == written,
            "a move between: {move_between}"
        );
        let end = anchor + "你".len();
        assert_eq!(selection(&app, ScrollPane::Source), (end, end));
        pass(&mut app, &clock, ScrollPane::Source, 32);
        let resumed = selection(&app, ScrollPane::Source);
        assert_eq!(resumed.0, end);
        assert!(resumed.1 > end, "the drag goes on to the pointer");
        app.handle_mouse_button(ElementState::Released, MouseButton::Left);
        app.dispatch(AppIntent::Undo);
        assert_eq!(app.app.coordinator.view().text, text);
    }
}

/// A button held still through a composition missed no move, so the new text is not selected for
/// the next key to replace.
#[test]
fn a_still_press_selects_nothing_of_the_committed_text() {
    let (mut app, clock) = split();
    let rect = rect(&app, ScrollPane::Source);
    press(&mut app, at(rect, 40.0, f64::from(rect.y) + 10.0));
    let caret = selection(&app, ScrollPane::Source).0;
    compose(&mut app);
    pass(&mut app, &clock, ScrollPane::Source, 16);
    commit_in_note(&mut app, "你");
    pass(&mut app, &clock, ScrollPane::Source, 32);
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
    let end = caret + "你".len();
    assert_eq!(selection(&app, ScrollPane::Source), (end, end));
}

/// A drag in Preview goes on over the composition its press holds.
#[test]
fn a_preview_drag_scrolls_over_a_held_composition() {
    let (mut app, clock) = split();
    compose_in_note(&mut app);
    let rect = rect(&app, ScrollPane::Preview);
    press(&mut app, at(rect, 20.0, f64::from(rect.y) + 10.0));
    assert!(app.app.editor.holds_composition());
    move_to(&mut app, at(rect, 40.0, f64::from(VIEW.height) + 60.0));
    pass(&mut app, &clock, ScrollPane::Preview, 16);
    assert!(offset(&mut app, ScrollPane::Preview) > 0.0);
}
