//! Every button that changes the note, pressed while the note is frozen: the pointer passes the
//! same gate as the keyboard and the IME. Presses go through the real handlers.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor
//! plan_ref: docs/plan/09_windows_shell.md#dock-auto-hide

use stickymd_app::config::ViewMode;
use stickymd_app::execution::IoCompletion;
use stickymd_app::flow::window::state::{LifecycleState, QuitStage, WindowIntent};
use stickymd_app::ports::AssetReconcileReport;
use stickymd_core::{Generation, Selection};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton};

use super::headless_tests::{HeadlessApp, offer_recovery, type_letter};
use super::keyboard_owner_tests::{in_view, note};
use super::phase15_receipt_tests::saved;
use crate::controls::ControlId;
use crate::search::SearchHit;
use stickymd_app::ports::PersistMode;

const TEXT: &str = "\\(x\\) b b";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Replace,
    ReplaceAll,
    ConvertMath,
}

const BUTTONS: [Button; 3] = [Button::Replace, Button::ReplaceAll, Button::ConvertMath];

/// Search open on the second word with a replacement, its first match selected.
fn ready_to_replace() -> HeadlessApp {
    let mut app = in_view(TEXT, ViewMode::Source);
    app.app.editor.selection = Selection::new(6, 7);
    app.open_search(true);
    app.app.search.replacement = "c".into();
    assert_eq!(app.app.search.query, "b");
    assert_eq!(app.app.editor.selection, Selection::new(6, 7));
    app
}

fn press(app: &mut HeadlessApp, button: Button) {
    let wanted = match button {
        Button::Replace => SearchHit::Replace,
        Button::ReplaceAll => SearchHit::ReplaceAll,
        Button::ConvertMath => {
            // Without a selection it converts the whole note.
            app.app.editor.selection = Selection::caret(0);
            let rect = app
                .control_layout
                .as_ref()
                .unwrap()
                .rect(ControlId::ConvertMath);
            return press_at(app, rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        }
    };
    let layout = app.search_layout().unwrap();
    let pane = app.view_geometry().unwrap().source.unwrap();
    let at = (0..pane.height.min(200))
        .step_by(4)
        .flat_map(|y| (0..pane.width).step_by(4).map(move |x| (x, y)))
        .map(|(x, y)| (f64::from(pane.x + x), f64::from(pane.y + y)))
        .find(|(x, y)| layout.hit(PhysicalPosition::new(*x, *y), true) == Some(wanted))
        .expect("the button is drawn");
    press_at(app, at.0, at.1);
}

fn press_at(app: &mut HeadlessApp, x: f64, y: f64) {
    app.cursor_position = PhysicalPosition::new(x, y);
    app.handle_mouse_button(ElementState::Pressed, MouseButton::Left);
    app.handle_mouse_button(ElementState::Released, MouseButton::Left);
}

fn quit(app: &mut HeadlessApp) {
    let guards = app.window_guards();
    app.dispatch_window_intent(WindowIntent::TrayQuitRequested { guards });
}

fn stage(app: &HeadlessApp) -> Option<QuitStage> {
    match app.app.window_flow.as_ref().unwrap().state().lifecycle() {
        LifecycleState::Quitting(stage) => Some(stage),
        LifecycleState::Running => None,
    }
}

/// The buttons edit only with every gate open, as a key does; Preview focus is not one of them
/// (`rules::mutation_allowed`).
#[test]
fn a_button_edits_the_note_only_with_every_gate_open() {
    let mut wrong = Vec::new();
    for button in BUTTONS {
        for mask in 0_u8..16 {
            let on = |bit: u8| mask & (1 << bit) != 0;
            let (quitting, recovery, reconcile, input_off) = (on(0), on(1), on(2), on(3));
            let mut app = ready_to_replace();
            // A quit comes first: a waiting recovery choice would block it.
            if quitting {
                quit(&mut app);
                assert!(stage(&app).is_some());
            }
            if recovery {
                offer_recovery(&mut app, Some("start"), None);
            }
            app.app.assets.reconcile_pending = reconcile;
            app.shell_input_enabled = !input_off;
            press(&mut app, button);
            if (note(&app) != TEXT) != (mask == 0) {
                wrong.push(format!(
                    "{button:?} quitting={quitting} recovery={recovery} reconcile={reconcile} \
                     input_off={input_off}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A press during any stage of a quit changes nothing, so the note the process exits with is the
/// one it saved.
#[test]
fn a_press_during_a_quit_leaves_the_saved_note_as_it_was() {
    for button in BUTTONS {
        for pressed_in in [
            QuitStage::AwaitingNoteSave,
            QuitStage::AwaitingAssetGc,
            QuitStage::AwaitingConfig,
        ] {
            let mut app = ready_to_replace();
            app.app.config_persistence_allowed = true;
            app.app.config.update(|config| config.opacity = 50).unwrap();
            // Unsaved, so the quit starts with the note's save.
            app.app.editor.selection = Selection::caret(TEXT.len());
            app.app.search.yield_keyboard();
            type_letter(&mut app);
            app.app.editor.selection = Selection::new(6, 7);
            let kept = note(&app).to_owned();
            quit(&mut app);

            let press_in = |app: &mut HeadlessApp, now: QuitStage| {
                assert_eq!(stage(app), Some(now));
                if now == pressed_in {
                    press(app, button);
                    assert_eq!(note(app), kept, "{button:?} in {now:?}");
                }
            };
            press_in(&mut app, QuitStage::AwaitingNoteSave);
            let receipt = saved(&app, PersistMode::Guarded { expected: None });
            app.handle_io_completion(receipt);

            press_in(&mut app, QuitStage::AwaitingAssetGc);
            let request_id = app.app.assets.quit_sync_request_id.unwrap();
            app.handle_io_completion(IoCompletion::AssetSync {
                request_id,
                generation: Generation::initial(),
                result: Ok(AssetReconcileReport::default()),
            });

            press_in(&mut app, QuitStage::AwaitingConfig);
            let revision = app.app.config.revision();
            app.handle_io_completion(IoCompletion::Config {
                revision,
                result: Ok(()),
            });
            assert!(app.exit_pending);
            assert!(!app.app.coordinator().view().dirty, "{button:?}");
        }
    }
}
