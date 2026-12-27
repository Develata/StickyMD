//! The end of the system's session: one save, and the answer the host waits for.
//!
//! plan_ref: docs/plan/09_windows_shell.md#session-end

use std::fs;

use super::headless_tests::{HeadlessApp, offer_recovery, receipt_fixture, saves, type_letter};
use super::storage_conformance::{enter_conflict, next};
use crate::host::HostSignal;
use crate::testing::HostCall;

fn answered(app: &mut HeadlessApp) -> bool {
    app.host
        .take_calls()
        .contains(&HostCall::SessionEndAnswered)
}

#[test]
fn the_end_of_the_session_saves_the_last_letters_and_then_answers() {
    let (mut app, receipts) = receipt_fixture("start");
    type_letter(&mut app);
    assert_eq!(saves(&app), 0, "the autosave has not come yet");
    app.handle_host_signal(HostSignal::SessionEnding);
    assert_eq!(saves(&app), 1);
    assert!(!answered(&mut app), "the save is still running");
    let saved = next(&receipts);
    assert_eq!(
        fs::read_to_string(&app.paths.note_file).unwrap(),
        app.app.coordinator.view().text
    );
    app.handle_io_completion(saved);
    assert!(answered(&mut app));
    // One answer per end: a later receipt has nobody waiting for it.
    type_letter(&mut app);
    app.handle_host_signal(HostSignal::SessionEnding);
    app.handle_io_completion(next(&receipts));
    assert!(answered(&mut app));
    app.handle_host_signal(HostSignal::NoteDirectoryChanged);
    assert!(!answered(&mut app));
}

#[test]
fn a_save_already_running_hands_over_to_the_newest_text_before_the_answer() {
    let (mut app, receipts) = receipt_fixture("start");
    type_letter(&mut app);
    app.handle_host_signal(HostSignal::SessionEnding);
    let older = next(&receipts);
    type_letter(&mut app);
    app.handle_host_signal(HostSignal::SessionEnding);
    app.handle_io_completion(older);
    assert!(!answered(&mut app), "the newest letter is not on disk yet");
    let newest = next(&receipts);
    app.handle_io_completion(newest);
    assert!(answered(&mut app));
    assert_eq!(
        fs::read_to_string(&app.paths.note_file).unwrap(),
        app.app.coordinator.view().text
    );
}

/// Nothing to write, or nothing that may be written: the end of the session is not held up, and a
/// version of the file nobody has chosen over is left alone.
#[test]
fn a_note_with_nothing_to_save_or_an_open_choice_answers_at_once() {
    let (mut app, _receipts) = receipt_fixture("start");
    app.handle_host_signal(HostSignal::SessionEnding);
    assert!(answered(&mut app));
    assert_eq!(saves(&app), 0);

    let (mut app, _receipts) = receipt_fixture("start");
    type_letter(&mut app);
    enter_conflict(&mut app);
    app.handle_host_signal(HostSignal::SessionEnding);
    assert!(answered(&mut app));
    assert_eq!(saves(&app), 0);

    let (mut app, _receipts) = receipt_fixture("start");
    type_letter(&mut app);
    offer_recovery(&mut app, Some("start"), None);
    app.handle_host_signal(HostSignal::SessionEnding);
    assert!(answered(&mut app));
    assert_eq!(saves(&app), 0);
}

#[test]
fn a_save_that_fails_answers_too() {
    let (mut app, receipts) = receipt_fixture("start");
    type_letter(&mut app);
    // A directory in the note's place refuses the write.
    fs::create_dir(&app.paths.note_file).unwrap();
    app.handle_host_signal(HostSignal::SessionEnding);
    app.handle_io_completion(next(&receipts));
    assert!(answered(&mut app));
    assert!(app.app.coordinator.view().dirty);
}

/// The dialog keeps the event loop's thread, so what was just typed is handed over before it opens.
#[test]
fn an_export_saves_the_note_before_its_dialog_opens() {
    let (mut app, _receipts) = receipt_fixture("start");
    type_letter(&mut app);
    app.request_export();
    assert_eq!(saves(&app), 1);
    assert!(app.host.take_calls().contains(&HostCall::ChooseExport));

    let (mut app, _receipts) = receipt_fixture("start");
    app.request_export();
    assert_eq!(saves(&app), 0);
}
