//! Applies typed window-domain effects to the window and the host's window port.
//!
//! plan_ref: docs/plan/09_windows_shell.md#windows-shell-purpose

use stickymd_app::config::ThemeMode;
use stickymd_app::flow::notice::Notice;
use winit::error::ExternalError;
use winit::window::{ResizeDirection, Theme};

use super::DesktopShell;
#[cfg(test)]
use super::shell_pins_tests::PressRoute;
use crate::host::Host;
use stickymd_app::flow::WindowPreferenceEffect;
use stickymd_app::flow::window::geometry::PhysicalRect;
use stickymd_app::flow::window::state::{TopmostRequest, WindowEffect, WindowIntent};
use stickymd_app::instruction::{WindowPlatformIntent, WindowPreferenceIntent, WindowResizeEdge};
use stickymd_app::ports::{FailureKind, TrayView, Visibility};
#[cfg(test)]
use stickymd_app::session::AppSession;

/// The theme a window is given for a preference. One that follows the system gets the theme the
/// host read (`Host::system_theme`), or none of its own where the window finds it itself.
pub(super) const fn window_theme(theme: ThemeMode, read: Option<Theme>) -> Option<Theme> {
    match theme {
        ThemeMode::Light => Some(Theme::Light),
        ThemeMode::System => read,
        ThemeMode::Dark => Some(Theme::Dark),
    }
}

impl<H: Host> DesktopShell<H> {
    /// Starts the native gesture; `None` without a window to ask.
    fn start_window_gesture(
        &self,
        intent: WindowPlatformIntent,
    ) -> Option<Result<(), ExternalError>> {
        #[cfg(test)]
        if let Some(started) = self.headless_window_gesture {
            return Some(started.then_some(()).ok_or(ExternalError::Ignored));
        }
        let window = self.window.as_ref()?;
        Some(match intent {
            WindowPlatformIntent::RequestDrag => window.drag_window(),
            WindowPlatformIntent::RequestResize(direction) => {
                window.drag_resize_window(winit_resize_direction(direction))
            }
        })
    }

    pub(super) fn dispatch_window_platform_intent(&mut self, intent: WindowPlatformIntent) -> bool {
        press_probe!(self, PressRoute::Window(intent), true);
        let frame = self.outer_frame();
        let Some(result) = self.start_window_gesture(intent) else {
            return false;
        };
        match result {
            Ok(()) => {
                self.move_resize_active = true;
                self.dispatch_window_intent(WindowIntent::MoveResizeStarted { frame });
                self.refresh_window_guards();
                true
            }
            Err(error) => {
                self.notify(Notice::MoveResizeFailed(error.to_string()));
                true
            }
        }
    }

    pub(super) fn dispatch_window_preference_intent(&mut self, intent: WindowPreferenceIntent) {
        press_probe!(self, PressRoute::Preference(intent));
        self.with_session(|app, _, out| app.dispatch_window_preference(intent, out));
    }

    /// Takes the system's theme: as the host reads it, else as the window `reported` it, else as
    /// the window has it now. Only a changed one is painted, and only while the preference follows
    /// the system.
    pub(super) fn apply_system_theme(&mut self, reported: Option<Theme>) {
        let preference = self.app.config().current().theme;
        let read = self.host.system_theme();
        // A host that reads the theme has a window that can be behind. That window has just themed
        // its edge by its own answer, whatever the preference, so it gets the right one each time.
        if let (Some(window), Some(_)) = (&self.window, read) {
            window.set_theme(window_theme(preference, read));
        }
        let theme = read.or(reported).or_else(|| self.window.as_ref()?.theme());
        let Some(theme) = theme else {
            return;
        };
        if theme == self.system_theme {
            return;
        }
        self.system_theme = theme;
        if preference == ThemeMode::System {
            self.request_preview_relayout();
            self.request_redraw();
        }
    }

    /// Shows a preference the configuration took.
    pub(super) fn show_window_preference(&mut self, effect: WindowPreferenceEffect) {
        match effect {
            WindowPreferenceEffect::NoOp | WindowPreferenceEffect::ApplySplitScrollSync(_) => {}
            WindowPreferenceEffect::ApplyTheme(theme) => {
                let read = self.host.system_theme();
                if let Some(window) = &self.window {
                    window.set_theme(window_theme(theme, read));
                }
                // macOS reports no system change while the window has a theme of its own.
                if theme == ThemeMode::System
                    && let Some(system) = read.or_else(|| self.window.as_ref()?.theme())
                {
                    self.system_theme = system;
                }
                self.source_paint_key = None;
                self.request_preview_relayout();
            }
            WindowPreferenceEffect::ApplyOpacity { opacity, .. } => {
                let opacity = self.controls.preview(opacity);
                if let Err(error) = self.host.set_opacity(opacity) {
                    self.app
                        .notify(Notice::OpacityPreviewFailed(error.to_string()));
                }
            }
            // The window took it before the configuration did: only the tray is left to tell.
            WindowPreferenceEffect::ApplyAlwaysOnTop(topmost) => {
                self.update_tray(TrayView {
                    always_on_top: topmost,
                    ..self.tray_view
                });
            }
            WindowPreferenceEffect::ApplyContentZoom(_) => {
                self.source_paint_key = None;
                self.configure_viewports();
                self.request_preview_relayout();
                self.update_ime_area();
                self.app.defer_zoom_config();
            }
        }
    }

