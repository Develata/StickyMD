//! Opt-in Windows runtime smoke using copied Release executables.

use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::dock_strip::primary_edge_collapsed;
use crate::evidence::runtime_result::{RuntimeEvidence, with_cleanup, with_runtime_cleanup};
use crate::evidence::{EvidenceGate, EvidenceMeasurement, EvidenceSample};
use crate::managed_process::{self, ChildGuard};
use crate::process_metrics::{self, MemorySample};
use crate::ready_event::ReadyEvent;
use crate::resource_plan::ImageResourceFixture;
use crate::resource_plan::readings::IdleCpu;
use crate::runner::RuntimeScenario;

const START_TIMEOUT: Duration = Duration::from_secs(10);
const EXIT_TIMEOUT: Duration = Duration::from_secs(5);
const RESOURCE_WARMUP: Duration = Duration::from_secs(crate::resource_plan::WARMUP_SECONDS);
const CPU_INTERVAL: Duration = Duration::from_secs(crate::resource_plan::CPU_SECONDS);
const RESOURCE_REPETITIONS: usize = crate::resource_plan::REPETITIONS;
const HIDDEN_PRIVATE_WORKING_SET_LIMIT: u64 =
    crate::resource_plan::HIDDEN_PRIVATE_WORKING_SET_LIMIT;
const IDLE_CPU_PERCENT_LIMIT: f64 = crate::resource_plan::IDLE_CPU_PERCENT_LIMIT;
const COLD_STARTUP_SAMPLE_COUNT: usize = 30;
const WARM_STARTUP_SAMPLE_COUNT: usize = 50;
const COLD_START_IDLE: Duration = Duration::from_secs(10);
use crate::startup_timing::{RAPID_RESTART_DIAGNOSTIC_IDLE, WARM_CACHE_START_IDLE};
const STARTUP_PREFERRED_TARGET: Duration = Duration::from_millis(180);
const STARTUP_ENGINEERING_TARGET: Duration = Duration::from_millis(400);
const V0_1_0_STARTUP_RELEASE_BOUNDARY: Duration = Duration::from_millis(550);
const ZOOM_RESOURCE_PRIVATE_GROWTH_LIMIT: u64 = crate::resource_plan::ZOOM_PRIVATE_GROWTH_LIMIT;
static JSON_OUTPUT: AtomicBool = AtomicBool::new(false);

macro_rules! runtime_report {
    ($($argument:tt)*) => {
        if JSON_OUTPUT.load(Ordering::Relaxed) {
            eprintln!($($argument)*);
        } else {
            println!($($argument)*);
        }
    };
}

#[cfg(test)]
mod native_diagnostics;
mod opacity_popup;
pub(crate) mod portable_isolation;
pub(crate) mod resources;
#[cfg(test)]
mod startup_focus;
mod window_stress;

pub(crate) use window_stress::run as run_window_stress_diagnostic;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ShellStateExpectation {
    Visible,
    Hidden,
    PrimaryEdgeCollapsed(crate::window_control::PrimaryDockEdge),
    PrimaryEdgeExpanded(crate::window_control::PrimaryDockEdge),
    EditorInputReady,
}

#[derive(Clone, Debug)]
struct ShellObservation {
    visible: bool,
    rect: crate::window_control::WindowRect,
    work: crate::window_control::WindowRect,
    activation: crate::window_control::WindowActivationFacts,
    cursor: crate::window_control::CursorFacts,
    style: crate::window_control::WindowStyleFacts,
    topmost: bool,
    alpha: crate::window_control::LayeredAlpha,
    title: String,
    stable_geometry: bool,
}

pub(crate) fn run(
    repository: &Path,
    scenario: RuntimeScenario,
    json_output: bool,
) -> Result<RuntimeEvidence, String> {
    if let Some(group) = scenario.resource_group() {
        return resources::run(
            repository,
            group,
            json_output,
            &mut resources::Cache::default(),
            &mut crate::resource_plan::progress::Console {
                remaining: crate::resource_plan::minimum_wait_seconds(
                    &[group],
                    true,
                    std::env::var("STICKYMD_SMOKE_RESOURCE_CASE")
                        .ok()
                        .as_deref(),
                ),
            },
        )
        .map(|output| RuntimeEvidence {
            measurements: output.measurements,
            gates: output.gates,
            samples: output.samples,
            gate_failure: output.failure,
        });
    }
    JSON_OUTPUT.store(json_output, Ordering::Relaxed);
    if requires_measurement_isolation(scenario) {
        managed_process::ensure_no_stale_smoke_stickymd()?;
    }
    let root = create_smoke_root()?;
    let mut children = Vec::new();
    let result = if scenario == RuntimeScenario::Startup {
        run_startup_measurement(repository, &root)
    } else {
        run_inner(repository, &root, scenario, &mut children)
            .map(|()| RuntimeEvidence::passed(Vec::new()))
    };
    let cleanup = with_cleanup(stop_children(&mut children), cleanup_root(&root));
    with_runtime_cleanup(result, cleanup)
}

const fn requires_measurement_isolation(scenario: RuntimeScenario) -> bool {
    matches!(
        scenario,
        RuntimeScenario::Startup
            | RuntimeScenario::Resources
            | RuntimeScenario::MathResources
            | RuntimeScenario::ImageResources
            | RuntimeScenario::WindowResources
            | RuntimeScenario::ZoomResources
    )
}

fn run_inner(
    repository: &Path,
    root: &Path,
    scenario: RuntimeScenario,
    children: &mut Vec<ChildGuard>,
) -> Result<(), String> {
    debug_assert!(!matches!(
        scenario,
        RuntimeScenario::Resources
            | RuntimeScenario::MathResources
            | RuntimeScenario::ImageResources
            | RuntimeScenario::WindowResources
            | RuntimeScenario::Startup
            | RuntimeScenario::ZoomResources
    ));
    let source = crate::qualification::release_executable(repository)?;
    if !source.is_file() {
        return Err(format!(
            "Release executable is missing: {}; run the planned Release build first",
            source.display()
        ));
    }
    let first_dir = root.join("first");
    let first_exe = copy_executable(&source, &first_dir)?;
    if scenario == RuntimeScenario::Preview {
        prepare_preview_layout(&first_dir, "preview")?;
    } else if scenario == RuntimeScenario::Math {
        prepare_math_layout(&first_dir, "preview")?;
    } else if scenario == RuntimeScenario::Assets {
        prepare_asset_layout(&first_dir, "preview", 12)?;
    } else if scenario == RuntimeScenario::Phase11B {
        prepare_phase11b_layout(&first_dir)?;
    }
    children.push(start(&first_exe)?);
    wait_for_layout(&first_dir)?;
    ensure_alive(&mut children[0], "first portable instance")?;

    if scenario == RuntimeScenario::WindowShell {
        return run_window_shell_lifecycle(repository, &first_dir, &first_exe, &mut children[0]);
    }
    if scenario == RuntimeScenario::Phase10 {
        return run_phase10_lifecycle(repository, &first_dir, &first_exe, &mut children[0]);
    }
    if scenario == RuntimeScenario::Phase11B {
        return run_phase11b_lifecycle(&first_dir, &mut children[0]);
    }

    if scenario == RuntimeScenario::Launch {
        return Ok(());
    }

    if scenario == RuntimeScenario::Assets {
        assert_asset_source_unchanged(&first_dir)?;
        return Ok(());
    }

    if matches!(scenario, RuntimeScenario::Preview | RuntimeScenario::Math) {
        if scenario == RuntimeScenario::Preview {
            let first_window = crate::window_control::visible_window(children[0].id())?;
            crate::window_control::focus_split_preview(first_window)?;
            wait_for_preview_projection(
                first_window,
                &["渲染引擎综合压力测试", "STICKYMD_RENDERING_STRESS_END"],
            )?;
            assert_preview_stress_source_unchanged(&first_dir)?;
        }
        let second_dir = root.join("split");
        let second_exe = copy_executable(&source, &second_dir)?;
        if scenario == RuntimeScenario::Math {
            prepare_math_layout(&second_dir, "split")?;
        } else {
            prepare_preview_layout(&second_dir, "split")?;
        }
        children.push(start(&second_exe)?);
        wait_for_layout(&second_dir)?;
        thread::sleep(Duration::from_secs(2));
        ensure_alive(&mut children[0], "Preview-mode portable instance")?;
        ensure_alive(&mut children[1], "Split-mode portable instance")?;
        if scenario == RuntimeScenario::Math {
            assert_math_source_unchanged(&first_dir)?;
            assert_math_source_unchanged(&second_dir)?;
        } else {
            let second_window = crate::window_control::visible_window(children[1].id())?;
            crate::window_control::focus_split_preview(second_window)?;
            wait_for_preview_projection(
                second_window,
                &["渲染引擎综合压力测试", "STICKYMD_RENDERING_STRESS_END"],
            )?;
            assert_preview_stress_source_unchanged(&second_dir)?;
        }
        return Ok(());
    }

    thread::sleep(Duration::from_millis(300));
    let note = first_dir.join("note/note.md");
    let config = first_dir.join("note/config.toml");
    let before = (file_state(&note)?, file_state(&config)?);
    let mut secondary = start(&first_exe)?;
    let secondary_status = wait_for_exit(&mut secondary, EXIT_TIMEOUT)?;
    if !secondary_status.success() {
        return Err(format!(
            "same-directory secondary exited unsuccessfully: {secondary_status}"
        ));
    }
    let after = (file_state(&note)?, file_state(&config)?);
    if before != after {
        return Err("same-directory secondary modified durable files".to_owned());
    }

    let second_dir = root.join("second");
    let second_exe = copy_executable(&source, &second_dir)?;
    children.push(start(&second_exe)?);
    wait_for_layout(&second_dir)?;
    ensure_alive(&mut children[0], "first portable instance")?;
    ensure_alive(&mut children[1], "different-directory portable instance")?;
    Ok(())
}

#[derive(Debug)]
struct StartupSample {
    external: Duration,
    milestones_us: Vec<(String, u128)>,
    // Sum over all process threads, sampled after the ready event is observed.
    // It can exceed wall time and is not an estimate of time spent waiting.
    process_cpu_at_observation: Duration,
    cpu_observation_lag: Duration,
}

fn run_startup_measurement(repository: &Path, root: &Path) -> Result<RuntimeEvidence, String> {
    let source = crate::qualification::release_executable(repository)?;
    if !source.is_file() {
        return Err(format!(
            "Release executable is missing: {}",
            source.display()
        ));
    }
    let directory = root.join("phase9-startup");
    let executable = copy_executable(&source, &directory)?;
    prepare_startup_layout(&directory)?;
    runtime_report!(
        "startup contract: fixture_bytes={} cold_samples={} cold_idle_seconds={} warm_samples={} warm_cache_idle_ms={} rapid_restart_diagnostic_ms={} preferred_ms={} engineering_ms={} release_boundary_ms={} ordering=interleaved",
        fs::metadata(directory.join("note/note.md"))
            .map_err(|error| format!("cannot inspect startup fixture: {error}"))?
            .len(),
        COLD_STARTUP_SAMPLE_COUNT,
        COLD_START_IDLE.as_secs(),
        WARM_STARTUP_SAMPLE_COUNT,
        WARM_CACHE_START_IDLE.as_millis(),
        RAPID_RESTART_DIAGNOSTIC_IDLE.as_millis(),
        STARTUP_PREFERRED_TARGET.as_millis(),
        STARTUP_ENGINEERING_TARGET.as_millis(),
        V0_1_0_STARTUP_RELEASE_BOUNDARY.as_millis(),
    );

    let mut sequence = 0_u64;
    let mut cold = Vec::with_capacity(COLD_STARTUP_SAMPLE_COUNT);
    let mut warm = Vec::with_capacity(WARM_STARTUP_SAMPLE_COUNT);
    let sampling = (|| {
        for run in 0..COLD_STARTUP_SAMPLE_COUNT {
            thread::sleep(COLD_START_IDLE);
            sequence = sequence.saturating_add(1);
            let sample = measure_editor_ready(&executable, &directory, sequence)?;
            print_startup_sample("cold", run + 1, &sample);
            cold.push(sample);

            thread::sleep(WARM_CACHE_START_IDLE);
            sequence = sequence.saturating_add(1);
            let sample = measure_editor_ready(&executable, &directory, sequence)?;
            print_startup_sample("warm", run + 1, &sample);
            warm.push(sample);
        }

        for run in COLD_STARTUP_SAMPLE_COUNT..WARM_STARTUP_SAMPLE_COUNT {
            thread::sleep(WARM_CACHE_START_IDLE);
            sequence = sequence.saturating_add(1);
            let sample = measure_editor_ready(&executable, &directory, sequence)?;
            print_startup_sample("warm", run + 1, &sample);
            warm.push(sample);
        }
        Ok::<_, String>(())
    })();
    if let Err(error) = sampling {
        return Ok(incomplete_startup(&cold, &warm, error));
    }

    let cold_summary = print_startup_summary("cold", &cold, COLD_STARTUP_SAMPLE_COUNT)?;
    let warm_summary = print_startup_summary("warm", &warm, WARM_STARTUP_SAMPLE_COUNT)?;
    print_startup_thresholds("cold", cold_summary.p95);
    print_startup_thresholds("warm", warm_summary.p95);
    let gate_failure = if cold_summary.p95 > V0_1_0_STARTUP_RELEASE_BOUNDARY {
        Some(format!(
            "cold editor-ready p95 {:.3} ms exceeds the USER-approved v0.1.0 550 ms release boundary",
            cold_summary.p95.as_secs_f64() * 1_000.0
        ))
    } else if warm_summary.p95 > V0_1_0_STARTUP_RELEASE_BOUNDARY {
        Some(format!(
            "warm editor-ready p95 {:.3} ms exceeds the USER-approved v0.1.0 550 ms release boundary",
            warm_summary.p95.as_secs_f64() * 1_000.0
        ))
    } else {
        None
    };
    Ok(RuntimeEvidence {
        measurements: startup_measurements(cold_summary, warm_summary, &cold, &warm)?,
        gates: startup_gates(),
        samples: startup_samples(&cold, &warm),
        gate_failure,
    })
}

