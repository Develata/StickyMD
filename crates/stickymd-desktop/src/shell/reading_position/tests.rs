use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use stickymd_app::config::ContentZoomPercent;
use stickymd_app::execution::{IoCompletion, PreviewWorker};
use stickymd_app::flow::window::state::{ShowReason, WindowIntent};
use stickymd_app::instruction::{AppIntent, PreviewIntent, WindowPreferenceIntent};
use stickymd_app::ports::{NoteReceipt, PreviewCompletion};
use stickymd_core::{EditKind, ExternalFileState, Selection};
use stickymd_render::source::SourceProjection;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode, ModifiersState};

use super::*;
use crate::scroll::ScrollPane;
use crate::shell::headless_tests::{HeadlessApp, TestClock, clocked_fixture_with, external};
use crate::shell::keyboard_owner_tests::{press_key, shown};

fn note() -> String {
    (0..100).map(|i| format!("Paragraph {i}\n\n")).collect()
}

fn fixture(text: &str, mode: ViewMode) -> (HeadlessApp, TestClock, Receiver<PreviewCompletion>) {
    let (app, clock) = clocked_fixture_with(text);
    let mut app = shown(app, mode);
    let geometry = app.view_geometry().unwrap();
    let pane = geometry.source.or(geometry.preview).unwrap();
    app.projection = Some(SourceProjection::new(
        &app.app.snapshot(),
        pane.width,
        pane.height,
        1.0,
    ));
    let (send, recv) = mpsc::channel();
    let worker = PreviewWorker::start(None, move |completion| {
        let _ = send.send(completion);
    })
    .unwrap();
    app.app.install_preview_worker(worker);
    (app, clock, recv)
}

fn receive(recv: &Receiver<PreviewCompletion>) -> PreviewCompletion {
    recv.recv_timeout(Duration::from_secs(120)).unwrap()
}

fn admit(app: &mut HeadlessApp, recv: &Receiver<PreviewCompletion>) {
    let completion = receive(recv);
    assert!(completion.result.is_ok(), "{:?}", completion.result);
    app.handle_preview_completion(completion);
}

fn submitted(app: &HeadlessApp) -> u64 {
    app.app
        .preview_worker()
        .unwrap()
        .metrics()
        .unwrap()
        .submitted
}

fn switch(app: &mut HeadlessApp, mode: ViewMode) {
    app.dispatch_preview_intent(PreviewIntent::SetViewMode(mode));
    assert_eq!(app.app.config().current().view_mode, mode);
}

fn sync(app: &mut HeadlessApp, enabled: bool) {
    app.dispatch_window_preference_intent(WindowPreferenceIntent::SetSplitScrollSync(enabled));
}

fn edit(app: &mut HeadlessApp, byte: usize) {
    let generation = app.app.coordinator().view().generation;
    let timestamp_ms = app.timestamp_ms();
    app.dispatch(AppIntent::Edit {
        expected_generation: generation,
        selection: Selection::caret(byte),
        inserted: "x".into(),
        kind: EditKind::Typing,
        timestamp_ms,
    });
}

fn settle(app: &mut HeadlessApp, clock: &TestClock, ms: u64) {
    clock.set(ms);
    app.with_session(|session, _, out| session.settle(ms, out));
}

#[test]
fn source_to_preview_aligns_before_the_first_frame_and_admits_the_target_once() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Source);
    app.scroll_pane_to_fraction(ScrollPane::Source, 0.57);
    let source = app.projection.as_ref().unwrap();
    let original = source.scroll();
    let anchor = source.scroll_anchor();
    let snapshot = app.app.snapshot();
    let selection = app.app.editor.selection;

    switch(&mut app, ViewMode::Preview);
    assert!(app.preview_frame.is_none());
    let first = receive(&recv);
    let request = app.preview_viewport().unwrap();
    assert_eq!(first.viewport, request);
    assert_eq!(
        request.alignment.unwrap().target,
        PreviewScrollTarget::Top(anchor)
    );
    let painted = first.result.as_ref().unwrap();
    let expected = painted
        .end()
        .clamp(painted.y_for_scroll_anchor(anchor).unwrap());
    assert!(expected > 500.0);
    assert_eq!(request.scroll_y, 0.0);
    assert_eq!(painted.scroll_y(), expected);

    // A second request before the first is applied still carries the target.
    app.request_preview_relayout();
    let duplicate = receive(&recv);
    assert_eq!(duplicate.viewport, request);
    let jobs = submitted(&app);
    app.handle_preview_completion(first);
    assert_eq!(app.preview_scroll_y, expected);
    assert!(app.preview_viewport().unwrap().alignment.is_none());
    let pixels = app.preview_frame.as_ref().unwrap().rgba().as_ptr();
    app.handle_preview_completion(duplicate);
    assert_eq!(app.preview_frame.as_ref().unwrap().rgba().as_ptr(), pixels);
    assert_eq!(submitted(&app), jobs);

    switch(&mut app, ViewMode::Source);
    assert_eq!(app.projection.as_ref().unwrap().scroll(), original);
    switch(&mut app, ViewMode::Preview);
    admit(&mut app, &recv);
    assert_eq!(app.preview_scroll_y, expected);
    assert_eq!(app.app.snapshot(), snapshot);
    assert_eq!(app.app.editor.selection, selection);
    assert!(!app.app.coordinator().view().dirty);
}

