//! A host that reads the system's theme (Windows) is believed over the window, whose own answer can
//! be an old one; what it reads reaches the paint once, and only while System is chosen.
//!
//! plan_ref: docs/plan/09_windows_shell.md#theme-opacity-and-content-zoom

use stickymd_app::config::{ThemeMode, ViewMode};
use stickymd_app::instruction::WindowPreferenceIntent;
use stickymd_render::source::SourceProjection;
use winit::dpi::PhysicalSize;
use winit::window::Theme;

use super::presentation::PendingRedraw;
use super::window_runtime::window_theme;
use crate::frame::SoftwareSurface;
use crate::host::HostSignal;
use crate::shell::headless_tests::{HeadlessApp, fixture};

const VIEW: PhysicalSize<u32> = PhysicalSize::new(900, 600);

/// A shown Split view on a light desktop whose host reads the system's theme, with nothing pending.
fn shown(preference: ThemeMode) -> HeadlessApp {
    let mut app = fixture("start\n");
    app.app
        .config
        .update(|config| {
            config.view_mode = ViewMode::Split;
            config.theme = preference;
        })
        .unwrap();
    app.host.system_theme = Some(Theme::Light);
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
    app.request_preview_relayout();
    app.pending_redraw = PendingRedraw::Full;
    assert!(app.draw_frame(None));
    app.pending_redraw = PendingRedraw::None;
    app
}

/// The system's theme changes and the host says so.
fn system_turns(app: &mut HeadlessApp, theme: Theme) {
    app.host.system_theme = Some(theme);
    app.handle_host_signal(HostSignal::SystemThemeChanged);
}

fn preview_jobs(app: &HeadlessApp) -> u64 {
    app.app
        .preview_worker
        .as_ref()
        .map_or(0, |worker| worker.metrics().unwrap().submitted)
}

/// Draws what is pending and tells whether the paper of the source pane is dark.
fn paints_dark(app: &mut HeadlessApp) -> bool {
    assert!(app.draw_frame(None));
    let paper = app
        .surface
        .as_ref()
        .unwrap()
        .pixmap()
        .pixel(VIEW.width / 4, VIEW.height - 40)
        .unwrap();
    paper.red() < 128
}

#[test]
fn a_changed_system_theme_is_painted_while_system_is_chosen() {
    let mut app = shown(ThemeMode::System);
    assert!(!paints_dark(&mut app));
    for theme in [Theme::Dark, Theme::Light] {
        let jobs = preview_jobs(&app);
        system_turns(&mut app, theme);
        assert_eq!(app.pending_redraw, PendingRedraw::Full, "{theme:?}");
        assert_eq!(preview_jobs(&app), jobs + 1, "{theme:?}");
        assert_eq!(paints_dark(&mut app), theme == Theme::Dark);
    }
}

#[test]
fn a_chosen_light_or_dark_theme_ignores_the_system() {
    for preference in [ThemeMode::Light, ThemeMode::Dark] {
        let mut app = shown(preference);
        for theme in [Theme::Dark, Theme::Light] {
            let jobs = preview_jobs(&app);
            system_turns(&mut app, theme);
            assert_eq!(app.pending_redraw, PendingRedraw::None, "{preference:?}");
            assert_eq!(preview_jobs(&app), jobs, "{preference:?}");
            assert_eq!(paints_dark(&mut app), preference == ThemeMode::Dark);
        }
    }
}

/// One switch can send several messages, and other settings send the same one.
#[test]
fn the_same_system_theme_again_paints_nothing() {
    let mut app = shown(ThemeMode::System);
    system_turns(&mut app, Theme::Dark);
    app.pending_redraw = PendingRedraw::None;
    let jobs = preview_jobs(&app);
    system_turns(&mut app, Theme::Dark);
    app.apply_system_theme(Some(Theme::Dark));
    assert_eq!(app.pending_redraw, PendingRedraw::None);
    assert_eq!(preview_jobs(&app), jobs);
}

/// The window can report the previous theme, after the host's signal or before it.
#[test]
fn the_window_does_not_overrule_the_theme_the_host_reads() {
    let mut app = shown(ThemeMode::System);
    system_turns(&mut app, Theme::Dark);
    app.pending_redraw = PendingRedraw::None;
    app.apply_system_theme(Some(Theme::Light));
    assert!(app.resolved_dark_theme());
    assert_eq!(app.pending_redraw, PendingRedraw::None);

    app.host.system_theme = Some(Theme::Light);
    app.apply_system_theme(Some(Theme::Dark));
    assert!(!app.resolved_dark_theme());
    assert_eq!(app.pending_redraw, PendingRedraw::Full);
}

/// The host is asked again when System is chosen, so a change it never signalled still counts.
#[test]
fn choosing_system_takes_the_theme_the_host_reads_now() {
    for preference in [ThemeMode::Light, ThemeMode::Dark] {
        let mut app = shown(preference);
        app.host.system_theme = Some(Theme::Dark);
        app.dispatch_window_preference_intent(WindowPreferenceIntent::SetTheme(ThemeMode::System));
        assert!(app.resolved_dark_theme(), "{preference:?}");
        assert_eq!(app.pending_redraw, PendingRedraw::Full, "{preference:?}");
        assert!(paints_dark(&mut app), "{preference:?}");
    }
}

/// macOS leaves the theme to its window.
#[test]
fn a_host_that_reads_no_theme_leaves_it_to_the_window() {
    let mut app = shown(ThemeMode::System);
    app.host.system_theme = None;
    app.apply_system_theme(Some(Theme::Dark));
    assert!(app.resolved_dark_theme());
    assert_eq!(app.pending_redraw, PendingRedraw::Full);

    // Nobody says what the theme is now, so it stays.
    app.pending_redraw = PendingRedraw::None;
    app.handle_host_signal(HostSignal::SystemThemeChanged);
    assert!(app.resolved_dark_theme());
    assert_eq!(app.pending_redraw, PendingRedraw::None);
}

#[test]
fn a_window_gets_the_chosen_theme_or_the_one_the_host_read() {
    for read in [None, Some(Theme::Light), Some(Theme::Dark)] {
        assert_eq!(window_theme(ThemeMode::Light, read), Some(Theme::Light));
        assert_eq!(window_theme(ThemeMode::Dark, read), Some(Theme::Dark));
        assert_eq!(window_theme(ThemeMode::System, read), read);
    }
}
