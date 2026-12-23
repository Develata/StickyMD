//! A startup that stops in a real event loop, for a host to run in its own test build: only a host
//! has a notice that waits for the user while the platform still delivers events, and an event loop
//! that buffers them.
//!
//! plan_ref: docs/plan/09_windows_shell.md#windows-shell-failure-paths

use std::rc::Rc;

use stickymd_app::flow::window::geometry::{MonitorGeometry, MonitorIdentity, PhysicalRect};
use stickymd_app::ports::{FailureKind, HostFailure, MonitorSnapshot, TrayCommand};
use winit::event_loop::EventLoop;
use winit::window::Window;

use super::headless_tests::{portable_storage, started_with};
use crate::host::{DesktopEvent, HostSignal};
use crate::testing::{FakeHost, HostCall};

const NOTE: &str = "start";

/// The window is already shown when its identity is lost, the latest a startup can stop. Then the
/// tray goes, `notice` shows the reason, and whatever arrives until it closes changes nothing: not
/// the note, not the window, and the program ends as failed. `notice` is given the shell's window
/// and the reason; it must let the platform deliver events until it returns, and may add its own.
pub fn a_stopped_startup_ignores_what_arrives_behind_its_notice(
    event_loop: EventLoop<DesktopEvent>,
    notice: impl Fn(&Window, &str) + 'static,
) {
    let proxy = event_loop.create_proxy();
    let mut host = FakeHost {
        monitors: Ok(MonitorSnapshot {
            displays: vec![MonitorGeometry::new(
                MonitorIdentity::new("a display"),
                PhysicalRect::new(0, 0, 1920, 1080),
                1.0,
                true,
            )],
            current: None,
        }),
        identity_answers: [
            Ok(()),
            Err(HostFailure::new(FailureKind::Failed, "style lost")),
        ]
        .into(),
        ..FakeHost::default()
    };
    let window = Rc::clone(&host.window);
    host.behind_error = Some(Box::new(move |reason| {
        for signal in [
            HostSignal::ShowRequested,
            HostSignal::Tray(TrayCommand::ToggleVisibility),
        ] {
            assert!(proxy.send_event(DesktopEvent::Host(signal)).is_ok());
        }
        let window = window.borrow();
        let window = window.as_ref().expect("a window");
        assert_ne!(
            window.is_visible(),
            Some(true),
            "it keeps the notice from showing"
        );
        notice(window, reason);
    }));
    let mut app = started_with(portable_storage, host, NOTE, None, |_| {});
    // Each callback has something the guard must stop: the signals above, what `notice` lets in, and
    // for the end of a pass a display change that would place the window again.
    app.display_recovery_due = true;

    let outcome = event_loop.run_app(&mut *app);

    let calls = app.host.take_calls();
    assert!(
        matches!(
            calls.as_slice(),
            [.., HostCall::TrayDestroyed, HostCall::ShowError(_)]
        ),
        "{calls:?}"
    );
    assert_eq!(&*app.app.coordinator().snapshot().text, NOTE);
    assert!(!app.end(outcome, |message| panic!(
        "the loop itself failed: {message}"
    )));
}
