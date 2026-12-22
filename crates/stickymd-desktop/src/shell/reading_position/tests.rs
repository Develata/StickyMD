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
        let (mut app, _, recv) = fixture(&note(), ViewMode::Source);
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
        if change == "zoom" {
            assert!(expected > before * 1.5, "{expected} after {before}");
        }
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
        let preview = app.preview_scroll_y;
        switch(&mut app, ViewMode::Split);
        admit(&mut app, &recv);
        assert_eq!(app.preview_scroll_y, preview);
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
    for cancel in ["scroll", "edit", "view switch"] {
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
            "scroll" => app.scroll_pane_by(ScrollPane::Preview, 48.0),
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
