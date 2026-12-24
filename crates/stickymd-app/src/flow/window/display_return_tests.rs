//! The note's own display goes missing and comes back: what brings the note back to it, and what
//! makes another display its own instead.
//!
//! plan_ref: docs/plan/09_windows_shell.md#display-return

use super::geometry::{
    MonitorGeometry, MonitorIdentity, PhysicalRect, WindowPlacement, expanded_frame,
};
use super::placement::tests::{fact, observe_at_target, placed};
use super::reducer::WindowShellCoordinator;
use super::state::{
    ANIMATION_DURATION_MS, AUTO_COLLAPSE_DELAY_MS, DockEdge, ShowReason, StableVisibility,
    VisibilityState, WindowEffect, WindowGuardSnapshot, WindowIntent,
};

const DOCKS: [Option<DockEdge>; 4] = [
    None,
    Some(DockEdge::Left),
    Some(DockEdge::Right),
    Some(DockEdge::Top),
];

fn primary() -> MonitorGeometry {
    MonitorGeometry::new(
        MonitorIdentity::new("primary"),
        PhysicalRect::new(0, 0, 1920, 1080),
        1.0,
        true,
    )
}

fn own_with(work: PhysicalRect, scale: f64) -> MonitorGeometry {
    MonitorGeometry::new(MonitorIdentity::new("own"), work, scale, false)
}

fn own() -> MonitorGeometry {
    own_with(PhysicalRect::new(-2560, -200, 2560, 1440), 1.5)
}

fn stable(edge: Option<DockEdge>) -> StableVisibility {
    edge.map_or(StableVisibility::Floating, StableVisibility::DockedExpanded)
}

fn placement() -> WindowPlacement {
    WindowPlacement::new(520.0, 680.0, Some(own().identity), 0.3, 0.7, 0.25)
}

/// A note on its own display, the second one.
fn at_home(visibility: StableVisibility) -> WindowShellCoordinator {
    WindowShellCoordinator::new(placement(), visibility, own(), true)
}

/// The displays are now `monitors`, and the host puts the window wherever it is asked to.
fn displays(
    coordinator: &mut WindowShellCoordinator,
    monitors: &[MonitorGeometry],
    now_ms: u64,
) -> Vec<WindowEffect> {
    let mut effects = coordinator.dispatch(WindowIntent::DisplayTopologyChanged {
        monitors: monitors.to_vec(),
        now_ms,
    });
    if placed(&effects).is_some() {
        let confirmed = observe_at_target(coordinator, &effects);
        effects.extend(confirmed);
    }
    effects
}

/// A note whose own display is gone, so it stands on the primary one.
fn away(visibility: StableVisibility) -> WindowShellCoordinator {
    let mut coordinator = at_home(visibility);
    displays(&mut coordinator, &[primary()], 10);
    assert_eq!(on(&coordinator), "primary");
    coordinator
}

fn on(coordinator: &WindowShellCoordinator) -> &str {
    coordinator.state().dock().monitor.identity.as_str()
}

/// One native drag or resize, from where the window really is to where it ends.
fn gesture(
    coordinator: &mut WindowShellCoordinator,
    from: PhysicalRect,
    to: PhysicalRect,
) -> Vec<WindowEffect> {
    coordinator.dispatch(WindowIntent::MoveResizeStarted { frame: Some(from) });
    release(coordinator, to, primary())
}

fn release(
    coordinator: &mut WindowShellCoordinator,
    frame: PhysicalRect,
    monitor: MonitorGeometry,
) -> Vec<WindowEffect> {
    coordinator.dispatch(WindowIntent::MoveResizeEnded);
    let mut effects = coordinator.dispatch(WindowIntent::DragEnded {
        frame,
        monitor,
        now_ms: 20,
    });
    if let Some((id, target)) = placed(&effects) {
        effects.extend(coordinator.dispatch(WindowIntent::PlacementObserved {
            id,
            observed: Ok(fact(target)),
            now_ms: 21,
        }));
    }
    effects
}

