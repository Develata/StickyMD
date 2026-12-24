//! The decisions the shell handed to the session (Phase 15 C6), without a shell: what each one
//! changes and what it asks of the shell, in order. The shell's side runs in its own tests.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-15-shared-core-migration

use crate::config::{
    ContentZoomPercent, DockEdge as ConfigDockEdge, RuntimeConfig, ThemeMode, ViewMode,
};
use crate::flow::window::geometry::{
    MonitorGeometry, MonitorIdentity, PhysicalRect, WindowPlacement,
};
use crate::flow::window::reducer::WindowShellCoordinator;
use crate::flow::window::state::{
    DockEdge, StableVisibility, VisibilityState, WindowGuardSnapshot, WindowIntent,
};
use crate::flow::{ClipboardError, ClipboardPort, RecoveryCoordinator};
use crate::instruction::{AppIntent, LineShift, LiteralSearchOptions, WindowPreferenceIntent};
use crate::interaction::ImeSignal;
use crate::interaction::rules::{SEARCH_COMPOSING, SearchViewChange};
use crate::ports::{FailureKind, FrameFact};
use stickymd_core::{EditKind, LineEnding, LoadedDocument, RecoveryCandidate, Selection};

use super::tests::{run, session, session_with};
use super::{AppSession, PreparedViewChange, SearchOpenStep, ViewFacts, ZoomInput};

/// Search open on the first "a" of "a b a".
fn searching() -> AppSession {
    let mut session = session("a b a");
    let view = session.coordinator.view();
    session
        .search
        .open(false, Some("a"), view.text, view.generation);
    session
}

/// A note whose IME is composing.
fn composing() -> AppSession {
    let mut session = session("text");
    let generation = session.coordinator.view().generation;
    session.editor.handle_ime(ImeSignal::Enabled, generation, 0);
    session.editor.handle_ime(
        ImeSignal::Preedit {
            text: "ni".into(),
            cursor: Some(2..2),
        },
        generation,
        1,
    );
    session
}

fn begin(session: &mut AppSession, mode: ViewMode) -> (Option<PreparedViewChange>, Vec<String>) {
    let mut decided = None;
    let seen = run(session, |session, out| {
        decided = session.begin_view_change(mode, out);
    });
    (decided, seen)
}

/// What a begun view change does to Search, or `None` when it was not allowed.
/// The text the notice bar shows now.
fn notice_text(session: &AppSession) -> Option<String> {
    session.notice_view().map(|view| view.text.into_owned())
}

fn decided(prepared: &Option<PreparedViewChange>) -> Option<SearchViewChange> {
    prepared.as_ref().map(PreparedViewChange::search)
}

fn commit(session: &mut AppSession, prepared: Option<PreparedViewChange>) -> Vec<String> {
    let prepared = prepared.expect("an allowed view change");
    run(session, |session, out| {
        session.commit_view_change(prepared, out);
    })
}

#[test]
fn the_view_shown_does_not_change_again() {
    let mut session = session("text");
    let (prepared, seen) = begin(&mut session, ViewMode::Source);
    assert_eq!((decided(&prepared), seen), (None, Vec::new()));
}

#[test]
fn a_composing_search_keeps_the_view_that_has_its_pane() {
    let mut session = searching();
    session.search.set_preedit("zh".into(), Some((0, 2)));
    let (prepared, seen) = begin(&mut session, ViewMode::Preview);
    assert_eq!(
        (decided(&prepared), seen),
        (None, vec!["RedrawNeeded".to_owned()])
    );
    assert_eq!(notice_text(&session).as_deref(), Some(SEARCH_COMPOSING));
    assert_eq!(session.config.current().view_mode, ViewMode::Source);
    assert!(session.search.open);
}

/// Preview parks the open Search and Source puts it back, its match selected again; the shell
/// lays the view out before the Preview is asked for and before Search moves.
#[test]
fn a_view_without_a_source_pane_parks_search_and_the_way_back_resumes_it() {
    let mut session = searching();
    let (prepared, _) = begin(&mut session, ViewMode::Preview);
    assert_eq!(decided(&prepared), Some(SearchViewChange::Park));
    let seen = commit(&mut session, prepared);
    assert_eq!(
        seen,
        [
            "ViewModeChanged(Preview)",
            "SubmitPreview",
            "ImeAreaChanged",
            "RedrawNeeded",
            "KeyboardOwnerChanged",
            "RedrawNeeded",
        ]
    );
    assert_eq!(session.config.current().view_mode, ViewMode::Preview);
    assert!(!session.search.open);
    assert!(session.parked_search.is_some());

    session.editor.selection = Selection::caret(0);
    let (prepared, _) = begin(&mut session, ViewMode::Source);
    assert_eq!(decided(&prepared), Some(SearchViewChange::Resume));
    let seen = commit(&mut session, prepared);
    assert_eq!(
        seen,
        [
            "ViewModeChanged(Source)",
            "SelectionChanged",
            "ImeAreaChanged",
            "RedrawNeeded",
            "KeyboardOwnerChanged",
            "RedrawNeeded",
        ]
    );
    assert!(session.search.open);
    assert!(session.parked_search.is_none());
    assert_eq!(session.editor.selection, Selection::new(0, 1));
}

