//! Shows what a resource run records of the input method next to what the product really loads.
//! Console only: it writes no evidence and judges nothing. Run it once under each input method.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use super::*;
use crate::window_control::{active_input_method, window_keyboard_layout};

const SWITCH_WAIT: Duration = Duration::from_secs(30);
const SETTLE: Duration = Duration::from_secs(5);

#[test]
#[ignore = "exclusive Windows desktop for about two minutes; requires STICKYMD_SMOKE_PROBE_REPOSITORY; diagnostic only"]
fn native_input_method_probe() {
    let repository = PathBuf::from(
        std::env::var_os("STICKYMD_SMOKE_PROBE_REPOSITORY").expect("explicit probe checkout"),
    );
    crate::window_control::enable_per_monitor_v2_dpi_awareness().unwrap();
    managed_process::ensure_no_stale_smoke_stickymd().unwrap();
    let root = create_smoke_root().unwrap();
    let outcome = ["source", "split"]
        .into_iter()
        .try_for_each(|view| observe(&repository, &root, view));
    let cleanup = cleanup_root(&root);
    outcome.unwrap();
    cleanup.unwrap();
}

fn observe(repository: &Path, root: &Path, view: &str) -> Result<(), String> {
    let source = crate::qualification::release_executable(repository)?;
    let directory = root.join(format!("input-method-{view}"));
    let executable = copy_executable(&source, &directory)?;
    prepare_resource_layout(&directory, view, 20, 0, ImageResourceFixture::None)?;
    let started = active_input_method()?;
    let mut child = start(&executable)?;
    let result = (|| {
        wait_for_layout(&directory)?;
        let window = crate::window_control::visible_window(child.id())?;
        crate::window_control::park_cursor_outside_window(window)?;
        thread::sleep(RESOURCE_WARMUP);
        ensure_alive(&mut child, "input method probe")?;
        let memory = process_metrics::memory(&child)?;
        let settled = active_input_method()?;
        eprintln!(
            "INPUT_METHOD_PROBE view={view} accepted={} tool_before_start={} tool_after_warmup={} private_working_set_bytes={} private_bytes={}",
            crate::resource_plan::input_method::refusal(started).is_none(),
            started.json(),
            settled.json(),
            memory.private_working_set_bytes,
            memory.private_bytes,
        );
        show_product(&child, window, view)?;
        if view == "split" {
            watch_for_a_switch(&child, window, &settled)?;
        }
        Ok(())
    })();
    with_cleanup(result, child.kill_and_wait())
}

/// Whether this process sees a switch, of the input method or of the per-window setting, made while
/// it runs, which the check at every sample needs.
fn watch_for_a_switch(
    child: &Child,
    window: crate::window_control::WindowHandle,
    started: &ActiveInputMethod,
) -> Result<(), String> {
    eprintln!(
        "INPUT_METHOD_PROBE within {} seconds, switch the input method with the StickyMD window active, or change the per-window setting",
        SWITCH_WAIT.as_secs()
    );
    let deadline = Instant::now() + SWITCH_WAIT;
    while Instant::now() < deadline {
        thread::sleep(Duration::from_secs(1));
        let current = active_input_method()?;
        if current != *started {
            eprintln!("INPUT_METHOD_PROBE switched tool={}", current.json());
            // The product loads the new one a moment later.
            thread::sleep(SETTLE);
            return show_product(child, window, "after-switch");
        }
    }
    eprintln!("INPUT_METHOD_PROBE no switch seen");
    show_product(child, window, "no-switch")
}

/// What the product itself has. The layout does not tell two text services of one language apart, and
/// the module names only one that loads a DLL of its own: WeType does, Microsoft Pinyin does not. A
/// DLL also stays after a switch away from it.
fn show_product(
    child: &Child,
    window: crate::window_control::WindowHandle,
    moment: &str,
) -> Result<(), String> {
    eprintln!(
        "INPUT_METHOD_PROBE at={moment} product_layout={:08X} loaded_modules={} modules={}",
        window_keyboard_layout(window)?,
        process_metrics::loaded_modules(child)?,
        module_names(child.id())?
    );
    Ok(())
}

fn module_names(process: u32) -> Result<String, String> {
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "$m = (Get-Process -Id {process} -ErrorAction Stop).Modules.ModuleName | Sort-Object; \"$($m.Count) $($m -join ',')\""
        ))
        .output()
        .map_err(|error| format!("cannot list the product's modules: {error}"))?;
    if !output.status.success() {
        return Err("cannot list the product's modules".into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
