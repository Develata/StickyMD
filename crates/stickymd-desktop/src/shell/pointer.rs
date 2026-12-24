//! Pointer input translation for the interaction shell: presses, the cursor, moves and the wheel
//! over the note, Preview, Search and the scrollbars. The keyboard is `input.rs`.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor

use stickymd_app::interaction::SelectionUnit;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};

use super::DesktopShell;
#[cfg(test)]
use super::shell_pins_tests::PressRoute;
use crate::host::Host;
use crate::input::ZoomCommand;
use crate::preview::{meaningful_preview_drag, pane_local};
use crate::scroll::ScrollPane;
use stickymd_app::session::ZoomInput;

impl<H: Host> DesktopShell<H> {
    pub(super) fn handle_mouse_button(&mut self, state: ElementState, button: MouseButton) {
        self.route_mouse_button(state, button);
        // After everything the release does with the frame on screen, which this makes stale, and
        // whichever way it was routed.
        if state == ElementState::Released && button == MouseButton::Left {
            self.write_held_composition();
        }
    }

    fn route_mouse_button(&mut self, state: ElementState, button: MouseButton) {
        // A rail press owns the pointer until its release, whatever lies under it by then.
        if state == ElementState::Released
            && button == MouseButton::Left
            && self.release_copy_rail()
        {
            return;
        }
        // Only presses on the note follow on each other: any other one in between starts them over.
        let source_clicks = match state {
            ElementState::Pressed => std::mem::take(&mut self.source_clicks),
            ElementState::Released => Default::default(),
        };
        // A press whose release never arrived is dropped, so no later release copies for it.
        if state == ElementState::Pressed && button == MouseButton::Left {
            self.copy_rail.press = None;
        }
        if state == ElementState::Released
            && self.preview_horizontal.drag.is_some()
            && self.handle_horizontal_button(state, button)
        {
            return;
        }
        if state == ElementState::Released
            && self.scrollbars.drag.is_some()
            && self.handle_scrollbar_button(state, button)
        {
            return;
        }
        if self.handle_shell_mouse_button(state, button) {
            return;
        }
        // The bar is drawn over Search and the panes, under the toolbar's popup, so it takes a
        // press in that order; its buttons answer a waiting decision before the edit guards, as F6
        // and F7 do.
        if state == ElementState::Pressed && self.press_notice_bar(button == MouseButton::Left) {
            return;
        }
        if self.handle_search_mouse_button(state, button) {
            return;
        }
        if !self.window_accepts_editor_mutation() {
            // The release still ends a selection drag, so none outlives its button.
            if state == ElementState::Released && button == MouseButton::Left {
                self.end_selection_drags();
            }
            return;
        }
        if self.handle_scrollbar_button(state, button)
            || self.handle_horizontal_button(state, button)
        {
            press_probe!(self, PressRoute::Scroll);
            return;
        }
        if button != MouseButton::Left {
            return;
        }
        match state {
            ElementState::Pressed => {
                if self.preview_at_cursor().is_some() {
                    // A rail takes the press before a selection can start (plan 06
                    // #preview-copy-rail); either way the press gives Preview the keyboard.
                    press_probe!(
                        self,
                        if self.copy_rail_under_pointer().is_some() {
                            PressRoute::CopyRail
                        } else {
                            PressRoute::Preview
                        }
                    );
                    self.preview_focused = true;
                    self.hold_composition();
                    self.yield_search_keyboard();
                    self.sync_ime_allowed();
                    if !self.press_copy_rail() {
                        self.press_preview_selection();
                    }
                    return;
                }
                // Only a press on the Source pane gives the note the keyboard; one that lands on no
                // pane (outside the client area while the mouse is captured) changes no focus.
                let Some(source_position) = self.source_local_cursor() else {
                    return;
                };
                press_probe!(self, PressRoute::Source);
                self.preview_focused = false;
                self.yield_search_keyboard();
                self.sync_ime_allowed();
                // A press that ends a composition is a single one, whatever came before it.
                if self.app.editor.is_composing() {
                    self.press_source_after_composition(source_position);
                } else {
                    self.source_clicks = source_clicks;
                    self.end_settling_press();
                    self.press_source_selection(source_position);
                }
            }
            ElementState::Released => {
                if self.preview_dragging {
                    self.release_preview_selection();
                }
                self.end_selection_drags();
            }
        }
    }

