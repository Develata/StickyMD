//! Zoom resource cohort and cache-growth check.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-module-qualification
use super::super::*;
use super::{
    Output,
    cohort::{Cohort, check_max, due, extend_after_second_run, runs_required},
    state,
};
use crate::resource_plan::{
    progress::Observer,
    zoom::{CycleStep, zoom_cycles},
};

pub(super) fn run_zoom_resource_measurement(
    repository: &Path,
    root: &Path,
    output: &mut Output,
    observer: &mut dyn Observer,
) -> Result<(), String> {
    let source = crate::qualification::release_executable(repository)?;
    if !source.is_file() {
        return Err(format!(
            "Release executable is missing: {}",
            source.display()
        ));
    }
    runtime_report!(
        "Phase 10 zoom resource contract: views=source/preview/split zoom=50/100/300 warmup={}s max_repetitions={}",
        RESOURCE_WARMUP.as_secs(),
        RESOURCE_REPETITIONS,
    );
    for case in crate::resource_plan::zoom::CASES {
        let fixture = case.fixture;
        let label = fixture.label;
        let zoom = case.percent;
        let limit = crate::resource_plan::baseline_private_working_set_limit(fixture.view_mode)
            .ok_or("unknown zoom fixture view")?;
        let mut cohort = Cohort::new(
            label,
            RESOURCE_WARMUP.as_secs(),
            Some(limit),
            fixture.measure_cpu,
        );
        let outcome = (|| {
            for repetition in 0..RESOURCE_REPETITIONS {
                if !due(&[&cohort], repetition) {
                    break;
                }
                observer.stage(label, repetition + 1, "starting", 0)?;
                let directory = root.join(format!("{label}-{repetition}"));
                let executable = copy_executable(&source, &directory)?;
                prepare_resource_layout(
                    &directory,
                    fixture.view_mode,
                    fixture.formula_count,
                    fixture.image_count,
                    fixture.image_fixture,
                )?;
                super::preflight_fixture(&directory, fixture)?;
                set_resource_zoom(&directory, zoom)?;
                let mut child = start(&executable)?;
                let result = (|| {
                    wait_for_layout(&directory)?;
                    let window = crate::window_control::visible_window(child.id())?;
                    // Keep Source-only and Preview-only cohorts free of view
                    // transitions that would preload another view's resources.
                    if fixture.view_mode == "split" && repetition == 0 {
                        verify_toolbar_view_clicks(&directory, &mut child, window, zoom, true)?;
                    }
                    crate::window_control::park_cursor_outside_window(window)?;
                    observer.stage(label, repetition + 1, "warmup", RESOURCE_WARMUP.as_secs())?;
                    thread::sleep(RESOURCE_WARMUP);
                    observer.waited(RESOURCE_WARMUP.as_secs());
                    ensure_alive(&mut child, "Phase 10 zoom resource instance")?;
                    state::confirm_shell(window, ShellStateExpectation::Visible, label)?;
                    if fixture.view_mode == "split" && zoom == 100 && repetition == 0 {
                        observer.stage(label, repetition + 1, "stress", 0)?;
                        let growth =
                            verify_zoom_relayout_does_not_leak(&directory, &mut child, window)?;
                        output.measurements.push(EvidenceMeasurement {
                            name: "zoom_cycles.private_growth".to_owned(),
                            unit: "bytes".to_owned(),
                            value: growth as f64,
                        });
                        check_max(
                            output,
                            "zoom_cycles.private_growth",
                            growth as f64,
                            ZOOM_RESOURCE_PRIVATE_GROWTH_LIMIT as f64,
                            "bytes",
                            "tools/stickymd-smoke/src/runtime.rs::ZOOM_RESOURCE_PRIVATE_GROWTH_LIMIT",
                        )?;
                    }
                    let memory = process_metrics::memory(&child)?;
                    cohort.memory(output, memory)?;
                    observer.stage(label, repetition + 1, "cpu", CPU_INTERVAL.as_secs())?;
                    let processors =
                        thread::available_parallelism().map_or(1, std::num::NonZero::get);
                    let cpu = measure_idle_cpu(&mut child, label, processors, window, |_| {
                        state::confirm_shell(window, ShellStateExpectation::Visible, label)
                    })?;
                    observer.waited(CPU_INTERVAL.as_secs());
                    cohort.cpu(output, cpu)?;
                    state::confirm_loaded(&directory, window, fixture.sampled_view(), zoom)?;
                    Ok::<_, String>(memory)
                })();
                let sample = with_cleanup(result, child.kill_and_wait())?;
                extend_after_second_run(
                    &[&cohort],
                    repetition + 1,
                    fixture.run_wait_seconds(),
                    observer,
                );
                runtime_report!(
                    "Phase 10 zoom resource sample cohort={label} zoom={zoom} run={} private_working_set_bytes={} private_bytes={} peak_working_set_bytes={} peak_private_bytes={}",
                    repetition + 1,
                    sample.private_working_set_bytes,
                    sample.private_bytes,
                    sample.peak_working_set_bytes,
                    sample.peak_private_bytes,
                );
            }
            Ok::<_, String>(())
        })();
        let runs = runs_required(&[&cohort]);
        let summary = cohort.finish(output, runs);
        outcome.and(summary)?;
        observer.stage(label, runs, "case-finished", 0)?;
        output.checkpoint(crate::cli::ResourceModule::Zoom, observer)?;
    }
    Ok(())
}

fn verify_zoom_relayout_does_not_leak(
    program_directory: &Path,
    child: &mut Child,
    window: crate::window_control::WindowHandle,
) -> Result<i64, String> {
    const SETTLE: Duration = Duration::from_secs(2);
    let before = process_metrics::memory(child)?;
    zoom_cycles(|step| match step {
        CycleStep::Press(key) => state::press(window, key),
        CycleStep::Settle => {
            thread::sleep(SETTLE);
            Ok(())
        }
        CycleStep::Confirm(zoom) => {
            wait_for_config_field(program_directory, &format!("content_zoom_percent = {zoom}"))
        }
    })
    .map_err(|error| format!("zoom stress: {error}"))?;
    thread::sleep(SETTLE);
    ensure_alive(child, "Phase 10 zoom-cycle instance")?;
    wait_for_config_field(program_directory, "content_zoom_percent = 100")?;
    let after = process_metrics::memory(child)?;
    runtime_report!(
        "Phase 10 zoom cycles before_private_bytes={} after_private_bytes={}",
        before.private_bytes,
        after.private_bytes,
    );
    Ok(after.private_bytes as i64 - before.private_bytes as i64)
}