#[test]
fn preview_to_source_maps_current_frame_and_round_trips_exactly_from_end_room() {
    let text = format!("{}\n{}", note(), "\n".repeat(60));
    let (mut app, _, recv) = fixture(&text, ViewMode::Preview);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    for fraction in [0.42, 1.0] {
        app.scroll_pane_to_fraction(ScrollPane::Preview, fraction);
        admit(&mut app, &recv);
        let original = app.preview_scroll_y;
        let frame = app.preview_frame.as_ref().unwrap();
        if fraction == 1.0 {
            assert_eq!(original, frame.end().max_scroll);
        }
        let anchor = frame.scroll_anchor_at_y(original).unwrap();
        let expected = app
            .projection
            .as_mut()
            .unwrap()
            .scroll_to_anchor(anchor)
            .unwrap();
        app.projection.as_mut().unwrap().restore_scroll(0, 0.0, 0.0);
        switch(&mut app, ViewMode::Source);
        assert_ne!(expected.line, 0);
        assert_eq!(app.projection.as_ref().unwrap().scroll(), expected);
        switch(&mut app, ViewMode::Preview);
        admit(&mut app, &recv);
        assert_eq!(app.preview_scroll_y, original);
    }
}

/// A remembered offset is in pixels of the layout it was read from: after a zoom or a resize the
/// way back is mapped by content again.
#[test]
fn a_zoom_or_resize_between_the_views_forgets_the_remembered_offsets() {
    for change in ["zoom", "resize"] {
        let (mut app, _, recv) = fixture(&wrapped_note(), ViewMode::Source);
        app.scroll_pane_to_fraction(ScrollPane::Source, 0.5);
        switch(&mut app, ViewMode::Preview);
        admit(&mut app, &recv);
        let before = app.preview_scroll_y;
        switch(&mut app, ViewMode::Source);
        if change == "zoom" {
            app.dispatch_window_preference_intent(WindowPreferenceIntent::SetContentZoom(
                ContentZoomPercent::new_clamped(200),
            ));
        } else {
            app.headless_view = Some(((400, 500).into(), 1.0));
            app.configure_viewports();
        }
        let anchor = app.projection.as_ref().unwrap().scroll_anchor();
        switch(&mut app, ViewMode::Preview);
        admit(&mut app, &recv);
        let frame = app.preview_frame.as_ref().unwrap();
        let expected = frame
            .end()
            .clamp(frame.y_for_scroll_anchor(anchor).unwrap());
        assert_eq!(app.preview_scroll_y, expected, "{change}");
        assert_ne!(
            expected, before,
            "{change} must distinguish old and mapped offsets"
        );
    }
}

#[test]
fn returning_before_the_first_frame_does_not_remember_the_unaligned_offset() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Source);
    app.scroll_pane_to_fraction(ScrollPane::Source, 0.64);
    let source = app.projection.as_ref().unwrap().scroll();
    switch(&mut app, ViewMode::Preview);
    let abandoned = receive(&recv);
    switch(&mut app, ViewMode::Source);
    assert_eq!(app.projection.as_ref().unwrap().scroll(), source);
    switch(&mut app, ViewMode::Preview);
    let latest = app.preview_viewport().unwrap().alignment.unwrap();
    assert_ne!(abandoned.viewport.alignment, Some(latest));
    app.handle_preview_completion(abandoned);
    assert!(app.preview_frame.is_none());
    admit(&mut app, &recv);
    assert!(app.preview_scroll_y > 500.0);
}

#[test]
fn repeated_direct_returns_keep_the_exact_offset_while_the_restored_frame_is_pending() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Preview);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    app.scroll_pane_to_fraction(ScrollPane::Preview, 1.0);
    admit(&mut app, &recv);
    let original = app.preview_scroll_y;
    switch(&mut app, ViewMode::Source);
    switch(&mut app, ViewMode::Preview);
    let pending = receive(&recv);
    assert!(pending.viewport.alignment.is_none());
    assert_eq!(pending.viewport.scroll_y, original);
    switch(&mut app, ViewMode::Source);
    switch(&mut app, ViewMode::Preview);
    let latest = receive(&recv);
    assert!(latest.viewport.alignment.is_none());
    app.handle_preview_completion(latest);
    assert_eq!(app.preview_scroll_y, original);
}

#[test]
fn source_retains_its_offset_without_a_current_preview_anchor() {
    for stale_frame in [false, true] {
        let (mut app, _, recv) = fixture(&note(), ViewMode::Preview);
        app.scroll_pane_to_fraction(ScrollPane::Source, 0.65);
        let original = app.projection.as_ref().unwrap().scroll();
        if stale_frame {
            app.request_preview_relayout();
            admit(&mut app, &recv);
            edit(&mut app, 0);
            assert_ne!(
                app.preview_frame.as_ref().unwrap().generation(),
                app.app.snapshot().generation
            );
        }
        switch(&mut app, ViewMode::Source);
        assert_eq!(app.projection.as_ref().unwrap().scroll(), original);
    }
}

#[test]
fn resuming_search_selects_the_match_without_scrolling_to_it() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Source);
    app.app.editor.selection = Selection::new(0, 9);
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyF, None);
    let matched = app.app.search.active_range().unwrap();
    app.scroll_pane_to_fraction(ScrollPane::Source, 0.8);
    let original = app.projection.as_ref().unwrap().scroll();
    switch(&mut app, ViewMode::Preview);
    admit(&mut app, &recv);
    assert!(!app.app.search.open);
    app.app.editor.selection = Selection::caret(0);
    switch(&mut app, ViewMode::Source);
    assert!(app.app.search.has_keyboard());
    assert_eq!(
        app.app.editor.selection,
        Selection::new(matched.start, matched.end)
    );
    assert_eq!(app.projection.as_ref().unwrap().scroll(), original);
}

