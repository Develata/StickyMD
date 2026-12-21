//! Native facts for resource comparisons on a smoke-owned disposable child only.
//! plan_ref: docs/plan/10_performance_reliability.md#initial-engineering-targets

use super::*;
use std::process::Child;

fn owned(child: &Child, window: WindowHandle) -> Result<(), String> {
    ensure_window(window)?;
    let mut pid = 0;
    // SAFETY: HWND is live; the output is writable scalar storage.
    let thread = unsafe { GetWindowThreadProcessId(window.0, &raw mut pid) };
    if thread == 0 || pid != child.id() {
        return Err("resource comparison HWND does not belong to the supplied child".into());
    }
    Ok(())
}

pub(crate) fn facts(child: &Child, window: WindowHandle) -> Result<(f64, f64, u32), String> {
    owned(child, window)?;
    let style = style_facts(window)?;
    validate_style(style)?;
    let rect = client_rect(window)?;
    // SAFETY: scalar query of the verified child's live HWND.
    let dpi = unsafe { GetDpiForWindow(window.0) };
    if dpi == 0 {
        return Err("cannot observe comparison window DPI".into());
    }
    let scale = f64::from(dpi) / 96.0;
    Ok((
        f64::from(rect.width) / scale,
        f64::from(rect.height) / scale,
        dpi,
    ))
}

/// The product's tool window: anything else would measure another style.
fn validate_style(style: WindowStyleFacts) -> Result<(), String> {
    if !style.tool_window || style.app_window || style.no_activate || style.transparent {
        return Err(format!(
            "resource comparison style changed or is ineligible: {style:?}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_product_tool_window_is_measured() {
        let valid = WindowStyleFacts {
            tool_window: true,
            app_window: false,
            no_activate: false,
            transparent: false,
        };
        assert!(validate_style(valid).is_ok());
        for changed in [
            WindowStyleFacts {
                tool_window: false,
                ..valid
            },
            WindowStyleFacts {
                app_window: true,
                ..valid
            },
            WindowStyleFacts {
                no_activate: true,
                ..valid
            },
            WindowStyleFacts {
                transparent: true,
                ..valid
            },
        ] {
            assert!(validate_style(changed).is_err(), "{changed:?}");
        }
    }
}
