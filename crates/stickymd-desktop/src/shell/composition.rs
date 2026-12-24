//! What the shell does when the user leaves a composition in the note: the text it shows stays in
//! the note, and the press that ended it still lands on what it was aimed at.
//!
//! A composition is painted over the text and moves none of it, so a press is matched against the
//! text as it was on screen, and the place it found is moved by what the write then changed.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#composition-kept

use stickymd_app::interaction::SelectionUnit;
use winit::dpi::PhysicalPosition;

use super::DesktopShell;
use crate::host::Host;
use crate::preview::meaningful_preview_drag;

/// Where a press that ends a composition was aimed, relative to what the composition replaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PressTarget {
    /// At this byte, before the composition: the write leaves it alone.
    Before(usize),
    /// This many bytes past what the composition replaces, so past the new text. Zero is its end,
    /// where a press on replaced text goes as well.
    After(usize),
    /// On the composed text itself.
    OnText,
}

impl<H: Host> DesktopShell<H> {
    /// The input method gives the note's composition up and its text stays shown, for
    /// `write_held_composition` to write. Comes before the IME is turned off.
    pub(super) fn hold_composition(&mut self) {
        self.with_session(|app, _, out| app.hold_composition(out));
    }

    /// Ends the note's composition, if there is one, and keeps its text in the note. `true` when
    /// the text then stands there.
    pub(super) fn commit_composition(&mut self) -> bool {
        let mut written = false;
        if self.app.editor.is_composing() {
            self.with_session(|app, _, out| written = app.commit_composition(out));
            // The composition held the window open.
            self.refresh_window_guards();
        }
        written
    }

    /// Writes what a press on Preview held. The press has ended, or was cut short.
    pub(super) fn write_held_composition(&mut self) {
        if self.app.editor.holds_composition() {
            self.commit_composition();
        }
    }

    /// Drops the note's composition, a held one too: a key cancelled it, or the input it would be
    /// written by is gone.
    pub(super) fn drop_composition(&mut self) {
        self.with_session(|app, _, out| app.cancel_composition(out));
        self.sync_preedit();
    }

    /// A press on the note that ends its composition: a single one. The viewport stays, and until
    /// the pointer moves as far as a drag does the press selects nothing, since the write may have
    /// moved the text from under it.
    pub(super) fn press_source_after_composition(&mut self, at: (f32, f32)) {
        let target = self.press_target(at);
        // Text that was dropped moved nothing: the press lands where it is.
        let written = self.commit_composition();
        let end = self.app.editor.selection.active.byte;
        let hit = match (target, &self.projection) {
            (Some(PressTarget::Before(byte)), _) if written => byte,
            (Some(PressTarget::After(distance)), _) if written => end + distance,
            (_, Some(projection)) => projection.hit_test(at.0, at.1),
            (_, None) => end,
        };
        let extend = self.modifiers.shift_key();
        let (editor, text) = self.app.editor_over_text();
        editor.press_selection(text, (hit, hit), SelectionUnit::Character, extend);
        self.settling_press = Some(self.cursor_position);
        self.after_caret_move();
    }

    fn press_target(&mut self, (x, y): (f32, f32)) -> Option<PressTarget> {
        let projection = self.projection.as_mut()?;
        let replaced = projection.preedit()?.replacement;
        if let Some(text) = projection.preedit_rect()
            && (text.y..text.y + text.height).contains(&y)
        {
            let end = text.x + text.width;
            if (text.x..end).contains(&x) {
                return Some(PressTarget::OnText);
            }
            // It covers the rest of its row, which nobody aims at in the blank past it.
            if x >= end && projection.row_end(y).is_some_and(|row| row <= end) {
                return Some(PressTarget::After(0));
            }
        }
        let byte = projection.hit_test(x, y);
        // At the very place of the composition only the pointer tells its two sides apart: past
        // the end of a line and below the note, the nearest boundary is that place too.
        let before = byte < replaced.start()
            || byte == replaced.start()
                && projection
                    .caret_rect(byte)
                    .is_some_and(|caret| y < caret.y || y < caret.y + caret.height && x < caret.x);
        Some(if before {
            PressTarget::Before(byte)
        } else {
            PressTarget::After(byte.saturating_sub(replaced.end()))
        })
    }

    /// Whether the press that ended a composition is still a click at `position`.
    pub(super) fn press_still_settles(&mut self, position: PhysicalPosition<f64>) -> bool {
        let Some(start) = self.settling_press else {
            return false;
        };
        let scale = self.shell_dpi().unwrap_or(1.0);
        let settles = !meaningful_preview_drag(start, position, scale);
        if !settles {
            self.end_settling_press();
        }
        settles
    }

    /// The press is over, or was no click: the pointer selects again.
    pub(super) fn end_settling_press(&mut self) {
        self.settling_press = None;
    }
}