#[test]
fn split_aligns_only_the_new_pane_when_sync_is_on_and_keeps_the_pane_on_exit() {
    for enabled in [false, true] {
        let (mut app, _, recv) = fixture(&note(), ViewMode::Source);
        sync(&mut app, enabled);
        app.scroll_pane_to_fraction(ScrollPane::Source, 0.45);
        let source = app.projection.as_ref().unwrap().scroll();
        switch(&mut app, ViewMode::Split);
        assert_eq!(app.preview_viewport().unwrap().alignment.is_some(), enabled);
        admit(&mut app, &recv);
        assert_eq!(app.preview_scroll_y > 500.0, enabled);
        assert_eq!(app.projection.as_ref().unwrap().scroll(), source);
        let preview = app.preview_scroll_y;
        switch(&mut app, ViewMode::Preview);
        admit(&mut app, &recv);
        assert_eq!(app.preview_scroll_y, preview);

        app.scroll_pane_to_fraction(ScrollPane::Preview, 0.69);
        admit(&mut app, &recv);
        let preview = app
            .preview_frame
            .as_ref()
            .unwrap()
            .scroll_anchor_at_y(app.preview_scroll_y)
            .unwrap();
        switch(&mut app, ViewMode::Split);
        admit(&mut app, &recv);
        assert_eq!(
            app.preview_scroll_y,
            app.preview_frame
                .as_ref()
                .unwrap()
                .y_for_scroll_anchor(preview)
                .unwrap()
        );
        let split_source = app.projection.as_ref().unwrap().scroll();
        assert_eq!(split_source != source, enabled);
        switch(&mut app, ViewMode::Source);
        assert_eq!(app.projection.as_ref().unwrap().scroll(), split_source);
    }
}

#[test]
fn split_reveals_only_the_newest_edits_caret_after_debounce() {
    let (mut app, clock, recv) = fixture(&note(), ViewMode::Split);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    edit(&mut app, 0);
    clock.set(400);
    let byte = app
        .app
        .coordinator()
        .view()
        .text
        .find("Paragraph 75")
        .unwrap()
        + 2;
    edit(&mut app, byte);
    let source = app.projection.as_ref().unwrap().scroll();
    app.request_preview_relayout();
    settle(&mut app, &clock, 1_399);
    assert_eq!(submitted(&app), 1);
    settle(&mut app, &clock, 1_400);
    let receipt = receive(&recv);
    assert_eq!(
        receipt.viewport.alignment.unwrap().target,
        PreviewScrollTarget::Reveal {
            source_byte: byte + 1,
        }
    );
    let frame = receipt.result.as_ref().unwrap();
    let caret_box = frame
        .index()
        .boxes()
        .iter()
        .find(|item| {
            item.source_range
                .is_some_and(|range| range.start <= byte && byte < range.end)
        })
        .unwrap();
    let visible_bottom = frame.scroll_y() + receipt.viewport.height_px as f32;
    assert!((visible_bottom - caret_box.rect.bottom()).abs() < 0.01);
    assert!(frame.scroll_y() > 500.0);
    app.handle_preview_completion(receipt);
    assert_eq!(app.projection.as_ref().unwrap().scroll(), source);
}

#[test]
fn pending_top_alignment_survives_relayout_and_is_voided_by_scroll_edit_or_view_switch() {
    for cancel in ["edit", "view switch"] {
        let (mut app, _, recv) = fixture(&note(), ViewMode::Source);
        app.scroll_pane_to_fraction(ScrollPane::Source, 0.6);
        switch(&mut app, ViewMode::Preview);
        let first = receive(&recv);
        let alignment = first.viewport.alignment.unwrap();
        app.headless_view = Some(((760, 500).into(), 1.0));
        app.configure_viewports();
        app.request_preview_relayout();
        let stale = receive(&recv);
        assert_ne!(first.viewport.width_px, stale.viewport.width_px);
        assert_eq!(stale.viewport.alignment, Some(alignment));
        assert!(stale.result.as_ref().unwrap().scroll_y() > 500.0);
        match cancel {
            "edit" => edit(&mut app, 0),
            "view switch" => switch(&mut app, ViewMode::Source),
            _ => unreachable!(),
        }
        assert!(app.app.preview_alignment().is_none());
        app.handle_preview_completion(stale);
        assert!(app.preview_frame.is_none(), "{cancel}");
        assert_eq!(app.preview_scroll_y, 0.0, "{cancel}");
        if cancel != "view switch" {
            admit(&mut app, &recv);
            assert_eq!(app.preview_scroll_y, 0.0, "{cancel}");
        }
    }
}

#[test]
fn split_keeps_preview_still_for_a_visible_caret_and_when_sync_is_off() {
    for enabled in [true, false] {
        let (mut app, clock, recv) = fixture(&note(), ViewMode::Split);
        sync(&mut app, enabled);
        app.request_preview_relayout();
        admit(&mut app, &recv);
        let byte = if enabled {
            app.app.snapshot().text.find("Paragraph 13").unwrap() + 2
        } else {
            app.app.snapshot().text.len() - 5
        };
        edit(&mut app, byte);
        settle(&mut app, &clock, 1_000);
        let completion = receive(&recv);
        assert_eq!(completion.viewport.alignment.is_some(), enabled);
        app.handle_preview_completion(completion);
        assert_eq!(app.preview_scroll_y, 0.0);
        assert_eq!(
            app.preview_frame.as_ref().unwrap().generation(),
            app.app.snapshot().generation
        );
    }
}

