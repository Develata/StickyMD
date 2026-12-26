//! The native caret overlay under the panels that float over the Source pane.
//!
//! plan_ref: docs/plan/09_windows_shell.md#windows-adapter-mapping

use stickymd_core::Selection;
use stickymd_render::source::SourceProjection;
use winit::dpi::PhysicalSize;

use super::headless_tests::{HeadlessApp, fixture};
use crate::frame::SoftwareSurface;

const VIEW: PhysicalSize<u32> = PhysicalSize::new(760, 480);

/// A caret position whose rectangle meets `panel`, or lies below it.
fn caret_at(app: &HeadlessApp, panel: [f32; 4], inside: bool) -> Selection {
    let pane = app.view_geometry().unwrap().source.unwrap();
    let [x, y, width, height] = panel;
    let projection = app.projection.as_ref().unwrap();
    (0..app.app.coordinator.snapshot().text.len())
        .find(|byte| {
            projection.caret_rect(*byte).is_some_and(|caret| {
                let (left, top) = (pane.x as f32 + caret.x, pane.y as f32 + caret.y);
                if inside {
                    left > x && left + 4.0 < x + width && top < y + height && top + caret.height > y
                } else {
                    top > y + height + 2.0
                }
            })
        })
        .map(Selection::caret)
        .expect("the text reaches there")
}

/// The overlay inverts what is under it, so under Search or the opacity popup it stays off; beside
/// them, and once they close, it shows. Either can be open while the note has the keyboard.
#[test]
fn the_native_caret_stays_off_search_and_the_opacity_popup() {
    let mut app = fixture(&"x".repeat(3_000));
    app.host.presents_frames = true;
    app.headless_view = Some((VIEW, 1.0));
    app.surface = Some(SoftwareSurface::for_host(VIEW.width, VIEW.height).unwrap());
    let snapshot = app.app.coordinator.snapshot();
    app.projection = Some(SourceProjection::new(
        &snapshot,
        VIEW.width,
        VIEW.height,
        1.0,
    ));
    app.configure_viewports();
    app.sync_control_layout();
    assert!(app.draw_frame(None), "the frame lays the lines out");

    let popup = app.control_layout.as_ref().unwrap().opacity_popup;
    let popup = [popup.x, popup.y, popup.width, popup.height].map(|value| value as f32);
    let search = app.search_layout().unwrap().panel_bounds();
    for (panel, is_search) in [(search, true), (popup, false)] {
        let mut shows = |inside: bool, open: bool| {
            if is_search {
                app.app.search.open = open;
                app.app.search.yield_keyboard();
            } else {
                app.controls.opacity_popup_open = open;
            }
            app.app.editor.focused = true;
            app.app.editor.caret_visible = true;
            app.app.editor.selection = caret_at(&app, panel, inside);
            app.sync_native_caret_overlay().unwrap();
            app.native_caret_overlay.is_some()
        };
        assert!(!shows(true, true), "over the panel, search {is_search}");
        assert!(shows(false, true), "below the panel, search {is_search}");
        assert!(shows(true, false), "closed, search {is_search}");
    }
}