/// A view change ends the note's composition; a closed Search stays as it is.
#[test]
fn a_view_change_ends_the_composition_and_keeps_a_closed_search() {
    let mut session = composing();
    assert!(session.editor.is_composing());
    let (prepared, _) = begin(&mut session, ViewMode::Split);
    assert_eq!(decided(&prepared), Some(SearchViewChange::Keep));
    let seen = commit(&mut session, prepared);
    assert_eq!(
        seen,
        [
            "DiscardComposition",
            "ViewModeChanged(Split)",
            "SubmitPreview",
            "KeyboardOwnerChanged",
            "RedrawNeeded",
        ]
    );
    assert!(!session.editor.is_composing());
    assert!(!session.search.open);
    assert_eq!(session.config.current().view_mode, ViewMode::Split);
}

fn prefer(session: &mut AppSession, intent: WindowPreferenceIntent) -> Vec<String> {
    run(session, |session, out| {
        session.dispatch_window_preference(intent, out);
    })
}

/// A changed theme, Split sync or committed opacity is written at once; a previewed
/// opacity and a zoom are not, and a value already held asks the shell for nothing.
#[test]
fn a_preference_is_shown_and_written_unless_it_is_previewed_or_a_zoom() {
    let zoom = ContentZoomPercent::new_clamped(150);
    for (intent, shown, written) in [
        (
            WindowPreferenceIntent::SetTheme(ThemeMode::Dark),
            Some("ApplyTheme(Dark)"),
            true,
        ),
        (
            WindowPreferenceIntent::SetSplitScrollSync(false),
            Some("ApplySplitScrollSync(false)"),
            true,
        ),
        (
            WindowPreferenceIntent::CommitOpacity(60),
            Some("ApplyOpacity { opacity: 60, persist: true }"),
            true,
        ),
        (
            WindowPreferenceIntent::PreviewOpacity(10),
            Some("ApplyOpacity { opacity: 40, persist: false }"),
            false,
        ),
        (
            WindowPreferenceIntent::SetContentZoom(zoom),
            Some("ApplyContentZoom(ContentZoomPercent(150))"),
            false,
        ),
        (
            WindowPreferenceIntent::SetTheme(RuntimeConfig::default().theme),
            None,
            false,
        ),
    ] {
        let mut session = session("text");
        session.config_persistence_allowed = true;
        let seen = prefer(&mut session, intent);
        let expected: Vec<String> = shown
            .into_iter()
            .map(str::to_owned)
            .chain(shown.map(|_| "RedrawNeeded".to_owned()))
            .collect();
        assert_eq!(seen, expected, "{intent:?}");
        assert_eq!(session.config.is_saving(), written, "{intent:?}");
        assert_eq!(session.zoom_config_deadline, None, "{intent:?}");
    }
}

fn answer_topmost(
    session: &mut AppSession,
    id: u64,
    outcome: Result<(), FailureKind>,
) -> Vec<String> {
    run(session, |session, out| {
        session.dispatch_window_intent(
            WindowIntent::ActionCompleted {
                id,
                outcome,
                now_ms: 9,
            },
            out,
        );
    })
}

/// The user's topmost reaches the configuration, its write and the shell only after the window
/// confirms it; a failure writes nothing and the same value can be asked for again. Each request
/// is the next action id of this fresh flow.
#[test]
fn a_topmost_is_written_only_after_the_window_confirmed_it() {
    let mut session = session("text");
    session.config_persistence_allowed = true;
    let seen = prefer(&mut session, WindowPreferenceIntent::SetAlwaysOnTop(true));
    assert_eq!(
        seen,
        ["ApplyTopmost(TopmostRequest { id: 1, desired_effective: true, source: User })"]
    );
    assert!(!session.config.current().always_on_top);
    assert!(!session.config.is_saving());

    let seen = answer_topmost(&mut session, 1, Err(FailureKind::Failed));
    assert_eq!(
        seen,
        [
            "TopmostRejected { source: User, kind: Failed }",
            "ApplyTopmost(TopmostRequest { id: 2, desired_effective: false, source: Reconcile })",
        ]
    );
    assert!(!session.config.current().always_on_top);
    assert!(!session.config.is_saving());

    prefer(&mut session, WindowPreferenceIntent::SetAlwaysOnTop(true));
    let seen = answer_topmost(&mut session, 3, Ok(()));
    assert_eq!(seen, ["ApplyAlwaysOnTop(true)", "RedrawNeeded"]);
    assert!(session.config.current().always_on_top);
    assert!(session.config.is_saving());
}

/// Before the window flow starts there is no window to ask: the configured value is the one the
/// startup applies.
#[test]
fn a_topmost_before_the_window_flow_goes_straight_to_the_configuration() {
    let mut session = session("text");
    session.window_flow = None;
    let seen = prefer(&mut session, WindowPreferenceIntent::SetAlwaysOnTop(true));
    assert_eq!(seen, ["ApplyAlwaysOnTop(true)", "RedrawNeeded"]);
    assert!(session.config.current().always_on_top);
}

