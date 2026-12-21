//! Confirms that a sampled instance is in the state its case names.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-module-qualification

use super::super::*;
use crate::resource_plan::readings::{ZoomKey, wrote_loaded_state, zoom_step};
use crate::window_control::{PrimaryDockEdge, WindowHandle};

pub(super) fn confirm_shell(
    window: WindowHandle,
    expected: ShellStateExpectation,
    label: &str,
) -> Result<(), String> {
    judge(&observe_shell(window)?, expected, label)
}

fn judge(
    observed: &ShellObservation,
    expected: ShellStateExpectation,
    label: &str,
) -> Result<(), String> {
    // Shown on screen, not only marked visible: a window collapsed to its edge strip is also
    // visible, and so is a minimized one, which Windows keeps at x = -32000. It need not hold
    // still between two looks, as a window at its edge must.
    const MINIMIZED_X: i32 = -32_000;
    let in_state = match expected {
        ShellStateExpectation::Visible => {
            observed.visible
                && observed.rect.x > MINIMIZED_X
                && ![
                    PrimaryDockEdge::Left,
                    PrimaryDockEdge::Right,
                    PrimaryDockEdge::Top,
                ]
                .into_iter()
                .any(|edge| {
                    shell_matches(observed, ShellStateExpectation::PrimaryEdgeCollapsed(edge))
                })
        }
        _ => shell_matches(observed, expected),
    };
    if in_state {
        Ok(())
    } else {
        Err(format!(
            "{label} was sampled outside its state: expected={expected:?} actual={}",
            format_shell_observation(observed)
        ))
    }
}

pub(super) fn press(window: WindowHandle, key: ZoomKey) -> Result<(), String> {
    match key {
        ZoomKey::In => crate::window_control::press_zoom_in(window),
        ZoomKey::Out => crate::window_control::press_zoom_out(window),
    }
}

/// One zoom step makes the product write the configuration it runs with. It changes what is
/// shown, so it comes after the last reading of a process.
pub(super) fn confirm_loaded(
    program_directory: &Path,
    window: WindowHandle,
    view: &str,
    percent: u16,
) -> Result<(), String> {
    let (key, zoom) = zoom_step(percent);
    crate::window_control::focus_window(window)?;
    press(window, key)?;
    let path = program_directory.join("note/config.toml");
    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        if let Ok(config) = fs::read_to_string(&path)
            && wrote_loaded_state(&config, view, zoom)?
        {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(25));
    }
    Err(format!(
        "{view} at {percent}% was not confirmed: one zoom step wrote no {zoom}% to {} within {} seconds",
        path.display(),
        START_TIMEOUT.as_secs()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window_control::{
        CursorFacts, LayeredAlpha, WindowActivationFacts, WindowRect, WindowStyleFacts,
    };

    #[test]
    fn a_window_that_reappears_or_expands_ends_the_sample() {
        let at = |visible, x| ShellObservation {
            visible,
            rect: WindowRect {
                x,
                y: 0,
                width: 520,
                height: 680,
            },
            work: WindowRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1040,
            },
            activation: WindowActivationFacts {
                foreground: false,
                active: false,
                focused: false,
                captured: false,
            },
            cursor: CursorFacts {
                x: 1900,
                y: 20,
                inside_window: false,
            },
            style: WindowStyleFacts {
                tool_window: true,
                app_window: false,
                no_activate: false,
                transparent: false,
            },
            topmost: false,
            alpha: LayeredAlpha {
                layered: false,
                alpha: None,
            },
            title: "StickyMD".into(),
            stable_geometry: true,
        };
        let hidden = ShellStateExpectation::Hidden;
        judge(&at(false, 0), hidden, "hidden-to-tray").unwrap();
        let shown = judge(&at(true, 0), hidden, "hidden-to-tray").unwrap_err();
        assert!(shown.contains("hidden-to-tray"));
        let collapsed = ShellStateExpectation::PrimaryEdgeCollapsed(PrimaryDockEdge::Left);
        judge(&at(true, -514), collapsed, "docked-collapsed").unwrap();
        assert!(judge(&at(true, 0), collapsed, "docked-collapsed").is_err());
        let visible = ShellStateExpectation::Visible;
        judge(&at(true, 0), visible, "visible-source").unwrap();
        assert!(judge(&at(false, 0), visible, "visible-source").is_err());
        // Collapsed to a strip, or minimized: both keep the native visible flag.
        assert!(judge(&at(true, -514), visible, "visible-source").is_err());
        assert!(judge(&at(true, -32_000), visible, "visible-source").is_err());
    }
}