fn written(effects: &[WindowEffect]) -> Vec<(WindowPlacement, Option<DockEdge>)> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            WindowEffect::CommitPlacement {
                placement,
                dock_edge,
            } => Some((placement.clone(), *dock_edge)),
            _ => None,
        })
        .collect()
}

fn hide(coordinator: &mut WindowShellCoordinator) {
    let effects = coordinator.dispatch(WindowIntent::CloseRequested {
        now_ms: 30,
        guards: WindowGuardSnapshot::default(),
    });
    let id = effects
        .iter()
        .find_map(|effect| match effect {
            WindowEffect::HideWindow { id } => Some(*id),
            _ => None,
        })
        .expect("a hide");
    done(coordinator, id);
}

fn show(coordinator: &mut WindowShellCoordinator) {
    let effects = coordinator.dispatch(WindowIntent::ShowRequested {
        reason: ShowReason::Tray,
        now_ms: 40,
    });
    let id = effects
        .iter()
        .find_map(|effect| match effect {
            WindowEffect::ShowWindow { id } => Some(*id),
            _ => None,
        })
        .expect("a show");
    done(coordinator, id);
}

fn done(coordinator: &mut WindowShellCoordinator, id: u64) {
    coordinator.dispatch(WindowIntent::ActionCompleted {
        id,
        outcome: Ok(()),
        now_ms: 41,
    });
}

/// Place, size and edge come back, as often as the display does, and what is saved is the note's
/// own placement the whole time.
#[test]
fn the_note_goes_back_every_time_its_display_returns() {
    for edge in DOCKS {
        let mut coordinator = at_home(stable(edge));
        let home = coordinator.state().frame();
        for round in 0..3 {
            let effects = displays(&mut coordinator, &[primary()], round * 100);
            assert_eq!(on(&coordinator), "primary");
            assert!(primary().work_area.contains(coordinator.state().frame()));
            assert_eq!(written(&effects), [(placement(), edge)]);

            let effects = displays(&mut coordinator, &[primary(), own()], round * 100 + 50);
            assert_eq!(on(&coordinator), "own");
            assert_eq!(coordinator.state().frame(), home, "{edge:?}, {round}");
            assert_eq!(
                coordinator.state().visibility(),
                VisibilityState::Presented(stable(edge))
            );
            assert_eq!(written(&effects), [(placement(), edge)]);
        }
    }
}

/// The display is told by its identity alone. The place is worked out for what it is now, and a
/// size that does not fit is cut for the window only.
#[test]
fn a_display_that_returns_changed_takes_the_note_at_its_new_measure() {
    for (work, scale) in [
        (PhysicalRect::new(1920, 0, 3840, 2100), 2.0),
        (PhysicalRect::new(0, 1080, 400, 500), 1.0),
    ] {
        for edge in DOCKS {
            let mut coordinator = away(stable(edge));
            let returned = own_with(work, scale);
            let effects = displays(&mut coordinator, &[primary(), returned.clone()], 50);
            assert_eq!(
                coordinator.state().frame(),
                expanded_frame(&placement(), edge, &returned)
            );
            assert!(work.contains(coordinator.state().frame()));
            assert_eq!(written(&effects), [(placement(), edge)], "the saved size");

            let cut = coordinator.state().frame();
            if cut.width < 520 {
                coordinator.dispatch(WindowIntent::MoveResizeStarted { frame: Some(cut) });
                assert!(written(&release(&mut coordinator, cut, returned)).is_empty());
                displays(&mut coordinator, &[primary(), own()], 60);
                let home = expanded_frame(&placement(), edge, &own());
                assert_eq!(
                    coordinator.state().frame(),
                    home,
                    "a press saved the cut size"
                );
            }
        }
    }
}