    /// Sets the cursor again when what lies under a still pointer changes (the opacity popup
    /// opening or closing), only while the pointer is over the window: the cursor is shared and
    /// belongs to the window under the pointer (Microsoft `SetCursor`).
    pub(super) fn refresh_cursor(&self) {
        if self.pointer_inside_window {
            #[cfg(test)]
            self.cursor_refreshes.set(self.cursor_refreshes.get() + 1);
            self.apply_cursor();
        }
    }

    /// The cursor for what lies under the pointer.
    pub(super) fn cursor_at_pointer(&self) -> winit::window::CursorIcon {
        self.shell_cursor_icon()
            .or_else(|| self.notice_bar_cursor())
            .or_else(|| {
                self.scrollbar_gutter_at_cursor()
                    .map(|_| winit::window::CursorIcon::Default)
            })
            .or_else(|| {
                self.copy_rail_under_pointer()
                    .map(|_| winit::window::CursorIcon::Pointer)
            })
            .unwrap_or_else(|| self.cursor_icon_for_position(self.cursor_position))
    }

    /// Sets the cursor for what lies under the pointer.
    fn apply_cursor(&self) {
        let cursor = self.cursor_at_pointer();
        if let Some(window) = &self.window {
            window.set_cursor(cursor);
        }
    }

    pub(super) fn handle_cursor_moved(&mut self, position: PhysicalPosition<f64>) {
        self.cursor_position = position;
        self.track_cursor_moved(position);
        // After every other reaction to the move, so the hover reads the state they left.
        self.refresh_copy_rail_hover();
        self.refresh_formula_hint();
    }

    fn track_cursor_moved(&mut self, position: PhysicalPosition<f64>) {
        // First, so no handler below that ends the move early can hide a drag past the threshold.
        let rail_press = self.move_copy_rail_press(position);
        if self.handle_shell_cursor_moved(position) {
            return;
        }
        if self.handle_horizontal_cursor() || self.handle_scrollbar_cursor() {
            return;
        }
        self.apply_cursor();
        if rail_press {
            return;
        }
        // A selection drag ends once the window takes no edits, so a stuck one cannot extend.
        if (self.preview_dragging || self.app.editor.dragging_selection)
            && !self.window_accepts_editor_mutation()
        {
            self.end_selection_drags();
            return;
        }
        // The formula error the title and the hint show is derived from the pointer and the current frame when
        // the event pass ends (`update_window_title`), so it cannot outlive either.
        if self.preview_dragging {
            if let Some(start) = self.preview_press_position {
                let scale = self
                    .window
                    .as_ref()
                    .map_or(1.0, |window| window.scale_factor());
                self.preview_drag_moved |= meaningful_preview_drag(start, position, scale);
            }
            self.extend_preview_selection(position);
            self.track_drag_autoscroll();
            return;
        }
        if self.app.editor.dragging_selection && !self.press_still_settles(position) {
            self.extend_source_selection(position);
            self.track_drag_autoscroll();
        }
    }

