//! The wait at the end of the Windows session, inside a real winit event loop. winit makes one
//! event loop per process, so this test has a program of its own.
//!
//! plan_ref: docs/plan/09_windows_shell.md#session-end
#![cfg(windows)]

#[path = "../src/platform/windows/session_end.rs"]
mod session_end;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use session_end::{NOTE_WAIT, SessionEnd};
use stickymd_desktop::host::{DesktopEvent, EventSink, HostSignal};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{MSG, PostMessageW, WM_APP};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::windows::EventLoopBuilderExtWindows;
use winit::window::WindowId;

/// Stands for the end of the session: the message hook runs where the window procedure does,
/// outside the shell's own callbacks.
const END: u32 = WM_APP;
/// Stands for a message that must wait its turn, such as the tray's or a window drag.
const BYSTANDER: u32 = WM_APP + 1;

#[derive(Debug, PartialEq)]
enum Step {
    WaitBegins,
    Asked,
    Saved,
    WaitEnds,
    Bystander,
}

type Steps = Rc<RefCell<Vec<Step>>>;

fn post(message: u32) {
    // SAFETY: a message of this thread that carries no pointer.
    unsafe { PostMessageW(None, message, WPARAM(0), LPARAM(0)) }.unwrap();
}

/// Answers as the shell does: not at the request, but at the receipt of the save it started, which
/// another thread posts.
struct Shell {
    sink: EventSink,
    session_end: SessionEnd,
    steps: Steps,
    request: u64,
}

impl ApplicationHandler<DesktopEvent> for Shell {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        post(BYSTANDER);
        post(END);
        post(BYSTANDER);
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: DesktopEvent) {
        match event {
            DesktopEvent::Host(HostSignal::SessionEnding(request)) => {
                self.steps.borrow_mut().push(Step::Asked);
                self.request = request;
                let sink = self.sink.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(50));
                    sink.post(DesktopEvent::Host(HostSignal::NoteDirectoryChanged));
                });
            }
            DesktopEvent::Host(HostSignal::NoteDirectoryChanged) => {
                self.steps.borrow_mut().push(Step::Saved);
                self.session_end.answer(self.request);
                self.sink
                    .post(DesktopEvent::Host(HostSignal::QuitDeadlinePassed));
            }
            _ => event_loop.exit(),
        }
    }
}

#[test]
fn the_end_of_the_session_hands_the_shell_its_events_and_nothing_else() {
    let steps = Steps::default();
    let session_end = SessionEnd::default();
    let sink = Rc::new(RefCell::new(None::<EventSink>));
    let mut builder = EventLoop::<DesktopEvent>::with_user_event();
    builder
        .with_any_thread(true)
        .with_dpi_aware(false)
        .with_msg_hook({
            let (steps, session_end, sink) = (steps.clone(), session_end.clone(), sink.clone());
            move |message| {
                // SAFETY: winit passes a live MSG for the length of this call.
                let message = unsafe { &*message.cast::<MSG>() }.message;
                match message {
                    END => {
                        steps.borrow_mut().push(Step::WaitBegins);
                        let sink = sink.borrow().clone().unwrap();
                        let started = Instant::now();
                        session_end.wait_for_note(&sink, NOTE_WAIT);
                        assert!(started.elapsed() < NOTE_WAIT, "no answer came");
                        steps.borrow_mut().push(Step::WaitEnds);
                    }
                    BYSTANDER => steps.borrow_mut().push(Step::Bystander),
                    _ => return false,
                }
                true
            }
        });
    let event_loop = builder.build().unwrap();
    let proxy = event_loop.create_proxy();
    let events = EventSink::new(move |event| {
        let _ = proxy.send_event(event);
    });
    *sink.borrow_mut() = Some(events.clone());
    let mut shell = Shell {
        sink: events,
        session_end,
        steps: steps.clone(),
        request: 0,
    };
    event_loop.run_app(&mut shell).unwrap();
    assert_eq!(
        *steps.borrow(),
        [
            Step::Bystander,
            Step::WaitBegins,
            Step::Asked,
            Step::Saved,
            Step::WaitEnds,
            Step::Bystander,
        ]
    );
}