/// A drag, a resize and a drop at another edge each choose the display they end on.
#[test]
fn a_move_or_resize_makes_the_stand_in_display_the_notes_own() {
    let from = away(StableVisibility::Floating).state().frame();
    let moved = PhysicalRect::new(from.x - 300, from.y + 60, from.width, from.height);
    let resized = PhysicalRect::new(from.x, from.y, from.width - 40, from.height);
    let docked = PhysicalRect::new(5, from.y, from.width, from.height);
    for (to, edge) in [
        (moved, None),
        (resized, None),
        (docked, Some(DockEdge::Left)),
    ] {
        let mut coordinator = away(StableVisibility::Floating);
        let effects = gesture(&mut coordinator, from, to);
        let saved = written(&effects);
        assert_eq!(saved.len(), 1, "{effects:?}");
        assert_eq!(saved[0].0.monitor_identity, Some(primary().identity));
        assert_eq!(saved[0].1, edge);

        let chosen = coordinator.state().frame();
        displays(&mut coordinator, &[primary(), own()], 50);
        assert_eq!(on(&coordinator), "primary");
        assert_eq!(coordinator.state().frame(), chosen);
    }
}

/// A press that moves nothing is no choice, also when the system had moved the window before it
/// or the display went missing under it.
#[test]
fn a_press_that_moves_nothing_does_not_keep_the_note_away() {
    for edge in [None, Some(DockEdge::Right)] {
        let placed_at = away(stable(edge)).state().frame();
        let elsewhere = PhysicalRect::new(300, 200, placed_at.width, placed_at.height);
        for stood_at in [placed_at, elsewhere] {
            let mut coordinator = away(stable(edge));
            assert!(written(&gesture(&mut coordinator, stood_at, stood_at)).is_empty());
            displays(&mut coordinator, &[primary(), own()], 50);
            assert_eq!(on(&coordinator), "own", "{edge:?}, {stood_at:?}");
        }

        let mut coordinator = at_home(stable(edge));
        let home = coordinator.state().frame();
        coordinator.dispatch(WindowIntent::MoveResizeStarted { frame: Some(home) });
        displays(&mut coordinator, &[primary()], 10);
        let under_the_press = coordinator.state().frame();
        release(&mut coordinator, under_the_press, primary());
        displays(&mut coordinator, &[primary(), own()], 50);
        assert_eq!(on(&coordinator), "own", "{edge:?}, lost under the press");
        assert_eq!(coordinator.state().frame(), home);
    }
}

/// One DIP is where a move starts, whatever the scale and whichever edge moved.
#[test]
fn a_move_counts_from_one_dip_on() {
    let stand_in = MonitorGeometry::new(
        MonitorIdentity::new("primary"),
        PhysicalRect::new(0, 0, 3840, 2160),
        2.0,
        true,
    );
    for (dx, dy, dw, dh) in [(1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 1, 0), (0, 0, 0, 1)] {
        for (pixels, home) in [(1, true), (2, false)] {
            let mut coordinator = at_home(StableVisibility::Floating);
            displays(&mut coordinator, std::slice::from_ref(&stand_in), 10);
            let from = coordinator.state().frame();
            let to = PhysicalRect::new(
                from.x + dx * pixels,
                from.y + dy * pixels,
                from.width + (dw * pixels) as u32,
                from.height + (dh * pixels) as u32,
            );
            coordinator.dispatch(WindowIntent::MoveResizeStarted { frame: Some(from) });
            release(&mut coordinator, to, stand_in.clone());
            displays(&mut coordinator, &[stand_in.clone(), own()], 50);
            assert_eq!(
                on(&coordinator) == "own",
                home,
                "{pixels} px, {dx} {dy} {dw} {dh}"
            );
        }
    }
}

