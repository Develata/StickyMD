//! Who gets a key or an IME event, in one order; the pointer is `pointer.rs`, and what the note
//! does with a key of its own is `note_keys.rs`.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor

use winit::event::{ElementState, Ime, KeyEvent};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};

use super::DesktopShell;
use crate::host::Host;
use crate::input::{KeyCommand, WindowKey, ZoomCommand, is_escape};
use stickymd_app::config::ContentZoomPercent;
use stickymd_app::instruction::{PersistenceIntent, PreviewIntent, WindowPreferenceIntent};
use stickymd_app::interaction::ImeSignal;
use stickymd_app::ports::TrayCommand;
use stickymd_app::session::ZoomInput;

/// Only the native key observations consumed by the shell; borrows text without copying.
#[derive(Clone, Copy)]
pub(super) struct ShellKey<'a> {
    pub physical_key: PhysicalKey,
    pub state: ElementState,
    pub repeat: bool,
    pub ime_owned: bool,
    pub text: Option<&'a str>,
}

impl<H: Host> DesktopShell<H> {
    pub(super) fn handle_ime(&mut self, event: Ime) {
        if self.handle_opacity_ime(&event) || self.handle_search_ime(&event) {
            return;
        }
        if !self
            .app
            .mutation_allowed(self.preview_focused, self.shell_input_enabled)
        {
            // What a press on Preview holds is out of the input method's reach (`composition.rs`).
            if !self.app.editor.holds_composition() {
                self.app.editor.cancel_preedit();
            }
            self.sync_preedit();
            return;
        }
        #[cfg(debug_assertions)]
        match &event {
            Ime::Enabled => eprintln!("IME Enabled"),
            Ime::Disabled => eprintln!("IME Disabled"),
            Ime::Preedit(text, cursor) => {
                eprintln!("IME Preedit len={} cursor={cursor:?}", text.len());
            }
            Ime::Commit(text) => eprintln!(
                "IME Commit len={} generation={}",
                text.len(),
                self.app.coordinator().view().generation.value()
            ),
        }
        let signal = match event {
            Ime::Enabled => ImeSignal::Enabled,
            Ime::Disabled => ImeSignal::Disabled,
            Ime::Preedit(text, cursor) => ImeSignal::Preedit {
                text,
                cursor: cursor.map(|(start, end)| start..end),
            },
            Ime::Commit(text) => ImeSignal::Commit(text),
        };
        let generation = self.app.coordinator().view().generation;
        let intent = self
            .app
            .editor
            .handle_ime(signal, generation, self.timestamp_ms());
        self.sync_preedit();
        if let Some(intent) = intent {
            self.dispatch(intent);
        } else if self.app.editor.is_composing() {
            self.after_presentation_change();
        } else {
            // The IME going on or off, with the focus for one, is no caret movement: the viewport
            // stays (plan 06 #reading-position).
            self.after_caret_move();
        }
    }

    /// Esc that no input state consumed collapses the window (plan 09, last row of the Esc order).
    pub(super) fn dispatch_escape_to_window(&mut self) {
        self.dispatch_window_intent(
            stickymd_app::flow::window::state::WindowIntent::EscapePressed {
                now_ms: self.timestamp_ms(),
            },
        );
    }

    pub(super) fn handle_key(&mut self, event: KeyEvent, is_synthetic: bool) {
        self.apply_key(
            ShellKey {
                physical_key: event.physical_key,
                state: event.state,
                repeat: event.repeat,
                ime_owned: event.logical_key == Key::Named(NamedKey::Process),
                text: event.text.as_deref(),
            },
            is_synthetic,
        );
    }

    pub(super) fn apply_key(&mut self, event: ShellKey<'_>, is_synthetic: bool) {
        if is_synthetic {
            return;
        }
        // The Enter that ended an opacity field edit keeps its repeats and release (`controls.rs`).
        if self.controls.takes_commit_key_event(
            event.physical_key,
            event.state == ElementState::Pressed,
            event.repeat,
        ) {
            return;
        }
        if event.state != ElementState::Pressed {
            return;
        }
        // Windows can deliver the IME-owned key after empty preedit/commit and
        // Disabled (observed with WeType Escape). Composition state is then
        // already clear, but VK_PROCESSKEY still belongs exclusively to the IME.
        // Its physical scancode must not close Search, collapse the dock, or edit.
        if event.ime_owned {
            return;
        }
        let code = match event.physical_key {
            PhysicalKey::Code(code) => Some(code),
            PhysicalKey::Unidentified(_) => None,
        };
        // Every Esc is decided in one place, in the plan 09 order (`escape.rs`).
        if is_escape(code, self.modifiers) {
            self.handle_escape();
            return;
        }
        let shift = self.modifiers.shift_key();
        let shortcut = (self.host.keymap().shortcut_held)(self.modifiers);
        let command = (self.host.keymap().command_key)(code, self.modifiers);
        if command == Some(KeyCommand::Quit) {
            self.handle_tray_command(TrayCommand::Quit);
            return;
        }

        if code == Some(KeyCode::F6)
            && self.dispatch_persistence_intent(PersistenceIntent::ResolvePrimary)
        {
            return;
        }
        if code == Some(KeyCode::F7)
            && self.dispatch_persistence_intent(PersistenceIntent::ResolveSecondary)
        {
            return;
        }
        // Not the focus: Preview takes its keys below, and window-wide shortcuts reach it first.
        if !self.app.mutation_allowed(false, self.shell_input_enabled) {
            return;
        }
        if let Some(intent) =
            (self.host.keymap().global_persistence_shortcut)(code, shortcut, shift)
        {
            self.dispatch_persistence_intent(intent);
            return;
        }
        // A modifier this desktop leaves unbound types nothing, in a field or in the note.
        if (self.host.keymap().unbound_held)(self.modifiers) {
            return;
        }
        // The edited opacity field takes every key past this point, before Search and the note.
        if self.controls.takes_keys() {
            self.handle_opacity_key(event.physical_key, event.text, code);
            return;
        }
        if let Some(KeyCommand::OpenFind | KeyCommand::OpenReplace) = command {
            self.open_search(command == Some(KeyCommand::OpenReplace));
            return;
        }
        match (self.host.keymap().window_key)(code, shortcut, self.app.search.is_composing()) {
            Some(WindowKey::Zoom(command)) => {
                self.apply_zoom_command(command, ZoomInput::Key);
                return;
            }
            Some(WindowKey::View(mode)) => {
                self.dispatch_preview_intent(PreviewIntent::SetViewMode(mode));
                return;
            }
            None => {}
        }
        if self.handle_search_key(event.text, code, shortcut, shift) {
            return;
        }
        // An open panel is navigated from the note and Preview too.
        if self.app.search.open && code == Some(KeyCode::F3) {
            if !self.app.editor.is_composing() {
                self.navigate_search(shift);
            }
            return;
        }

        if self.preview_focused {
            self.handle_preview_key(code, command, shortcut, shift);
            return;
        }
        self.handle_note_key(code, command, shortcut, event.text);
    }

    pub(super) fn apply_zoom_command(&mut self, command: ZoomCommand, input: ZoomInput) {
        let current = self.app.config().current().content_zoom_percent;
        let next = match command {
            ZoomCommand::Step(delta) => current.stepped(delta),
            ZoomCommand::Reset => ContentZoomPercent::default(),
        };
        self.dispatch_window_preference_intent(WindowPreferenceIntent::SetContentZoom(next));
        self.app.finish_zoom_input(input);
    }
}
