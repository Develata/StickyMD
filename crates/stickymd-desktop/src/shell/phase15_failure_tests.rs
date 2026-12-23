//! Faults no desktop produces on request, put into the host's answers: a show that fails, a window
//! that never arrives where it was sent, an event loop that breaks. Each leaves the shell at rest
//! and the next request works.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-15-shared-core-migration

use std::cell::RefCell;
use std::rc::Rc;

use crate::shell::headless_tests::{
    HeadlessApp, TestClock, clocked_fixture, fixture, fixture_on, window_flow,
};
use crate::testing::{FakeHost, HostCall};
use stickymd_app::config::{DockEdge as DockEdgeConfig, ViewMode};
use stickymd_app::flow::window::geometry::{MonitorGeometry, MonitorIdentity, PhysicalRect};
use stickymd_app::flow::window::state::{DockEdge, ShowReason, StableVisibility, WindowIntent};
use stickymd_app::ports::{FailureKind, FrameFact, Visibility};

/// Lets the time pass as the event loop would, waking at each deadline, until nothing is left to
/// wait for. A wait or an animation that never ends fails here.
fn come_to_rest(app: &mut HeadlessApp, clock: &TestClock, now_ms: &mut u64) {
    for _ in 0..1_000 {
        let Some(deadline) = app.app.next_deadline() else {
            return;
        };
        *now_ms = deadline.max(*now_ms + 1);
        clock.set(*now_ms);
        app.settle_event_pass(*now_ms);
    }
    panic!("still waiting for {:?}", app.app.next_deadline());
}

fn show(app: &mut HeadlessApp, now_ms: u64) {
    app.dispatch_window_intent(WindowIntent::ShowRequested {
        reason: ShowReason::Tray,
        now_ms,
    });
}

/// Every way a show can fail, three times in a row, from each state a window is hidden from: the
/// window stays hidden, its input and the tray are left alone, the failure is said, and nothing
/// waits. The same request then works.
#[test]
fn phase15_failed_shows_leave_nothing_waiting_and_the_next_one_works() {
    let seen = |visible, minimized| Ok(Visibility { visible, minimized });
    let failures = [
        seen(Some(false), Some(false)),
        seen(Some(true), Some(true)),
        seen(None, Some(false)),
        Err(FailureKind::Failed),
        Err(FailureKind::Unavailable),
        Err(FailureKind::Unsupported),
    ];
    for hidden_from in [
        StableVisibility::Floating,
        StableVisibility::DockedExpanded(DockEdge::Left),
        StableVisibility::DockedCollapsed(DockEdge::Top),
    ] {
        for view in [ViewMode::Source, ViewMode::Split, ViewMode::Preview] {
            for answer in failures {
                let case = format!("{hidden_from:?}, {view:?}, {answer:?}");
                let (mut app, clock) = clocked_fixture();
                app.app
                    .config
                    .update(|config| config.view_mode = view)
                    .unwrap();
                app.app.window_flow = Some(window_flow(hidden_from));
                let mut now_ms = 1;
                clock.set(now_ms);
                let guards = app.window_guards();
                app.dispatch_window_intent(WindowIntent::CloseRequested { now_ms, guards });
                come_to_rest(&mut app, &clock, &mut now_ms);
                assert!(app.app.hidden_to_tray(), "{case}");
                app.host.take_calls();
                app.applied_window_effects.clear();

                for _ in 0..3 {
                    app.host.show_answers.push_back(answer);
                    show(&mut app, now_ms);
                    let notice = app.notice_text().expect("the failure is said");
                    assert!(notice.starts_with("窗口未能显示或激活"), "{case}: {notice}");
                    come_to_rest(&mut app, &clock, &mut now_ms);
                    assert!(app.app.hidden_to_tray(), "{case}");
                    assert!(!app.shell_input_enabled, "{case}");
                    let calls = app.host.take_calls();
                    let asked = calls.iter().filter(|call| **call == HostCall::Show);
                    assert_eq!(asked.count(), 1, "{case}: {calls:?}");
                    assert!(
                        !calls
                            .iter()
                            .any(|call| matches!(call, HostCall::TrayUpdated(_) | HostCall::Focus)),
                        "{case}: {calls:?}"
                    );
                }
                let shown = |app: &HeadlessApp| {
                    let effects = &app.applied_window_effects;
                    effects.iter().any(|effect| effect == "WindowShown")
                };
                assert!(!shown(&app), "{case}");

                show(&mut app, now_ms);
                assert!(!app.app.hidden_to_tray(), "{case}");
                assert!(app.shell_input_enabled, "{case}");
                assert!(shown(&app), "{case}");
                come_to_rest(&mut app, &clock, &mut now_ms);
            }
        }
    }
}

