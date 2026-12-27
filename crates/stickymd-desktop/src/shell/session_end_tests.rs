//! The end of the system's session: one save, and the answer the host waits for.
//!
//! plan_ref: docs/plan/09_windows_shell.md#session-end

use std::fs;

use super::headless_tests::{HeadlessApp, offer_recovery, receipt_fixture, saves, type_letter};
use super::storage_conformance::{enter_conflict, next};
use crate::host::HostSignal;
use crate::testing::HostCall;

/// The requests answered since the last look.
fn answers(app: &mut HeadlessApp) -> Vec<u64> {
    let calls = app.host.take_calls();
    calls
        .into_iter()
        .filter_map(|call| match call {
            HostCall::SessionEndAnswered(request) => Some(request),
            _ => None,
        })
        .collect()
}

fn on_disk(app: &HeadlessApp) -> bool {
    fs::read_to_string(&app.paths.note_file).unwrap() == app.app.coordinator.view().text
}

#[test]
fn the_end_of_the_session_saves_the_last_letters_and_then_answers() {
    let (mut app, receipts) = receipt_fixture("start");
    type_letter(&mut app);
    assert_eq!(saves(&app), 0, "the autosave has not come yet");
    app.handle_host_signal(HostSignal::SessionEnding(1));
    assert_eq!(saves(&app), 1);
    assert!(answers(&mut app).is_empty(), "the save is still running");
    let saved = next(&receipts);
    assert!(on_disk(&app));
    app.handle_io_completion(saved);
    assert_eq!(answers(&mut app), [1]);
    // One answer per request: a later save has nobody waiting for it.
    type_letter(&mut app);
    app.apply_focus_change(false);
    app.handle_io_completion(next(&receipts));
    assert!(answers(&mut app).is_empty());
}

#[test]
fn a_save_already_running_hands_over_to_the_newest_text_before_the_answer() {
    let (mut app, receipts) = receipt_fixture("start");
    type_letter(&mut app);
    app.apply_focus_change(false);
    let older = next(&receipts);
    type_letter(&mut app);
    app.handle_host_signal(HostSignal::SessionEnding(1));
    app.handle_io_completion(older);
    assert!(
        answers(&mut app).is_empty(),
        "the newest letter is not on disk yet"
    );
    let newest = next(&receipts);
    assert!(on_disk(&app));
    app.handle_io_completion(newest);
    assert_eq!(answers(&mut app), [1]);
}

/// A failed save ends the wait and is not followed by another, whether it held the newest text or an
/// older one: what the failure left on the disk stays as it is.
#[test]
fn a_failed_save_lets_the_host_go_without_another_write() {
    for older_succeeds in [false, true] {
        let (mut app, receipts) = receipt_fixture("start");
        type_letter(&mut app);
        if !older_succeeds {
            // A directory in the note's place refuses the write.
            fs::create_dir(&app.paths.note_file).unwrap();
        }
        app.apply_focus_change(false);
        let older = next(&receipts);
        type_letter(&mut app);
        app.handle_host_signal(HostSignal::SessionEnding(1));
        if older_succeeds {
            fs::remove_file(&app.paths.note_file).unwrap();
            fs::create_dir(&app.paths.note_file).unwrap();
            app.handle_io_completion(older);
            assert!(answers(&mut app).is_empty());
            app.handle_io_completion(next(&receipts));
        } else {
            app.handle_io_completion(older);
        }
        assert_eq!(answers(&mut app), [1]);
        assert!(!app.app.persistence().note_save_in_flight());
        assert!(app.app.coordinator.view().dirty);
    }
}

/// The host stopped waiting for the first request; what ends it later answers the second one.
#[test]
fn a_second_request_takes_the_place_of_an_unanswered_one() {
    let (mut app, receipts) = receipt_fixture("start");
    type_letter(&mut app);
    app.handle_host_signal(HostSignal::SessionEnding(1));
    let first = next(&receipts);
    type_letter(&mut app);
    app.handle_host_signal(HostSignal::SessionEnding(2));
    app.handle_io_completion(first);
    assert!(answers(&mut app).is_empty());
    app.handle_io_completion(next(&receipts));
    assert_eq!(answers(&mut app), [2]);
    assert!(on_disk(&app));
}

/// Nothing to write, or nothing that may be written: the end of the session is not held up, and a
/// version of the file nobody has chosen over is left alone.
#[test]
fn a_note_with_nothing_to_save_or_an_open_choice_answers_at_once() {
    let (mut app, _receipts) = receipt_fixture("start");
    app.handle_host_signal(HostSignal::SessionEnding(1));
    assert_eq!(answers(&mut app), [1]);
    assert_eq!(saves(&app), 0);

    let (mut app, _receipts) = receipt_fixture("start");
    type_letter(&mut app);
    enter_conflict(&mut app);
    app.handle_host_signal(HostSignal::SessionEnding(1));
    assert_eq!(answers(&mut app), [1]);
    assert_eq!(saves(&app), 0);

    let (mut app, _receipts) = receipt_fixture("start");
    type_letter(&mut app);
    offer_recovery(&mut app, Some("start"), None);
    app.handle_host_signal(HostSignal::SessionEnding(1));
    assert_eq!(answers(&mut app), [1]);
    assert_eq!(saves(&app), 0);
}

/// The dialog keeps the event loop's thread, so what was just typed is handed to the worker first.
#[test]
fn an_export_hands_unsaved_text_to_the_worker() {
    let (mut app, receipts) = receipt_fixture("start");
    type_letter(&mut app);
    app.request_export();
    assert_eq!(saves(&app), 1);
    // On disk without the event loop's help: the receipt has not been taken in.
    let _saved = next(&receipts);
    assert!(on_disk(&app));

    let (mut app, _receipts) = receipt_fixture("start");
    app.request_export();
    assert_eq!(saves(&app), 0);
}
