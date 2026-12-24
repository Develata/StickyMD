//! The compact window's cohorts: the base note and views at 220×120 DIP.
//! plan_ref: docs/plan/10_performance_reliability.md#initial-engineering-targets

use super::*;
use crate::resource_plan::window_comparison::{self, CASES, HEIGHT_DIP, WIDTH_DIP};
use crate::window_control::resource_comparison as native;

pub(super) fn run(
    repository: &Path,
    root: &Path,
    output: &mut Output,
    observer: &mut dyn Observer,
) -> Result<(), String> {
    let source = crate::qualification::release_executable(repository)?;
    let mut cohorts: Vec<_> = CASES
        .iter()
        .map(|case| {
            cohort::Cohort::new(
                case.label,
                WARMUP_SECONDS,
                crate::resource_plan::baseline_private_working_set_limit(case.view_mode),
                case.measure_cpu,
            )
        })
        .collect();
    let processors = thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut cohort_dpi = None;
    let outcome = (|| {
        for repetition in 0..RESOURCE_REPETITIONS {
            for (index, &case) in CASES.iter().enumerate() {
                let label = case.label;
                if !cohort::due(&[&cohorts[index]], repetition) {
                    continue;
                }
                observer.stage(label, repetition + 1, "starting", 0)?;
                let directory = root.join(format!("{label}-{repetition}"));
                let executable = copy_executable(&source, &directory)?;
                prepare(&directory, case)?;
                let note = fs::read(directory.join("note/note.md")).map_err(|e| e.to_string())?;
                let ready = ReadyEvent::create((repetition * CASES.len() + index) as u64)?;
                let mut command = Command::new(&executable);
                command
                    .current_dir(&directory)
                    .env("STICKYMD_DIAGNOSTIC_READY_EVENT", ready.name())
                    .env_remove("STICKYMD_DIAGNOSTIC_EXIT_AFTER_READY")
                    .env_remove("STICKYMD_DIAGNOSTIC_STARTUP_TRACE")
                    .env_remove("STICKYMD_DIAGNOSTIC_STARTUP_DETAILS")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                let mut child =
                    ChildGuard::spawn(&mut command, "start window resource comparison")?;
                let result = (|| {
                    ready.wait(START_TIMEOUT)?;
                    let window = crate::window_control::visible_window(child.id())?;
                    let (_, _, dpi) = check(&child, window, case, cohort_dpi)?;
                    cohort_dpi = Some(dpi);
                    crate::window_control::park_cursor_outside_window(window)?;
                    observer.stage(label, repetition + 1, "warmup", RESOURCE_WARMUP.as_secs())?;
                    thread::sleep(RESOURCE_WARMUP);
                    observer.waited(RESOURCE_WARMUP.as_secs());
                    state::confirm_shell(window, ShellStateExpectation::Visible, label)?;
                    facts(output, &child, window, case, repetition + 1, "before", dpi)?;
                    let memory = reading::take(&child, output)?;
                    cohorts[index].memory(output, memory)?;
                    observer.stage(label, repetition + 1, "cpu", CPU_INTERVAL.as_secs())?;
                    let cpu = measure_idle_cpu(&mut child, label, processors, window, |child| {
                        state::confirm_shell(window, ShellStateExpectation::Visible, label)?;
                        check(child, window, case, Some(dpi)).map(|_| ())
                    })?;
                    observer.waited(CPU_INTERVAL.as_secs());
                    let judged = cohorts[index].cpu(output, &cpu);
                    reading::unchanged(output).and(judged)?;
                    facts(output, &child, window, case, repetition + 1, "after", dpi)?;
                    if fs::read(directory.join("note/note.md")).map_err(|e| e.to_string())? != note
                    {
                        return Err("window comparison fixture changed during observation".into());
                    }
                    state::confirm_loaded(&directory, window, case.sampled_view(), 100)?;
                    runtime_report!(
                        "window comparison cohort={label} run={} pws_bytes={} private_bytes={} cpu_percent={:.6}",
                        repetition + 1,
                        memory.memory.private_working_set_bytes,
                        memory.memory.private_bytes,
                        cpu.percent()
                    );
                    Ok::<_, String>(())
                })();
                with_cleanup(result, child.kill_and_wait())?;
                cohort::extend_after_second_run(
                    &[&cohorts[index]],
                    repetition + 1,
                    case.run_wait_seconds(),
                    observer,
                );
                observer.stage(label, repetition + 1, "sample-finished", 0)?;
                output.checkpoint(ResourceModule::Window, observer)?;
            }
        }
        Ok(())
    })();
    let mut summary = Ok(());
    for cohort in cohorts {
        if let Err(error) = cohort.finish(output, cohort::runs_required(&[&cohort])) {
            summary = Err(error);
        }
    }
    outcome.and(summary)
}