    pub(super) fn refresh_window_guards(&mut self) {
        self.dispatch_window_intent(WindowIntent::GuardsChanged {
            guards: self.window_guards(),
            now_ms: self.timestamp_ms(),
        });
    }

    pub(super) fn dispatch_window_intent(&mut self, intent: WindowIntent) {
        self.with_session(|app, _, out| app.dispatch_window_intent(intent, out));
    }

    /// One effect, on the way the reducer's effects take.
    #[cfg(test)]
    pub(super) fn apply_window_effect(&mut self, effect: WindowEffect) {
        self.with_session(|_, _, out| AppSession::route_window_effect(effect, out));
    }

    pub(super) fn run_window_effect(&mut self, effect: WindowEffect) {
        #[cfg(test)]
        self.applied_window_effects.push(format!("{effect:?}"));
        if self.quit_notice.on_window_effect(&effect) {
            self.update_window_title();
        }
        match effect {
            WindowEffect::ApplyFrame { id, target, last } => self.apply_frame(id, target, last),
            WindowEffect::ObservePlacement { id } => {
                // The tick that asked may also have replaced this placement (an auto-collapse
                // due at the same time), and then there is nothing to judge.
                if self.pending_placement() == Some(id) {
                    self.observe_placement(id);
                }
            }
            WindowEffect::PlacementFailed(kind) => {
                self.notify(Notice::PlacementMissed(kind));
            }
            WindowEffect::ApplyTopmost(request) => self.apply_topmost(request),
            WindowEffect::TopmostRejected { kind, .. } => {
                self.notify(Notice::TopmostFailed(kind));
            }
            WindowEffect::HideWindow { id } => {
                self.scrollbars = Default::default();
                self.controls.opacity_popup_open = false;
                self.controls.opacity_dragging = false;
                self.controls.opacity_input_focused = false;
                self.controls.opacity_preview = self.app.config().current().opacity;
                self.controls.opacity_input = self.app.config().current().opacity.to_string();
                // The closed popup no longer holds the window open, whichever way the hide ends.
                self.refresh_window_guards();
                let outcome = self.hide_native();
                self.dispatch_window_intent(WindowIntent::ActionCompleted {
                    id,
                    outcome,
                    now_ms: self.timestamp_ms(),
                });
            }
            WindowEffect::ShowWindow { id } => {
                self.restore_hidden_frames();
                let outcome = self.show_native();
                self.dispatch_window_intent(WindowIntent::ActionCompleted {
                    id,
                    outcome,
                    now_ms: self.timestamp_ms(),
                });
            }
            WindowEffect::WindowShown => {
                self.update_tray(TrayView {
                    window_visible: true,
                    ..self.tray_view
                });
                self.configure_viewports();
                if let Some(action) = self.app.show_preview_action() {
                    self.submit_preview_action(action);
                }
            }
            WindowEffect::FocusWindow { id } => {
                let outcome = self.host.focus().and_then(Visibility::show_outcome);
                self.keep_window_identity();
                self.dispatch_window_intent(WindowIntent::ActionCompleted {
                    id,
                    outcome,
                    now_ms: self.timestamp_ms(),
                });
            }
            WindowEffect::CancelImePreedit => {
                self.drop_composition();
            }
            WindowEffect::SetImeAllowed(allowed) => {
                if allowed {
                    // Allowed means: back to whoever takes the keyboard (`sync_ime_allowed`).
                    self.sync_ime_allowed();
                } else if let Some(window) = &self.window {
                    window.set_ime_allowed(false);
                }
            }
            WindowEffect::SetEditorInputEnabled(enabled) => {
                self.shell_input_enabled = enabled;
                if !enabled {
                    self.scrollbars = Default::default();
                    // A rail press does not survive a hide or a quit: its release copies nothing.
                    self.copy_rail.press = None;
                    // Nor does a selection drag: input that comes back finds no button held.
                    self.end_selection_drags();
                    // A quit that is cancelled brings the input back, but no composition.
                    self.drop_composition();
                    if self.controls.opacity_input_focused {
                        // Hiding or quitting takes the keyboard from the field, which commits it
                        // (plan 09) before the hide clears the popup or the quit flushes config.
                        self.commit_opacity_input();
                    }
                }
                // Input going away turns the IME off; input coming back (a show, a cancelled hide
                // or quit) gives it to whoever takes the keyboard, which an opacity field edit may
                // have turned off. Before the window is focused that is off, until `Focused(true)`.
                self.sync_ime_allowed();
            }
            WindowEffect::ReleaseHiddenCaches => {
                self.drop_preview_frame();
                self.preview_selection = Default::default();
                self.app.release_hidden_preview();
                self.source_frame = None;
                self.source_paint_key = None;
                if let Some(source) = &mut self.projection {
                    source.release_glyphs();
                }
                self.release_hidden_frames();
            }
            WindowEffect::ReportTrayUnavailable => {
                self.notify(Notice::TrayUnavailable);
            }
            WindowEffect::HideBlocked => {
                self.notify(Notice::HideNeedsDecision);
            }
            WindowEffect::HideRejected(kind) => {
                self.notify(Notice::HideFailed(kind));
            }
            WindowEffect::ShowRejected(kind) => {
                self.app.notify(Notice::ShowFailed(kind));
                // A failed show leaves the window hidden, so what the show rebuilt goes again. A
                // failed focus reports the same effect on a shown window, which keeps its frames.
                if self.app.hidden_to_tray() {
                    self.release_hidden_frames();
                }
                self.request_redraw();
            }
            WindowEffect::HideCancelled => {
                self.notify(Notice::HideCancelledSaveFailed);
            }
            WindowEffect::QuitBlocked => {
                self.notify(Notice::QuitNeedsDecision);
                self.host.quit_abandoned();
                // A conflict can also end a quit that had begun, and had stopped the dock timers.
                self.refresh_window_guards();
            }
            WindowEffect::QuitTimedOut => {
                self.notify(Notice::QuitTimedOut);
                self.host.quit_abandoned();
                self.refresh_window_guards();
            }
            WindowEffect::QuitCancelled(barrier) => {
                self.notify(Notice::QuitCancelled(barrier));
                self.host.quit_abandoned();
                // Quitting stopped the dock timers; a window that stays gets them back.
                self.refresh_window_guards();
            }
            WindowEffect::QuitWarning(barrier) => {
                self.app.notify(Notice::QuitBarrierUnfinished(barrier));
            }
            WindowEffect::RequestRedraw => self.request_redraw(),
            WindowEffect::WakeAt(_) => {}
            WindowEffect::RequestNoteSave(_)
            | WindowEffect::RequestSafeAssetGc
            | WindowEffect::RequestConfigFlush
            | WindowEffect::CommitPlacement { .. }
            | WindowEffect::CommitAlwaysOnTop(_)
            | WindowEffect::ExitProcess => {
                debug_assert!(false, "`route_window_effect` keeps these from the shell");
            }
        }
    }

