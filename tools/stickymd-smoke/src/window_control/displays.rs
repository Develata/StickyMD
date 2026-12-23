//! Native display bounds and work areas, shared by the Windows smoke probes.
//! plan_ref: docs/plan/09_windows_shell.md#platform-adapter-boundary

use super::{NativeRect, WindowRect};

#[repr(C)]
struct MonitorInfo {
    size: u32,
    monitor: NativeRect,
    work: NativeRect,
    flags: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumDisplayMonitors(
        dc: isize,
        clip: *const NativeRect,
        callback: unsafe extern "system" fn(isize, isize, *mut NativeRect, isize) -> i32,
        data: isize,
    ) -> i32;
    fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Monitor {
    pub(crate) primary: bool,
    pub(crate) bounds: WindowRect,
    pub(crate) work: WindowRect,
}

pub(crate) fn monitors() -> Result<Vec<Monitor>, String> {
    let mut found: Result<Vec<Monitor>, String> = Ok(Vec::new());
    // SAFETY: callback is synchronous; its context is exclusively borrowed until return.
    if unsafe { EnumDisplayMonitors(0, std::ptr::null(), collect, (&raw mut found) as isize) } == 0
    {
        return Err(found
            .err()
            .unwrap_or_else(|| "cannot enumerate display rectangles".to_owned()));
    }
    let mut monitors = found?;
    monitors.sort_by_key(|monitor| (monitor.bounds.x, monitor.bounds.y));
    if monitors.is_empty()
        || monitors.len() > 16
        || monitors.iter().filter(|m| m.primary).count() != 1
    {
        return Err("display topology has no unique primary or exceeds 16 monitors".to_owned());
    }
    Ok(monitors)
}

unsafe extern "system" fn collect(handle: isize, _: isize, _: *mut NativeRect, data: isize) -> i32 {
    // SAFETY: data is the live Result<Vec<Monitor>, String> supplied to this enumeration.
    let result = unsafe { &mut *(data as *mut Result<Vec<Monitor>, String>) };
    let mut info = MonitorInfo {
        size: std::mem::size_of::<MonitorInfo>() as u32,
        monitor: NativeRect::default(),
        work: NativeRect::default(),
        flags: 0,
    };
    // SAFETY: the enumerated monitor is live and info has the advertised Win32 layout.
    if unsafe { GetMonitorInfoW(handle, &raw mut info) } == 0 {
        *result = Err("cannot read enumerated display rectangle".to_owned());
        return 0;
    }
    let rect = |r: NativeRect| WindowRect {
        x: r.left,
        y: r.top,
        width: r.right.saturating_sub(r.left).max(0) as u32,
        height: r.bottom.saturating_sub(r.top).max(0) as u32,
    };
    if let Ok(monitors) = result {
        monitors.push(Monitor {
            primary: info.flags & 1 != 0,
            bounds: rect(info.monitor),
            work: rect(info.work),
        });
        if monitors.len() > 16 {
            *result = Err("more than 16 displays".to_owned());
            return 0;
        }
    }
    1
}
