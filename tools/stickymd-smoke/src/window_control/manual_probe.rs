//! Read-only native facts for the manual recorder; no input or window mutation.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#manual-observation-log

use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) struct State {
    pub(crate) visible: bool,
    pub(crate) minimized: bool,
    pub(crate) collapsed: bool,
    pub(crate) expanded: bool,
    pub(crate) activated: bool,
}

pub(crate) fn state(hwnd: WindowHandle, monitors: &[Monitor]) -> Result<State, String> {
    let rect = window_rect(hwnd)?;
    let visible = is_visible(hwnd)?;
    let minimized = is_iconic(hwnd)?;
    // The product's 2 DIP sensor strip at this window's DPI (plan 09 #dock-auto-hide).
    let strip = crate::dock_strip::strip_pixels(window_dpi(hwnd));
    let right = i64::from(rect.x) + i64::from(rect.width);
    let bottom = i64::from(rect.y) + i64::from(rect.height);
    let works: Vec<_> = monitors.iter().map(|monitor| monitor.work.into()).collect();
    let collapsed = crate::dock_strip::collapsed_on(rect.into(), &works, strip);
    let expanded = visible
        && !minimized
        && monitors.iter().any(|m| {
            rect.x >= m.work.x
                && rect.y >= m.work.y
                && right <= i64::from(m.work.x) + i64::from(m.work.width)
                && bottom <= i64::from(m.work.y) + i64::from(m.work.height)
        });
    let activation = activation_facts(hwnd)?;
    Ok(State {
        visible,
        minimized,
        collapsed,
        expanded,
        activated: activation.foreground && activation.active && activation.focused,
    })
}