/// The sensor's temporary value never reaches the configuration, whatever its receipts say.
#[test]
fn a_sensor_receipt_writes_no_configuration() {
    let mut session = session("text");
    session.config_persistence_allowed = true;
    session.window_flow = Some(WindowShellCoordinator::new(
        WindowPlacement::new(900.0, 600.0, None, 0.0, 0.5, 0.5),
        StableVisibility::DockedExpanded(DockEdge::Left),
        display("primary", true),
        true,
    ));
    let seen = run(&mut session, |session, out| {
        session.dispatch_window_intent(WindowIntent::ManualCollapse { now_ms: 10 }, out);
    });
    let request = seen
        .iter()
        .find(|effect| effect.starts_with("ApplyTopmost"))
        .expect("the collapse asks for the sensor's topmost");
    assert!(request.contains("source: Sensor"), "{request}");
    answer_topmost(&mut session, 1, Ok(()));
    assert!(!session.config.current().always_on_top);
    assert!(!session.config.is_saving());
}

/// A drag's end reaches the configuration only with the frame the window was observed at, and a
/// placement that never gets there writes nothing.
#[test]
fn a_drag_is_written_only_after_its_frame_was_observed() {
    let drag = |session: &mut AppSession| {
        run(session, |session, out| {
            session.dispatch_window_intent(
                WindowIntent::DragEnded {
                    frame: PhysicalRect::new(10, 100, 780, 900),
                    monitor: display("primary", true),
                    now_ms: 10,
                },
                out,
            );
        })
    };
    let request = |seen: &[String]| {
        seen.iter()
            .find(|effect| effect.starts_with("ApplyFrame"))
            .expect("the drag places the window")
            .clone()
    };
    let observe = |session: &mut AppSession, observed, now_ms| {
        let id = session
            .window_flow
            .as_ref()
            .unwrap()
            .state()
            .pending_placement_id()
            .expect("a placement waits");
        run(session, |session, out| {
            session.dispatch_window_intent(
                WindowIntent::PlacementObserved {
                    id,
                    observed,
                    now_ms,
                },
                out,
            );
        })
    };

    let mut session = session("text");
    let seen = drag(&mut session);
    assert_eq!(
        session.config.current().window.dock_edge,
        ConfigDockEdge::None,
        "{seen:?}"
    );
    let target = session.window_flow.as_ref().unwrap().state().frame();
    assert!(request(&seen).contains("last: true"), "{seen:?}");
    let seen = observe(&mut session, Ok(FrameFact::exact(target)), 11);
    assert!(seen.is_empty(), "{seen:?}");
    assert_eq!(
        session.config.current().window.dock_edge,
        ConfigDockEdge::Left
    );

    let mut session = self::session("text");
    drag(&mut session);
    let seen = observe(&mut session, Err(FailureKind::Unsupported), 11);
    assert_eq!(seen, ["PlacementFailed(Unsupported)"]);
    assert_eq!(
        session.config.current().window.dock_edge,
        ConfigDockEdge::None
    );
}

/// The zoom's write waits 250 ms from when the shell has shown it.
#[test]
fn a_shown_zoom_is_written_once_it_has_been_still() {
    let mut session = session("text");
    session.defer_zoom_config();
    assert_eq!(session.zoom_config_deadline, Some(1_250));
}

/// A zoom from a key is written at once and leaves no settle deadline behind to write it a second
/// time; a wheel's keeps the deadline its shown zoom took and is not written yet.
#[test]
fn a_zoom_written_now_drops_its_settle_deadline() {
    let zoom = ContentZoomPercent::default().stepped(1);
    for (input, deadline, written) in [
        (ZoomInput::Key, None, true),
        (ZoomInput::Wheel, Some(1_250), false),
    ] {
        let mut session = session("text");
        session.config_persistence_allowed = true;
        prefer(&mut session, WindowPreferenceIntent::SetContentZoom(zoom));
        session.defer_zoom_config();
        session.finish_zoom_input(input);
        assert_eq!(session.zoom_config_deadline, deadline, "{input:?}");
        assert_eq!(session.config.is_saving(), written, "{input:?}");
    }
}

fn display(name: &str, primary: bool) -> MonitorGeometry {
    MonitorGeometry::new(
        MonitorIdentity::new(name),
        PhysicalRect::new(0, 0, 1920, 1080),
        1.0,
        primary,
    )
}

fn opens_on(session: &AppSession, displays: &[MonitorGeometry]) -> Option<String> {
    session
        .startup_display(displays)
        .map(|display| display.identity.as_str().to_owned())
}