#[test]
fn scroll_sync_off_new_edit_and_view_switch_void_an_in_flight_reveal() {
    for cancel in [
        "source wheel",
        "preview wheel",
        "source drag",
        "sync off",
        "config refresh",
        "edit",
        "view switch",
    ] {
        let (mut app, clock, recv) = fixture(&note(), ViewMode::Split);
        app.request_preview_relayout();
        admit(&mut app, &recv);
        let byte = app.app.snapshot().text.len() - 5;
        edit(&mut app, byte);
        settle(&mut app, &clock, 1_000);
        let stale = receive(&recv);
        assert!(stale.result.as_ref().unwrap().scroll_y() > 500.0);
        match cancel {
            "source wheel" | "preview wheel" => {
                let geometry = app.view_geometry().unwrap();
                let pane = if cancel == "source wheel" {
                    geometry.source
                } else {
                    geometry.preview
                }
                .unwrap();
                app.cursor_position = (f64::from(pane.x) + 5.0, f64::from(pane.y) + 5.0).into();
                app.handle_scroll(MouseScrollDelta::LineDelta(0.0, -1.0));
            }
            "sync off" => {
                sync(&mut app, false);
                sync(&mut app, true);
            }
            "config refresh" => {
                app.app
                    .config
                    .update(|config| config.split_scroll_sync = false)
                    .unwrap();
                app.configure_viewports();
                sync(&mut app, true);
            }
            "source drag" => {
                let pane = app.view_geometry().unwrap().source.unwrap();
                app.cursor_position = (f64::from(pane.x) + 14.0, f64::from(pane.y) + 12.0).into();
                app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
                assert!(app.app.editor.dragging_selection);
                app.cursor_position.y = f64::from(pane.y) - 40.0;
                app.track_drag_autoscroll();
                let before = app.projection.as_ref().unwrap().scroll();
                let wake = app.drag_autoscroll_wake_ms().unwrap();
                app.tick_drag_autoscroll(wake);
                assert_ne!(app.projection.as_ref().unwrap().scroll(), before);
                assert!(app.app.preview_alignment().is_none());
            }
            "edit" => edit(&mut app, 1),
            "view switch" => switch(&mut app, ViewMode::Preview),
            _ => unreachable!(),
        }
        let offset = app.preview_scroll_y;
        let current_alignment = app.preview_viewport().unwrap().alignment;
        assert_ne!(current_alignment, stale.viewport.alignment, "{cancel}");
        let previous_generation = app.preview_frame.as_ref().map(|frame| frame.generation());
        app.handle_preview_completion(stale);
        assert_eq!(app.preview_scroll_y, offset, "{cancel}");
        assert_eq!(
            app.preview_frame.as_ref().map(|f| f.generation()),
            previous_generation,
            "{cancel}"
        );
        if cancel == "edit" {
            settle(&mut app, &clock, 2_000);
        }
        admit(&mut app, &recv);
        assert_eq!(app.preview_scroll_y, offset, "{cancel}");
    }
}

#[test]
fn hide_and_show_discards_a_pending_alignment_even_when_the_receipt_arrives_after_show() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Source);
    app.host.releases_hidden_frames = true;
    app.scroll_pane_to_fraction(ScrollPane::Source, 0.65);
    switch(&mut app, ViewMode::Preview);
    let stale = receive(&recv);
    assert!(stale.viewport.alignment.is_some());
    let guards = app.window_guards();
    app.dispatch_window_intent(WindowIntent::CloseRequested { now_ms: 1, guards });
    assert!(app.app.hidden_to_tray());
    app.dispatch_window_intent(WindowIntent::ShowRequested {
        reason: ShowReason::Tray,
        now_ms: 2,
    });
    assert!(!app.app.hidden_to_tray());
    assert!(app.app.preview_alignment().is_none());
    app.handle_preview_completion(stale);
    assert!(app.preview_frame.is_none());
    admit(&mut app, &recv);
    assert_eq!(app.preview_scroll_y, 0.0);
}

#[test]
fn external_reload_in_split_does_not_create_a_follow_target() {
    let (mut app, clock, recv) = fixture(&note(), ViewMode::Split);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    let selection = Selection::caret(app.app.snapshot().text.len() - 3);
    app.app.editor.selection = selection;
    let requested_base = app.app.coordinator().view().base_disk_hash;
    app.handle_io_completion(IoCompletion::Note(NoteReceipt::External {
        requested_base,
        result: Ok(ExternalFileState::Present(external(&format!(
            "{}added",
            note()
        )))),
    }));
    settle(&mut app, &clock, 1_000);
    let completion = receive(&recv);
    assert!(completion.viewport.alignment.is_none());
    app.handle_preview_completion(completion);
    assert_eq!(app.preview_scroll_y, 0.0);
    assert_eq!(app.app.editor.selection, selection);
}

#[test]
fn typing_does_not_starve_the_first_split_frame() {
    let (mut app, clock, recv) = fixture(&note(), ViewMode::Source);
    switch(&mut app, ViewMode::Split);
    let first = receive(&recv);
    settle(&mut app, &clock, 500);
    edit(&mut app, 0);
    app.handle_preview_completion(first);
    assert!(app.preview_frame.is_none());
    assert_eq!(
        submitted(&app),
        2,
        "a stale first frame must request the latest generation"
    );
    admit(&mut app, &recv);
    for at in (1_000..10_000).step_by(500) {
        settle(&mut app, &clock, at);
        edit(&mut app, 0);
    }
    assert!(app.preview_frame.is_some());
    assert_eq!(
        submitted(&app),
        2,
        "a frame that fills the pane can wait for debounce"
    );
}

#[test]
fn resizing_during_debounce_fills_the_new_preview_pane() {
    let (mut app, clock, recv) = fixture(&note(), ViewMode::Split);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    let old_width = app.preview_frame.as_ref().unwrap().width();
    edit(&mut app, 0);
    app.headless_view = Some(((760, 500).into(), 1.0));
    app.configure_viewports();
    app.request_preview_relayout();
    assert_eq!(submitted(&app), 2);
    admit(&mut app, &recv);
    let frame = app.preview_frame.as_ref().unwrap();
    assert_ne!(frame.width(), old_width);
    assert!(crate::shell::render::fills_pane(
        frame,
        app.view_geometry().unwrap().preview.unwrap(),
    ));
    settle(&mut app, &clock, 1_000);
    assert_eq!(submitted(&app), 2, "the latest frame already arrived");
}

fn wrapped_note() -> String {
    (0..100)
        .map(|i| {
            format!(
                "Paragraph {i} {}\n\n",
                "a word in the paragraph ".repeat(12)
            )
        })
        .collect()
}