    pub(super) fn handle_scroll(&mut self, delta: MouseScrollDelta) {
        if (self.host.keymap().shortcut_held)(self.modifiers) {
            let dpi = self
                .window
                .as_ref()
                .map_or(1.0, |window| window.scale_factor());
            let steps = self.zoom_wheel.push(delta, dpi);
            if steps != 0 {
                let delta =
                    (steps.saturating_mul(5)).clamp(i32::from(i16::MIN), i32::from(i16::MAX));
                self.apply_zoom_command(ZoomCommand::Step(delta as i16), ZoomInput::Wheel);
            }
            return;
        }
        if self.scroll_preview_horizontally(delta) {
            return;
        }
        let pixels = match delta {
            MouseScrollDelta::LineDelta(_, lines) => -lines * WHEEL_LINE_PIXELS,
            MouseScrollDelta::PixelDelta(position) => -position.y as f32,
        };
        let pane = if self.preview_at_cursor().is_some()
            || self.scrollbar_gutter_at_cursor() == Some(ScrollPane::Preview)
        {
            ScrollPane::Preview
        } else {
            ScrollPane::Source
        };
        self.scroll_pane_by(pane, pixels);
    }

    /// One press puts the caret, two select the word and three the line under the pointer; the drag
    /// that may follow extends by the same unit (plan 07 #common-editing). Shift extends the
    /// selection there is and counts for nothing.
    fn press_source_selection(&mut self, (x, y): (f32, f32)) {
        let Some(projection) = &self.projection else {
            return;
        };
        let hit = projection.hit_test(x, y);
        let under = projection.character_under(hit, x, y);
        let extend = self.modifiers.shift_key();
        let unit = if extend {
            self.source_clicks.reset();
            SelectionUnit::Character
        } else {
            let (now, scale) = (self.timestamp_ms(), self.shell_dpi().unwrap_or(1.0));
            self.source_clicks.press(now, self.cursor_position, scale)
        };
        let (editor, text) = self.app.editor_over_text();
        editor.press_selection(text, (hit, under), unit, extend);
        if unit == SelectionUnit::Character {
            self.after_presentation_change();
        } else {
            // What was pressed is on screen; the selection's end may be the next line's start,
            // and showing it would move the text from under the pointer.
            self.after_caret_move();
        }
    }

    fn source_local_cursor(&self) -> Option<(f32, f32)> {
        self.source_local_position(self.cursor_position)
    }

    fn source_local_position(&self, position: PhysicalPosition<f64>) -> Option<(f32, f32)> {
        pane_local(self.view_geometry()?.source?, position)
    }
}

/// How far one wheel line, or one arrow key in Preview, scrolls.
pub(super) const WHEEL_LINE_PIXELS: f32 = 48.0;

#[derive(Debug, Default)]
pub(super) struct ZoomWheelAccumulator {
    units: f64,
}

impl ZoomWheelAccumulator {
    const UNITS_PER_NOTCH: f64 = 120.0;

    fn push(&mut self, delta: MouseScrollDelta, dpi_scale: f64) -> i32 {
        self.units += match delta {
            MouseScrollDelta::LineDelta(_, lines) => f64::from(lines) * Self::UNITS_PER_NOTCH,
            MouseScrollDelta::PixelDelta(position) => position.y / dpi_scale.max(0.5),
        };
        let steps = (self.units / Self::UNITS_PER_NOTCH).trunc() as i32;
        self.units -= f64::from(steps) * Self::UNITS_PER_NOTCH;
        steps
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::ZoomWheelAccumulator;
    use winit::dpi::PhysicalPosition;
    use winit::event::MouseScrollDelta;

    #[test]
    fn phase10_high_resolution_wheel_is_deterministic() {
        let mut accumulator = ZoomWheelAccumulator::default();
        for _ in 0..3 {
            assert_eq!(
                accumulator.push(
                    MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 30.0)),
                    1.0,
                ),
                0
            );
        }
        assert_eq!(
            accumulator.push(
                MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, 30.0)),
                1.0,
            ),
            1
        );
        assert_eq!(
            accumulator.push(MouseScrollDelta::LineDelta(0.0, -0.5), 1.0),
            0
        );
        assert_eq!(
            accumulator.push(MouseScrollDelta::LineDelta(0.0, -0.5), 1.0),
            -1
        );
    }
}