#[test]
fn the_window_opens_on_the_configured_display_else_the_primary_else_any() {
    let mut session = session("text");
    let displays = [display("a", false), display("b", true), display("c", false)];
    assert_eq!(opens_on(&session, &displays).as_deref(), Some("b"));
    for (configured, expected) in [("c", "c"), ("gone", "b")] {
        session
            .config
            .update(|config| config.window.monitor_id = configured.into())
            .unwrap();
        assert_eq!(opens_on(&session, &displays).as_deref(), Some(expected));
    }
    let no_primary = [display("a", false), display("c", false)];
    session
        .config
        .update(|config| config.window.monitor_id = String::new())
        .unwrap();
    assert_eq!(opens_on(&session, &no_primary).as_deref(), Some("a"));
    assert_eq!(opens_on(&session, &[]), None);
}

/// The flow starts docked where the configuration says, and the frame the window takes first is
/// the flow's.
#[test]
fn the_window_flow_starts_where_the_configuration_put_the_window() {
    let mut session = session("text");
    session.window_flow = None;
    session
        .config
        .update(|config| config.window.dock_edge = ConfigDockEdge::Right)
        .unwrap();
    let frame = session.start_window_flow(display("b", true), true);
    let state = session.window_flow.as_ref().unwrap().state();
    assert_eq!(state.frame(), frame);
    assert!(matches!(
        state.visibility(),
        VisibilityState::Presented(StableVisibility::DockedExpanded(DockEdge::Right))
    ));
}

/// A start while the configured display is missing opens on another one and still belongs to the
/// configured one; with none configured, the note belongs to the one it opened on.
#[test]
fn a_start_without_the_configured_display_keeps_the_note_its_own() {
    for (configured, belongs_to) in [("own", "own"), ("", "stand-in")] {
        let mut session = session("text");
        session.window_flow = None;
        session
            .config
            .update(|config| config.window.monitor_id = configured.into())
            .unwrap();
        session.start_window_flow(display("stand-in", true), true);
        let standing_on = |session: &AppSession| {
            let state = session.window_flow.as_ref().unwrap().state();
            state.dock().monitor.identity.as_str().to_owned()
        };
        assert_eq!(standing_on(&session), "stand-in");
        run(&mut session, |session, out| {
            session.dispatch_window_intent(
                WindowIntent::DisplayTopologyChanged {
                    monitors: vec![display("stand-in", true), display("own", false)],
                    now_ms: 10,
                },
                out,
            );
        });
        assert_eq!(standing_on(&session), belongs_to);
        assert_eq!(session.config.current().window.monitor_id, configured);
    }
}

fn open(session: &mut AppSession, replace: bool) -> (SearchOpenStep, Vec<String>) {
    let mut step = SearchOpenStep::Done;
    let seen = run(session, |session, out| {
        step = session.open_search(replace, out);
    });
    (step, seen)
}

/// Search opens on the selected text, takes the keyboard and selects its first match.
#[test]
fn search_opens_on_the_selected_text_and_selects_its_match() {
    let mut session = session("a b a");
    session.editor.selection = Selection::new(4, 5);
    assert_eq!(
        open(&mut session, false),
        (
            SearchOpenStep::Done,
            [
                "SourceFocused",
                "PresentationChanged",
                "KeyboardOwnerChanged",
                "ImeAreaChanged",
                "RedrawNeeded",
            ]
            .map(str::to_owned)
            .to_vec()
        )
    );
    assert!(session.search.open);
    assert_eq!(session.search.query, "a");
    assert_eq!(
        session.editor.selection,
        session
            .search
            .active_range()
            .map(|range| Selection::new(range.start, range.end))
            .unwrap()
    );
}

/// On an open Search, Ctrl+F closes it and Ctrl+H shows its replacement row.
#[test]
fn the_shortcut_closes_an_open_search_or_shows_its_replacement_row() {
    let mut session = searching();
    assert_eq!(
        open(&mut session, false),
        (SearchOpenStep::Close, Vec::new())
    );
    assert!(session.search.open);
    assert_eq!(
        open(&mut session, true),
        (
            SearchOpenStep::Done,
            vec!["ImeAreaChanged".to_owned(), "RedrawNeeded".to_owned()]
        )
    );
    assert!(session.search.replace_visible);
}

/// While the note has the keyboard, Ctrl+F and Ctrl+H give it back to the open Search and move
/// nothing; only then does Ctrl+F close it.
#[test]
fn an_open_search_takes_the_keyboard_back_before_it_closes() {
    for replace in [false, true] {
        let mut session = searching();
        session.search.yield_keyboard();
        session.editor.selection = Selection::caret(3);
        let before = (session.search.query.clone(), session.search.active_range());
        let effects = [
            "SourceFocused",
            "KeyboardOwnerChanged",
            "ImeAreaChanged",
            "RedrawNeeded",
        ];
        assert_eq!(
            open(&mut session, replace),
            (SearchOpenStep::Done, effects.map(str::to_owned).to_vec())
        );
        assert!(session.search.has_keyboard());
        assert_eq!(session.search.replace_visible, replace);
        assert_eq!(
            (session.search.query.clone(), session.search.active_range()),
            before
        );
        assert_eq!(session.editor.selection, Selection::caret(3));
        assert_eq!(open(&mut session, false).0, SearchOpenStep::Close);
    }
}