#[test]
fn a_preview_pane_that_stays_visible_maps_its_top_across_wrapping() {
    for (from, to) in [
        (ViewMode::Preview, ViewMode::Split),
        (ViewMode::Split, ViewMode::Preview),
    ] {
        let (mut app, _, recv) = fixture(&wrapped_note(), from);
        app.request_preview_relayout();
        admit(&mut app, &recv);
        app.scroll_pane_to_fraction(ScrollPane::Preview, 0.31);
        admit(&mut app, &recv);
        let frame = app.preview_frame.as_ref().unwrap();
        let anchor = frame.scroll_anchor_at_y(app.preview_scroll_y).unwrap();
        let before = app.preview_scroll_y;
        let width = frame.width();
        switch(&mut app, to);
        admit(&mut app, &recv);
        let frame = app.preview_frame.as_ref().unwrap();
        assert_ne!(frame.width(), width);
        let expected = frame.y_for_scroll_anchor(anchor).unwrap();
        assert!((before - expected).abs() > 400.0);
        assert_eq!(app.preview_scroll_y, expected, "{from:?} to {to:?}");
        assert_eq!(
            frame.scroll_anchor_at_y(expected).unwrap().source_byte,
            anchor.source_byte
        );
        switch(&mut app, from);
        admit(&mut app, &recv);
        assert_eq!(app.preview_scroll_y, before, "{to:?} back to {from:?}");
    }
}

#[test]
fn a_source_pane_that_stays_visible_preserves_the_wrapped_row_anchor() {
    for (from, to) in [
        (ViewMode::Source, ViewMode::Split),
        (ViewMode::Split, ViewMode::Source),
    ] {
        let (mut app, _, _) = fixture(&wrapped_note(), from);
        let text = app.app.snapshot().text;
        let start = text.find("Paragraph 40").unwrap();
        let source = app.projection.as_mut().unwrap();
        source
            .scroll_to_anchor(ScrollAnchor::point(start + 180))
            .unwrap();
        let anchor = source.scroll_anchor();
        let old = source.scroll();
        assert!(old.vertical > 0.0);
        switch(&mut app, to);
        let source = app.projection.as_mut().unwrap();
        let actual = source.scroll();
        let expected = source.scroll_to_anchor(anchor).unwrap();
        assert_ne!(expected, old);
        assert_eq!(actual, expected, "{from:?} to {to:?}");
    }
}

#[test]
fn preview_scroll_inputs_before_the_first_frame_leave_its_position_and_target_alone() {
    for input in ["wheel", "down", "home", "scrollbar", "drag"] {
        let (mut app, _, recv) = fixture(&note(), ViewMode::Source);
        app.scroll_pane_to_fraction(ScrollPane::Source, 0.65);
        switch(&mut app, ViewMode::Preview);
        admit(&mut app, &recv);
        let before = app.preview_scroll_y;
        assert!(before > 500.0);
        switch(&mut app, ViewMode::Source);
        app.scroll_pane_to_fraction(ScrollPane::Source, 0.45);
        switch(&mut app, ViewMode::Preview);
        let alignment = app.app.preview_alignment().unwrap();
        let pane = app.view_geometry().unwrap().preview.unwrap();
        app.cursor_position = (f64::from(pane.x + 10), f64::from(pane.y + 10)).into();
        match input {
            "wheel" => app.handle_scroll(MouseScrollDelta::LineDelta(0.0, -1.0)),
            "down" => press_key(&mut app, ModifiersState::empty(), KeyCode::ArrowDown, None),
            "home" => press_key(&mut app, ModifiersState::empty(), KeyCode::Home, None),
            "scrollbar" => {
                app.cursor_position.x = f64::from(pane.x + pane.width + 2);
                assert!(app.handle_scrollbar_button(ElementState::Pressed, MouseButton::Left));
                assert!(app.scrollbars.drag.is_none());
            }
            "drag" => {
                // A drag was already active when the frame became unavailable.
                app.preview_dragging = true;
                app.cursor_position.y = f64::from(pane.y + pane.height + 40);
                app.track_drag_autoscroll();
                let wake = app.drag_autoscroll_wake_ms().unwrap();
                app.tick_drag_autoscroll(wake);
            }
            _ => unreachable!(),
        }
        assert_eq!(app.preview_scroll_y, before, "{input}");
        assert_eq!(app.app.preview_alignment(), Some(alignment), "{input}");
        admit(&mut app, &recv);
        assert_ne!(app.preview_scroll_y, before, "{input}");
        assert!(app.app.preview_alignment().is_none(), "{input}");
    }
}

#[test]
fn three_view_cycle_with_sync_off_carries_the_departing_reading_position() {
    for (start, other) in [
        (ViewMode::Source, ViewMode::Preview),
        (ViewMode::Preview, ViewMode::Source),
    ] {
        let (mut app, _, recv) = fixture(&note(), ViewMode::Split);
        sync(&mut app, false);
        app.request_preview_relayout();
        admit(&mut app, &recv);
        app.scroll_pane_to_fraction(ScrollPane::Source, 0.13);
        app.scroll_pane_to_fraction(ScrollPane::Preview, 0.77);
        admit(&mut app, &recv);
        switch(&mut app, start);
        if start == ViewMode::Preview {
            admit(&mut app, &recv);
        }
        switch(&mut app, ViewMode::Split);
        admit(&mut app, &recv);
        switch(&mut app, other);
        let source = app.projection.as_ref().unwrap().scroll_anchor();
        let preview_y = if other == ViewMode::Preview {
            admit(&mut app, &recv);
            app.preview_scroll_y
        } else {
            0.0
        };
        let preview = app
            .preview_frame
            .as_ref()
            .and_then(|frame| frame.scroll_anchor_at_y(preview_y));
        switch(&mut app, start);
        if start == ViewMode::Source {
            let preview = preview.unwrap();
            let source = app.projection.as_mut().unwrap();
            let actual = source.scroll();
            assert_eq!(actual, source.scroll_to_anchor(preview).unwrap());
        } else {
            admit(&mut app, &recv);
            let frame = app.preview_frame.as_ref().unwrap();
            assert_eq!(
                app.preview_scroll_y,
                frame.y_for_scroll_anchor(source).unwrap()
            );
        }
    }
}

