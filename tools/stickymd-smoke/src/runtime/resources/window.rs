//! Complete window resource cohort and indivisible stress procedure.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-module-qualification
use super::super::*;
use super::{
    Output,
    cohort::{Cohort, check_max, due, extend_after_second_run, runs_required},
    reading,
    state::confirm_shell,
};
use crate::resource_plan::{loaded_modules, progress::Observer, window_stress};

const COLLAPSED: ShellStateExpectation =
    ShellStateExpectation::PrimaryEdgeCollapsed(crate::window_control::PrimaryDockEdge::Left);

pub(super) fn run_window_resource_measurement(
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
    let logical_processors = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    runtime_report!(
        "Phase 8 window resource contract: warmup={}s max_repetitions={} cpu_interval={}s logical_processors={logical_processors}",
        RESOURCE_WARMUP.as_secs(),
        RESOURCE_REPETITIONS,
        CPU_INTERVAL.as_secs(),
    );
    let [visible, collapsed, hidden] = crate::resource_plan::early_stop::WINDOW_STATES;
    let warmup = RESOURCE_WARMUP.as_secs();
    let mut visible_cohort = Cohort::new(visible, warmup, None, true);
    let mut collapsed_cohort = Cohort::new(collapsed, warmup, None, true);
    let mut hidden_cohort =
        Cohort::new(hidden, warmup, Some(HIDDEN_PRIVATE_WORKING_SET_LIMIT), true);
    let mut startup_samples = Vec::with_capacity(RESOURCE_REPETITIONS);
    let outcome: Result<(), String> = (|| {
        for repetition in 0..RESOURCE_REPETITIONS {
            // The three states share a process, so they end together or not at all.
            let unit = [&visible_cohort, &collapsed_cohort, &hidden_cohort];
            let run_wait = unit.len() as u64 * (warmup + CPU_INTERVAL.as_secs());
            if !due(&unit, repetition) {
                break;
            }
            observer.stage("visible-source", repetition + 1, "starting", 0)?;
            let directory = root.join(format!("window-resource-{repetition}"));
            let executable = copy_executable(&source, &directory)?;
            prepare_resource_layout(&directory, "source", 0, 0, ImageResourceFixture::None)?;
            super::preflight_fixture(&directory, crate::cli::ResourceModule::Images.cases()[0])?;
            let note = directory.join("note/note.md");
            let baseline_note = fs::read(&note)
                .map_err(|error| format!("cannot read window resource baseline: {error}"))?;
            let startup_started = Instant::now();
            let mut child = start(&executable)?;
            let result = (|| {
                wait_for_layout(&directory)?;
                let window = crate::window_control::visible_window(child.id())?;
                let startup = startup_started.elapsed();
                startup_samples.push(startup);
                output.measurements.push(EvidenceMeasurement {
                    name: format!("window.run_{}.startup_to_paper", repetition + 1),
                    unit: "ms".into(),
                    value: startup.as_secs_f64() * 1_000.0,
                });
                runtime_report!(
                    "window startup run={} elapsed_ms={:.3}",
                    repetition + 1,
                    startup.as_secs_f64() * 1_000.0
                );
                observer.stage(
                    "visible-source",
                    repetition + 1,
                    "warmup",
                    RESOURCE_WARMUP.as_secs(),
                )?;
                thread::sleep(RESOURCE_WARMUP);
                observer.waited(RESOURCE_WARMUP.as_secs());
                ensure_alive(&mut child, "visible window resource instance")?;
                confirm_shell(window, ShellStateExpectation::Visible, "visible-source")?;
                let visible = reading::take(&child, output)?;
                runtime_report!(
                    "resource sample mode=visible-source run={} private_working_set_bytes={} private_bytes={} peak_working_set_bytes={} peak_private_bytes={}",
                    repetition + 1,
                    visible.memory.private_working_set_bytes,
                    visible.memory.private_bytes,
                    visible.memory.peak_working_set_bytes,
                    visible.memory.peak_private_bytes,
                );
                visible_cohort.memory(output, visible)?;
                observer.stage(
                    "visible-source",
                    repetition + 1,
                    "cpu",
                    CPU_INTERVAL.as_secs(),
                )?;
                let cpu = measure_idle_cpu(
                    &mut child,
                    "visible-source",
                    logical_processors,
                    window,
                    |_| confirm_shell(window, ShellStateExpectation::Visible, "visible-source"),
                )?;
                observer.waited(CPU_INTERVAL.as_secs());
                let judged = visible_cohort.cpu(output, &cpu);
                reading::unchanged(output).and(judged)?;
                crate::window_control::move_to_primary_left_edge(window)?;
                wait_for_config_field(&directory, "dock_edge = \"left\"")?;
                crate::window_control::park_cursor_at_primary_right(window)?;
                crate::window_control::click_toolbar(
                    window,
                    crate::window_control::ToolbarControl::Collapse,
                )?;
                wait_for_primary_left_state(window, true)?;
                observer.stage(
                    "docked-collapsed",
                    repetition + 1,
                    "warmup",
                    RESOURCE_WARMUP.as_secs(),
                )?;
                thread::sleep(RESOURCE_WARMUP);
                observer.waited(RESOURCE_WARMUP.as_secs());
                ensure_alive(&mut child, "collapsed window resource instance")?;
                confirm_shell(window, COLLAPSED, "docked-collapsed")?;
                let collapsed = reading::take(&child, output)?;
                runtime_report!(
                    "resource sample mode=docked-collapsed run={} private_working_set_bytes={} private_bytes={} peak_working_set_bytes={} peak_private_bytes={}",
                    repetition + 1,
                    collapsed.memory.private_working_set_bytes,
                    collapsed.memory.private_bytes,
                    collapsed.memory.peak_working_set_bytes,
                    collapsed.memory.peak_private_bytes,
                );
                collapsed_cohort.memory(output, collapsed)?;
                observer.stage(
                    "docked-collapsed",
                    repetition + 1,
                    "cpu",
                    CPU_INTERVAL.as_secs(),
                )?;
                let cpu = measure_idle_cpu(
                    &mut child,
                    "docked-collapsed",
                    logical_processors,
                    window,
                    |_| confirm_shell(window, COLLAPSED, "docked-collapsed"),
                )?;
                observer.waited(CPU_INTERVAL.as_secs());
                let judged = collapsed_cohort.cpu(output, &cpu);
                reading::unchanged(output).and(judged)?;
                if repetition == 0 {
                    observer.stage("window-stress", repetition + 1, "stress", 0)?;
                    let [before, after] =
                        run_window_leak_cycles(&directory, &executable, &mut child, window)?;
                    let judged = record_stress(output, before, after);
                    reading::unchanged(output).and(judged)?;
                    // Persistence/image stress replaces the document. Restore the same
                    // baseline before hidden warmup so every sample measures it.
                    crate::atomic_evidence::write(&note, &baseline_note)?;
                    wait_for_source_projection(window, &baseline_note)?;
                    wait_for_window_title(
                        window,
                        |title| title == "StickyMD",
                        "restored window resource baseline",
                    )?;
                    output.measurements.push(EvidenceMeasurement {
                        name: "window.stress_completed".into(),
                        unit: "count".into(),
                        value: 1.0,
                    });
                }
                crate::window_control::request_close(window)?;
                wait_for_window_visibility(window, false)?;
                observer.stage(
                    "hidden-to-tray",
                    repetition + 1,
                    "warmup",
                    RESOURCE_WARMUP.as_secs(),
                )?;
                thread::sleep(RESOURCE_WARMUP);
                observer.waited(RESOURCE_WARMUP.as_secs());
                ensure_alive(&mut child, "hidden-to-tray resource instance")?;
                confirm_shell(window, ShellStateExpectation::Hidden, "hidden-to-tray")?;
                let hidden = reading::take(&child, output)?;
                runtime_report!(
                    "resource sample mode=hidden-to-tray run={} private_working_set_bytes={} private_bytes={} peak_working_set_bytes={} peak_private_bytes={}",
                    repetition + 1,
                    hidden.memory.private_working_set_bytes,
                    hidden.memory.private_bytes,
                    hidden.memory.peak_working_set_bytes,
                    hidden.memory.peak_private_bytes,
                );
                hidden_cohort.memory(output, hidden)?;
                observer.stage(
                    "hidden-to-tray",
                    repetition + 1,
                    "cpu",
                    CPU_INTERVAL.as_secs(),
                )?;
                let cpu = measure_idle_cpu(
                    &mut child,
                    "hidden-to-tray",
                    logical_processors,
                    window,
                    |_| confirm_shell(window, ShellStateExpectation::Hidden, "hidden-to-tray"),
                )?;
                observer.waited(CPU_INTERVAL.as_secs());
                let judged = hidden_cohort.cpu(output, &cpu);
                reading::unchanged(output).and(judged)?;
                let observed_note = fs::read(&note)
                    .map_err(|error| format!("cannot verify hidden resource baseline: {error}"))?;
                if observed_note != baseline_note {
                    return Err(format!(
                        "hidden resource run={} changed its baseline: expected_bytes={} actual_bytes={}",
                        repetition + 1,
                        baseline_note.len(),
                        observed_note.len(),
                    ));
                }
                runtime_report!(
                    "resource fixture mode=hidden-to-tray run={} bytes={} baseline_matches=true",
                    repetition + 1,
                    observed_note.len(),
                );
                output.measurements.push(EvidenceMeasurement {
                    name: format!("hidden-to-tray.run_{}.fixture_bytes", repetition + 1),
                    unit: "bytes".to_owned(),
                    value: baseline_note.len() as f64,
                });
                Ok::<_, String>(())
            })();
            with_cleanup(result, child.kill_and_wait())?;
            extend_after_second_run(
                &[&visible_cohort, &collapsed_cohort, &hidden_cohort],
                repetition + 1,
                run_wait,
                observer,
            );
            output.checkpoint(crate::cli::ResourceModule::Window, observer)?;
        }
        print_duration_summary("startup-to-paper", &mut startup_samples)?;
        output.measurements.extend(duration_measurements(
            "window.startup_to_paper",
            &startup_samples,
        ));
        Ok(())
    })();
    let required = runs_required(&[&visible_cohort, &collapsed_cohort, &hidden_cohort]);
    let summaries = [
        visible_cohort.finish(output, required),
        collapsed_cohort.finish(output, required),
        hidden_cohort.finish(output, required),
    ];
    outcome?;
    for summary in summaries {
        summary?;
    }
    Ok(())
}