/// A Search parked while the note had the keyboard comes back the same way: the note's selection
/// stays the user's own, and nothing takes the keyboard from the note.
#[test]
fn a_parked_search_comes_back_with_the_keyboard_where_it_was() {
    let mut session = searching();
    session.search.yield_keyboard();
    session.editor.selection = Selection::caret(3);
    for mode in [ViewMode::Preview, ViewMode::Source] {
        let (prepared, _) = begin(&mut session, mode);
        commit(&mut session, prepared);
    }
    assert!(session.search.open);
    assert!(!session.search.has_keyboard());
    assert_eq!(session.editor.selection, Selection::caret(3));
}

/// A composition refuses opening Search: in Search the status line says so, as it does in the note.
#[test]
fn a_composition_refuses_opening_search() {
    let mut session = searching();
    session.search.set_preedit("zh".into(), Some((0, 2)));
    assert_eq!(
        open(&mut session, true),
        (SearchOpenStep::Done, vec!["RedrawNeeded".to_owned()])
    );
    assert_eq!(notice_text(&session).as_deref(), Some(SEARCH_COMPOSING));
    assert!(!session.search.replace_visible);

    let mut session = composing();
    assert_eq!(
        open(&mut session, false),
        (SearchOpenStep::Done, vec!["RedrawNeeded".to_owned()])
    );
    assert_eq!(
        notice_text(&session).as_deref(),
        Some("请先完成当前输入法组合，再打开查找。")
    );
    assert!(!session.search.open);
}

/// From Preview the view changes first. A view that stayed Preview opens nothing; a parked Search
/// that came back keeps its query and only shows its row on Ctrl+H.
#[test]
fn search_from_preview_waits_for_the_source_view() {
    let mut session = searching();
    let (prepared, _) = begin(&mut session, ViewMode::Preview);
    commit(&mut session, prepared);
    assert_eq!(
        open(&mut session, true),
        (SearchOpenStep::SourceViewFirst, Vec::new())
    );
    let seen = run(&mut session, |session, out| {
        session.open_search_in_source_view(true, out);
    });
    assert!(seen.is_empty());
    assert!(!session.search.open);

    let (prepared, _) = begin(&mut session, ViewMode::Source);
    commit(&mut session, prepared);
    let seen = run(&mut session, |session, out| {
        session.open_search_in_source_view(true, out);
    });
    assert_eq!(seen, ["ImeAreaChanged", "RedrawNeeded"]);
    assert!(session.search.replace_visible);
    assert_eq!(session.search.query, "a");
}

/// Search with its replacement row open on "a" in "a b a", replacing with `replacement`; the
/// note shows the active match, the first "a", selected.
fn replacing(replacement: &str) -> AppSession {
    let mut session = session("a b a");
    let view = session.coordinator.view();
    session
        .search
        .open(true, Some("a"), view.text, view.generation);
    session.search.replacement = replacement.into();
    session.editor.selection = Selection::new(0, 1);
    session
}

fn replace_current(session: &mut AppSession) -> Vec<String> {
    run(session, |session, out| session.replace_current_match(out))
}

fn text(session: &AppSession) -> &str {
    session.coordinator.view().text
}

/// Without the replacement row, or while Search composes, neither replace touches the note.
#[test]
fn replacing_is_refused_while_it_is_not_allowed() {
    let mut hidden_row = searching();
    hidden_row.editor.selection = Selection::new(0, 1);
    let mut composing_search = replacing("x");
    composing_search
        .search
        .set_preedit("zh".into(), Some((0, 2)));
    for mut session in [hidden_row, composing_search] {
        assert!(replace_current(&mut session).is_empty());
        let seen = run(&mut session, |session, out| {
            session.replace_all_matches(out)
        });
        assert!(seen.is_empty());
        assert_eq!(text(&session), "a b a");
    }
}

const NOTE: &str = "a \\(b\\) a";