#[test]
fn a_frame_of_the_old_split_width_cannot_scroll_away_the_new_alignment() {
    let (mut app, _, recv) = fixture(&wrapped_note(), ViewMode::Preview);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    app.scroll_pane_to_fraction(ScrollPane::Preview, 0.5);
    admit(&mut app, &recv);
    let before = app.preview_scroll_y;
    switch(&mut app, ViewMode::Split);
    let pane = app.view_geometry().unwrap().preview.unwrap();
    let alignment = app.app.preview_alignment().unwrap();
    assert_ne!(app.preview_frame.as_ref().unwrap().width(), pane.width);
    app.cursor_position = (f64::from(pane.x + 4), f64::from(pane.y + 4)).into();
    app.handle_scroll(MouseScrollDelta::LineDelta(0.0, 1.0));
    assert_eq!(app.preview_scroll_y, before);
    assert_eq!(app.app.preview_alignment(), Some(alignment));
    admit(&mut app, &recv);
    assert!(app.app.preview_alignment().is_none());
}

#[test]
fn restoring_size_or_zoom_does_not_restore_invalidated_offsets() {
    for change in ["size", "zoom", "equal scale"] {
        let text = note();
        let (mut app, _, recv) = fixture(&text, ViewMode::Preview);
        let (size, dpi) = app.headless_view.unwrap();
        app.request_preview_relayout();
        admit(&mut app, &recv);
        app.scroll_pane_to_fraction(ScrollPane::Preview, 0.67);
        admit(&mut app, &recv);
        let old = app.preview_scroll_y;
        switch(&mut app, ViewMode::Source);
        match change {
            "size" => {
                app.headless_view = Some(((size.width, 6000).into(), dpi));
                app.configure_viewports();
                assert_eq!(app.projection.as_ref().unwrap().scroll().line, 0);
                app.headless_view = Some((size, dpi));
                app.configure_viewports();
            }
            "zoom" => {
                for percent in [200, 100] {
                    app.dispatch_window_preference_intent(WindowPreferenceIntent::SetContentZoom(
                        ContentZoomPercent::new_clamped(percent),
                    ));
                }
            }
            "equal scale" => {
                app.headless_view = Some((size, dpi * 2.0));
                app.app
                    .config
                    .update(|c| c.content_zoom_percent = ContentZoomPercent::new_clamped(50))
                    .unwrap();
                app.configure_viewports();
                assert_eq!(app.document_scale_factor(), 1.0);
            }
            _ => unreachable!(),
        }
        switch(&mut app, ViewMode::Preview);
        let completion = receive(&recv);
        assert!(
            matches!(
                completion.viewport.alignment.map(|a| a.target),
                Some(PreviewScrollTarget::Top(_))
            ),
            "{change}"
        );
        app.handle_preview_completion(completion);
        if change == "size" {
            assert!(old > 500.0);
            assert_eq!(app.preview_scroll_y, 0.0);
        }
    }
}

#[test]
fn switching_at_the_document_start_keeps_preview_padding_visible() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Source);
    switch(&mut app, ViewMode::Preview);
    admit(&mut app, &recv);
    assert_eq!(app.preview_scroll_y, 0.0);
}

#[test]
fn preview_at_the_document_start_aligns_source_to_offset_zero() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Preview);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    app.scroll_pane_by(ScrollPane::Source, 5.0);
    let source = app.projection.as_ref().unwrap();
    assert_eq!(source.scroll().vertical, 5.0);
    assert_eq!(source.scroll_anchor(), ScrollAnchor::point(0));
    switch(&mut app, ViewMode::Source);
    assert_eq!(app.projection.as_ref().unwrap().scroll().vertical, 0.0);
}

#[test]
fn switching_uses_the_requested_preview_scroll_before_it_is_painted() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Preview);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    app.scroll_pane_to_fraction(ScrollPane::Preview, 0.68);
    let frame = app.preview_frame.as_ref().unwrap();
    assert_eq!(frame.scroll_y(), 0.0);
    let anchor = frame.scroll_anchor_at_y(app.preview_scroll_y).unwrap();
    switch(&mut app, ViewMode::Source);
    let source = app.projection.as_mut().unwrap();
    let actual = source.scroll();
    let expected = source.scroll_to_anchor(anchor).unwrap();
    assert!(expected.line > 100);
    assert_eq!(actual, expected);
}

#[test]
fn source_scroll_updates_the_split_entry_target_before_the_first_frame() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Source);
    app.scroll_pane_to_fraction(ScrollPane::Source, 0.18);
    switch(&mut app, ViewMode::Split);
    let old = receive(&recv);
    app.scroll_pane_to_fraction(ScrollPane::Source, 0.79);
    let anchor = app.projection.as_ref().unwrap().scroll_anchor();
    assert_eq!(
        app.app.preview_alignment().unwrap().target,
        PreviewScrollTarget::Top(anchor)
    );
    app.handle_preview_completion(old);
    assert!(app.preview_frame.is_none());
    admit(&mut app, &recv);
    let frame = app.preview_frame.as_ref().unwrap();
    assert_eq!(frame.scroll_y(), frame.y_for_scroll_anchor(anchor).unwrap());
}

/// A page turned while Preview is laid out for a new width: the new frame starts where Source is.
#[test]
fn source_scroll_before_a_relayout_arrives_carries_over_to_it() {
    let (mut app, _, recv) = fixture(&wrapped_note(), ViewMode::Split);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    app.scroll_pane_by(ScrollPane::Source, 4_000.0);
    admit(&mut app, &recv);
    let old = app.preview_scroll_y;
    app.headless_view = Some(((620, 500).into(), 1.0));
    app.configure_viewports();
    app.request_preview_relayout();
    app.scroll_pane_by(ScrollPane::Source, -3_000.0);
    while app.app.preview_alignment().is_some() {
        admit(&mut app, &recv);
    }
    let frame = app.preview_frame.as_ref().unwrap();
    let anchor = app.projection.as_ref().unwrap().scroll_anchor();
    let expected = frame
        .end()
        .clamp(frame.y_for_scroll_anchor(anchor).unwrap());
    assert!(
        (frame.scroll_y() - expected).abs() < 1.0,
        "{} {expected}",
        frame.scroll_y()
    );
    assert!((old - expected).abs() > 100.0, "{old} {expected}");
}