    /// Hides the window and reports what the host saw. Only a confirmed hide tells the tray the
    /// window is gone.
    fn hide_native(&mut self) -> Result<(), FailureKind> {
        let outcome = self.host.hide();
        self.keep_window_identity();
        if outcome.is_ok() {
            self.update_tray(TrayView {
                window_visible: false,
                ..self.tray_view
            });
        }
        outcome
    }

    /// Moves the window. A frame with a verdict is observed at once, because a window already at
    /// its target sends no move event; an animation frame is never observed.
    fn apply_frame(&mut self, id: u64, target: PhysicalRect, last: bool) {
        let result = self.host.apply_frame(target);
        if !last {
            return;
        }
        match result {
            Ok(()) => self.observe_placement(id),
            Err(kind) => self.dispatch_window_intent(WindowIntent::ActionCompleted {
                id,
                outcome: Err(kind),
                now_ms: self.timestamp_ms(),
            }),
        }
    }

    /// Reports where the window is, for placement `id`. No placement waits during a native drag
    /// or resize, so this never reads a window under the user's hand as a confirmation.
    fn observe_placement(&mut self, id: u64) {
        // A display change is still to be applied: the frame read now belongs to the old
        // display. The deferred recovery replaces this placement, or observes it afterwards.
        if self.display_recovery_due {
            return;
        }
        let observed = self.host.observe_frame();
        self.dispatch_window_intent(WindowIntent::PlacementObserved {
            id,
            observed,
            now_ms: self.timestamp_ms(),
        });
    }

    /// The window reported a change: judge the waiting placement, if one is. Without one the
    /// window is not read at all.
    pub(super) fn observe_pending_placement(&mut self) {
        if let Some(id) = self.pending_placement() {
            self.observe_placement(id);
        }
    }

    fn pending_placement(&self) -> Option<u64> {
        self.app
            .window_flow()
            .and_then(|flow| flow.state().pending_placement_id())
    }