fn incomplete_startup(
    cold: &[StartupSample],
    warm: &[StartupSample],
    error: String,
) -> RuntimeEvidence {
    let mut measurements: Vec<_> = [("cold", cold.len()), ("warm", warm.len())]
        .into_iter()
        .map(|(kind, count)| EvidenceMeasurement {
            name: format!("{kind}.samples"),
            unit: "count".into(),
            value: count as f64,
        })
        .collect();
    measurements.extend(startup_interval_measurements());
    RuntimeEvidence {
        measurements,
        gates: startup_gates(),
        samples: startup_samples(cold, warm),
        gate_failure: Some(error),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct StartupSummary {
    p50: Duration,
    p90: Duration,
    p95: Duration,
    p99: Duration,
    max: Duration,
    mean_us: u128,
    stddev_us: u128,
}

fn startup_measurements(
    cold: StartupSummary,
    warm: StartupSummary,
    cold_samples: &[StartupSample],
    warm_samples: &[StartupSample],
) -> Result<Vec<EvidenceMeasurement>, String> {
    let mut measurements = Vec::with_capacity(50);
    measurements.push(EvidenceMeasurement {
        name: "cold.samples".to_owned(),
        unit: "count".to_owned(),
        value: COLD_STARTUP_SAMPLE_COUNT as f64,
    });
    measurements.extend(startup_summary_measurements("cold", cold));
    measurements.push(EvidenceMeasurement {
        name: "warm.samples".to_owned(),
        unit: "count".to_owned(),
        value: WARM_STARTUP_SAMPLE_COUNT as f64,
    });
    measurements.extend(startup_summary_measurements("warm", warm));
    measurements.extend(startup_interval_measurements());
    for (name, value) in [
        ("startup.preferred_target", STARTUP_PREFERRED_TARGET),
        ("startup.engineering_target", STARTUP_ENGINEERING_TARGET),
        (
            "startup.v0_1_0_release_boundary",
            V0_1_0_STARTUP_RELEASE_BOUNDARY,
        ),
    ] {
        measurements.push(EvidenceMeasurement {
            name: name.to_owned(),
            unit: "ms".to_owned(),
            value: value.as_secs_f64() * 1_000.0,
        });
    }
    measurements.extend(startup_category_measurements("cold", cold_samples)?);
    measurements.extend(startup_category_measurements("warm", warm_samples)?);
    Ok(measurements)
}

fn startup_interval_measurements() -> [EvidenceMeasurement; 2] {
    [
        ("startup.warm_cache_idle", WARM_CACHE_START_IDLE),
        (
            "startup.rapid_restart_diagnostic_idle",
            RAPID_RESTART_DIAGNOSTIC_IDLE,
        ),
    ]
    .map(|(name, value)| EvidenceMeasurement {
        name: name.to_owned(),
        unit: "ms".to_owned(),
        value: value.as_secs_f64() * 1_000.0,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StartupThresholdClass {
    Preferred,
    Engineering,
    ReleaseOnly,
    Failed,
}

fn startup_threshold_class(p95: Duration) -> StartupThresholdClass {
    if p95 <= STARTUP_PREFERRED_TARGET {
        StartupThresholdClass::Preferred
    } else if p95 <= STARTUP_ENGINEERING_TARGET {
        StartupThresholdClass::Engineering
    } else if p95 <= V0_1_0_STARTUP_RELEASE_BOUNDARY {
        StartupThresholdClass::ReleaseOnly
    } else {
        StartupThresholdClass::Failed
    }
}

fn print_startup_thresholds(kind: &str, p95: Duration) {
    runtime_report!(
        "startup thresholds kind={kind} p95_ms={:.3} preferred_180={} engineering_400={} release_550={} class={:?}",
        p95.as_secs_f64() * 1_000.0,
        p95 <= STARTUP_PREFERRED_TARGET,
        p95 <= STARTUP_ENGINEERING_TARGET,
        p95 <= V0_1_0_STARTUP_RELEASE_BOUNDARY,
        startup_threshold_class(p95),
    );
}

const STARTUP_CATEGORIES: &[(&str, &str, &str)] = &[
    ("bootstrap", "main_enter", "event_loop_ready"),
    ("window_surface", "event_loop_ready", "font_system_begin"),
    ("font_discovery", "font_system_begin", "font_system_end"),
    (
        "source_layout",
        "font_system_end",
        "source_projection_ready",
    ),
    ("shell_setup", "source_projection_ready", "window_visible"),
    ("focus_guards", "window_visible", "editor_ready"),
];

fn startup_category_measurements(
    cohort: &str,
    samples: &[StartupSample],
) -> Result<Vec<EvidenceMeasurement>, String> {
    let mut measurements = Vec::with_capacity((STARTUP_CATEGORIES.len() + 1) * 2);
    let process_overhead = samples
        .iter()
        .map(|sample| {
            sample
                .external
                .saturating_sub(Duration::from_micros(
                    milestone_us(sample, "editor_ready") as u64
                ))
        })
        .collect::<Vec<_>>();
    extend_category_summary(
        &mut measurements,
        cohort,
        "process_overhead",
        process_overhead,
    )?;
    for (category, start, end) in STARTUP_CATEGORIES {
        let values = samples
            .iter()
            .map(|sample| {
                Duration::from_micros(
                    milestone_us(sample, end).saturating_sub(milestone_us(sample, start)) as u64,
                )
            })
            .collect::<Vec<_>>();
        extend_category_summary(&mut measurements, cohort, category, values)?;
    }
    Ok(measurements)
}

fn extend_category_summary(
    measurements: &mut Vec<EvidenceMeasurement>,
    cohort: &str,
    category: &str,
    mut values: Vec<Duration>,
) -> Result<(), String> {
    values.sort_unstable();
    for (statistic, value) in [
        ("p50", nearest_rank(&values, 50)?),
        ("p95", nearest_rank(&values, 95)?),
    ] {
        measurements.push(EvidenceMeasurement {
            name: format!("{cohort}.category.{category}.{statistic}"),
            unit: "ms".to_owned(),
            value: value.as_secs_f64() * 1_000.0,
        });
    }
    Ok(())
}

fn startup_summary_measurements(
    kind: &str,
    summary: StartupSummary,
) -> impl Iterator<Item = EvidenceMeasurement> {
    let durations = [
        ("p50", summary.p50),
        ("p90", summary.p90),
        ("p95", summary.p95),
        ("p99", summary.p99),
        ("max", summary.max),
    ];
    durations
        .into_iter()
        .map(move |(statistic, duration)| EvidenceMeasurement {
            name: format!("{kind}.{statistic}"),
            unit: "ms".to_owned(),
            value: duration.as_secs_f64() * 1_000.0,
        })
        .chain(
            [
                ("mean", summary.mean_us as f64 / 1_000.0),
                ("stddev", summary.stddev_us as f64 / 1_000.0),
            ]
            .into_iter()
            .map(move |(statistic, value)| EvidenceMeasurement {
                name: format!("{kind}.{statistic}"),
                unit: "ms".to_owned(),
                value,
            }),
        )
}

fn startup_gates() -> Vec<EvidenceGate> {
    let source = "docs/plan/10_performance_reliability.md#initial-engineering-targets";
    vec![
        EvidenceGate {
            metric: "cold.p95".to_owned(),
            comparator: "<=".to_owned(),
            value: V0_1_0_STARTUP_RELEASE_BOUNDARY.as_secs_f64() * 1_000.0,
            unit: "ms".to_owned(),
            source: source.to_owned(),
        },
        EvidenceGate {
            metric: "warm.p95".to_owned(),
            comparator: "<=".to_owned(),
            value: V0_1_0_STARTUP_RELEASE_BOUNDARY.as_secs_f64() * 1_000.0,
            unit: "ms".to_owned(),
            source: source.to_owned(),
        },
    ]
}

fn startup_samples(cold: &[StartupSample], warm: &[StartupSample]) -> Vec<EvidenceSample> {
    let mut samples = Vec::with_capacity(cold.len() + warm.len());
    for (cohort, cohort_samples) in [("cold", cold), ("warm", warm)] {
        for (index, sample) in cohort_samples.iter().enumerate() {
            let internal_us = milestone_us(sample, "editor_ready");
            let external_us = sample.external.as_micros();
            let mut measurements = Vec::with_capacity(sample.milestones_us.len() + 5);
            measurements.push(EvidenceMeasurement {
                name: "external".to_owned(),
                unit: "ms".to_owned(),
                value: external_us as f64 / 1_000.0,
            });
            measurements.push(EvidenceMeasurement {
                name: "internal".to_owned(),
                unit: "ms".to_owned(),
                value: internal_us as f64 / 1_000.0,
            });
            measurements.push(EvidenceMeasurement {
                name: "process_overhead".to_owned(),
                unit: "ms".to_owned(),
                value: external_us.saturating_sub(internal_us) as f64 / 1_000.0,
            });
            measurements.extend([
                EvidenceMeasurement {
                    name: "process_cpu_at_ready_observation".into(),
                    unit: "ms".into(),
                    value: sample.process_cpu_at_observation.as_secs_f64() * 1_000.0,
                },
                EvidenceMeasurement {
                    name: "cpu_observation_lag".into(),
                    unit: "ms".into(),
                    value: sample.cpu_observation_lag.as_secs_f64() * 1_000.0,
                },
            ]);
            measurements.extend(sample.milestones_us.iter().map(|(name, value)| {
                EvidenceMeasurement {
                    name: format!("milestone.{name}"),
                    unit: "ms".to_owned(),
                    value: *value as f64 / 1_000.0,
                }
            }));
            samples.push(EvidenceSample {
                cohort: cohort.to_owned(),
                run: index + 1,
                shared_from: None,
                measurements,
            });
        }
    }
    samples
}

fn measure_editor_ready(
    executable: &Path,
    directory: &Path,
    sequence: u64,
) -> Result<StartupSample, String> {
    let ready = ReadyEvent::create(sequence)?;
    let trace = directory.join(format!("startup-trace-{sequence}.txt"));
    let started = Instant::now();
    let mut command = startup_command(executable, directory, ready.name(), &trace);
    let mut child = ChildGuard::spawn(
        &mut command,
        &format!("cannot start {}", executable.display()),
    )?;
    let result = (|| {
        ready.wait(START_TIMEOUT)?;
        let external = started.elapsed();
        let process_cpu_at_observation = process_metrics::cpu_time(&child)?;
        let cpu_observation_lag = started.elapsed().saturating_sub(external);
        Ok(StartupSample {
            external,
            milestones_us: finish_startup(&mut child, &trace)?,
            process_cpu_at_observation,
            cpu_observation_lag,
        })
    })();
    with_cleanup(result, child.kill_and_wait())
}

/// The product exits by itself once it is ready, so by now it may already have gone: its trace
/// and exit status say whether the start was good, not whether it still runs.
fn finish_startup(child: &mut ChildGuard, trace: &Path) -> Result<Vec<(String, u128)>, String> {
    let milestones_us = wait_for_startup_trace(trace)?;
    let status = wait_for_exit(child, EXIT_TIMEOUT)?;
    if !status.success() {
        return Err(format!(
            "diagnostic startup instance exited unsuccessfully: {status}"
        ));
    }
    Ok(milestones_us)
}

fn startup_command(executable: &Path, directory: &Path, ready: &str, trace: &Path) -> Command {
    let mut command = Command::new(executable);
    command
        .current_dir(directory)
        .env("STICKYMD_DIAGNOSTIC_READY_EVENT", ready)
        .env("STICKYMD_DIAGNOSTIC_STARTUP_TRACE", trace)
        .env("STICKYMD_DIAGNOSTIC_EXIT_AFTER_READY", "1")
        // Fine substeps are opt-in observations, never part of a formal cohort.
        .env_remove("STICKYMD_DIAGNOSTIC_STARTUP_DETAILS")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn wait_for_startup_trace(path: &Path) -> Result<Vec<(String, u128)>, String> {
    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        match fs::read_to_string(path) {
            Ok(content) => return crate::startup_trace::parse(&content),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "cannot read startup trace {}: {error}",
                    path.display()
                ));
            }
        }
        if Instant::now() >= deadline {
            return Err(format!("startup trace was not written: {}", path.display()));
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn print_startup_sample(kind: &str, run: usize, sample: &StartupSample) {
    let internal = sample
        .milestones_us
        .last()
        .map_or(0.0, |(_, value)| *value as f64 / 1_000.0);
    let font_begin = milestone_us(sample, "font_system_begin");
    let font_end = milestone_us(sample, "font_system_end");
    runtime_report!(
        "startup sample kind={kind} run={run} external_ms={:.3} internal_ms={internal:.3} process_overhead_ms={:.3} font_system_ms={:.3} process_cpu_at_ready_observation_ms={:.3} cpu_observation_lag_ms={:.3}",
        sample.external.as_secs_f64() * 1_000.0,
        (sample.external.as_secs_f64() * 1_000.0 - internal).max(0.0),
        font_end.saturating_sub(font_begin) as f64 / 1_000.0,
        sample.process_cpu_at_observation.as_secs_f64() * 1_000.0,
        sample.cpu_observation_lag.as_secs_f64() * 1_000.0,
    );
}

fn milestone_us(sample: &StartupSample, name: &str) -> u128 {
    sample
        .milestones_us
        .iter()
        .find_map(|(observed, value)| (observed == name).then_some(*value))
        .unwrap_or_default()
}

fn print_startup_summary(
    kind: &str,
    samples: &[StartupSample],
    expected_count: usize,
) -> Result<StartupSummary, String> {
    if samples.len() != expected_count {
        return Err(format!("{kind} startup produced {} samples", samples.len()));
    }
    let mut external = samples
        .iter()
        .map(|sample| sample.external)
        .collect::<Vec<_>>();
    external.sort_unstable();
    let p50 = nearest_rank(&external, 50)?;
    let p90 = nearest_rank(&external, 90)?;
    let p95 = nearest_rank(&external, 95)?;
    let p99 = nearest_rank(&external, 99)?;
    let max = *external
        .last()
        .ok_or_else(|| "startup samples are empty".to_owned())?;
    let total_us = external
        .iter()
        .try_fold(0_u128, |total, sample| {
            total.checked_add(sample.as_micros())
        })
        .ok_or_else(|| "startup sample duration sum overflowed".to_owned())?;
    let mean_us = total_us / external.len() as u128;
    let variance = external.iter().fold(0.0_f64, |total, sample| {
        let delta = sample.as_micros() as f64 - mean_us as f64;
        total + delta * delta
    }) / external.len() as f64;
    let stddev_us = variance.sqrt().round() as u128;
    runtime_report!(
        "startup summary kind={kind} samples={} p50_ms={:.3} p90_ms={:.3} p95_ms={:.3} p99_ms={:.3} max_ms={:.3} mean_ms={:.3} stddev_ms={:.3}",
        external.len(),
        p50.as_secs_f64() * 1_000.0,
        p90.as_secs_f64() * 1_000.0,
        p95.as_secs_f64() * 1_000.0,
        p99.as_secs_f64() * 1_000.0,
        max.as_secs_f64() * 1_000.0,
        mean_us as f64 / 1_000.0,
        stddev_us as f64 / 1_000.0,
    );
    for name in [
        "program_dir_ready",
        "single_instance_ready",
        "persistence_ready",
        "config_ready",
        "document_ready",
        "event_loop_ready",
        "window_created",
        "surface_ready",
        "display_ready",
        "font_system_end",
        "source_buffer_ready",
        "source_layout_end",
        "source_projection_ready",
        "monitor_ready",
        "tray_ready",
        "window_visible",
        "opacity_ready",
        "topmost_ready",
        "focus_ready",
        "guards_ready",
        "shell_ready",
        "editor_ready",
    ] {
        let mut values = samples
            .iter()
            .map(|sample| Duration::from_micros(milestone_us(sample, name) as u64))
            .collect::<Vec<_>>();
        values.sort_unstable();
        runtime_report!(
            "startup milestone kind={kind} name={name} p50_ms={:.3} p95_ms={:.3}",
            nearest_rank(&values, 50)?.as_secs_f64() * 1_000.0,
            nearest_rank(&values, 95)?.as_secs_f64() * 1_000.0,
        );
    }
    Ok(StartupSummary {
        p50,
        p90,
        p95,
        p99,
        max,
        mean_us,
        stddev_us,
    })
}

fn nearest_rank(samples: &[Duration], percentile: usize) -> Result<Duration, String> {
    if samples.is_empty() || !(1..=100).contains(&percentile) {
        return Err("nearest-rank percentile requires samples and 1..=100".to_owned());
    }
    let rank = samples.len().saturating_mul(percentile).div_ceil(100);
    samples
        .get(rank.saturating_sub(1))
        .copied()
        .ok_or_else(|| "percentile rank is outside startup samples".to_owned())
}

fn run_window_shell_lifecycle(
    repository: &Path,
    program_directory: &Path,
    executable: &Path,
    primary: &mut Child,
) -> Result<(), String> {
    let window = crate::window_control::visible_window(primary.id())?;
    runtime_report!(
        "Phase 8 runtime paper rect={:?}",
        crate::window_control::window_rect(window)?
    );
    // The HWND becomes observable immediately after `ShowWindow`, while the
    // UI thread applies its configured layered alpha in the following native
    // projection step. Poll the native fact instead of racing those two calls.
    wait_for_layered_alpha(window, Some(245))?;

    // Exercise all three supported edges through physical pointer dragging and
    // real focus loss. Headless reducer tests own the exact virtual-clock
    // boundaries; this copied-Release receipt proves the native bridge reaches
    // the 700-ms auto-collapse path without a product-only test command channel.
    exercise_primary_edge(
        program_directory,
        window,
        crate::window_control::PrimaryDockEdge::Left,
        "left",
    )?;
    // Change edges directly from an expanded sensor reveal. This is a distinct
    // product path from Floating -> Dock: the new edge must win over detach
    // from the previous edge in the same drag completion.
    exercise_primary_edge(
        program_directory,
        window,
        crate::window_control::PrimaryDockEdge::Top,
        "top",
    )?;
    exercise_primary_edge(
        program_directory,
        window,
        crate::window_control::PrimaryDockEdge::Left,
        "left",
    )?;

    // Pin is deliberately enabled before the Right-edge focus-loss cycle.
    // The same auto-collapse/reveal behavior must hold with configured
    // topmost ON, proving that Pin contributes only to effective Z-order.
    crate::window_control::click_toolbar(window, crate::window_control::ToolbarControl::Topmost)?;
    wait_for_config_field(program_directory, "always_on_top = true")?;
    if !crate::window_control::is_topmost(window)? {
        return Err("configured topmost did not reach the real HWND".to_owned());
    }
    exercise_primary_edge(
        program_directory,
        window,
        crate::window_control::PrimaryDockEdge::Right,
        "right",
    )?;
    move_to_primary_floating_and_wait(program_directory, window, "after pinned right edge")?;
    if !crate::window_control::is_topmost(window)? {
        return Err("configured topmost was lost across auto-collapse/reveal".to_owned());
    }
    crate::window_control::click_toolbar(window, crate::window_control::ToolbarControl::Topmost)?;
    wait_for_config_field(program_directory, "always_on_top = false")?;
    if crate::window_control::is_topmost(window)? {
        return Err("cleared configured topmost remained on the real HWND".to_owned());
    }

    // A screen corner is simultaneously eligible for Top and one horizontal
    // edge. Exercise both physical corners so the runtime bridge preserves the
    // frozen Top > Left > Right tie order instead of only proving the reducer.
    for right in [false, true] {
        move_to_primary_floating_and_wait(
            program_directory,
            window,
            if right {
                "before top-right corner"
            } else {
                "before top-left corner"
            },
        )?;
        crate::window_control::move_to_primary_corner(window, right)?;
        wait_for_config_field(program_directory, "dock_edge = \"top\"")?;
    }
    move_to_primary_floating_and_wait(program_directory, window, "after top-right corner")?;

    wait_for_config_field(program_directory, "theme = \"system\"")?;
    for theme in ["dark", "light", "system"] {
        crate::window_control::click_toolbar(window, crate::window_control::ToolbarControl::Theme)?;
        wait_for_config_field(program_directory, &format!("theme = \"{theme}\""))?;
    }

    crate::window_control::click_toolbar(window, crate::window_control::ToolbarControl::Opacity)?;
    crate::window_control::commit_opacity_slider(window, 70)?;
    wait_for_config_field(program_directory, "opacity = 70")?;
    wait_for_layered_alpha(window, Some(179))?;
    crate::window_control::commit_opacity_slider(window, 100)?;
    wait_for_config_field(program_directory, "opacity = 100")?;
    wait_for_layered_alpha(window, None)?;
    let note_before_opacity_check =
        opacity_popup::verify_button_closes_open_popup(program_directory, window)?;

    crate::window_control::request_close(window)?;
    if let Err(error) = wait_for_window_visibility(window, false) {
        let process_state = match primary
            .try_wait()
            .map_err(|inspect| format!("cannot inspect close-to-tray process: {inspect}"))?
        {
            Some(status) => format!("exited with {status}"),
            None => "still running".to_owned(),
        };
        return Err(format!("{error}; primary process is {process_state}"));
    }
    ensure_alive(primary, "close-to-tray primary instance")?;

    // Let the primary finish any close-triggered save before isolating the
    // secondary-instance wake effect.
    thread::sleep(Duration::from_millis(300));
    note_before_opacity_check.verify_unchanged()?;
    let note = program_directory.join("note/note.md");
    let config = program_directory.join("note/config.toml");
    let before = (file_state(&note)?, file_state(&config)?);
    let mut secondary = start(executable)?;
    let secondary_status = wait_for_exit(&mut secondary, EXIT_TIMEOUT)?;
    if !secondary_status.success() {
        return Err(format!(
            "same-directory wake instance exited unsuccessfully: {secondary_status}"
        ));
    }
    wait_for_window_visibility(window, true)?;
    ensure_alive(primary, "woken primary instance")?;
    let after = (file_state(&note)?, file_state(&config)?);
    if before != after {
        return Err("secondary-instance wake modified durable files".to_owned());
    }

    portable_isolation::run(repository, program_directory, executable, primary, window)
}

fn run_phase10_lifecycle(
    repository: &Path,
    program_directory: &Path,
    executable: &Path,
    primary: &mut Child,
) -> Result<(), String> {
    let window = crate::window_control::visible_window(primary.id())?;
    let initial_style = wait_for_tool_window_style(window)?;

    run_window_shell_lifecycle(repository, program_directory, executable, primary)?;
    let restored_style = wait_for_tool_window_style(window)?;

    verify_zoomed_toolbar_alignment(program_directory, primary, window)?;

    crate::window_control::resize_to_dip(window, 220, 120)?;
    wait_for_config_field(program_directory, "width_dip = 220")?;
    wait_for_config_field(program_directory, "height_dip = 120")?;
    let compact = crate::window_control::window_rect(window)?;
    if compact.width == 0 || compact.height == 0 {
        return Err("Phase 10 compact HWND has an empty extent".to_owned());
    }

    crate::window_control::click_toolbar(window, crate::window_control::ToolbarControl::Opacity)?;
    crate::window_control::commit_opacity_slider(window, 40)?;
    wait_for_config_field(program_directory, "opacity = 40")?;
    wait_for_layered_alpha(window, Some(102))?;
    runtime_report!(
        "Phase 10 runtime initial_style={initial_style:?} restored_style={restored_style:?} compact_rect={compact:?} opacity=40"
    );
    Ok(())
}

fn verify_zoomed_toolbar_alignment(
    program_directory: &Path,
    primary: &mut Child,
    window: crate::window_control::WindowHandle,
) -> Result<(), String> {
    crate::window_control::switch_to_source(primary.id())?;
    wait_for_config_field(program_directory, "view_mode = \"source\"")?;
    crate::window_control::focus_source_editor(window)?;

    let mut current_zoom = 100_u16;
    for target_zoom in [50_u16, 100, 300] {
        if target_zoom == 100 {
            crate::window_control::press_zoom_reset(window)?;
        } else {
            let steps = current_zoom.abs_diff(target_zoom) / 10;
            for _ in 0..steps {
                if target_zoom > current_zoom {
                    crate::window_control::press_zoom_in(window)?;
                } else {
                    crate::window_control::press_zoom_out(window)?;
                }
            }
        }
        wait_for_config_field(
            program_directory,
            &format!("content_zoom_percent = {target_zoom}"),
        )?;
        verify_toolbar_view_clicks(program_directory, primary, window, target_zoom, false)?;
        current_zoom = target_zoom;
    }

    crate::window_control::press_zoom_reset(window)?;
    wait_for_config_field(program_directory, "content_zoom_percent = 100")
}

fn verify_toolbar_view_clicks(
    program_directory: &Path,
    child: &mut Child,
    window: crate::window_control::WindowHandle,
    zoom: u16,
    finish_in_split: bool,
) -> Result<(), String> {
    crate::window_control::switch_to_source(child.id())?;
    wait_for_config_field(program_directory, "view_mode = \"source\"")?;
    crate::window_control::switch_to_preview(window)?;
    wait_for_config_field(program_directory, "view_mode = \"preview\"")?;
    crate::window_control::switch_to_split(window)?;
    wait_for_config_field(program_directory, "view_mode = \"split\"")?;
    if !finish_in_split {
        crate::window_control::switch_to_source(child.id())?;
        wait_for_config_field(program_directory, "view_mode = \"source\"")?;
    }
    ensure_alive(child, "Phase 10 zoomed toolbar instance")?;
    runtime_report!(
        "Phase 10 runtime zoom={zoom} shell paint coordinates and simulated toolbar hit targets remained aligned"
    );
    Ok(())
}

fn run_phase11b_lifecycle(program_directory: &Path, primary: &mut Child) -> Result<(), String> {
    let window = crate::window_control::visible_window(primary.id())?;
    let note = program_directory.join("note/note.md");
    crate::window_control::click_math_conversion(window)?;
    wait_for_note(&note, |bytes| bytes == PHASE11B_CONVERTED.as_bytes())?;
    wait_for_source_projection(window, PHASE11B_CONVERTED.as_bytes())?;
    crate::window_control::switch_to_split(window)?;
    wait_for_config_field(program_directory, "view_mode = \"split\"")?;
    crate::window_control::focus_split_preview(window)?;
    wait_for_preview_projection(window, &["Phase 11-B", "$x^2+中$", "$$\\frac{a}{b}$$"])?;
    crate::window_control::switch_to_preview(window)?;
    wait_for_config_field(program_directory, "view_mode = \"preview\"")?;
    wait_for_preview_projection(window, &["Phase 11-B", "$x^2+中$", "$$\\frac{a}{b}$$"])?;
    ensure_alive(primary, "post Phase 11-B toolbar-conversion lifecycle")?;
    runtime_report!(
        "Phase 11-B runtime toolbar conversion, immediate source projection, preview relayout, literal safety, and autosave lifecycle PASS"
    );
    Ok(())
}

fn exercise_primary_edge(
    program_directory: &Path,
    window: crate::window_control::WindowHandle,
    edge: crate::window_control::PrimaryDockEdge,
    config_value: &str,
) -> Result<(), String> {
    runtime_report!("Phase 8 runtime edge={config_value} transition=drag");
    crate::window_control::move_to_primary_edge(window, edge)?;
    wait_for_config_field(
        program_directory,
        &format!("dock_edge = \"{config_value}\""),
    )
    .map_err(|error| {
        let shell = observe_shell(window).map_or_else(
            |inspect| format!("unavailable: {inspect}"),
            |facts| format_shell_observation(&facts),
        );
        format!("edge={config_value}: {error}; shell={shell}")
    })?;
    crate::window_control::focus_shell_desktop(window)?;
    wait_for_primary_edge_state(window, edge, true)?;
    reveal_primary_edge_and_wait(window, edge)
}

fn move_to_primary_floating_and_wait(
    program_directory: &Path,
    window: crate::window_control::WindowHandle,
    stage: &str,
) -> Result<(), String> {
    runtime_report!("Phase 8 runtime floating transition={stage}");
    crate::window_control::move_to_primary_floating(window)?;
    wait_for_config_field(program_directory, "dock_edge = \"none\"").map_err(|error| {
        let shell = observe_shell(window).map_or_else(
            |inspect| format!("unavailable: {inspect}"),
            |facts| format_shell_observation(&facts),
        );
        format!("{stage}: {error}; shell={shell}")
    })
}

fn wait_for_tool_window_style(
    window: crate::window_control::WindowHandle,
) -> Result<crate::window_control::WindowStyleFacts, String> {
    let deadline = Instant::now() + START_TIMEOUT;
    let mut observed = crate::window_control::style_facts(window)?;
    while Instant::now() < deadline {
        observed = crate::window_control::style_facts(window)?;
        if observed.tool_window
            && !observed.app_window
            && !observed.no_activate
            && !observed.transparent
        {
            return Ok(observed);
        }
        thread::sleep(Duration::from_millis(10));
    }
    Err(format!(
        "Phase 10 tool-window style invariant failed: {observed:?}"
    ))
}

fn wait_for_config_field(program_directory: &Path, expected: &str) -> Result<(), String> {
    let path = program_directory.join("note/config.toml");
    let deadline = Instant::now() + START_TIMEOUT;
    let mut observed = String::new();
    while Instant::now() < deadline {
        if let Ok(source) = fs::read_to_string(&path) {
            observed = source;
            if observed.contains(expected) {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_millis(25));
    }
    let expected_key = expected
        .split('=')
        .next()
        .map(str::trim)
        .unwrap_or(expected);
    let observed_field = observed
        .lines()
        .find(|line| line.split('=').next().map(str::trim) == Some(expected_key))
        .unwrap_or("<missing>");
    Err(format!(
        "config did not contain `{expected}` within {} seconds: {}; observed_field={observed_field:?} config_bytes={}",
        START_TIMEOUT.as_secs(),
        path.display(),
        observed.len(),
    ))
}

fn prepare_isolation_layout(program_directory: &Path) -> Result<(), String> {
    let note_directory = program_directory.join("note");
    fs::create_dir(&note_directory)
        .map_err(|error| format!("cannot create isolated note directory: {error}"))?;
    fs::write(
        note_directory.join("note.md"),
        "# Independent Phase 8 portable instance\n",
    )
    .map_err(|error| format!("cannot seed isolated note: {error}"))?;
    fs::write(
        note_directory.join("config.toml"),
        "version = 1\ntheme = \"light\"\nview_mode = \"source\"\n",
    )
    .map_err(|error| format!("cannot seed isolated config: {error}"))
}

fn wait_for_window_visibility(
    window: crate::window_control::WindowHandle,
    expected: bool,
) -> Result<(), String> {
    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        if crate::window_control::is_visible(window)? == expected {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(25));
    }
    Err(format!(
        "StickyMD window did not become {} within {} seconds",
        if expected { "visible" } else { "hidden" },
        START_TIMEOUT.as_secs()
    ))
}

fn wait_for_layered_alpha(
    window: crate::window_control::WindowHandle,
    expected: Option<u8>,
) -> Result<(), String> {
    let deadline = Instant::now() + START_TIMEOUT;
    let mut observed = None;
    let mut last_error = None;
    while Instant::now() < deadline {
        match crate::window_control::layered_alpha(window) {
            Ok(alpha) => {
                observed = Some(alpha);
                last_error = None;
                let matches = match expected {
                    Some(value) => alpha.layered && alpha.alpha == Some(value),
                    None => !alpha.layered && alpha.alpha.is_none(),
                };
                if matches {
                    return Ok(());
                }
            }
            Err(error) => last_error = Some(error),
        }
        thread::sleep(Duration::from_millis(10));
    }
    Err(format!(
        "whole-window alpha did not become {expected:?} within {} seconds; last observation={observed:?}; last query error={last_error:?}",
        START_TIMEOUT.as_secs(),
    ))
}

/// A case that ended after two runs reports its maximum and raw samples only (plan 11
/// #resource-early-stop).
fn reported(statistic: &str, runs: usize) -> bool {
    runs >= RESOURCE_REPETITIONS || statistic.ends_with("max")
}

fn memory_measurements(mode: &str, samples: &[MemorySample]) -> Vec<EvidenceMeasurement> {
    let mut private_working_set = samples
        .iter()
        .map(|sample| sample.private_working_set_bytes)
        .collect::<Vec<_>>();
    let mut private_bytes = samples
        .iter()
        .map(|sample| sample.private_bytes)
        .collect::<Vec<_>>();
    private_working_set.sort_unstable();
    private_bytes.sort_unstable();
    let middle = samples.len() / 2;
    [
        ("private_working_set_median", private_working_set[middle]),
        (
            "private_working_set_max",
            private_working_set[samples.len() - 1],
        ),
        ("private_bytes_median", private_bytes[middle]),
        ("private_bytes_max", private_bytes[samples.len() - 1]),
    ]
    .into_iter()
    .filter(|(statistic, _)| reported(statistic, samples.len()))
    .map(|(statistic, value)| EvidenceMeasurement {
        name: format!("{mode}.{statistic}"),
        unit: "bytes".to_owned(),
        value: value as f64,
    })
    .collect()
}

fn cpu_measurements(mode: &str, samples: &[f64]) -> Vec<EvidenceMeasurement> {
    if samples.is_empty() {
        return Vec::new();
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    [
        ("idle_cpu_median", sorted[middle]),
        ("idle_cpu_p95", sorted[nearest_rank_index(sorted.len(), 95)]),
        ("idle_cpu_max", sorted[sorted.len() - 1]),
    ]
    .into_iter()
    .filter(|(statistic, _)| reported(statistic, sorted.len()))
    .map(|(statistic, value)| EvidenceMeasurement {
        name: format!("{mode}.{statistic}"),
        unit: "percent".to_owned(),
        value,
    })
    .collect()
}

fn duration_measurements(mode: &str, samples: &[Duration]) -> Vec<EvidenceMeasurement> {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let middle = sorted.len() / 2;
    [
        ("median", sorted[middle]),
        ("max", sorted[sorted.len() - 1]),
    ]
    .into_iter()
    .filter(|(statistic, _)| reported(statistic, sorted.len()))
    .map(|(statistic, value)| EvidenceMeasurement {
        name: format!("{mode}.{statistic}"),
        unit: "ms".to_owned(),
        value: value.as_secs_f64() * 1_000.0,
    })
    .collect()
}

/// `observe` confirms, in every bucket, that the instance still is what the sample names.
fn measure_idle_cpu(
    child: &mut Child,
    mode: &str,
    logical_processors: usize,
    window: crate::window_control::WindowHandle,
    observe: impl Fn(&Child) -> Result<(), String>,
) -> Result<IdleCpu, String> {
    const BUCKETS: u32 = 6;
    let before = process_metrics::cpu_time(child)?;
    let wall_started = Instant::now();
    let mut previous_cpu = before;
    let mut previous_wall = wall_started;
    for bucket in 1..=BUCKETS {
        // Every bucket sleeps in full, so that a stall never leaves two checks back to back. It
        // only lengthens the window, which can raise the reading but not lower it.
        thread::sleep(CPU_INTERVAL / BUCKETS);
        ensure_alive(child, &format!("{mode} idle CPU instance"))?;
        let current_cpu = process_metrics::cpu_time(child)?;
        let current_wall = Instant::now();
        observe(child)?;
        let bucket_cpu = current_cpu.saturating_sub(previous_cpu).as_secs_f64()
            / current_wall.duration_since(previous_wall).as_secs_f64()
            / logical_processors as f64
            * 100.0;
        let memory = process_metrics::memory(child)?;
        let rect = crate::window_control::window_rect(window)?;
        runtime_report!(
            "resource cpu bucket mode={mode} bucket={}/{} average_percent={bucket_cpu:.6} \
             private_working_set_bytes={} private_bytes={} window_x={} window_y={} \
             window_width={} window_height={}",
            bucket,
            BUCKETS,
            memory.private_working_set_bytes,
            memory.private_bytes,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
        );
        previous_cpu = current_cpu;
        previous_wall = current_wall;
    }
    let cpu = IdleCpu::new(previous_cpu.saturating_sub(before), logical_processors);
    runtime_report!(
        "resource cpu mode={mode} interval_seconds={:.3} average_percent={:.6}",
        previous_wall.duration_since(wall_started).as_secs_f64(),
        cpu.percent()
    );
    Ok(cpu)
}

fn wait_for_primary_left_state(
    window: crate::window_control::WindowHandle,
    collapsed: bool,
) -> Result<(), String> {
    wait_for_primary_edge_state(
        window,
        crate::window_control::PrimaryDockEdge::Left,
        collapsed,
    )
}

fn wait_for_primary_edge_state(
    window: crate::window_control::WindowHandle,
    edge: crate::window_control::PrimaryDockEdge,
    collapsed: bool,
) -> Result<(), String> {
    wait_for_primary_edge_state_with_timeout(window, edge, collapsed, START_TIMEOUT)
}

fn wait_for_primary_edge_state_with_timeout(
    window: crate::window_control::WindowHandle,
    edge: crate::window_control::PrimaryDockEdge,
    collapsed: bool,
    timeout: Duration,
) -> Result<(), String> {
    let expectation = if collapsed {
        ShellStateExpectation::PrimaryEdgeCollapsed(edge)
    } else {
        ShellStateExpectation::PrimaryEdgeExpanded(edge)
    };
    wait_for_shell_state(window, expectation, timeout).map(|_| ())
}

fn wait_for_shell_state(
    window: crate::window_control::WindowHandle,
    expectation: ShellStateExpectation,
    timeout: Duration,
) -> Result<ShellObservation, String> {
    let deadline = Instant::now() + timeout;
    let mut last = None;
    while Instant::now() < deadline {
        let observed = observe_shell(window)?;
        if shell_matches(&observed, expectation) {
            return Ok(observed);
        }
        last = Some(observed);
        thread::sleep(Duration::from_millis(10));
    }
    Err(format!(
        "expected={expectation:?} timeout_seconds={:.3} actual={}",
        timeout.as_secs_f64(),
        last.as_ref()
            .map_or_else(|| "unobserved".to_owned(), format_shell_observation)
    ))
}

fn observe_shell(window: crate::window_control::WindowHandle) -> Result<ShellObservation, String> {
    let rect = crate::window_control::window_rect(window)?;
    thread::sleep(Duration::from_millis(20));
    let final_rect = crate::window_control::window_rect(window)?;
    Ok(ShellObservation {
        visible: crate::window_control::is_visible(window)?,
        rect: final_rect,
        work: crate::window_control::primary_work_area()?,
        activation: crate::window_control::activation_facts(window)?,
        cursor: crate::window_control::cursor_facts(window)?,
        style: crate::window_control::style_facts(window)?,
        topmost: crate::window_control::is_topmost(window)?,
        alpha: crate::window_control::layered_alpha(window)?,
        title: crate::window_control::title(window)?,
        stable_geometry: rect == final_rect,
    })
}

fn shell_matches(observed: &ShellObservation, expectation: ShellStateExpectation) -> bool {
    let rect_right = i64::from(observed.rect.x) + i64::from(observed.rect.width);
    let work_right = i64::from(observed.work.x) + i64::from(observed.work.width);
    let edge_expanded = |edge| match edge {
        crate::window_control::PrimaryDockEdge::Left => {
            (observed.rect.x - observed.work.x).abs() <= 1
        }
        crate::window_control::PrimaryDockEdge::Right => (rect_right - work_right).abs() <= 1,
        crate::window_control::PrimaryDockEdge::Top => {
            (observed.rect.y - observed.work.y).abs() <= 1
        }
    };
    match expectation {
        ShellStateExpectation::Visible => observed.visible && observed.stable_geometry,
        ShellStateExpectation::Hidden => !observed.visible,
        ShellStateExpectation::PrimaryEdgeCollapsed(edge) => {
            observed.visible
                && observed.stable_geometry
                && primary_edge_collapsed(observed.rect.into(), observed.work.into(), edge)
        }
        ShellStateExpectation::PrimaryEdgeExpanded(edge) => {
            observed.visible && observed.stable_geometry && edge_expanded(edge)
        }
        ShellStateExpectation::EditorInputReady => {
            observed.visible
                && observed.stable_geometry
                && observed.activation.foreground
                && observed.activation.active
                && observed.activation.focused
        }
    }
}

fn format_shell_observation(observed: &ShellObservation) -> String {
    format!(
        "visible={} stable_geometry={} rect={:?} work={:?} foreground={} active={} focused={} captured={} cursor=({},{} inside={}) title={:?} topmost={} alpha={:?} style={:?}",
        observed.visible,
        observed.stable_geometry,
        observed.rect,
        observed.work,
        observed.activation.foreground,
        observed.activation.active,
        observed.activation.focused,
        observed.activation.captured,
        observed.cursor.x,
        observed.cursor.y,
        observed.cursor.inside_window,
        observed.title,
        observed.topmost,
        observed.alpha,
        observed.style,
    )
}

fn reveal_primary_left_and_wait(window: crate::window_control::WindowHandle) -> Result<(), String> {
    reveal_primary_edge_and_wait(window, crate::window_control::PrimaryDockEdge::Left)
}

fn reveal_primary_edge_and_wait(
    window: crate::window_control::WindowHandle,
    edge: crate::window_control::PrimaryDockEdge,
) -> Result<(), String> {
    const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(1);
    let deadline = Instant::now() + START_TIMEOUT;
    let mut last_error = None;
    while Instant::now() < deadline {
        crate::window_control::reveal_primary_sensor(window, edge)?;
        match wait_for_primary_edge_state_with_timeout(window, edge, false, ATTEMPT_TIMEOUT) {
            Ok(()) => return Ok(()),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| "StickyMD sensor reveal produced no observation".into()))
}

/// Runs the window stress procedure and returns its readings before and after.
fn run_window_leak_cycles(
    program_directory: &Path,
    executable: &Path,
    child: &mut Child,
    window: crate::window_control::WindowHandle,
) -> Result<[crate::resource_plan::window_stress::Readings; 2], String> {
    const ANIMATION_CYCLES: usize = 1_000;
    const TRAY_CYCLES: usize = 100;
    const CONTROL_CYCLES: usize = 100;
    reveal_primary_left_and_wait(window)?;
    warm_window_leak_paths(program_directory, executable, child, window)?;
    thread::sleep(Duration::from_secs(2));
    let before_memory = process_metrics::memory(child)?;
    let before_objects = process_metrics::objects(child)?;
    let before_cpu = process_metrics::cpu_time(child)?;
    let cycle_started = Instant::now();
    for cycle in 0..ANIMATION_CYCLES {
        crate::window_control::park_cursor_at_primary_right(window)?;
        crate::window_control::click_toolbar(
            window,
            crate::window_control::ToolbarControl::Collapse,
        )?;
        wait_for_primary_left_state(window, true)?;
        reveal_primary_left_and_wait(window)?;
        if cycle % 250 == 249 {
            let checkpoint = process_metrics::memory(child)?;
            runtime_report!(
                "window cycle checkpoint expand_collapse={} private_bytes={}",
                cycle + 1,
                checkpoint.private_bytes
            );
        }
    }
    let cycle_elapsed = cycle_started.elapsed();
    let after_cpu = process_metrics::cpu_time(child)?;
    let animation_cpu =
        after_cpu.saturating_sub(before_cpu).as_secs_f64() / cycle_elapsed.as_secs_f64() * 100.0;
    runtime_report!(
        "window animation cycles={} elapsed_seconds={:.3} single_core_cpu_percent={animation_cpu:.3}",
        ANIMATION_CYCLES,
        cycle_elapsed.as_secs_f64()
    );

    for _ in 0..TRAY_CYCLES {
        crate::window_control::request_close(window)?;
        wait_for_window_visibility(window, false)?;
        let mut secondary = start(executable)?;
        let status = wait_for_exit(&mut secondary, EXIT_TIMEOUT)?;
        if !status.success() {
            return Err(format!("tray-cycle wake instance failed: {status}"));
        }
        wait_for_window_visibility(window, true)?;
    }

    for _ in 0..CONTROL_CYCLES {
        crate::window_control::click_toolbar(
            window,
            crate::window_control::ToolbarControl::Topmost,
        )?;
    }
    for _ in 0..102 {
        crate::window_control::click_toolbar(window, crate::window_control::ToolbarControl::Theme)?;
    }
    crate::window_control::click_toolbar(window, crate::window_control::ToolbarControl::Opacity)?;
    for cycle in 0..CONTROL_CYCLES {
        crate::window_control::commit_opacity_slider(
            window,
            if cycle % 2 == 0 { 70 } else { 100 },
        )?;
    }
    wait_for_config_field(program_directory, "opacity = 100")?;
    run_persistence_and_image_leak_cycles(program_directory, child, window, 100)?;
    thread::sleep(Duration::from_secs(2));
    ensure_alive(child, "post-cycle Phase 8 resource instance")?;
    let after_memory = process_metrics::memory(child)?;
    let after_objects = process_metrics::objects(child)?;
    runtime_report!(
        "window cycle resources before_private_bytes={} after_private_bytes={} before_objects={before_objects:?} after_objects={after_objects:?}",
        before_memory.private_bytes,
        after_memory.private_bytes
    );
    let readings = |memory: MemorySample, objects: process_metrics::ObjectSample| {
        [
            memory.private_bytes,
            objects.handles.into(),
            objects.gdi_objects.into(),
            objects.user_objects.into(),
        ]
    };
    Ok([
        readings(before_memory, before_objects),
        readings(after_memory, after_objects),
    ])
}

fn warm_window_leak_paths(
    program_directory: &Path,
    executable: &Path,
    child: &mut Child,
    window: crate::window_control::WindowHandle,
) -> Result<(), String> {
    crate::window_control::park_cursor_at_primary_right(window)?;
    crate::window_control::click_toolbar(window, crate::window_control::ToolbarControl::Collapse)?;
    wait_for_primary_left_state(window, true)?;
    reveal_primary_left_and_wait(window)?;

    crate::window_control::request_close(window)?;
    wait_for_window_visibility(window, false)?;
    let mut secondary = start(executable)?;
    let status = wait_for_exit(&mut secondary, EXIT_TIMEOUT)?;
    if !status.success() {
        return Err(format!(
            "window resource warm-up wake instance failed: {status}"
        ));
    }
    wait_for_window_visibility(window, true)?;

    for _ in 0..2 {
        crate::window_control::click_toolbar(
            window,
            crate::window_control::ToolbarControl::Topmost,
        )?;
    }
    for _ in 0..3 {
        crate::window_control::click_toolbar(window, crate::window_control::ToolbarControl::Theme)?;
    }
    crate::window_control::click_toolbar(window, crate::window_control::ToolbarControl::Opacity)?;
    crate::window_control::commit_opacity_slider(window, 70)?;
    crate::window_control::commit_opacity_slider(window, 100)?;
    wait_for_config_field(program_directory, "opacity = 100")?;
    run_persistence_and_image_leak_cycles(program_directory, child, window, 1)
}

fn run_persistence_and_image_leak_cycles(
    program_directory: &Path,
    child: &mut Child,
    window: crate::window_control::WindowHandle,
    cycles: usize,
) -> Result<(), String> {
    let note = program_directory.join("note/note.md");
    crate::window_control::switch_to_source(child.id())?;
    wait_for_config_field(program_directory, "view_mode = \"source\"")?;
    reveal_primary_left_and_wait(window)?;
    crate::window_control::focus_source_editor(window)?;

    for cycle in 0..cycles {
        let external = format!("external reload cycle {cycle}\n").into_bytes();
        fs::write(&note, &external)
            .map_err(|error| format!("cannot simulate external reload: {error}"))?;
        wait_for_source_projection(window, &external)?;
        crate::window_control::press_enter(window)?;
        wait_for_note(&note, |bytes| {
            is_single_byte_insertion(bytes, &external, b'\n')
        })?;
        wait_for_window_title(window, |title| title == "StickyMD", "clean autosave")?;
        if cycle % 25 == 24 {
            print_cycle_checkpoint(child, "autosave_external_reload", cycle + 1)?;
        }
    }

    for cycle in 0..cycles {
        let source = fs::read(&note)
            .map_err(|error| format!("stage=conflict-source-read cycle={} {error}", cycle + 1))?;
        wait_for_source_projection(window, &source)
            .map_err(|error| format!("stage=conflict-source-ready cycle={} {error}", cycle + 1))?;
        crate::window_control::press_enter(window)
            .map_err(|error| format!("stage=conflict-edit cycle={} {error}", cycle + 1))?;
        wait_for_window_title(window, |title| title == "StickyMD *", "dirty edit")
            .map_err(|error| format!("stage=conflict-dirty cycle={} {error}", cycle + 1))?;
        let external = format!("external conflict cycle {cycle}\n");
        fs::write(&note, external.as_bytes())
            .map_err(|error| format!("cannot simulate external conflict: {error}"))?;
        wait_for_window_title(
            window,
            |title| title.contains("外部修改冲突"),
            "external conflict",
        )?;
        crate::window_control::press_f6(window)
            .map_err(|error| format!("stage=conflict-resolve cycle={} {error}", cycle + 1))?;
        wait_for_window_title(window, |title| title == "StickyMD", "conflict resolution")
            .map_err(|error| format!("stage=conflict-clean cycle={} {error}", cycle + 1))?;
        if cycle % 25 == 24 {
            print_cycle_checkpoint(child, "conflict", cycle + 1)?;
        }
    }

    let image_directory = program_directory.join("note/images");
    fs::create_dir_all(&image_directory)
        .map_err(|error| format!("cannot create image-cycle directory: {error}"))?;
    for cycle in 0..cycles {
        let leaf = format!("leak-cycle-{cycle}.bmp");
        write_bmp(&image_directory.join(&leaf), 128, 128, cycle)?;
        let external = format!("![cycle {cycle}](images/{leaf})\n");
        fs::write(&note, external.as_bytes())
            .map_err(|error| format!("cannot simulate image source reload: {error}"))?;
        wait_for_source_projection(window, external.as_bytes())?;
        crate::window_control::switch_to_preview(window)?;
        wait_for_config_field(program_directory, "view_mode = \"preview\"")
            .map_err(|error| format!("stage=image-preview-config cycle={} {error}", cycle + 1))?;
        thread::sleep(Duration::from_millis(150));
        crate::window_control::switch_to_source(child.id())?;
        wait_for_source_projection(window, external.as_bytes()).map_err(|error| {
            format!("stage=image-source-projection cycle={} {error}", cycle + 1)
        })?;
        wait_for_config_field(program_directory, "view_mode = \"source\"")
            .map_err(|error| format!("stage=image-source-config cycle={} {error}", cycle + 1))?;
        if cycle % 25 == 24 {
            print_cycle_checkpoint(child, "image_decode", cycle + 1)?;
        }
    }
    ensure_alive(child, "post persistence/image leak cycles")
}

fn wait_for_source_projection(
    window: crate::window_control::WindowHandle,
    expected: &[u8],
) -> Result<(), String> {
    let expected = std::str::from_utf8(expected)
        .map_err(|error| format!("source projection fixture is invalid UTF-8: {error}"))?;
    crate::window_control::focus_source_editor(window)
        .map_err(|error| format!("cannot focus source projection probe: {error}"))?;
    wait_for_shell_state(
        window,
        ShellStateExpectation::EditorInputReady,
        START_TIMEOUT,
    )?;
    crate::window_control::clear_clipboard()?;
    let deadline = Instant::now() + START_TIMEOUT;
    let mut last = None;
    let mut last_input_error = None;
    while Instant::now() < deadline {
        if let Err(error) = crate::window_control::press_select_all(window) {
            last_input_error = Some(error);
            crate::window_control::focus_source_editor(window).map_err(|focus_error| {
                format!(
                    "cannot restore source projection focus after input-route loss: {focus_error}"
                )
            })?;
            continue;
        }
        if let Err(error) = crate::window_control::press_copy(window) {
            last_input_error = Some(error);
            crate::window_control::focus_source_editor(window).map_err(|focus_error| {
                format!(
                    "cannot restore source projection focus after copy-route loss: {focus_error}"
                )
            })?;
            continue;
        }
        last = crate::window_control::clipboard_text()?;
        if last
            .as_deref()
            .is_some_and(|text| normalize_clipboard_newlines(text).as_ref() == expected)
        {
            crate::window_control::press_document_end(window)?;
            return Ok(());
        }
        thread::sleep(Duration::from_millis(20));
    }
    let _ = crate::window_control::press_document_end(window);
    let shell = observe_shell(window)?;
    Err(format!(
        "source projection did not reach expected text; expected_bytes={} actual_clipboard_bytes={} last_input_error={} shell={}",
        expected.len(),
        last.as_ref().map_or(0, String::len),
        last_input_error.as_deref().unwrap_or("none"),
        format_shell_observation(&shell),
    ))
}

fn wait_for_preview_projection(
    window: crate::window_control::WindowHandle,
    required_fragments: &[&str],
) -> Result<(), String> {
    crate::window_control::clear_clipboard()?;
    let deadline = Instant::now() + START_TIMEOUT;
    let mut last = None;
    while Instant::now() < deadline {
        crate::window_control::press_select_all(window)?;
        crate::window_control::press_copy(window)?;
        last = crate::window_control::clipboard_text()?;
        if last.as_deref().is_some_and(|text| {
            required_fragments
                .iter()
                .all(|fragment| text.contains(fragment))
        }) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(20));
    }
    Err(format!(
        "preview projection did not expose the converted document within {} seconds; required={required_fragments:?} actual={:?}",
        START_TIMEOUT.as_secs(),
        last.as_deref()
    ))
}

fn normalize_clipboard_newlines(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains("\r\n") {
        std::borrow::Cow::Owned(text.replace("\r\n", "\n"))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

fn is_single_byte_insertion(observed: &[u8], original: &[u8], inserted: u8) -> bool {
    if observed.len() != original.len().saturating_add(1) {
        return false;
    }
    observed.iter().enumerate().any(|(index, byte)| {
        *byte == inserted
            && observed[..index] == original[..index]
            && observed[index + 1..] == original[index..]
    })
}

fn wait_for_note(path: &Path, accepted: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + START_TIMEOUT;
    let mut observed = Vec::new();
    while Instant::now() < deadline {
        if let Ok(bytes) = fs::read(path) {
            observed = bytes;
            if accepted(&observed) {
                return Ok(observed);
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    Err(format!(
        "note did not reach the expected state; path={} bytes={}",
        path.display(),
        observed.len()
    ))
}

fn wait_for_window_title(
    window: crate::window_control::WindowHandle,
    accepted: impl Fn(&str) -> bool,
    label: &str,
) -> Result<(), String> {
    let deadline = Instant::now() + START_TIMEOUT;
    let mut observed = String::new();
    while Instant::now() < deadline {
        observed = crate::window_control::title(window)?;
        if accepted(&observed) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(20));
    }
    Err(format!(
        "window title did not reach {label}; last title={observed:?}"
    ))
}

fn print_cycle_checkpoint(child: &mut Child, label: &str, completed: usize) -> Result<(), String> {
    let memory = process_metrics::memory(child)?;
    runtime_report!(
        "lifecycle cycle checkpoint kind={label} completed={completed} private_bytes={}",
        memory.private_bytes
    );
    Ok(())
}

fn print_duration_summary(mode: &str, samples: &mut [Duration]) -> Result<(), String> {
    if samples.is_empty() {
        return Err(format!("{mode} produced no timing samples"));
    }
    samples.sort_unstable();
    let median = if reported("median", samples.len()) {
        format!("{:.3}", samples[samples.len() / 2].as_secs_f64() * 1_000.0)
    } else {
        "not-reported".to_owned()
    };
    runtime_report!(
        "timing summary mode={mode} runs={} median_ms={median} max_ms={:.3}",
        samples.len(),
        samples[samples.len() - 1].as_secs_f64() * 1_000.0
    );
    Ok(())
}

fn wait_for_view_mode(program_directory: &Path, expected: &str) -> Result<(), String> {
    let config = program_directory.join("note/config.toml");
    let deadline = Instant::now() + START_TIMEOUT;
    let needle = format!("view_mode = \"{expected}\"");
    while Instant::now() < deadline {
        if fs::read_to_string(&config).is_ok_and(|content| content.contains(&needle)) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(format!(
        "StickyMD did not acknowledge view mode `{expected}` in {}",
        config.display()
    ))
}

fn prepare_resource_layout(
    program_directory: &Path,
    view_mode: &str,
    formula_count: usize,
    image_count: usize,
    image_fixture: ImageResourceFixture,
) -> Result<(), String> {
    const RESOURCE_NOTE_SEED: &str =
        include_str!("../../../tests/fixtures/performance/resource-note-seed.md");
    prepare_resource_layout_with_seed(
        program_directory,
        view_mode,
        formula_count,
        image_count,
        image_fixture,
        RESOURCE_NOTE_SEED,
    )
}

fn prepare_startup_layout(program_directory: &Path) -> Result<(), String> {
    // Startup comparisons keep the existing mixed-note bytes. Resource cohorts
    // need math-free padding so their explicit formula counts remain accurate.
    const TYPICAL_NOTE_SEED: &str =
        include_str!("../../../tests/fixtures/performance/typical-note-seed.md");
    prepare_resource_layout_with_seed(
        program_directory,
        "source",
        0,
        0,
        ImageResourceFixture::None,
        TYPICAL_NOTE_SEED,
    )
}

fn prepare_resource_layout_with_seed(
    program_directory: &Path,
    view_mode: &str,
    formula_count: usize,
    image_count: usize,
    image_fixture: ImageResourceFixture,
    padding_seed: &str,
) -> Result<(), String> {
    let note_directory = program_directory.join("note");
    fs::create_dir(&note_directory)
        .map_err(|error| format!("cannot create resource note directory: {error}"))?;
    let mut fixture = String::from("# StickyMD Resource Baseline\n\n");
    for index in 0..formula_count {
        fixture.push_str(&format!(
            "Formula {index}: $x_{index}^2+y_{index}^2=1$.\n\n"
        ));
    }
    if image_count > 0 {
        write_tiny_png(&note_directory.join("images/local.png"))?;
        for index in 0..image_count {
            fixture.push_str(&format!("Image {index}:\n\n![local](images/local.png)\n\n"));
        }
    }
    if image_fixture == ImageResourceFixture::FourK {
        write_4k_bmp(&note_directory.join("images/large.bmp"))?;
        fixture.push_str("4K image:\n\n![large](images/large.bmp)\n\n");
    }
    if image_fixture == ImageResourceFixture::SaturatedCache {
        const IMAGE_COUNT: usize = 420;
        fs::create_dir_all(note_directory.join("images"))
            .map_err(|error| format!("cannot create saturated-cache fixture directory: {error}"))?;
        fixture.push_str("Cache saturation: ");
        for index in 0..IMAGE_COUNT {
            let leaf = format!("cache-{index}.bmp");
            write_bmp(&note_directory.join("images").join(&leaf), 128, 128, index)?;
            fixture.push_str(&format!("![cache-{index}](images/{leaf})"));
        }
        fixture.push_str("\n\n");
    }
    if fixture.len() < 20 * 1024 {
        while fixture.len() < 20 * 1024 {
            fixture.push_str(padding_seed);
        }
        // Truncating at a UTF-8 boundary can leave the fixture just under 20 KiB.
        while fixture.len() > 20 * 1024 {
            fixture.pop();
        }
    }
    fs::write(note_directory.join("note.md"), fixture)
        .map_err(|error| format!("cannot seed resource note: {error}"))?;
    fs::write(
        note_directory.join("config.toml"),
        format!("version = 1\ntheme = \"light\"\nview_mode = \"{view_mode}\"\n"),
    )
    .map_err(|error| format!("cannot seed resource config: {error}"))?;
    Ok(())
}

fn set_resource_zoom(program_directory: &Path, zoom: u16) -> Result<(), String> {
    let path = program_directory.join("note/config.toml");
    let mut config = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read resource config: {error}"))?;
    config.push_str(&format!("content_zoom_percent = {zoom}\n"));
    fs::write(&path, config).map_err(|error| format!("cannot seed resource zoom: {error}"))
}

fn write_4k_bmp(path: &Path) -> Result<(), String> {
    write_bmp(path, 3_840, 2_160, 0)
}

fn write_bmp(path: &Path, width: u32, height: u32, seed: usize) -> Result<(), String> {
    const HEADER_BYTES: u32 = 54;
    let pixel_bytes = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "4K BMP fixture size overflowed".to_owned())?;
    let file_bytes = HEADER_BYTES
        .checked_add(pixel_bytes)
        .ok_or_else(|| "4K BMP file size overflowed".to_owned())?;
    let parent = path
        .parent()
        .ok_or_else(|| "4K BMP fixture path has no parent".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("cannot create 4K image fixture directory: {error}"))?;
    let file =
        fs::File::create(path).map_err(|error| format!("cannot create 4K BMP fixture: {error}"))?;
    let mut output = BufWriter::new(file);
    let mut header = [0_u8; HEADER_BYTES as usize];
    header[0..2].copy_from_slice(b"BM");
    header[2..6].copy_from_slice(&file_bytes.to_le_bytes());
    header[10..14].copy_from_slice(&HEADER_BYTES.to_le_bytes());
    header[14..18].copy_from_slice(&40_u32.to_le_bytes());
    header[18..22].copy_from_slice(&(width as i32).to_le_bytes());
    header[22..26].copy_from_slice(&(height as i32).to_le_bytes());
    header[26..28].copy_from_slice(&1_u16.to_le_bytes());
    header[28..30].copy_from_slice(&32_u16.to_le_bytes());
    header[34..38].copy_from_slice(&pixel_bytes.to_le_bytes());
    output
        .write_all(&header)
        .map_err(|error| format!("cannot write 4K BMP header: {error}"))?;
    let mut row = vec![0_u8; (width * 4) as usize];
    for (index, pixel) in row.chunks_exact_mut(4).enumerate() {
        let value = ((index + seed) % 256) as u8;
        pixel.copy_from_slice(&[value, seed as u8, 192, 255]);
    }
    for _ in 0..height {
        output
            .write_all(&row)
            .map_err(|error| format!("cannot write 4K BMP pixels: {error}"))?;
    }
    output
        .flush()
        .map_err(|error| format!("cannot flush 4K BMP fixture: {error}"))
}

fn prepare_asset_layout(
    program_directory: &Path,
    view_mode: &str,
    image_count: usize,
) -> Result<(), String> {
    let note_directory = program_directory.join("note");
    fs::create_dir(&note_directory)
        .map_err(|error| format!("cannot create asset smoke note directory: {error}"))?;
    write_tiny_png(&note_directory.join("images/local.png"))?;
    let mut fixture = String::from("# StickyMD Asset Smoke\n\n");
    for index in 0..image_count {
        fixture.push_str(&format!("![local-{index}](images/local.png)\n\n"));
    }
    fixture.push_str("![remote](https://example.invalid/no-fetch.png)\n");
    fs::write(note_directory.join("note.md"), fixture)
        .map_err(|error| format!("cannot seed asset smoke note: {error}"))?;
    fs::write(
        note_directory.join("config.toml"),
        format!("version = 1\ntheme = \"light\"\nview_mode = \"{view_mode}\"\n"),
    )
    .map_err(|error| format!("cannot seed asset smoke config: {error}"))
}

fn write_tiny_png(path: &Path) -> Result<(), String> {
    const PNG: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 4,
        0, 0, 0, 181, 28, 12, 2, 0, 0, 0, 11, 73, 68, 65, 84, 120, 218, 99, 100, 248, 15, 0, 1, 5,
        1, 1, 39, 24, 227, 102, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    let parent = path
        .parent()
        .ok_or_else(|| "asset fixture path has no parent".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("cannot create asset fixture directory: {error}"))?;
    fs::write(path, PNG).map_err(|error| format!("cannot seed tiny PNG: {error}"))
}

fn assert_asset_source_unchanged(program_directory: &Path) -> Result<(), String> {
    let note = program_directory.join("note/note.md");
    let content = fs::read_to_string(&note)
        .map_err(|error| format!("cannot inspect asset smoke source: {error}"))?;
    if !content.contains("images/local.png") || !content.contains("https://example.invalid") {
        return Err("asset Preview runtime changed canonical Markdown source".to_owned());
    }
    if !program_directory.join("note/images/local.png").is_file() {
        return Err("asset Preview runtime removed user-supplied local image".to_owned());
    }
    Ok(())
}

fn print_resource_summary(
    mode: &str,
    samples: &[MemorySample],
    cpu_samples: &[f64],
) -> Result<(), String> {
    if samples.is_empty() {
        return Err(format!("{mode} produced no samples"));
    }
    let mut private_working_set: Vec<_> = samples
        .iter()
        .map(|sample| sample.private_working_set_bytes)
        .collect();
    let mut private_bytes: Vec<_> = samples.iter().map(|sample| sample.private_bytes).collect();
    let mut peak_working_set: Vec<_> = samples
        .iter()
        .map(|sample| sample.peak_working_set_bytes)
        .collect();
    let mut peak_private_bytes: Vec<_> = samples
        .iter()
        .map(|sample| sample.peak_private_bytes)
        .collect();
    private_working_set.sort_unstable();
    private_bytes.sort_unstable();
    peak_working_set.sort_unstable();
    peak_private_bytes.sort_unstable();
    let mut cpu_sorted = cpu_samples.to_vec();
    cpu_sorted.sort_by(f64::total_cmp);
    if !cpu_sorted.is_empty() && cpu_sorted.len() != samples.len() {
        return Err(format!(
            "{mode} produced {} idle CPU samples",
            cpu_sorted.len()
        ));
    }
    if !reported("median", samples.len()) {
        runtime_report!(
            "resource summary mode={mode} runs={} private_working_set_max_bytes={} \
             private_bytes_max={} peak_working_set_max_bytes={} peak_private_bytes_max={} \
             idle_cpu_percent_max={}",
            samples.len(),
            private_working_set[samples.len() - 1],
            private_bytes[samples.len() - 1],
            peak_working_set[samples.len() - 1],
            peak_private_bytes[samples.len() - 1],
            cpu_sorted
                .last()
                .map_or_else(|| "not-measured".to_owned(), |max| format!("{max:.6}")),
        );
        return Ok(());
    }
    let middle = samples.len() / 2;
    let cpu_summary = if cpu_sorted.is_empty() {
        "samples=0 median=not-measured p95=not-measured max=not-measured".to_owned()
    } else {
        format!(
            "samples={} median={:.6} p95={:.6} max={:.6}",
            cpu_sorted.len(),
            cpu_sorted[middle],
            cpu_sorted[nearest_rank_index(cpu_sorted.len(), 95)],
            cpu_sorted[cpu_sorted.len() - 1],
        )
    };
    runtime_report!(
        "resource summary mode={mode} private_working_set_median_bytes={} private_working_set_max_bytes={} \
         private_bytes_median={} private_bytes_max={} peak_working_set_median_bytes={} \
         peak_working_set_max_bytes={} peak_private_bytes_median={} peak_private_bytes_max={} \
         idle_cpu_percent={cpu_summary}",
        private_working_set[middle],
        private_working_set[samples.len() - 1],
        private_bytes[middle],
        private_bytes[samples.len() - 1],
        peak_working_set[middle],
        peak_working_set[samples.len() - 1],
        peak_private_bytes[middle],
        peak_private_bytes[samples.len() - 1],
    );
    Ok(())
}

fn nearest_rank_index(sample_count: usize, percentile: usize) -> usize {
    sample_count
        .saturating_mul(percentile)
        .div_ceil(100)
        .saturating_sub(1)
}

fn prepare_preview_layout(program_directory: &Path, view_mode: &str) -> Result<(), String> {
    let note_directory = program_directory.join("note");
    fs::create_dir(&note_directory).map_err(|error| {
        format!(
            "cannot create preview smoke note directory {}: {error}",
            note_directory.display()
        )
    })?;
    write_tiny_png(&note_directory.join("images/stress-top.png"))?;
    write_tiny_png(&note_directory.join("images/stress-bottom.png"))?;
    fs::write(note_directory.join("note.md"), RENDERING_STRESS_FIXTURE)
        .map_err(|error| format!("cannot seed preview smoke note: {error}"))?;
    fs::write(
        note_directory.join("config.toml"),
        format!("version = 1\ntheme = \"light\"\nview_mode = \"{view_mode}\"\n"),
    )
    .map_err(|error| format!("cannot seed preview smoke config: {error}"))?;
    Ok(())
}

const RENDERING_STRESS_FIXTURE: &str =
    include_str!("../../../crates/stickymd-render/tests/fixtures/rendering-stress.md");

fn assert_preview_stress_source_unchanged(program_directory: &Path) -> Result<(), String> {
    let actual = fs::read_to_string(program_directory.join("note/note.md"))
        .map_err(|error| format!("cannot read rendering stress note: {error}"))?;
    if actual == RENDERING_STRESS_FIXTURE {
        Ok(())
    } else {
        Err("native rendering stress preview changed canonical Markdown source".to_owned())
    }
}

const PHASE11B_SOURCE: &str = concat!(
    "# Phase 11-B\n\n",
    "Inline: \\(x^2+中\\)\n\n",
    "Display: \\[\\frac{a}{b}\\]\n\n",
    "Literal: `\\(example\\)` and $already$.\n",
);

const PHASE11B_CONVERTED: &str = concat!(
    "# Phase 11-B\n\n",
    "Inline: $x^2+中$\n\n",
    "Display: $$\\frac{a}{b}$$\n\n",
    "Literal: `\\(example\\)` and $already$.\n",
);

fn prepare_phase11b_layout(program_directory: &Path) -> Result<(), String> {
    let note_directory = program_directory.join("note");
    fs::create_dir(&note_directory)
        .map_err(|error| format!("cannot create Phase 11-B smoke note directory: {error}"))?;
    fs::write(note_directory.join("note.md"), PHASE11B_SOURCE)
        .map_err(|error| format!("cannot seed Phase 11-B smoke note: {error}"))?;
    fs::write(
        note_directory.join("config.toml"),
        "version = 1\ntheme = \"light\"\nview_mode = \"source\"\n",
    )
    .map_err(|error| format!("cannot seed Phase 11-B smoke config: {error}"))
}

const MATH_RUNTIME_FIXTURE: &str = concat!(
    "# 数学测试\n\n",
    "这是一个行内公式 $x^2+y^2=1$ and this is English.\n\n",
    "Euler: $e^{i\\pi}+1=0$\n\n",
    "\\[\\int_0^1 x^2\\,dx=\\frac13\\]\n\n",
    "\\[A=\\begin{pmatrix}a&b\\\\c&d\\end{pmatrix}\\]\n\n",
    "\\[f(x)=\\begin{cases}x^2,&x\\ge0\\\\-x,&x<0\\end{cases}\\]\n\n",
    "坏公式：\\[\\frac{\\]\n",
);

fn prepare_math_layout(program_directory: &Path, view_mode: &str) -> Result<(), String> {
    let note_directory = program_directory.join("note");
    fs::create_dir(&note_directory)
        .map_err(|error| format!("cannot create math smoke note directory: {error}"))?;
    fs::write(note_directory.join("note.md"), MATH_RUNTIME_FIXTURE)
        .map_err(|error| format!("cannot seed math smoke note: {error}"))?;
    fs::write(
        note_directory.join("config.toml"),
        format!("version = 1\ntheme = \"light\"\nview_mode = \"{view_mode}\"\n"),
    )
    .map_err(|error| format!("cannot seed math smoke config: {error}"))?;
    Ok(())
}

fn assert_math_source_unchanged(program_directory: &Path) -> Result<(), String> {
    let actual = fs::read(program_directory.join("note/note.md"))
        .map_err(|error| format!("cannot read math smoke note: {error}"))?;
    let expected = MATH_RUNTIME_FIXTURE.as_bytes();
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "native math preview changed canonical Markdown source ({})",
            byte_mismatch_summary(expected, &actual)
        ))
    }
}

fn byte_mismatch_summary(expected: &[u8], actual: &[u8]) -> String {
    let first_difference = expected
        .iter()
        .zip(actual)
        .position(|(expected, actual)| expected != actual)
        .unwrap_or(expected.len().min(actual.len()));
    let newline_counts = |bytes: &[u8]| {
        (
            bytes.iter().filter(|byte| **byte == b'\r').count(),
            bytes.iter().filter(|byte| **byte == b'\n').count(),
        )
    };
    let (expected_cr, expected_lf) = newline_counts(expected);
    let (actual_cr, actual_lf) = newline_counts(actual);
    format!(
        "first_difference={first_difference}, expected_bytes={}, actual_bytes={}, expected_crlf_bytes={expected_cr}/{expected_lf}, actual_crlf_bytes={actual_cr}/{actual_lf}",
        expected.len(),
        actual.len()
    )
}

fn create_smoke_root() -> Result<PathBuf, String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("system clock is before Unix epoch: {error}"))?
        .as_nanos();
    let root = std::env::temp_dir().join(format!("stickymd-smoke-{}-{nonce}", std::process::id()));
    fs::create_dir(&root)
        .map_err(|error| format!("cannot create smoke root {}: {error}", root.display()))?;
    Ok(root)
}

fn copy_executable(source: &Path, directory: &Path) -> Result<PathBuf, String> {
    fs::create_dir(directory)
        .map_err(|error| format!("cannot create {}: {error}", directory.display()))?;
    let destination = directory.join("StickyMD.exe");
    fs::copy(source, &destination).map_err(|error| {
        format!(
            "cannot copy {} to {}: {error}",
            source.display(),
            destination.display()
        )
    })?;
    Ok(destination)
}

fn start(executable: &Path) -> Result<ChildGuard, String> {
    ChildGuard::start(executable)
}

fn wait_for_layout(program_directory: &Path) -> Result<(), String> {
    let note = program_directory.join("note/note.md");
    let config = program_directory.join("note/config.toml");
    let deadline = Instant::now() + START_TIMEOUT;
    while Instant::now() < deadline {
        if note.is_file() && config.is_file() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(format!(
        "portable layout was not created within {:?}: {}",
        START_TIMEOUT,
        program_directory.display()
    ))
}

fn ensure_alive(child: &mut Child, label: &str) -> Result<(), String> {
    match child
        .try_wait()
        .map_err(|error| format!("cannot inspect {label}: {error}"))?
    {
        None => Ok(()),
        Some(status) => Err(format!("{label} exited early with {status}")),
    }
}

fn wait_for_exit(
    child: &mut ChildGuard,
    timeout: Duration,
) -> Result<std::process::ExitStatus, String> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("cannot inspect secondary process: {error}"))?
        {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            return with_cleanup(
                Err(format!("secondary process did not exit within {timeout:?}")),
                child.kill_and_wait(),
            );
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn file_state(path: &Path) -> Result<(Vec<u8>, SystemTime), String> {
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let modified = fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .map_err(|error| format!("cannot inspect {}: {error}", path.display()))?;
    Ok((bytes, modified))
}

/// Stops every child, each within `STOP_WAIT`, even when an earlier one could not be stopped.
fn stop_children(children: &mut [ChildGuard]) -> Result<(), String> {
    children
        .iter_mut()
        .map(ChildGuard::kill_and_wait)
        .fold(Ok(()), with_cleanup)
}

fn cleanup_root(root: &Path) -> Result<(), String> {
    let temporary = std::env::temp_dir();
    let safe_name = root
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("stickymd-smoke-"));
    if !root.starts_with(&temporary) || !safe_name {
        return Err(format!(
            "refusing to remove unverified smoke directory {}",
            root.display()
        ));
    }
    let retry_delays = [0, 50, 100, 200, 400, 800];
    let mut last_error = None;
    for delay_ms in retry_delays {
        if delay_ms != 0 {
            thread::sleep(Duration::from_millis(delay_ms));
        }
        match fs::remove_dir_all(root) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => last_error = Some(error),
        }
    }
    Err(format!(
        "cannot remove smoke directory {} after bounded retries: {}",
        root.display(),
        last_error.map_or_else(|| "unknown error".to_owned(), |error| error.to_string())
    ))
}

#[cfg(test)]
mod tests {
    #[test]
    fn startup_cohort_disables_inherited_detail_capture() {
        let command = super::startup_command(
            std::path::Path::new("app.exe"),
            std::path::Path::new("isolated"),
            "unique-ready",
            std::path::Path::new("trace.txt"),
        );
        let environment: std::collections::BTreeMap<_, _> = command.get_envs().collect();
        assert_eq!(
            environment.get(std::ffi::OsStr::new("STICKYMD_DIAGNOSTIC_STARTUP_DETAILS")),
            Some(&None)
        );
        assert_eq!(
            environment.get(std::ffi::OsStr::new("STICKYMD_DIAGNOSTIC_READY_EVENT")),
            Some(&Some(std::ffi::OsStr::new("unique-ready")))
        );
    }

    #[test]
    fn a_startup_instance_that_already_exited_is_judged_by_its_trace_and_status() {
        let root = super::create_smoke_root().unwrap();
        let trace = root.join("startup.trace");
        std::fs::write(&trace, crate::startup_trace::fixture()).unwrap();
        let exited = |code: &str| {
            let mut command = super::Command::new("cmd.exe");
            command.args(["/D", "/C", "exit", code]);
            let mut child = super::ChildGuard::spawn(&mut command, "start exit fixture").unwrap();
            // The race: the product has gone before the harness looks at it. Its CPU time can
            // still be read.
            child.wait().unwrap();
            super::process_metrics::cpu_time(&child).unwrap();
            child
        };
        let milestones = super::finish_startup(&mut exited("0"), &trace);
        assert_eq!(milestones.unwrap().len(), 26);
        let failed = super::finish_startup(&mut exited("3"), &trace).unwrap_err();
        assert!(failed.contains("unsuccessfully"), "{failed}");
        std::fs::write(&trace, "truncated").unwrap();
        assert!(super::finish_startup(&mut exited("0"), &trace).is_err());
        super::cleanup_root(&root).unwrap();
    }

    const WAITING_CHILD_ENV: &str = "STICKYMD_SMOKE_WAITING_CHILD";

    #[test]
    #[ignore = "subprocess fixture for the exit timeout test"]
    fn waiting_child_fixture() {
        use std::io::Read;

        if let Some(ready) = std::env::var_os(WAITING_CHILD_ENV) {
            super::fs::File::create_new(ready).unwrap();
            // The parent keeps the write end open until termination. If it goes away,
            // the pipe closes and this fixture can exit on its own.
            assert_eq!(std::io::stdin().read(&mut [0]).unwrap(), 0);
        }
    }

    #[test]
    fn a_process_that_does_not_exit_is_stopped_and_reported() {
        let root = super::create_smoke_root().unwrap();
        let ready = root.join("waiting");
        let result = test_exit_timeout(&ready);
        super::with_cleanup(result, super::cleanup_root(&root)).unwrap();
    }

    fn test_exit_timeout(ready: &super::Path) -> Result<(), String> {
        let mut command = super::Command::new(
            std::env::current_exe()
                .map_err(|error| format!("cannot locate test executable: {error}"))?,
        );
        command
            .args([
                "--exact",
                "runtime::tests::waiting_child_fixture",
                "--ignored",
            ])
            .stdin(super::Stdio::piped())
            .stdout(super::Stdio::null());

        // A helper that exits without entering its wait must fail before the timeout test.
        let mut exited = super::ChildGuard::spawn(
            command.env_remove(WAITING_CHILD_ENV),
            "start fixture without readiness",
        )?;
        let result = match wait_for_fixture(&mut exited, ready) {
            Err(error) if error.contains("exited early") => Ok(()),
            result => Err(format!(
                "expected fixture to exit before readiness, got {result:?}"
            )),
        };
        super::with_cleanup(result, exited.kill_and_wait())?;

        command.env(WAITING_CHILD_ENV, ready);
        let mut child = super::ChildGuard::spawn(&mut command, "start waiting fixture")?;
        let result = (|| {
            wait_for_fixture(&mut child, ready)?;
            match super::wait_for_exit(&mut child, Duration::from_millis(100)) {
                Err(error)
                    if error.contains("did not exit within") && !error.contains("cleanup") =>
                {
                    if child.is_running()? {
                        return Err("timed-out fixture was not stopped".into());
                    }
                    Ok(())
                }
                result => Err(format!("expected a clean timeout, got {result:?}")),
            }
        })();
        super::with_cleanup(result, child.kill_and_wait())
    }

    fn wait_for_fixture(child: &mut super::ChildGuard, ready: &super::Path) -> Result<(), String> {
        let deadline = super::Instant::now() + super::START_TIMEOUT;
        loop {
            super::ensure_alive(child, "waiting fixture before readiness")?;
            if ready.try_exists().map_err(|error| error.to_string())? {
                return Ok(());
            }
            if super::Instant::now() >= deadline {
                return Err("waiting fixture did not signal readiness".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    use std::time::Duration;

    use super::{
        RAPID_RESTART_DIAGNOSTIC_IDLE, StartupThresholdClass, WARM_CACHE_START_IDLE,
        byte_mismatch_summary, cpu_measurements, duration_measurements, is_single_byte_insertion,
        nearest_rank_index, normalize_clipboard_newlines, requires_measurement_isolation,
        startup_interval_measurements, startup_threshold_class,
    };
    use crate::runner::RuntimeScenario;

    #[test]
    fn resource_fixtures_contain_only_the_requested_formulas_and_images() {
        let root = super::create_smoke_root().unwrap();
        for formula_count in [0, 1, 20] {
            for (mode, image_count) in [("source", 0), ("preview", 0), ("split", 12)] {
                let program = root.join(format!("{mode}-{formula_count}"));
                std::fs::create_dir(&program).unwrap();
                super::prepare_resource_layout(
                    &program,
                    mode,
                    formula_count,
                    image_count,
                    super::ImageResourceFixture::None,
                )
                .unwrap();
                let text = std::fs::read_to_string(program.join("note/note.md")).unwrap();
                assert_eq!(
                    text.matches('$').count(),
                    2 * formula_count,
                    "{mode}/{formula_count}"
                );
                assert_eq!(
                    text.matches("![local](images/local.png)").count(),
                    image_count
                );
                assert!((20 * 1024 - 3..=20 * 1024).contains(&text.len()));
                for index in 0..formula_count {
                    assert!(text.contains(&format!("$x_{index}^2+y_{index}^2=1$")));
                }
                assert!(!text.contains("$x^2+y^2=1$"));
                assert!(!text.contains("\\("));
                assert!(!text.contains("\\["));
            }
        }
        super::cleanup_root(&root).unwrap();
    }

    #[test]
    fn startup_fixture_keeps_its_existing_mixed_note_identity() {
        let root = super::create_smoke_root().unwrap();
        super::prepare_startup_layout(&root).unwrap();
        let note = root.join("note/note.md");
        assert_eq!(std::fs::metadata(&note).unwrap().len(), 20 * 1024);
        assert_eq!(
            crate::integrity::sha256(&note).unwrap(),
            "cba874eb6af0fce3f6798f6c85122b9be9f745224260a16436b04aa663a2655c",
        );
        super::cleanup_root(&root).unwrap();
    }

    #[test]
    fn startup_and_resource_measurements_require_process_isolation() {
        for scenario in [
            RuntimeScenario::Startup,
            RuntimeScenario::Resources,
            RuntimeScenario::MathResources,
            RuntimeScenario::ImageResources,
            RuntimeScenario::WindowResources,
            RuntimeScenario::ZoomResources,
        ] {
            assert!(requires_measurement_isolation(scenario));
        }

        for scenario in [
            RuntimeScenario::Launch,
            RuntimeScenario::Portable,
            RuntimeScenario::Preview,
            RuntimeScenario::Math,
            RuntimeScenario::Assets,
            RuntimeScenario::WindowShell,
            RuntimeScenario::Phase10,
            RuntimeScenario::Phase11B,
        ] {
            assert!(!requires_measurement_isolation(scenario));
        }
    }

    #[test]
    fn formal_warm_cache_and_rapid_restart_intervals_remain_distinct() {
        assert_eq!(WARM_CACHE_START_IDLE, Duration::from_millis(1_000));
        assert_eq!(RAPID_RESTART_DIAGNOSTIC_IDLE, Duration::from_millis(250));
        assert!(WARM_CACHE_START_IDLE > RAPID_RESTART_DIAGNOSTIC_IDLE);

        let receipt = startup_interval_measurements();
        assert_eq!(receipt[0].name, "startup.warm_cache_idle");
        assert_eq!(receipt[0].unit, "ms");
        assert_eq!(receipt[0].value, 1_000.0);
        assert_eq!(receipt[1].name, "startup.rapid_restart_diagnostic_idle");
        assert_eq!(receipt[1].value, 250.0);
    }

    #[test]
    fn five_sample_p95_is_the_observed_maximum() {
        assert_eq!(nearest_rank_index(5, 50), 2);
        assert_eq!(nearest_rank_index(5, 95), 4);
    }

    #[test]
    fn autosave_receipt_accepts_exactly_one_requested_byte() {
        assert!(is_single_byte_insertion(b"ab\ncd", b"abcd", b'\n'));
        assert!(is_single_byte_insertion(b"abcd\n", b"abcd", b'\n'));
        assert!(!is_single_byte_insertion(b"abcd", b"abcd", b'\n'));
        assert!(!is_single_byte_insertion(b"abycd", b"abcd", b'\n'));
    }

    #[test]
    fn source_projection_probe_normalizes_only_windows_newlines() {
        assert_eq!(normalize_clipboard_newlines("a\r\nb\r\n"), "a\nb\n");
        assert_eq!(normalize_clipboard_newlines("a\rb\n"), "a\rb\n");
    }

    #[test]
    fn byte_mismatch_diagnostic_reports_boundary_and_newline_counts_without_content() {
        assert_eq!(
            byte_mismatch_summary(b"a\nb\n", b"a\r\nb\r\n"),
            "first_difference=1, expected_bytes=4, actual_bytes=6, expected_crlf_bytes=0/2, actual_crlf_bytes=2/2"
        );
    }

    #[test]
    fn resource_summaries_project_structured_machine_measurements() {
        let cpu = cpu_measurements("source", &[0.01, 0.03, 0.02, 0.04, 0.05]);
        assert_eq!(cpu.len(), 3);
        assert_eq!(cpu[0].name, "source.idle_cpu_median");
        assert_eq!(cpu[0].value, 0.03);
        assert_eq!(cpu[1].value, 0.05);
        assert_eq!(cpu[2].value, 0.05);

        let duration = duration_measurements(
            "window.startup",
            &[
                Duration::from_millis(1),
                Duration::from_millis(3),
                Duration::from_millis(2),
                Duration::from_millis(5),
                Duration::from_millis(4),
            ],
        );
        assert_eq!(duration.len(), 2);
        assert_eq!(duration[0].value, 3.0);
        assert_eq!(duration[1].value, 5.0);
        let early = duration_measurements(
            "window.startup",
            &[Duration::from_millis(9), Duration::from_millis(7)],
        );
        assert_eq!(early.len(), 1);
        assert_eq!(early[0].name, "window.startup.max");
        assert_eq!(early[0].value, 9.0);
    }

    #[test]
    fn startup_thresholds_keep_targets_diagnostic_and_550_ms_release_blocking() {
        assert_eq!(
            startup_threshold_class(Duration::from_millis(180)),
            StartupThresholdClass::Preferred
        );
        assert_eq!(
            startup_threshold_class(Duration::from_millis(400)),
            StartupThresholdClass::Engineering
        );
        assert_eq!(
            startup_threshold_class(Duration::from_millis(550)),
            StartupThresholdClass::ReleaseOnly
        );
        assert_eq!(
            startup_threshold_class(Duration::from_millis(551)),
            StartupThresholdClass::Failed
        );
    }
}