#[test]
fn caret_navigation_invalidates_a_saved_round_trip_offset() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Preview);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    app.scroll_pane_to_fraction(ScrollPane::Preview, 0.74);
    admit(&mut app, &recv);
    let saved = app.preview_scroll_y;
    switch(&mut app, ViewMode::Source);
    press_key(&mut app, ModifiersState::CONTROL, KeyCode::Home, None);
    assert_eq!(app.projection.as_ref().unwrap().scroll().line, 0);
    switch(&mut app, ViewMode::Preview);
    let completion = receive(&recv);
    assert!(completion.viewport.alignment.is_some());
    app.handle_preview_completion(completion);
    assert_ne!(app.preview_scroll_y, saved);
}

#[test]
fn undo_paste_and_replace_all_follow_their_edit_caret() {
    for operation in ["undo", "paste", "replace all"] {
        let (mut app, clock, recv) = fixture(&note(), ViewMode::Split);
        app.request_preview_relayout();
        admit(&mut app, &recv);
        let generation = app.app.snapshot().generation;
        let byte = app.app.snapshot().text.find("Paragraph 85").unwrap();
        match operation {
            "undo" => {
                edit(&mut app, byte);
                app.dispatch(AppIntent::Undo);
            }
            "paste" => {
                app.dispatch(AppIntent::CopySelection {
                    expected_generation: generation,
                    selection: Selection::new(0, 9),
                });
                app.dispatch(AppIntent::PasteClipboard {
                    expected_generation: generation,
                    selection: Selection::caret(byte + 9),
                    timestamp_ms: 0,
                });
            }
            "replace all" => {
                app.app.editor.selection = Selection::new(byte, byte + "Paragraph 85".len());
                press_key(&mut app, ModifiersState::CONTROL, KeyCode::KeyH, None);
                app.app.search.replacement = "Replacement".into();
                press_key(
                    &mut app,
                    ModifiersState::CONTROL | ModifiersState::SHIFT,
                    KeyCode::Enter,
                    None,
                );
                assert!(app.notice_text().is_some_and(|text| text.contains('1')));
            }
            _ => unreachable!(),
        }
        assert_ne!(app.app.snapshot().generation, generation, "{operation}");
        let caret = app.app.editor.selection.active.byte;
        assert!(caret >= byte, "{operation}: {caret} < {byte}");
        settle(&mut app, &clock, 1_000);
        let completion = receive(&recv);
        assert_eq!(
            completion.viewport.alignment.unwrap().target,
            PreviewScrollTarget::Reveal { source_byte: caret },
            "{operation}"
        );
        let frame = completion.result.as_ref().unwrap();
        assert!(frame.scroll_y() > 500.0, "{operation}");
        let expected_text = match operation {
            "undo" => "Paragraph 85",
            "paste" => "ParagraphParagraph 85",
            _ => "Replacement",
        };
        let display_byte = frame.text().find(expected_text).unwrap();
        let row = frame
            .index()
            .boxes()
            .iter()
            .find(|item| item.selection_range.contains(&display_byte))
            .unwrap();
        let pane = app.view_geometry().unwrap().preview.unwrap();
        let visible_height = if operation == "replace all" {
            app.notice_bar_layout().unwrap().bar.y - pane.y as f32
        } else {
            pane.height as f32
        };
        assert!(
            frame.scroll_y() <= row.rect.y,
            "{operation}: revealed row starts above the pane"
        );
        assert!(
            row.rect.bottom() <= frame.scroll_y() + visible_height,
            "{operation}: revealed row extends below the visible pane"
        );
        app.handle_preview_completion(completion);
        assert!(app.app.preview_alignment().is_none());
    }
}

/// A frame that shows can be scrolled by hand while a newer one is on its way: the place the view
/// was entered with gives way, and the late frame does not bring it back.
#[test]
fn a_preview_scrolled_by_hand_voids_a_pending_top() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Split);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    app.app
        .align_preview(PreviewScrollTarget::Top(ScrollAnchor::point(900)));
    app.request_preview_relayout();
    let late = receive(&recv);
    assert!(late.viewport.alignment.is_some());
    let pane = app.view_geometry().unwrap().preview.unwrap();
    app.cursor_position = (f64::from(pane.x) + 5.0, f64::from(pane.y) + 5.0).into();
    app.handle_scroll(MouseScrollDelta::LineDelta(0.0, -1.0));
    let scrolled = app.preview_scroll_y;
    assert!(scrolled > 0.0);
    assert!(app.app.preview_alignment().is_none());
    app.handle_preview_completion(late);
    assert_eq!(app.preview_scroll_y, scrolled);
}

/// A horizontal scroll of a block is a scroll of Preview: it voids the pending place and what was
/// remembered for the way back.
#[test]
fn a_horizontal_scroll_voids_what_was_pending_and_remembered() {
    let text = format!("{}\n```\n{}\n```\n", note(), "wide ".repeat(200));
    let (mut app, _, recv) = fixture(&text, ViewMode::Split);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    app.scroll_pane_to_fraction(ScrollPane::Preview, 1.0);
    while app.preview_frame.as_ref().unwrap().scroll_y() != app.preview_scroll_y {
        admit(&mut app, &recv);
    }
    app.update_reading_layout();
    app.reading_positions.previous = Some(ViewMode::Preview);
    app.app
        .align_preview(PreviewScrollTarget::Top(ScrollAnchor::point(900)));
    let pane = app.view_geometry().unwrap().preview.unwrap();
    let mut scrolled = false;
    for y in (5..pane.height).step_by(8) {
        app.cursor_position = (f64::from(pane.x) + 40.0, f64::from(pane.y) + f64::from(y)).into();
        app.handle_scroll(MouseScrollDelta::LineDelta(-2.0, 0.0));
        if app.preview_horizontal.offsets != Default::default() {
            scrolled = true;
            break;
        }
    }
    assert!(scrolled, "no block took the horizontal scroll");
    assert!(app.app.preview_alignment().is_none());
    assert!(app.reading_positions.previous.is_none());
}