fn prepare(directory: &Path, fixture: ResourceCase) -> Result<(), String> {
    prepare_resource_layout(
        directory,
        fixture.view_mode,
        fixture.formula_count,
        fixture.image_count,
        fixture.image_fixture,
    )?;
    super::preflight_fixture(directory, fixture)?;
    let config = format!(
        "version = 1\ntheme = \"light\"\nview_mode = \"{}\"\ncontent_zoom_percent = 100\n[window]\nwidth_dip = {WIDTH_DIP}\nheight_dip = {HEIGHT_DIP}\n",
        fixture.view_mode
    );
    crate::atomic_evidence::write(&directory.join("note/config.toml"), config.as_bytes())
}

fn check(
    child: &Child,
    window: crate::window_control::WindowHandle,
    case: ResourceCase,
    expected_dpi: Option<u32>,
) -> Result<(f64, f64, u32), String> {
    let (width, height, dpi) = native::facts(child, window)?;
    window_comparison::validate_geometry(case, width, height, f64::from(dpi))?;
    if let Some(expected) = expected_dpi {
        window_comparison::validate_matching_dpi(f64::from(expected), f64::from(dpi))?;
    }
    Ok((width, height, dpi))
}

fn facts(
    output: &mut Output,
    child: &Child,
    window: crate::window_control::WindowHandle,
    case: ResourceCase,
    run: usize,
    stage: &str,
    expected_dpi: u32,
) -> Result<(), String> {
    let (width, height, dpi) = check(child, window, case, Some(expected_dpi))?;
    let objects = process_metrics::objects(child)?;
    output.measurements.extend(
        [
            ("width", width, "px"),
            ("height", height, "px"),
            ("dpi", f64::from(dpi), "dpi"),
            ("style_verified", 1.0, "count"),
            ("handles", f64::from(objects.handles), "count"),
            ("gdi_objects", f64::from(objects.gdi_objects), "count"),
            ("user_objects", f64::from(objects.user_objects), "count"),
        ]
        .into_iter()
        .map(|(name, value, unit)| EvidenceMeasurement {
            name: format!("{}.run_{run}.{stage}.{name}", case.label),
            unit: unit.into(),
            value,
        }),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_compact_cases_share_one_note_and_configure_only_size_and_view() {
        let root = create_smoke_root().unwrap();
        let mut note = None;
        for (index, &case) in CASES.iter().enumerate() {
            let directory = root.join(index.to_string());
            fs::create_dir(&directory).unwrap();
            prepare(&directory, case).unwrap();
            let bytes = fs::read(directory.join("note/note.md")).unwrap();
            assert_eq!(&bytes, note.get_or_insert_with(|| bytes.clone()));
            let config = fs::read_to_string(directory.join("note/config.toml")).unwrap();
            assert!(config.contains("width_dip = 220\nheight_dip = 120"));
            assert!(config.contains("content_zoom_percent = 100"));
        }
        cleanup_root(&root).unwrap();
    }
}