/// Every edit a key or a button can ask for, with the text it makes of `NOTE` when the last
/// "a" was typed and the first one is selected.
fn edits(session: &AppSession) -> [(AppIntent, &'static str); 11] {
    let expected_generation = session.coordinator.view().generation;
    let selection = Selection::new(0, 1);
    let options = LiteralSearchOptions::default();
    let timestamp_ms = 1;
    [
        (
            AppIntent::Edit {
                expected_generation,
                selection,
                inserted: "x".into(),
                kind: EditKind::Typing,
                timestamp_ms,
            },
            "x \\(b\\) a",
        ),
        (
            AppIntent::Delete {
                expected_generation,
                range: 0..1,
                selection: Selection::caret(1),
                kind: EditKind::Backspace,
                timestamp_ms,
            },
            " \\(b\\) a",
        ),
        (AppIntent::Undo, "a \\(b\\) "),
        (AppIntent::Redo, "a \\(b\\) a!"),
        (
            AppIntent::CutSelection {
                expected_generation,
                selection,
                timestamp_ms,
            },
            " \\(b\\) a",
        ),
        (
            AppIntent::PasteClipboard {
                expected_generation,
                selection,
                timestamp_ms,
            },
            "x \\(b\\) a",
        ),
        (
            AppIntent::ConvertLatexMathDelimiters {
                expected_generation,
                selection,
                scope_to_selection: false,
                timestamp_ms,
            },
            "a $b$ a",
        ),
        (
            AppIntent::ReplaceLiteralMatch {
                expected_generation,
                range: 0..1,
                query: "a".into(),
                replacement: "x".into(),
                options,
                timestamp_ms,
            },
            "x \\(b\\) a",
        ),
        (
            AppIntent::ReplaceAllLiteral {
                expected_generation,
                selection,
                query: "a".into(),
                replacement: "x".into(),
                options,
                timestamp_ms,
            },
            "x \\(b\\) x",
        ),
        (
            AppIntent::ShiftLines {
                expected_generation,
                selection,
                shift: LineShift::Indent,
                timestamp_ms,
            },
            "    a \\(b\\) a",
        ),
        (
            AppIntent::InsertNewline {
                expected_generation,
                selection,
                timestamp_ms,
            },
            "\n \\(b\\) a",
        ),
    ]
}

/// `NOTE` with its last "a" typed and a "!" after it undone, so there is something to undo, to redo
/// and to save.
fn typed() -> AppSession {
    let mut session = session("a \\(b\\) ");
    for (at, inserted) in [(8, "a"), (9, "!")] {
        let intent = AppIntent::Edit {
            expected_generation: session.coordinator.view().generation,
            selection: Selection::caret(at),
            inserted: inserted.into(),
            kind: EditKind::Other,
            timestamp_ms: 0,
        };
        run(&mut session, |session, out| session.dispatch(intent, out));
    }
    run(&mut session, |session, out| {
        session.dispatch(AppIntent::Undo, out)
    });
    assert_eq!(text(&session), NOTE);
    session
}

/// Hides the window to the tray, whatever its note still owes.
fn hide(session: &mut AppSession) {
    tray_toggle(session, WindowGuardSnapshot::default());
    let state = session.window_flow.as_ref().unwrap().state();
    let VisibilityState::HidePending { id, .. } = state.visibility() else {
        panic!("the hide is on its way: {:?}", state.visibility());
    };
    run(session, |session, out| {
        let done = WindowIntent::ActionCompleted {
            id,
            outcome: Ok(()),
            now_ms: 8,
        };
        session.dispatch_window_intent(done, out);
    });
    assert!(session.hidden_to_tray());
}

/// One gate for every edit: a frozen note refuses each of them without a word, whoever asks, and
/// takes it when nothing freezes it. Copying is no edit.
#[test]
fn a_frozen_note_refuses_every_edit() {
    type Freeze = fn(&mut AppSession);
    let freezes: [(&str, Freeze); 7] = [
        ("open", |_| {}),
        ("recovery choice", |session| {
            let temporary =
                LoadedDocument::from_durable_bytes(b"temporary", LineEnding::Lf).unwrap();
            session.recovery = RecoveryCoordinator::new(
                Some(RecoveryCandidate {
                    canonical: None,
                    temporary,
                    temporary_is_newer: true,
                    new_note: LineEnding::Lf,
                }),
                None,
            );
            assert!(session.recovery.is_pending());
        }),
        ("image check", |session| {
            session.assets.reconcile_pending = true;
        }),
        ("quit", |session| {
            let guards = session.guards(ViewFacts::default());
            run(session, |session, out| {
                session.dispatch_window_intent(WindowIntent::TrayQuitRequested { guards }, out);
            });
        }),
        ("hide waiting for the save", |session| {
            let guards = session.guards(ViewFacts::default());
            let close = WindowIntent::CloseRequested { now_ms: 0, guards };
            run(session, |session, out| {
                session.dispatch_window_intent(close, out);
            });
        }),
        ("collapsed at the edge", |session| {
            session.window_flow = Some(WindowShellCoordinator::new(
                WindowPlacement::new(900.0, 600.0, None, 0.0, 0.5, 0.5),
                StableVisibility::DockedCollapsed(DockEdge::Left),
                display("primary", true),
                true,
            ));
        }),
        ("hidden in the tray", hide),
    ];
    for (name, freeze) in freezes {
        let open = name == "open";
        for index in 0..edits(&typed()).len() {
            let mut session = typed();
            freeze(&mut session);
            let (intent, edited) = edits(&session)[index].clone();
            assert!(intent.edits_note());
            let label = format!("{name}: {intent:?}");
            let seen = run(&mut session, |session, out| session.dispatch(intent, out));
            assert_eq!(text(&session), if open { edited } else { NOTE }, "{label}");
            assert_ne!(edited, NOTE);
            assert!(open || seen.is_empty(), "{label}: {seen:?}");
        }

        // Replace Current does not come through `dispatch`.
        let mut session = typed();
        let view = session.coordinator.view();
        session
            .search
            .open(true, Some("a"), view.text, view.generation);
        session.search.replacement = "x".into();
        session.editor.selection = Selection::new(0, 1);
        freeze(&mut session);
        replace_current(&mut session);
        let expected = if open { "x \\(b\\) a" } else { NOTE };
        assert_eq!(text(&session), expected, "{name}: replace current");

        let copy = AppIntent::CopySelection {
            expected_generation: session.coordinator.view().generation,
            selection: Selection::new(0, 1),
        };
        assert!(!copy.edits_note());
    }
}

/// With the note's selection elsewhere, the first press selects the active match and replaces
/// nothing; the next press replaces it.
#[test]
fn replace_current_first_selects_an_unselected_match() {
    let mut session = replacing("x");
    session.editor.selection = Selection::caret(3);
    assert_eq!(replace_current(&mut session), ["PresentationChanged"]);
    assert_eq!(text(&session), "a b a");
    assert_eq!(session.editor.selection, Selection::new(0, 1));
    replace_current(&mut session);
    assert_eq!(text(&session), "x b a");
}

/// The change reaches the note and Search first; then the next match is selected.
#[test]
fn replace_current_replaces_the_selected_match_and_selects_the_next() {
    let mut session = replacing("x");
    assert_eq!(
        replace_current(&mut session),
        [
            "PreviewDocumentChanged",
            "Delta",
            "PresentationChanged",
            "TitleDirty",
            "PresentationChanged",
        ]
    );
    assert_eq!(text(&session), "x b a");
    assert_eq!(session.editor.selection, Selection::new(4, 5));
    assert_eq!(session.search.active_range(), Some(4..5));
}

/// A replacement that contains the query is not found again in place: the next match is the one
/// after the inserted text.
#[test]
fn a_replacement_containing_the_query_is_not_replaced_again_in_place() {
    let mut session = replacing("aa");
    replace_current(&mut session);
    assert_eq!(text(&session), "aa b a");
    assert_eq!(session.editor.selection, Selection::new(5, 6));
    replace_current(&mut session);
    assert_eq!(text(&session), "aa b aa");
}

/// Replace All needs a query; an empty one asks nothing of the note or the shell.
#[test]
fn replace_all_with_an_empty_query_does_nothing() {
    let mut session = session("a b a");
    let view = session.coordinator.view();
    session.search.open(true, None, view.text, view.generation);
    session.search.replacement = "x".into();
    assert!(session.search.query.is_empty());
    let seen = run(&mut session, |session, out| {
        session.replace_all_matches(out)
    });
    assert!(seen.is_empty());
    assert_eq!(text(&session), "a b a");

    let mut session = replacing("x");
    run(&mut session, |session, out| {
        session.replace_all_matches(out)
    });
    assert_eq!(text(&session), "x b x");
}

fn tray_toggle(session: &mut AppSession, guards: WindowGuardSnapshot) -> Vec<String> {
    run(session, |session, out| {
        session.toggle_visibility_from_tray(7, guards, out);
    })
}

/// A shown window is toggled by the flow, which takes the guards from then on; one hidden to the
/// tray is shown, and the guards the flow holds stay as they were.
#[test]
fn the_tray_toggles_a_shown_window_and_shows_a_hidden_one() {
    let mut session = session("text");
    let focused = WindowGuardSnapshot {
        window_focused: true,
        ..Default::default()
    };
    let seen = tray_toggle(&mut session, focused);
    let state = session.window_flow.as_ref().unwrap().state();
    assert_eq!(state.guards(), focused);
    let VisibilityState::HidePending { id, .. } = state.visibility() else {
        panic!("a clean note hides at once: {:?}", state.visibility());
    };
    assert!(
        seen.contains(&format!("HideWindow {{ id: {id} }}")),
        "{seen:?}"
    );
    run(&mut session, |session, out| {
        session.dispatch_window_intent(
            WindowIntent::ActionCompleted {
                id,
                outcome: Ok(()),
                now_ms: 8,
            },
            out,
        );
    });
    assert!(session.hidden_to_tray());

    let unsaved = WindowGuardSnapshot {
        note_save_required: true,
        ..Default::default()
    };
    let seen = tray_toggle(&mut session, unsaved);
    let state = session.window_flow.as_ref().unwrap().state();
    let VisibilityState::ShowPending { id: show, .. } = state.visibility() else {
        panic!("a hidden window is asked to show: {:?}", state.visibility());
    };
    assert_eq!(state.guards(), focused);
    assert!(
        seen.contains(&format!("ShowWindow {{ id: {show} }}")),
        "{seen:?}"
    );
    run(&mut session, |session, out| {
        session.dispatch_window_intent(
            WindowIntent::ActionCompleted {
                id: show,
                outcome: Ok(()),
                now_ms: 9,
            },
            out,
        );
    });
    let state = session.window_flow.as_ref().unwrap().state();
    assert_eq!(
        state.visibility(),
        VisibilityState::Presented(StableVisibility::Floating)
    );
}

/// After a replacement an edited query is looked for from the next match, not from the text put in.
#[test]
fn an_edited_query_looks_on_from_the_match_after_a_replacement() {
    let mut session = session("cat xx cat xx cat");
    let view = session.coordinator.view();
    session
        .search
        .open(true, Some("cat"), view.text, view.generation);
    session.search.replacement = "dog".to_owned();
    session.editor.selection = Selection::new(0, 3);
    run(&mut session, |session, out| {
        session.replace_current_match(out);
    });
    let view = session.coordinator.view();
    assert_eq!(view.text, "dog xx cat xx cat");
    assert_eq!(session.search.active_range(), Some(7..10));
    session.search.query = "x".to_owned();
    session.search.toggle_case(view.text, view.generation);
    assert_eq!(session.search.active_range(), Some(11..12));
}

/// An edited query is looked for from where the search is by then: the match navigated to, the
/// active match after the note changed, the user's selection once the panel took the keyboard back.
#[test]
fn an_edited_query_looks_on_from_where_the_search_is() {
    type Step = fn(&mut AppSession);
    let steps: [(&str, Step, std::ops::Range<usize>); 3] = [
        (
            "navigated to the second",
            |session| {
                run(session, |session, out| session.navigate_search(false, out));
            },
            9..10,
        ),
        (
            "the note changed before the first",
            |session| {
                let intent = AppIntent::Edit {
                    expected_generation: session.coordinator.view().generation,
                    selection: Selection::caret(0),
                    inserted: "x ".into(),
                    kind: EditKind::Typing,
                    timestamp_ms: 0,
                };
                run(session, |session, out| session.dispatch(intent, out));
            },
            6..7,
        ),
        (
            "the user went to the end",
            |session| {
                session.search.yield_keyboard();
                session.editor.selection = Selection::caret(11);
                run(session, |session, out| session.focus_search(out));
            },
            14..15,
        ),
    ];
    for (name, step, expected) in steps {
        let mut session = session("cat xcat xcat x");
        let view = session.coordinator.view();
        session
            .search
            .open(false, Some("cat"), view.text, view.generation);
        step(&mut session);
        session.search.mark_field();
        run(&mut session, |session, out| {
            session.edit_search(|search, text, at| search.insert("x", text, at), out);
        });
        assert_eq!(session.search.query, "x", "{name}");
        assert_eq!(
            session.search.active_range(),
            Some(expected.clone()),
            "{name}"
        );
        assert_eq!(
            session.editor.selection.normalized_range(),
            expected,
            "{name}"
        );
    }
}

/// With nothing to undo or redo the key does nothing, and says nothing.
#[test]
fn undo_and_redo_without_history_ask_nothing_of_the_shell() {
    let mut session = session("text");
    for intent in [AppIntent::Undo, AppIntent::Redo] {
        let seen = run(&mut session, |session, out| session.dispatch(intent, out));
        assert!(seen.is_empty(), "{seen:?}");
        assert_eq!(notice_text(&session), None);
    }
}

/// Counts what reaches the clipboard.
struct CountingClipboard(std::rc::Rc<std::cell::Cell<u32>>);

impl ClipboardPort for CountingClipboard {
    fn read_text(&mut self) -> Result<Option<String>, ClipboardError> {
        self.0.set(self.0.get() + 1);
        Ok(Some("x".into()))
    }

    fn write_text(&mut self, _text: &str) -> Result<(), ClipboardError> {
        self.0.set(self.0.get() + 1);
        Ok(())
    }
}

/// A refused cut leaves the clipboard as it was, and a refused paste does not even read it.
#[test]
fn a_frozen_note_touches_no_clipboard() {
    for frozen in [false, true] {
        let touched = std::rc::Rc::default();
        let clipboard = CountingClipboard(std::rc::Rc::clone(&touched));
        let mut session = session_with("a b", Box::new(clipboard));
        session.assets.reconcile_pending = frozen;
        for cut in [true, false] {
            let expected_generation = session.coordinator.view().generation;
            let selection = Selection::new(0, 1);
            let timestamp_ms = 1;
            let intent = if cut {
                AppIntent::CutSelection {
                    expected_generation,
                    selection,
                    timestamp_ms,
                }
            } else {
                AppIntent::PasteClipboard {
                    expected_generation,
                    selection,
                    timestamp_ms,
                }
            };
            run(&mut session, |session, out| session.dispatch(intent, out));
        }
        assert_eq!(touched.get(), if frozen { 0 } else { 2 });
    }
}

/// The choice that ends a freeze is no edit: it is taken while the note refuses every other change.
#[test]
fn a_recovery_choice_is_taken_while_the_note_is_frozen() {
    for image_check in [false, true] {
        let mut session = session("canonical");
        let temporary = LoadedDocument::from_durable_bytes(b"temporary", LineEnding::Lf).unwrap();
        session.recovery = RecoveryCoordinator::new(
            Some(RecoveryCandidate {
                canonical: None,
                temporary,
                temporary_is_newer: true,
                new_note: LineEnding::Lf,
            }),
            None,
        );
        session.assets.reconcile_pending = image_check;
        assert!(!session.takes_edits());
        run(&mut session, |session, out| {
            assert!(session.resolve(true, out));
        });
        assert_eq!(text(&session), "temporary", "image check {image_check}");
    }
}