/// Typing before the first frame arrives asks for one build, not one a key.
#[test]
fn typing_before_the_first_frame_keeps_one_build_on_its_way() {
    let (mut app, clock, recv) = fixture(&note(), ViewMode::Source);
    switch(&mut app, ViewMode::Split);
    for at in 0..8 {
        settle(&mut app, &clock, 100 * at);
        edit(&mut app, 0);
    }
    assert_eq!(submitted(&app), 1);
    let first = receive(&recv);
    app.handle_preview_completion(first);
    assert_eq!(
        submitted(&app),
        2,
        "the newest text follows the stale frame"
    );
    admit(&mut app, &recv);
    assert!(app.preview_frame.is_some());
}

/// The edited row inside the pane but under the notice bar is not in view: Preview scrolls it out
/// from under the bar.
#[test]
fn a_row_under_the_notice_bar_is_brought_above_it() {
    let rows: String = (100..200).map(|i| format!("row {i}\n")).collect();
    for noticed in [false, true] {
        let (mut app, clock, recv) = fixture(&format!("```\n{rows}```\n"), ViewMode::Split);
        app.request_preview_relayout();
        admit(&mut app, &recv);
        let height = app.view_geometry().unwrap().preview.unwrap().height as f32;
        let frame = app.preview_frame.as_ref().unwrap();
        let bottom = |row: &str| {
            let at = frame.text().find(row).unwrap();
            let boxes = frame.index().boxes().iter();
            boxes
                .filter(|item| item.selection_range.contains(&at))
                .map(|item| item.rect.bottom())
                .fold(0.0, f32::max)
        };
        // The last row the pane holds whole, with the leading below it, ends under the bar.
        let row = rows
            .lines()
            .take_while(|row| bottom(row) <= height - 8.0)
            .last()
            .unwrap();
        assert!(bottom(row) > height - 34.0);
        let byte = app.app.snapshot().text.find(row).unwrap() + 2;
        edit(&mut app, byte);
        if noticed {
            app.app.notify(stickymd_app::flow::notice::Notice::Saved);
            assert!(app.notice_bar_layout().is_some());
        }
        settle(&mut app, &clock, 1_000);
        let row = row.to_owned();
        let completion = receive(&recv);
        let frame = completion.result.as_ref().unwrap();
        assert_eq!(frame.scroll_y() > 0.0, noticed);
        if noticed {
            // Just above the bar, with the leading below the row.
            let at = frame.text().find(&row[..2]).unwrap();
            assert!(at < frame.text().len());
            let edited = format!("{}x{}", &row[..2], &row[2..]);
            let at = frame.text().find(&edited).unwrap();
            let boxes = frame.index().boxes().iter();
            let end = boxes
                .filter(|item| item.selection_range.contains(&at))
                .map(|item| item.rect.bottom())
                .fold(0.0, f32::max);
            let bar = frame.scroll_y() + height - 34.0;
            assert!(end <= bar && end > bar - 30.0, "{end} above {bar}");
        }
    }
}

/// The place remembered for the other view survives the window losing and regaining the focus.
#[test]
fn a_focus_change_keeps_the_remembered_position() {
    let (mut app, _, recv) = fixture(&note(), ViewMode::Preview);
    app.request_preview_relayout();
    admit(&mut app, &recv);
    app.scroll_pane_to_fraction(ScrollPane::Preview, 0.74);
    admit(&mut app, &recv);
    let saved = app.preview_scroll_y;
    switch(&mut app, ViewMode::Source);
    app.apply_focus_change(false);
    app.handle_ime(winit::event::Ime::Disabled);
    app.apply_focus_change(true);
    app.handle_ime(winit::event::Ime::Enabled);
    switch(&mut app, ViewMode::Preview);
    assert_eq!(app.preview_scroll_y, saved);
}

/// Outside changes keep Source inside the note: a reload that shortens it, and a window that grows.
#[test]
fn a_shorter_note_or_a_taller_window_shows_no_space_past_the_end() {
    let (mut app, _, _recv) = fixture(&note(), ViewMode::Source);
    app.scroll_pane_to_fraction(ScrollPane::Source, 1.0);
    let end = app.projection.as_ref().unwrap().scroll().line;
    app.app.editor.selection = Selection::caret(app.app.snapshot().text.len());
    let requested_base = app.app.coordinator().view().base_disk_hash;
    let shorter: String = (0..40).map(|i| format!("Paragraph {i}\n\n")).collect();
    app.handle_io_completion(IoCompletion::Note(NoteReceipt::External {
        requested_base,
        result: Ok(ExternalFileState::Present(external(&shorter))),
    }));
    assert_eq!(app.app.snapshot().text.as_ref(), shorter);
    let at_end = |app: &mut HeadlessApp| {
        let source = app.projection.as_mut().unwrap();
        let shown = source.scroll();
        source.scroll_to_fraction(1.0);
        assert!(source.scroll_metrics().fraction > 0.99);
        assert_eq!(source.scroll(), shown);
        shown.line
    };
    let reloaded = at_end(&mut app);
    assert!(reloaded < end);
    app.headless_view = Some(((900, 900).into(), 1.0));
    app.configure_viewports();
    assert!(at_end(&mut app) < reloaded);
}