    /// Asks for the effective bit and reports what it reads back. A host error's own words stay on
    /// the status line; the coordinator reports the outcome of every other failure.
    fn apply_topmost(&mut self, request: TopmostRequest) {
        let answer = self.host.set_topmost(request.desired_effective);
        let outcome = match &answer {
            Ok(fact) => fact.outcome(request.desired_effective),
            Err(failure) => Err(failure.kind()),
        };
        self.dispatch_window_intent(WindowIntent::ActionCompleted {
            id: request.id,
            outcome,
            now_ms: self.timestamp_ms(),
        });
        if let Err(failure) = answer {
            self.notify(Notice::TopmostRefused(failure.to_string()));
        }
    }

    /// Shows the window and reads back whether it is visible and not minimized. The tray is told
    /// only once the coordinator commits (`WindowShown`).
    fn show_native(&mut self) -> Result<(), FailureKind> {
        let outcome = self.host.show().and_then(Visibility::show_outcome);
        self.keep_window_identity();
        outcome
    }

    /// After a committed hide, a host that asks for it gets the frame storage released (`09`
    /// macOS mapping). A failed present still counts as released: the show rebuilds either way.
    fn release_hidden_frames(&mut self) {
        if self.frames_released || !self.host.releases_hidden_frames() {
            return;
        }
        self.frames_released = true;
        self.present_retry_at = None;
        self.source_frame = None;
        self.source_paint_key = None;
        if let Some(surface) = &mut self.surface
            && let Err(error) = surface.release_frames()
        {
            self.app.notify(Notice::RenderFailed(error.to_string()));
        }
        self.host.hidden_frames_released(true);
        self.tell_preview_frames_wanted(false);
    }

    /// Before the window shows, the released storage comes back at the window's size and one full
    /// frame is presented, so the window does not show the one-pixel image. If that frame fails
    /// the show still goes ahead (refusing it would leave the note unreachable) and a redraw is
    /// asked for at once. A show that then fails releases the storage again (`ShowRejected`).
    fn restore_hidden_frames(&mut self) {
        if !self.frames_released {
            return;
        }
        self.frames_released = false;
        self.host.hidden_frames_released(false);
        // The window's size (the headless view in tests).
        let size = self.shell_view().map(|(size, _)| size);
        if let (Some(size), Some(surface)) = (size, &mut self.surface)
            && size.width > 0
            && size.height > 0
            && let Err(error) = surface.resize(size.width, size.height)
        {
            self.app.notify(Notice::RenderFailed(error.to_string()));
        }
        self.sync_control_layout();
        self.configure_viewports();
        // A full frame, whatever was pending: a caret-only redraw would leave the rest unpainted.
        self.pending_redraw = super::presentation::PendingRedraw::Full;
        if !self.draw_frame(None) {
            self.request_redraw();
        }
    }

    fn update_tray(&mut self, view: TrayView) {
        self.tray_view = view;
        self.host.update(view);
    }

    fn keep_window_identity(&mut self) {
        if let Err(error) = self.host.reassert_identity() {
            self.host.restore_ordinary_entry();
            self.notify(Notice::ToolWindowFailed(error.to_string()));
        }
    }
}

fn winit_resize_direction(direction: WindowResizeEdge) -> ResizeDirection {
    match direction {
        WindowResizeEdge::North => ResizeDirection::North,
        WindowResizeEdge::NorthEast => ResizeDirection::NorthEast,
        WindowResizeEdge::East => ResizeDirection::East,
        WindowResizeEdge::SouthEast => ResizeDirection::SouthEast,
        WindowResizeEdge::South => ResizeDirection::South,
        WindowResizeEdge::SouthWest => ResizeDirection::SouthWest,
        WindowResizeEdge::West => ResizeDirection::West,
        WindowResizeEdge::NorthWest => ResizeDirection::NorthWest,
    }
}

#[cfg(test)]
mod phase8_runtime_tests {
    use super::*;
    use stickymd_app::flow::window::state::QuitBarrier;

    #[test]
    fn runtime_every_window_effect_preserves_notice_except_failed_note_quit() {
        for active in [false, true] {
            for effect in crate::title::testing::every_effect() {
                let mut app = crate::shell::headless_tests::fixture("saved text");
                if active {
                    app.apply_window_effect(WindowEffect::QuitCancelled(QuitBarrier::NoteSave));
                }
                let expected =
                    active || effect == WindowEffect::QuitCancelled(QuitBarrier::NoteSave);
                let description = format!("{effect:?}");
                app.apply_window_effect(effect);
                assert_eq!(
                    app.quit_notice.active(),
                    expected,
                    "active={active}, {description}"
                );
                assert_eq!(
                    app.quit_notice.settle_count, 0,
                    "effect must not settle a partial event pass"
                );
            }
        }
    }
}