fn drag_to_the_left_edge(app: &mut HeadlessApp, now_ms: u64) {
    app.dispatch_window_intent(WindowIntent::DragEnded {
        frame: PhysicalRect::new(10, 100, 780, 900),
        monitor: MonitorGeometry::new(
            MonitorIdentity::new("headless"),
            PhysicalRect::new(0, 0, 1920, 1080),
            1.0,
            true,
        ),
        now_ms,
    });
}

/// Every way a placement can fail, three times in a row: the request is refused, the window cannot
/// be read, or it is somewhere else. Each ends by itself, is said and leaves the configured dock alone. The
/// same drag then docks. (The fixture writes no configuration file.)
#[test]
fn phase15_failed_placements_leave_nothing_waiting_and_the_next_one_works() {
    let elsewhere = FrameFact::exact(PhysicalRect::new(9, 9, 700, 700));
    let failures = [
        (Err(FailureKind::Failed), None),
        (Err(FailureKind::Unsupported), None),
        (Ok(()), Some(Err(FailureKind::Unavailable))),
        (Ok(()), Some(Ok(elsewhere))),
    ];
    for (request, observed) in failures {
        let case = format!("{request:?}, {observed:?}");
        let (mut app, clock) = clocked_fixture();
        let mut now_ms = 50;
        clock.set(now_ms);
        app.host.frame_result = request;
        app.host.observed_frame = observed;
        for _ in 0..3 {
            app.app.clear_timed_notices();
            drag_to_the_left_edge(&mut app, now_ms);
            let mut said = app.notice_text();
            while said.is_none() {
                let deadline = app.app.next_deadline().expect("a wait that ends");
                now_ms = deadline.max(now_ms + 1);
                clock.set(now_ms);
                app.settle_event_pass(now_ms);
                said = app.notice_text();
            }
            assert!(
                said.as_deref().unwrap().starts_with("窗口未能到达目标位置"),
                "{case}: {said:?}"
            );
            come_to_rest(&mut app, &clock, &mut now_ms);
            let flow = app.app.window_flow.as_ref().unwrap();
            assert_eq!(flow.state().pending_placement_id(), None, "{case}");
            let window = &app.app.config.current().window;
            assert_eq!(window.dock_edge, DockEdgeConfig::None, "{case}");
        }

        app.host.frame_result = Ok(());
        app.host.observed_frame = None;
        app.app.clear_timed_notices();
        drag_to_the_left_edge(&mut app, now_ms);
        let window = &app.app.config.current().window;
        assert_eq!(window.dock_edge, DockEdgeConfig::Left, "{case}");
        assert_eq!(app.notice_text(), None, "{case}");
        come_to_rest(&mut app, &clock, &mut now_ms);
    }
}

/// How the program ends: well, or as failed because its startup stopped or its event loop broke.
/// Only the last still needs a notice, and by then the shell and its host are gone.
#[test]
fn phase15_the_program_ends_as_failed_after_a_stopped_startup_or_a_broken_loop() {
    let healthy = fixture("start");
    assert!(healthy.end(Ok::<(), &str>(()), |message| panic!("{message}")));

    let mut stopped = fixture("start");
    stopped.startup_failed = true;
    assert!(!stopped.end(Ok::<(), &str>(()), |message| panic!("{message}")));

    for startup_failed in [false, true] {
        let alive = Rc::new(());
        let host = FakeHost {
            dropped_with_host: Some(Box::new(Rc::clone(&alive))),
            ..FakeHost::default()
        };
        let mut broken = fixture_on(host, "start");
        broken.startup_failed = startup_failed;
        assert_eq!(Rc::strong_count(&alive), 2);
        let said = RefCell::new(Vec::new());
        assert!(!broken.end(Err("the queue is gone"), |message| {
            assert_eq!(Rc::strong_count(&alive), 1, "the host ends first");
            said.borrow_mut().push(message.to_owned());
        }));
        assert_eq!(said.take(), ["事件循环异常结束：the queue is gone"]);
    }
}