/// Every reading and gate is in the output before any of them is judged, so that a failed
/// receipt shows all four, and the module counts that help explain them.
fn record_stress(
    output: &mut Output,
    (before, modules_before): (window_stress::Readings, u32),
    (after, modules_after): (window_stress::Readings, u32),
) -> Result<(), String> {
    output
        .measurements
        .extend(window_stress::measurements(before, after));
    output.measurements.extend(loaded_modules::around(
        loaded_modules::WINDOW_STRESS,
        modules_before,
        modules_after,
    ));
    let mut outcome = Ok(());
    for growth in window_stress::growths(before, after) {
        let checked = check_max(
            output,
            &growth.metric,
            growth.value,
            growth.limit,
            growth.unit,
            "docs/plan/10_performance_reliability.md#initial-engineering-targets",
        );
        outcome = outcome.and(checked);
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_stress_keeps_all_four_readings_and_gates() {
        let mut output = Output::default();
        let error = record_stress(
            &mut output,
            ([1024, 400, 19, 29], 78),
            ([1024, 417, 19, 29], 92),
        );
        assert!(error.unwrap_err().contains("window.stress.handles.growth"));
        assert_eq!((output.measurements.len(), output.gates.len()), (14, 4));
        let mut output = Output::default();
        record_stress(
            &mut output,
            ([1024, 400, 19, 29], 78),
            ([512, 416, 27, 20], 78),
        )
        .unwrap();
        assert_eq!((output.measurements.len(), output.gates.len()), (14, 4));
    }
}