/// Folding, revealing, hiding, showing and the always-on-top switch choose no display.
#[test]
fn nothing_but_a_move_or_resize_keeps_the_note_away() {
    let mut coordinator = away(StableVisibility::DockedExpanded(DockEdge::Left));
    let due = 10 + AUTO_COLLAPSE_DELAY_MS;
    for now_ms in [due, due + ANIMATION_DURATION_MS] {
        coordinator.dispatch(WindowIntent::Tick { now_ms });
    }
    assert_eq!(
        coordinator.state().visibility(),
        VisibilityState::Presented(StableVisibility::DockedCollapsed(DockEdge::Left))
    );
    coordinator.dispatch(WindowIntent::UserTopmostRequested {
        on: true,
        now_ms: due + 200,
    });
    hide(&mut coordinator);
    show(&mut coordinator);
    assert_eq!(on(&coordinator), "primary");
    displays(&mut coordinator, &[primary(), own()], due + 300);
    assert_eq!(on(&coordinator), "own");
    assert_eq!(coordinator.state().dock().edge, Some(DockEdge::Left));
}

/// In the tray the note stays hidden, and the next show is on its own display.
#[test]
fn a_hidden_note_is_shown_on_its_display_after_the_return() {
    for edge in DOCKS {
        let mut coordinator = at_home(stable(edge));
        let home = coordinator.state().frame();
        hide(&mut coordinator);
        for monitors in [&[primary()][..], &[primary(), own()][..]] {
            let effects = displays(&mut coordinator, monitors, 35);
            assert!(written(&effects).is_empty());
            assert!(matches!(
                coordinator.state().visibility(),
                VisibilityState::HiddenToTray { .. }
            ));
        }
        show(&mut coordinator);
        assert_eq!(on(&coordinator), "own");
        assert_eq!(coordinator.state().frame(), home);
    }
}

/// A return in the middle of the folding ends it: the note is out on its own display, then folds.
#[test]
fn a_return_during_an_animation_opens_the_note_at_home_and_folds_it() {
    let mut coordinator = away(StableVisibility::DockedExpanded(DockEdge::Right));
    let due = 10 + AUTO_COLLAPSE_DELAY_MS;
    coordinator.dispatch(WindowIntent::Tick { now_ms: due });
    let half = due + ANIMATION_DURATION_MS / 2;
    coordinator.dispatch(WindowIntent::Tick { now_ms: half });
    assert!(matches!(
        coordinator.state().visibility(),
        VisibilityState::Animating(_)
    ));
    displays(&mut coordinator, &[primary(), own()], half);
    assert_eq!(on(&coordinator), "own");
    assert_eq!(
        coordinator.state().visibility(),
        VisibilityState::Presented(StableVisibility::DockedExpanded(DockEdge::Right))
    );
    let due = half + AUTO_COLLAPSE_DELAY_MS;
    for now_ms in [due, due + ANIMATION_DURATION_MS] {
        coordinator.dispatch(WindowIntent::Tick { now_ms });
    }
    assert_eq!(
        coordinator.state().visibility(),
        VisibilityState::Presented(StableVisibility::DockedCollapsed(DockEdge::Right))
    );
}

/// A drag that is running when the display returns decides by where it ends.
#[test]
fn a_drag_running_at_the_return_decides_by_its_end() {
    for (end, monitor) in [
        (PhysicalRect::new(700, 300, 520, 680), primary()),
        (PhysicalRect::new(-1500, 300, 780, 1020), own()),
    ] {
        let mut coordinator = away(StableVisibility::Floating);
        let from = coordinator.state().frame();
        coordinator.dispatch(WindowIntent::MoveResizeStarted { frame: Some(from) });
        displays(&mut coordinator, &[primary(), own()], 15);
        let effects = release(&mut coordinator, end, monitor.clone());
        assert_eq!(
            written(&effects)[0].0.monitor_identity,
            Some(monitor.identity.clone())
        );
        displays(&mut coordinator, &[primary(), own()], 50);
        assert_eq!(on(&coordinator), monitor.identity.as_str());
    }
}
