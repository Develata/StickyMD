//! Deduplicated task planning and subprocess execution.

mod candidate_input;
#[cfg(any(windows, test))]
pub(crate) mod filtered_tasks;
pub(crate) mod headless;
mod package;
mod performance;
mod resource_observer;
mod resource_priority;
mod resource_progress;
#[cfg(windows)]
mod resource_resume;
mod resource_session;
#[cfg(test)]
mod test_filters;
mod timing;

use std::path::Path;
use std::process::Command;

use performance::{
    phase1_markdown_performance, phase1_persistence_performance, phase2_performance,
    phase4_performance, phase5_performance, phase6_performance, phase7_performance,
    phase8_performance, phase10_performance, phase11b_performance, phase14_performance,
    phase14_search_performance, phase19_performance, push_source_performance,
};

use crate::cli::{CiShard, Options, Phase, ResourceModule, Selection};
use crate::evidence::{
    self, EvidenceGate, EvidenceMeasurement, EvidenceResult, EvidenceSample, EvidenceStatus,
};
use crate::governance;
use crate::qualification_environment::{
    self, QualificationEnvironment, QualificationEnvironmentStatus,
};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum TaskId {
    Governance,
    QualificationEnvironment,
    WorkspaceCheck,
    Phase1MarkdownMathTests,
    Phase1PersistenceTests,
    WorkspaceTests,
    CoreTests,
    RenderWinTests,
    CoreWinTests,
    Phase1MarkdownMathPerformance,
    Phase1PersistencePerformance,
    Phase2Performance,
    Phase3Performance,
    SourceScrollbarPerformance,
    Phase4Performance,
    Phase5PreviewTests,
    Phase5Performance,
    Phase6MathTests,
    Phase6Performance,
    Phase7AssetTests,
    Phase7Performance,
    Phase8WindowTests,
    Phase8Performance,
    Phase9ConvergenceTests,
    Phase10UxTests,
    Phase10Performance,
    Phase11BTests,
    Phase11BPerformance,
    Phase14Performance,
    Phase14SearchPerformance,
    Phase15AppTests,
    Phase15DesktopTests,
    Phase15BaselineTests,
    Phase16MacTests,
    Phase17Tests,
    Phase18MacTests,
    Phase18ReleaseTests,
    Phase18IgnoredTestTable,
    Phase19Tests,
    Phase19Performance,
    FormatCheck,
    ClippyCheck,
    DependencyPolicy,
    ReleaseBuild,
    VerifyPromotedCandidate,
    VerifyNativeRuntimeDependencies,
    PackageArtifact,
    GenerateSbom,
    VerifyPackage,
    RuntimeLaunch,
    RuntimePortable,
    RuntimePreview,
    RuntimeMath,
    RuntimeAssets,
    RuntimeResources,
    RuntimeMathResources,
    RuntimeImageResources,
    RuntimeWindowShell,
    RuntimeWindowResources,
    RuntimeStartup,
    RuntimePhase10,
    RuntimePhase11B,
    RuntimeZoomResources,
    UnitTestOwners,
    ContractProbe,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Task {
    Governance,
    QualificationEnvironment,
    Cargo {
        id: TaskId,
        label: &'static str,
        args: Vec<&'static str>,
    },
    PackageArtifact,
    GenerateSbom,
    Runtime {
        id: TaskId,
        scenario: RuntimeScenario,
    },
    NativeRuntimeDependencies,
    PromotedCandidate,
    VerifyPackage,
    /// Verify the unit tests that own manual obligations (plan 11); `None` checks every
    /// owner, a projection names the selected packages.
    UnitTestOwners {
        packages: Option<Vec<&'static str>>,
    },
    /// Compare the macOS ignored-test table of the readiness check with what the eight packages'
    /// targets list as ignored (plan 11 #macos-readiness-check); macOS only.
    IgnoredTestTable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RuntimeScenario {
    Launch,
    Portable,
    Preview,
    Math,
    Assets,
    Resources,
    MathResources,
    ImageResources,
    WindowShell,
    WindowResources,
    Startup,
    Phase10,
    Phase11B,
    ZoomResources,
}

impl RuntimeScenario {
    pub(crate) const fn resource_group(self) -> Option<ResourceModule> {
        match self {
            Self::Resources => Some(ResourceModule::SourcePreview),
            Self::MathResources => Some(ResourceModule::Math),
            Self::ImageResources => Some(ResourceModule::Images),
            Self::WindowResources => Some(ResourceModule::Window),
            Self::ZoomResources => Some(ResourceModule::Zoom),
            _ => None,
        }
    }
}

enum TaskExecution {
    Passed(TaskEvidence),
    #[cfg(windows)]
    Failed {
        detail: String,
        evidence: TaskEvidence,
    },
    #[cfg(not(windows))]
    NotTested(String),
}

#[derive(Default)]
struct TaskEvidence {
    measurements: Vec<EvidenceMeasurement>,
    gates: Vec<EvidenceGate>,
    samples: Vec<EvidenceSample>,
    owners: Vec<String>,
    input_method: Option<crate::input_method::ActiveInputMethod>,
}

impl Task {
    const fn id(&self) -> TaskId {
        match self {
            Self::Governance => TaskId::Governance,
            Self::QualificationEnvironment => TaskId::QualificationEnvironment,
            Self::NativeRuntimeDependencies => TaskId::VerifyNativeRuntimeDependencies,
            Self::PromotedCandidate => TaskId::VerifyPromotedCandidate,
            Self::VerifyPackage => TaskId::VerifyPackage,
            Self::PackageArtifact => TaskId::PackageArtifact,
            Self::GenerateSbom => TaskId::GenerateSbom,
            Self::UnitTestOwners { .. } => TaskId::UnitTestOwners,
            Self::IgnoredTestTable => TaskId::Phase18IgnoredTestTable,
            Self::Cargo { id, .. } | Self::Runtime { id, .. } => *id,
        }
    }
}

pub(crate) fn execute(root: &Path, options: &Options) -> Result<(), String> {
    crate::qualification::smoke_scope::validate(root, options)?;
    if options.resource_plan {
        let groups = options.resource_module.map_or_else(
            || crate::resource_plan::GROUPS.to_vec(),
            |group| vec![group],
        );
        println!(
            "{}",
            crate::qualification::resource_diagnostics::plan::preview(
                root,
                &groups,
                options.resource_failure_first
            )?
        );
        return Ok(());
    }
    if options.json
        && let Some(path) = options.evidence_file.as_deref()
        && crate::qualification::reuse_last_success_for_evidence(root, path)?
    {
        return Ok(());
    }
    let tasks = performance::share_test_build(candidate_input::execution_plan(root, options)?);
    let label = match (options.selection, options.ci_shard) {
        (Selection::All, Some(shard)) => format!("all-ci-{}", shard.as_str()),
        (Selection::Phase(phase), _) => format!("phase-{}", phase.number()),
        (Selection::All, None) => "all".to_owned(),
    };
    if !options.json {
        println!(
            "StickyMD smoke: selection={label} mode={} tasks={}",
            if options.ci { "ci" } else { "local" },
            tasks.len()
        );
    }

    run_plan(root, options, &label, &tasks)
}

/// The evidence contract without a phase: one command that does nothing, run and reported as
/// phase tasks are. Every phase plan starts with governance, too slow to repeat where only the
/// process contract is under test. It has its own suite name and takes no options, so it cannot
/// stand for a phase run.
pub(crate) fn contract_probe(root: &Path) -> Result<(), String> {
    let options = Options::parse(["phase", "00", "--json"].map(str::to_owned))?;
    let probe = cargo(
        TaskId::ContractProbe,
        "evidence contract probe",
        &["--version"],
    );
    run_plan(root, &options, "contract-probe", &[probe])
}

fn run_plan(root: &Path, options: &Options, label: &str, tasks: &[Task]) -> Result<(), String> {
    // The evidence binds the source as it was when the run started.
    let identity = evidence::SourceIdentity::capture(root);
    let mut results = Vec::with_capacity(tasks.len() + 8);
    let mut environment = None;
    let mut outcome = execute_tasks(
        root,
        options,
        label,
        tasks,
        &identity,
        &mut results,
        &mut environment,
    );
    if let Err(error) = resource_observer::command_state(
        root,
        options,
        if outcome.is_ok() {
            "command-finished"
        } else {
            "failed"
        },
    ) {
        results.push(failed_task("resource progress finalization", &error));
        outcome = Err(match outcome {
            Ok(()) => error,
            Err(original) => format!("{original}; progress finalization failed: {error}"),
        });
    }
    let emitted = if options.json {
        evidence::emit(
            root,
            label,
            &results,
            environment.as_ref(),
            options.evidence_file.as_deref(),
            Some(&identity),
        )
    } else {
        Ok(())
    };
    match (outcome, emitted) {
        (Ok(()), Ok(())) => {
            if !options.json {
                println!("StickyMD smoke PASS: {label}");
            }
            Ok(())
        }
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Err(task_error), Err(evidence_error)) => Err(format!(
            "{task_error}; evidence emission also failed: {evidence_error}"
        )),
    }
}

fn execute_tasks(
    root: &Path,
    options: &Options,
    label: &str,
    tasks: &[Task],
    identity: &evidence::SourceIdentity,
    results: &mut Vec<EvidenceResult>,
    environment: &mut Option<QualificationEnvironment>,
) -> Result<(), String> {
    let (ordered, priority) =
        resource_priority::prepare(root, options, tasks).inspect_err(|error| {
            results.push(failed_task("resource priority preflight", error));
        })?;
    let tasks = &ordered;
    resource_progress::emit(root, label, options, results, environment.as_ref())?;
    if let Err(error) = resource_observer::command_state(root, options, "planning") {
        results.push(failed_task("resource progress initialization", &error));
        return Err(error);
    }
    let mut resources = match resource_session::Session::prepare(root, options, tasks, priority) {
        Ok(session) => session,
        Err(error) => {
            results.push(failed_task("resource campaign preflight", &error));
            return Err(error);
        }
    };
    for (index, task) in tasks.iter().enumerate() {
        let started = std::time::Instant::now();
        let result_start = results.len();
        let task_name = task_label(task);
        if !options.json {
            println!("[{}/{}] {task_name}", index + 1, tasks.len());
        }
        let outcome = (|| {
            if matches!(task, Task::QualificationEnvironment) {
                let observed = qualification_environment::inspect();
                *environment = Some(observed.clone());
                let status = environment_evidence_status(&observed);
                let detail = (status != EvidenceStatus::Passed).then(|| observed.summary());
                results.push(EvidenceResult {
                    id: task_name.to_owned(),
                    status,
                    detail,
                    measurements: Vec::new(),
                    gates: Vec::new(),
                    samples: Vec::new(),
                    owners: Vec::new(),
                    input_method: None,
                });
                if observed.status != QualificationEnvironmentStatus::Valid {
                    return Err(environment_failure(&observed));
                }
                return Ok(());
            }

            let resource_group = match task {
                Task::Runtime { scenario, .. } => scenario.resource_group(),
                _ => None,
            };
            if let Some(group) = resource_group {
                match resources.reuse(root, group) {
                    Ok(Some(reused)) => {
                        results.push(reused);
                        return Ok(());
                    }
                    Ok(None) => {}
                    Err(error) => {
                        results.push(failed_task(task_name, &error));
                        return Err(error);
                    }
                }
            }
            if options.resources && is_resource_stage(task) {
                let observed = qualification_environment::inspect();
                *environment = Some(observed.clone());
                let status = environment_evidence_status(&observed);
                results.push(EvidenceResult {
                    id: format!("qualification environment before {task_name}"),
                    status,
                    detail: (status != EvidenceStatus::Passed).then(|| observed.summary()),
                    measurements: Vec::new(),
                    gates: Vec::new(),
                    samples: Vec::new(),
                    owners: Vec::new(),
                    input_method: None,
                });
                if observed.status != QualificationEnvironmentStatus::Valid {
                    return Err(environment_failure(&observed));
                }
            }

            if let Some(group) = resource_group {
                let mut observer = resource_observer::Reporter::new(
                    root,
                    label,
                    options,
                    group,
                    results,
                    environment.as_ref(),
                    resources.remaining_wait(),
                );
                let outcome = resources.run(
                    root,
                    group,
                    options.json,
                    environment.as_ref(),
                    &mut observer,
                );
                resources.update_remaining_wait(observer.remaining());
                let progress = observer.finish(
                    outcome
                        .as_ref()
                        .is_ok_and(|r| r.status == EvidenceStatus::Passed),
                );
                return resource_session::finish_group(results, task_name, outcome, progress);
            }
            if task.id() == TaskId::WorkspaceTests
                && crate::qualification::workspace_tests::eligible(root, options)
                && let Task::Cargo { label, args, .. } = task
            {
                let result = crate::qualification::workspace_tests::execute(root, || {
                    run_cargo(root, label, args, options.json)
                });
                return resource_session::append_result(results, result);
            }
            match run_task(root, task, options.json, identity) {
                Ok(TaskExecution::Passed(evidence)) => results.push(EvidenceResult {
                    id: task_name.to_owned(),
                    status: EvidenceStatus::Passed,
                    detail: None,
                    measurements: evidence.measurements,
                    gates: evidence.gates,
                    samples: evidence.samples,
                    owners: evidence.owners,
                    input_method: evidence.input_method,
                }),
                #[cfg(windows)]
                Ok(TaskExecution::Failed { detail, evidence }) => {
                    results.push(EvidenceResult {
                        id: task_name.to_owned(),
                        status: EvidenceStatus::Failed,
                        detail: Some(detail.clone()),
                        measurements: evidence.measurements,
                        gates: evidence.gates,
                        samples: evidence.samples,
                        owners: Vec::new(),
                        input_method: evidence.input_method,
                    });
                    return Err(detail);
                }
                #[cfg(not(windows))]
                Ok(TaskExecution::NotTested(detail)) => {
                    results.push(EvidenceResult {
                        id: task_name.to_owned(),
                        status: EvidenceStatus::NotTested,
                        detail: Some(detail.clone()),
                        measurements: Vec::new(),
                        gates: Vec::new(),
                        samples: Vec::new(),
                        owners: Vec::new(),
                        input_method: None,
                    });
                    return Err(format!("`{task_name}` is NOT_TESTED: {detail}"));
                }
                Err(error) => {
                    results.push(EvidenceResult {
                        id: task_name.to_owned(),
                        status: EvidenceStatus::Failed,
                        detail: Some(error.clone()),
                        measurements: Vec::new(),
                        gates: Vec::new(),
                        samples: Vec::new(),
                        owners: Vec::new(),
                        input_method: None,
                    });
                    return Err(error);
                }
            }
            Ok(())
        })();
        timing::record(
            task_name,
            started.elapsed(),
            &mut results[result_start..],
            outcome.is_ok(),
        );
        outcome?;
        if is_resource_stage(task) {
            resource_progress::emit(root, label, options, results, environment.as_ref())?;
        }
    }
    // A probe stops here: it may not report a task set or a phase readiness it did not run.
    if tasks.iter().any(|task| task.id() == TaskId::ContractProbe) {
        return Ok(());
    }
    if requires_full_readiness(options)
        && let Err(error) = governance::verify_ready_status(root, options.selection)
    {
        results.push(EvidenceResult {
            id: "acceptance readiness".to_owned(),
            status: EvidenceStatus::Failed,
            detail: Some(error.clone()),
            measurements: Vec::new(),
            gates: Vec::new(),
            samples: Vec::new(),
            owners: Vec::new(),
            input_method: None,
        });
        return Err(error);
    }
    results.push(EvidenceResult {
        id: if options.ci {
            HEADLESS_TASK_SET.to_owned()
        } else {
            "acceptance readiness".to_owned()
        },
        status: EvidenceStatus::Passed,
        detail: None,
        measurements: Vec::new(),
        gates: Vec::new(),
        samples: Vec::new(),
        owners: Vec::new(),
        input_method: None,
    });
    Ok(())
}

fn failed_task(task: &str, error: &str) -> EvidenceResult {
    EvidenceResult {
        id: task.into(),
        status: EvidenceStatus::Failed,
        detail: Some(error.into()),
        measurements: Vec::new(),
        gates: Vec::new(),
        samples: Vec::new(),
        owners: Vec::new(),
        input_method: None,
    }
}

pub(crate) fn formal_task_labels(runtime: bool) -> Result<Vec<&'static str>, String> {
    let options = Options::parse(
        [
            "phase",
            "14",
            if runtime {
                "--runtime"
            } else {
                "--performance"
            },
        ]
        .map(str::to_owned),
    )?;
    let mut tasks = build_plan(&options)?;
    candidate_input::use_promoted_candidate(&mut tasks);
    let mut labels: Vec<_> = tasks.iter().map(task_label).collect();
    labels.push("acceptance readiness");
    Ok(labels)
}

/// The result ids of a complete local headless CI run (`all --ci`), in order: one per
/// planned task, then the task-set marker. Readiness checks receipts against this plan
/// instead of keeping its own list.
pub(crate) fn headless_task_labels() -> Result<Vec<&'static str>, String> {
    let options = Options::parse(["all", "--ci"].map(str::to_owned))?;
    let mut labels: Vec<_> = build_plan(&options)?.iter().map(task_label).collect();
    labels.push(HEADLESS_TASK_SET);
    Ok(labels)
}

pub(crate) const HEADLESS_TASK_SET: &str = "requested headless CI task set";
/// The result id of the unit-test owner verification; only its result may list owners.
pub(crate) const UNIT_TEST_OWNERS_TASK: &str = "unit-test owner verification";

const fn environment_evidence_status(environment: &QualificationEnvironment) -> EvidenceStatus {
    match environment.status {
        QualificationEnvironmentStatus::Valid => EvidenceStatus::Passed,
        QualificationEnvironmentStatus::EnvironmentBlocked
        | QualificationEnvironmentStatus::Unsupported => EvidenceStatus::NotTested,
        QualificationEnvironmentStatus::Error => EvidenceStatus::Failed,
    }
}

fn environment_failure(environment: &QualificationEnvironment) -> String {
    match environment.status {
        QualificationEnvironmentStatus::EnvironmentBlocked => "Qualification environment is blocked by a locked/non-interactive desktop or unavailable physical cursor control. Restore an unlocked, controllable Windows input desktop and rerun the Phase 14 evidence campaign.".to_owned(),
        QualificationEnvironmentStatus::Unsupported => {
            "qualification environment is unsupported on this host".to_owned()
        }
        QualificationEnvironmentStatus::Error => format!(
            "qualification environment inspection failed: {}",
            environment.summary()
        ),
        QualificationEnvironmentStatus::Valid => {
            "qualification environment unexpectedly reported a failure".to_owned()
        }
    }
}

const fn is_resource_stage(task: &Task) -> bool {
    matches!(
        task,
        Task::Runtime {
            scenario: RuntimeScenario::Resources
                | RuntimeScenario::MathResources
                | RuntimeScenario::ImageResources
                | RuntimeScenario::WindowResources
                | RuntimeScenario::ZoomResources,
            ..
        }
    )
}

const fn requires_full_readiness(options: &Options) -> bool {
    !options.ci
}

fn task_label(task: &Task) -> &'static str {
    match task {
        Task::Governance => "governance contracts",
        Task::QualificationEnvironment => "qualification environment preflight",
        Task::NativeRuntimeDependencies => "portable native-runtime dependency gate",
        Task::PromotedCandidate => "promoted candidate identity and artifact verification",
        Task::VerifyPackage => "portable package verification",
        Task::UnitTestOwners { .. } => UNIT_TEST_OWNERS_TASK,
        Task::IgnoredTestTable => "Phase 18 macOS ignored-test table against the targets' listings",
        Task::Cargo { label, .. } => label,
        Task::PackageArtifact => "portable package creation",
        Task::GenerateSbom => "SPDX SBOM generation",
        Task::Runtime {
            scenario: RuntimeScenario::Launch,
            ..
        } => "copied Release native-shell launch",
        Task::Runtime {
            scenario: RuntimeScenario::Portable,
            ..
        } => "copied Release portable instance lifecycle",
        Task::Runtime {
            scenario: RuntimeScenario::Preview,
            ..
        } => "copied Release Preview/Split lifecycle",
        Task::Runtime {
            scenario: RuntimeScenario::Math,
            ..
        } => "copied Release RaTeX Preview/Split lifecycle",
        Task::Runtime {
            scenario: RuntimeScenario::Assets,
            ..
        } => "copied Release local-image Preview lifecycle",
        Task::Runtime {
            scenario: RuntimeScenario::Resources,
            ..
        } => "copied Release Source/Preview/Split resource measurement",
        Task::Runtime {
            scenario: RuntimeScenario::MathResources,
            ..
        } => "copied Release Phase 6 math resource matrix",
        Task::Runtime {
            scenario: RuntimeScenario::ImageResources,
            ..
        } => "copied Release Phase 7 image resource matrix",
        Task::Runtime {
            scenario: RuntimeScenario::WindowShell,
            ..
        } => "copied Release Phase 8 close-to-tray/show lifecycle",
        Task::Runtime {
            scenario: RuntimeScenario::WindowResources,
            ..
        } => "copied Release Phase 8 hidden-window resource matrix",
        Task::Runtime {
            scenario: RuntimeScenario::Startup,
            ..
        } => "copied Release Phase 9 editor-ready cold/warm startup matrix",
        Task::Runtime {
            scenario: RuntimeScenario::Phase10,
            ..
        } => "copied Release Phase 10 compact/tool-window/opacity lifecycle",
        Task::Runtime {
            scenario: RuntimeScenario::Phase11B,
            ..
        } => "copied Release Phase 11-B semantic-conversion lifecycle",
        Task::Runtime {
            scenario: RuntimeScenario::ZoomResources,
            ..
        } => "copied Release Phase 10 zoom resource matrix",
    }
}

fn run_task(
    root: &Path,
    task: &Task,
    capture_output: bool,
    identity: &evidence::SourceIdentity,
) -> Result<TaskExecution, String> {
    if let Some(refusal) = refused_on_host(task.id(), cfg!(target_os = "macos")) {
        // Recorded as not tested where the evidence model has that state; the run still stops.
        #[cfg(not(windows))]
        return Ok(TaskExecution::NotTested(refusal));
        #[cfg(windows)]
        return Err(refusal);
    }
    match task {
        Task::Governance => {
            governance::verify(root).map(|()| TaskExecution::Passed(TaskEvidence::default()))
        }
        Task::QualificationEnvironment => Err(
            "qualification environment tasks are handled by the evidence coordinator".to_owned(),
        ),
        Task::PromotedCandidate => crate::qualification::verify_promoted_candidate(root)
            .map(|()| TaskExecution::Passed(TaskEvidence::default())),
        Task::NativeRuntimeDependencies => {
            let executable = crate::qualification::release_executable(root)?;
            crate::pe_dependencies::verify_portable_executable(&executable)
                .map(|_| TaskExecution::Passed(TaskEvidence::default()))
        }
        Task::Cargo { label, args, .. } => run_cargo(root, label, args, capture_output)
            .map(|()| TaskExecution::Passed(TaskEvidence::default())),
        Task::VerifyPackage => package::run(root, capture_output)
            .map(|()| TaskExecution::Passed(TaskEvidence::default())),
        Task::PackageArtifact => package::build(root, capture_output)
            .map(|()| TaskExecution::Passed(TaskEvidence::default())),
        Task::GenerateSbom => package::sbom(root, capture_output)
            .map(|()| TaskExecution::Passed(TaskEvidence::default())),
        Task::Runtime { scenario, .. } => run_runtime(root, *scenario, capture_output),
        Task::UnitTestOwners { packages } => {
            run_unit_test_owners(root, packages.as_deref(), identity)
        }
        Task::IgnoredTestTable => ignored_test_table(root),
    }
}

/// Off macOS the host crate compiles to a stub with no tests, so cargo would pass without testing
/// anything, and the ignored-test table describes the macOS listings; these tasks are refused
/// there as NOT_TESTED instead.
fn refused_on_host(id: TaskId, macos: bool) -> Option<String> {
    (matches!(
        id,
        TaskId::Phase16MacTests | TaskId::Phase18MacTests | TaskId::Phase18IgnoredTestTable
    ) && !macos)
        .then(|| "NOT_TESTED: the macOS host tests require a macOS host".to_owned())
}

/// The ignored-test table against the targets' own listings, on a Mac (whole-gate review A1).
#[cfg(target_os = "macos")]
fn ignored_test_table(root: &Path) -> Result<TaskExecution, String> {
    crate::release::macos::ignored_table_check(root)
        .map(|()| TaskExecution::Passed(TaskEvidence::default()))
}

/// Refused before it gets here (`refused_on_host`).
#[cfg(not(target_os = "macos"))]
fn ignored_test_table(_root: &Path) -> Result<TaskExecution, String> {
    Err("the ignored-test table is checked on a macOS host".to_owned())
}

/// The owners of the selected packages (all owners for `None`), verified on Windows.
#[cfg(windows)]
fn run_unit_test_owners(
    root: &Path,
    packages: Option<&[&'static str]>,
    identity: &evidence::SourceIdentity,
) -> Result<TaskExecution, String> {
    let owners = crate::qualification::unit_test_owners()
        .into_iter()
        .filter(|owner| packages.is_none_or(|packages| packages.contains(&owner.package)))
        .collect();
    // A package run narrows the plans, so only a whole-workspace run can judge the name filters.
    let filtered = if packages.is_none() {
        filtered_tasks::all()?
    } else {
        Vec::new()
    };
    crate::unit_owners::verify(root, &owners, packages, &filtered, identity).map(|owners| {
        TaskExecution::Passed(TaskEvidence {
            owners,
            ..TaskEvidence::default()
        })
    })
}

#[cfg(not(windows))]
fn run_unit_test_owners(
    _root: &Path,
    _packages: Option<&[&'static str]>,
    _identity: &evidence::SourceIdentity,
) -> Result<TaskExecution, String> {
    Ok(TaskExecution::NotTested(
        "unit-test owners are verified on Windows, where their package builds".to_owned(),
    ))
}

fn run_cargo(root: &Path, label: &str, args: &[&str], capture_output: bool) -> Result<(), String> {
    let mut command = Command::new("cargo");
    command.args(args).current_dir(root);
    if capture_output {
        run_captured(command, label)
    } else {
        run_inherited(command, label)
    }
}

fn run_inherited(mut command: Command, label: &str) -> Result<(), String> {
    let status = command
        .status()
        .map_err(|error| format!("cannot start `{label}`: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{label}` failed with {status}"))
    }
}

fn run_captured(mut command: Command, label: &str) -> Result<(), String> {
    let output = command
        .output()
        .map_err(|error| format!("cannot start `{label}`: {error}"))?;
    let detail = captured_failure_detail(&output.stdout, &output.stderr);
    if output.status.success() {
        // Keep stdout machine-readable while retaining benchmark measurements
        // and build/test summaries in the CI log, including successful runs.
        if !detail.is_empty() {
            eprintln!("[{label}]\n{detail}");
        }
        return Ok(());
    }
    Err(if detail.is_empty() {
        format!("`{label}` failed with {}", output.status)
    } else {
        format!("`{label}` failed with {}: {detail}", output.status)
    })
}

const CAPTURED_FAILURE_STREAM_LIMIT: usize = 32 * 1024;

fn captured_failure_detail(stdout: &[u8], stderr: &[u8]) -> String {
    let stdout = String::from_utf8_lossy(stdout);
    let stderr = String::from_utf8_lossy(stderr);
    let stdout = tail_at_char_boundary(stdout.trim(), CAPTURED_FAILURE_STREAM_LIMIT);
    let stderr = tail_at_char_boundary(stderr.trim(), CAPTURED_FAILURE_STREAM_LIMIT);
    match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => format!("stdout:\n{stdout}"),
        (true, false) => format!("stderr:\n{stderr}"),
        (false, false) => format!("stdout:\n{stdout}\nstderr:\n{stderr}"),
    }
}

fn tail_at_char_boundary(source: &str, maximum_bytes: usize) -> &str {
    if source.len() <= maximum_bytes {
        return source;
    }
    let mut start = source.len() - maximum_bytes;
    while !source.is_char_boundary(start) {
        start += 1;
    }
    &source[start..]
}

#[cfg(windows)]
fn run_runtime(
    root: &Path,
    scenario: RuntimeScenario,
    quiet: bool,
) -> Result<TaskExecution, String> {
    crate::runtime::run(root, scenario, quiet).map(|outcome| {
        if let Some(detail) = outcome.gate_failure {
            TaskExecution::Failed {
                detail,
                evidence: TaskEvidence {
                    measurements: outcome.measurements,
                    gates: outcome.gates,
                    samples: outcome.samples,
                    owners: Vec::new(),
                    input_method: outcome.input_method,
                },
            }
        } else {
            TaskExecution::Passed(TaskEvidence {
                measurements: outcome.measurements,
                gates: outcome.gates,
                samples: outcome.samples,
                owners: Vec::new(),
                input_method: outcome.input_method,
            })
        }
    })
}

#[cfg(not(windows))]
fn run_runtime(
    _root: &Path,
    _scenario: RuntimeScenario,
    _quiet: bool,
) -> Result<TaskExecution, String> {
    Ok(TaskExecution::NotTested(
        "runtime smoke requires Windows".to_owned(),
    ))
}

fn build_plan(options: &Options) -> Result<Vec<Task>, String> {
    let mut tasks = Vec::new();
    // Only CI, which schedules the tests shard beside this one, leaves it out.
    if !options.governance_in_tests_shard {
        push_unique(&mut tasks, governance());
    }
    if options.performance || options.runtime || options.resources {
        push_unique(&mut tasks, qualification_environment());
    }
    if options.resources {
        push_unique(&mut tasks, release_build());
        if let Some(module) = options.resource_module {
            push_unique(
                &mut tasks,
                match module {
                    ResourceModule::SourcePreview => runtime_resources(),
                    ResourceModule::Math => runtime_math_resources(),
                    ResourceModule::Images => runtime_image_resources(),
                    ResourceModule::Window => runtime_window_resources(),
                    ResourceModule::Zoom => runtime_zoom_resources(),
                },
            );
            return Ok(tasks);
        }
        match options.selection {
            Selection::Phase(Phase::P06) => push_unique(&mut tasks, runtime_math_resources()),
            Selection::Phase(Phase::P07) => push_unique(&mut tasks, runtime_image_resources()),
            Selection::Phase(Phase::P08) => push_unique(&mut tasks, runtime_window_resources()),
            Selection::Phase(Phase::P10) => {
                push_unique(&mut tasks, runtime_resources());
                push_unique(&mut tasks, runtime_math_resources());
                push_unique(&mut tasks, runtime_image_resources());
                push_unique(&mut tasks, runtime_window_resources());
                push_unique(&mut tasks, runtime_zoom_resources());
            }
            Selection::Phase(Phase::P11 | Phase::P11B | Phase::P12 | Phase::P13 | Phase::P14) => {
                push_unique(&mut tasks, runtime_resources());
                push_unique(&mut tasks, runtime_math_resources());
                push_unique(&mut tasks, runtime_image_resources());
                push_unique(&mut tasks, runtime_window_resources());
                push_unique(&mut tasks, runtime_zoom_resources());
            }
            Selection::All => {
                push_unique(&mut tasks, runtime_resources());
                push_unique(&mut tasks, runtime_math_resources());
                push_unique(&mut tasks, runtime_image_resources());
                push_unique(&mut tasks, runtime_window_resources());
                push_unique(&mut tasks, runtime_zoom_resources());
            }
            _ => push_unique(&mut tasks, runtime_resources()),
        }
        return Ok(tasks);
    }
    if options.package {
        push_unique(&mut tasks, release_build());
        push_unique(&mut tasks, verify_native_runtime_dependencies());
        push_unique(&mut tasks, package_artifact());
        push_unique(&mut tasks, generate_sbom());
        push_unique(&mut tasks, verify_package());
        return Ok(tasks);
    }
    if options.release {
        push_unique(&mut tasks, format_check());
        push_unique(&mut tasks, clippy_check());
        push_unique(&mut tasks, workspace_tests());
        push_unique(&mut tasks, dependency_policy());
        push_unique(&mut tasks, release_build());
        push_unique(&mut tasks, verify_native_runtime_dependencies());
        push_unique(&mut tasks, package_artifact());
        push_unique(&mut tasks, generate_sbom());
        push_unique(&mut tasks, verify_package());
        return Ok(tasks);
    }
    let include_headless = options.ci_shard != Some(CiShard::Performance);
    if include_headless {
        match options.selection {
            Selection::All => {
                push_unique(&mut tasks, phase1_markdown_tests());
                push_unique(&mut tasks, phase1_persistence_tests());
                push_unique(&mut tasks, workspace_tests());
                // The owners' package builds only on Windows, so only there is it planned.
                #[cfg(windows)]
                push_unique(&mut tasks, Task::UnitTestOwners { packages: None });
            }
            Selection::Phase(Phase::P00) => {}
            Selection::Phase(Phase::P01) => {
                push_unique(&mut tasks, workspace_check());
                push_unique(&mut tasks, phase1_markdown_tests());
                push_unique(&mut tasks, phase1_persistence_tests());
            }
            Selection::Phase(Phase::P02) => push_unique(&mut tasks, core_tests()),
            Selection::Phase(Phase::P03) => push_unique(&mut tasks, render_win_tests()),
            Selection::Phase(Phase::P04) => push_unique(&mut tasks, core_win_tests()),
            Selection::Phase(Phase::P05) => push_unique(&mut tasks, phase5_preview_tests()),
            Selection::Phase(Phase::P06) => push_unique(&mut tasks, phase6_math_tests()),
            Selection::Phase(Phase::P07) => push_unique(&mut tasks, phase7_asset_tests()),
            Selection::Phase(Phase::P08) => push_unique(&mut tasks, phase8_window_tests()),
            Selection::Phase(Phase::P09) => push_unique(&mut tasks, phase9_convergence_tests()),
            Selection::Phase(Phase::P10) => push_unique(&mut tasks, phase10_ux_tests()),
            Selection::Phase(Phase::P11) => push_unique(&mut tasks, workspace_tests()),
            Selection::Phase(Phase::P11B) => push_unique(&mut tasks, phase11b_tests()),
            Selection::Phase(Phase::P12 | Phase::P13 | Phase::P14) => {
                push_unique(&mut tasks, workspace_tests());
            }
            Selection::Phase(Phase::P15) => {
                push_unique(&mut tasks, phase15_app_tests());
                push_unique(&mut tasks, phase15_desktop_tests());
                push_unique(&mut tasks, phase15_baseline_tests());
            }
            // Planned on every host and refused off macOS (see `run_task`), so a run elsewhere
            // is NOT_TESTED rather than a green run of the stub. `all` never plans it.
            Selection::Phase(Phase::P16) => push_unique(&mut tasks, phase16_mac_tests()),
            Selection::Phase(Phase::P17) => push_unique(&mut tasks, phase17_tests()),
            // The release tooling tests run on any host and come first; the host tests are then
            // refused off macOS, as for Phase 16, and the phase stays incomplete.
            Selection::Phase(Phase::P18) => {
                push_unique(&mut tasks, phase18_release_tests());
                push_unique(&mut tasks, phase18_mac_tests());
                push_unique(&mut tasks, Task::IgnoredTestTable);
            }
            Selection::Phase(Phase::P19) => push_unique(&mut tasks, phase19_tests()),
        }
    }

    // CI owns every headless task. `--performance` remains the explicit local
    // spelling, while CI runs the same Release baselines without treating
    // machine-specific measurements as portable receipts.
    let include_ci_performance = options.ci && options.ci_shard != Some(CiShard::Tests);
    if options.performance || include_ci_performance {
        for phase in selected_phases(options.selection) {
            match phase {
                Phase::P00 => {}
                Phase::P01 => {
                    push_unique(&mut tasks, phase1_markdown_performance());
                    push_unique(&mut tasks, phase1_persistence_performance());
                }
                Phase::P02 => push_unique(&mut tasks, phase2_performance()),
                Phase::P03 => push_source_performance(&mut tasks),
                Phase::P04 => push_unique(&mut tasks, phase4_performance()),
                Phase::P05 => push_unique(&mut tasks, phase5_performance()),
                Phase::P06 => push_unique(&mut tasks, phase6_performance()),
                Phase::P07 => push_unique(&mut tasks, phase7_performance()),
                Phase::P08 => push_unique(&mut tasks, phase8_performance()),
                Phase::P09 => {
                    if options.performance {
                        push_unique(&mut tasks, phase1_markdown_performance());
                        push_unique(&mut tasks, phase1_persistence_performance());
                        push_unique(&mut tasks, phase2_performance());
                        push_source_performance(&mut tasks);
                        push_unique(&mut tasks, phase4_performance());
                        push_unique(&mut tasks, phase5_performance());
                        push_unique(&mut tasks, phase6_performance());
                        push_unique(&mut tasks, phase7_performance());
                        push_unique(&mut tasks, phase8_performance());
                    }
                }
                Phase::P10 => {
                    if options.performance {
                        push_unique(&mut tasks, phase1_markdown_performance());
                        push_unique(&mut tasks, phase1_persistence_performance());
                        push_unique(&mut tasks, phase2_performance());
                        push_source_performance(&mut tasks);
                        push_unique(&mut tasks, phase4_performance());
                        push_unique(&mut tasks, phase5_performance());
                        push_unique(&mut tasks, phase6_performance());
                        push_unique(&mut tasks, phase7_performance());
                        push_unique(&mut tasks, phase8_performance());
                    }
                    push_unique(&mut tasks, phase10_performance());
                }
                Phase::P11 => {
                    if options.performance {
                        push_unique(&mut tasks, phase1_markdown_performance());
                        push_unique(&mut tasks, phase1_persistence_performance());
                        push_unique(&mut tasks, phase2_performance());
                        push_source_performance(&mut tasks);
                        push_unique(&mut tasks, phase4_performance());
                        push_unique(&mut tasks, phase5_performance());
                        push_unique(&mut tasks, phase6_performance());
                        push_unique(&mut tasks, phase7_performance());
                        push_unique(&mut tasks, phase8_performance());
                    }
                    push_unique(&mut tasks, phase10_performance());
                }
                Phase::P11B => {
                    if options.performance {
                        push_unique(&mut tasks, phase1_markdown_performance());
                        push_unique(&mut tasks, phase1_persistence_performance());
                        push_unique(&mut tasks, phase2_performance());
                        push_source_performance(&mut tasks);
                        push_unique(&mut tasks, phase4_performance());
                        push_unique(&mut tasks, phase5_performance());
                        push_unique(&mut tasks, phase6_performance());
                        push_unique(&mut tasks, phase7_performance());
                        push_unique(&mut tasks, phase8_performance());
                    }
                    push_unique(&mut tasks, phase10_performance());
                    push_unique(&mut tasks, phase11b_performance());
                }
                Phase::P12 | Phase::P13 | Phase::P14 => {
                    if options.performance {
                        push_unique(&mut tasks, phase1_markdown_performance());
                        push_unique(&mut tasks, phase1_persistence_performance());
                        push_unique(&mut tasks, phase2_performance());
                        push_source_performance(&mut tasks);
                        push_unique(&mut tasks, phase4_performance());
                        push_unique(&mut tasks, phase5_performance());
                        push_unique(&mut tasks, phase6_performance());
                        push_unique(&mut tasks, phase7_performance());
                        push_unique(&mut tasks, phase8_performance());
                    }
                    push_unique(&mut tasks, phase10_performance());
                    push_unique(&mut tasks, phase11b_performance());
                    if phase == Phase::P14 {
                        push_unique(&mut tasks, phase14_performance());
                        push_unique(&mut tasks, phase14_search_performance());
                    }
                }
                // The Release baselines of the code Phase 15 moves (plan 10 migration gates).
                Phase::P15 => {
                    push_source_performance(&mut tasks);
                    push_unique(&mut tasks, phase8_performance());
                    push_unique(&mut tasks, phase14_search_performance());
                }
                // The macOS measurements (P16-R01, P16-R02) are not automated yet.
                Phase::P16 | Phase::P18 => {}
                // Phase 17 must not regress Preview frame time, Source input latency or memory
                // (plan 11 #phase-17-copy-and-notices, every milestone).
                Phase::P17 => {
                    push_source_performance(&mut tasks);
                    push_unique(&mut tasks, phase5_performance());
                    push_unique(&mut tasks, phase6_performance());
                    push_unique(&mut tasks, phase8_performance());
                }
                // Typing goes through the same pipeline as before; the new operations have ratios
                // of their own (plan 11 #phase-19-editing-operations).
                Phase::P19 => {
                    push_source_performance(&mut tasks);
                    push_unique(&mut tasks, phase19_performance());
                }
            }
        }
    }

    if options.performance
        && selected_phases(options.selection).iter().any(|phase| {
            matches!(
                phase,
                Phase::P09
                    | Phase::P10
                    | Phase::P11
                    | Phase::P11B
                    | Phase::P12
                    | Phase::P13
                    | Phase::P14
            )
        })
    {
        push_unique(&mut tasks, release_build());
        push_unique(&mut tasks, runtime_startup());
    }

    if options.runtime {
        push_unique(&mut tasks, release_build());
        match options.selection {
            Selection::Phase(Phase::P03) => push_unique(&mut tasks, runtime_launch()),
            Selection::Phase(Phase::P04) => push_unique(&mut tasks, runtime_portable()),
            Selection::Phase(Phase::P05) => push_unique(&mut tasks, runtime_preview()),
            Selection::Phase(Phase::P06) => push_unique(&mut tasks, runtime_math()),
            Selection::Phase(Phase::P07) => push_unique(&mut tasks, runtime_assets()),
            Selection::Phase(Phase::P08) => push_unique(&mut tasks, runtime_window_shell()),
            Selection::Phase(Phase::P09) => {
                push_unique(&mut tasks, runtime_startup());
            }
            Selection::Phase(Phase::P10) => {
                push_unique(&mut tasks, runtime_phase10());
            }
            Selection::Phase(Phase::P11 | Phase::P11B | Phase::P12 | Phase::P13 | Phase::P14) => {
                push_unique(&mut tasks, runtime_portable());
                push_unique(&mut tasks, runtime_preview());
                push_unique(&mut tasks, runtime_math());
                push_unique(&mut tasks, runtime_assets());
                push_unique(&mut tasks, runtime_window_shell());
                push_unique(&mut tasks, runtime_phase10());
                if matches!(
                    options.selection,
                    Selection::Phase(Phase::P11B | Phase::P12 | Phase::P13 | Phase::P14)
                ) {
                    push_unique(&mut tasks, runtime_phase11b());
                }
            }
            Selection::All => {
                push_unique(&mut tasks, runtime_portable());
                push_unique(&mut tasks, runtime_preview());
                push_unique(&mut tasks, runtime_math());
                push_unique(&mut tasks, runtime_assets());
                push_unique(&mut tasks, runtime_window_shell());
            }
            Selection::Phase(
                Phase::P00
                | Phase::P01
                | Phase::P02
                | Phase::P15
                | Phase::P16
                | Phase::P17
                | Phase::P18
                | Phase::P19,
            ) => {
                return Err("selected phase has no runtime smoke".to_owned());
            }
        }
    }
    Ok(tasks)
}

fn selected_phases(selection: Selection) -> Vec<Phase> {
    match selection {
        Selection::Phase(phase) => vec![phase],
        Selection::All => Phase::ALL.to_vec(),
    }
}

fn push_unique(tasks: &mut Vec<Task>, task: Task) {
    if !tasks.iter().any(|existing| existing.id() == task.id()) {
        tasks.push(task);
    }
}

const fn governance() -> Task {
    Task::Governance
}

const fn qualification_environment() -> Task {
    Task::QualificationEnvironment
}

const fn verify_native_runtime_dependencies() -> Task {
    Task::NativeRuntimeDependencies
}

fn cargo(id: TaskId, label: &'static str, args: &[&'static str]) -> Task {
    Task::Cargo {
        id,
        label,
        args: args.to_vec(),
    }
}

fn format_check() -> Task {
    cargo(
        TaskId::FormatCheck,
        "workspace formatting",
        &["fmt", "--check"],
    )
}

fn clippy_check() -> Task {
    cargo(
        TaskId::ClippyCheck,
        "workspace strict clippy",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    )
}

fn dependency_policy() -> Task {
    cargo(
        TaskId::DependencyPolicy,
        "dependency policy",
        &["deny", "check"],
    )
}

fn package_artifact() -> Task {
    Task::PackageArtifact
}

fn generate_sbom() -> Task {
    Task::GenerateSbom
}

fn verify_package() -> Task {
    Task::VerifyPackage
}

fn workspace_check() -> Task {
    cargo(
        TaskId::WorkspaceCheck,
        "workspace check",
        &["check", "--workspace", "--locked"],
    )
}

fn phase1_markdown_tests() -> Task {
    cargo(
        TaskId::Phase1MarkdownMathTests,
        "Phase 1 Markdown/Math tests",
        &[
            "test",
            "--manifest-path",
            "experiments/phase-01/markdown-math/Cargo.toml",
            "--locked",
        ],
    )
}

fn phase1_persistence_tests() -> Task {
    cargo(
        TaskId::Phase1PersistenceTests,
        "Phase 1 persistence tests",
        &[
            "test",
            "--manifest-path",
            "experiments/phase-01/persistence/Cargo.toml",
            "--locked",
        ],
    )
}

fn workspace_tests() -> Task {
    cargo(
        TaskId::WorkspaceTests,
        "workspace tests",
        &crate::qualification::workspace_tests::ARGS,
    )
}

fn core_tests() -> Task {
    cargo(
        TaskId::CoreTests,
        "Phase 2 core tests",
        &["test", "-p", "stickymd-core", "--locked"],
    )
}

fn render_win_tests() -> Task {
    cargo(
        TaskId::RenderWinTests,
        "Phase 3 render/app tests",
        &[
            "test",
            "-p",
            "stickymd-render",
            "-p",
            "stickymd-app",
            "-p",
            "stickymd-desktop",
            "-p",
            "stickymd-win",
            "--locked",
        ],
    )
}

fn core_win_tests() -> Task {
    cargo(
        TaskId::CoreWinTests,
        "Phase 4 core/app tests",
        &[
            "test",
            "-p",
            "stickymd-core",
            "-p",
            "stickymd-app",
            "-p",
            "stickymd-desktop",
            "-p",
            "stickymd-win",
            "--locked",
        ],
    )
}

fn phase5_preview_tests() -> Task {
    cargo(
        TaskId::Phase5PreviewTests,
        "Phase 5 semantic/native-preview tests",
        &[
            "test",
            "-p",
            "stickymd-render",
            "-p",
            "stickymd-app",
            "-p",
            "stickymd-desktop",
            "-p",
            "stickymd-win",
            "--locked",
        ],
    )
}

fn phase6_math_tests() -> Task {
    cargo(
        TaskId::Phase6MathTests,
        "Phase 6 RaTeX/native-math tests",
        &[
            "test",
            "-p",
            "stickymd-render",
            "-p",
            "stickymd-app",
            "-p",
            "stickymd-desktop",
            "-p",
            "stickymd-win",
            "--locked",
        ],
    )
}

fn phase7_asset_tests() -> Task {
    cargo(
        TaskId::Phase7AssetTests,
        "Phase 7 managed-image/preview/export tests",
        &["test", "--workspace", "--locked"],
    )
}

fn phase8_window_tests() -> Task {
    cargo(
        TaskId::Phase8WindowTests,
        "Phase 8 native-window state/geometry/lifecycle tests",
        &[
            "test",
            "-p",
            "stickymd-app",
            "-p",
            "stickymd-desktop",
            "-p",
            "stickymd-win",
            "--locked",
            "phase8_",
        ],
    )
}

fn phase15_app_tests() -> Task {
    cargo(
        TaskId::Phase15AppTests,
        "Phase 15 Shared Application tests",
        &["test", "-p", "stickymd-app", "--locked"],
    )
}

fn phase15_desktop_tests() -> Task {
    cargo(
        TaskId::Phase15DesktopTests,
        "Phase 15 Shared Desktop tests",
        &["test", "-p", "stickymd-desktop", "--locked"],
    )
}

fn phase15_baseline_tests() -> Task {
    cargo(
        TaskId::Phase15BaselineTests,
        "Phase 15 byte-compatibility and hot-path baselines",
        &[
            "test",
            "-p",
            "stickymd-desktop",
            "-p",
            "stickymd-win",
            "--locked",
            "phase15_",
        ],
    )
}

fn phase16_mac_tests() -> Task {
    cargo(
        TaskId::Phase16MacTests,
        "Phase 16 macOS host tests",
        &[
            "test",
            "-p",
            "stickymd-core",
            "-p",
            "stickymd-render",
            "-p",
            "stickymd-app",
            "-p",
            "stickymd-desktop",
            "-p",
            "stickymd-posix",
            "-p",
            "stickymd-mac",
            "--locked",
        ],
    )
}

fn phase17_tests() -> Task {
    cargo(
        TaskId::Phase17Tests,
        "Phase 17 notice, end room, copy and copy rail tests",
        &[
            "test",
            "-p",
            "stickymd-render",
            "-p",
            "stickymd-app",
            "-p",
            "stickymd-desktop",
            "--locked",
        ],
    )
}

fn phase19_tests() -> Task {
    cargo(
        TaskId::Phase19Tests,
        "Phase 19 editing, find, reading position and freeze tests",
        &[
            "test",
            "-p",
            "stickymd-render",
            "-p",
            "stickymd-app",
            "-p",
            "stickymd-desktop",
            "--locked",
        ],
    )
}

/// The installed-note location (plan 05 #note-root) lives in the macOS host and the POSIX layer.
fn phase18_mac_tests() -> Task {
    cargo(
        TaskId::Phase18MacTests,
        "Phase 18 macOS host tests",
        &[
            "test",
            "-p",
            "stickymd-posix",
            "-p",
            "stickymd-mac",
            "--locked",
        ],
    )
}

/// The release tooling of plan 11 #macos-release-artifact and #platform-artifact-reuse: the
/// packaging crate and the verification CLI that depends on it.
fn phase18_release_tests() -> Task {
    cargo(
        TaskId::Phase18ReleaseTests,
        "Phase 18 release tooling tests",
        &[
            "test",
            "-p",
            "stickymd-package",
            "-p",
            "stickymd-smoke",
            "--locked",
        ],
    )
}

fn phase9_convergence_tests() -> Task {
    cargo(
        TaskId::Phase9ConvergenceTests,
        "Phase 9 full workspace convergence tests",
        &["test", "--workspace", "--locked"],
    )
}

fn phase10_ux_tests() -> Task {
    cargo(
        TaskId::Phase10UxTests,
        "Phase 10 UX correction tests",
        &[
            "test",
            "-p",
            "stickymd-render",
            "-p",
            "stickymd-app",
            "-p",
            "stickymd-desktop",
            "-p",
            "stickymd-win",
            "--locked",
            "phase10_",
        ],
    )
}

fn phase11b_tests() -> Task {
    cargo(
        TaskId::Phase11BTests,
        "Phase 11-B semantic-conversion and Pin orthogonality tests",
        &["test", "--workspace", "--locked", "phase11b_"],
    )
}

fn release_build() -> Task {
    cargo(
        TaskId::ReleaseBuild,
        "Release Windows app build",
        &["build", "-p", "stickymd-win", "--release", "--locked"],
    )
}

const fn runtime_launch() -> Task {
    Task::Runtime {
        id: TaskId::RuntimeLaunch,
        scenario: RuntimeScenario::Launch,
    }
}

const fn runtime_portable() -> Task {
    Task::Runtime {
        id: TaskId::RuntimePortable,
        scenario: RuntimeScenario::Portable,
    }
}

const fn runtime_preview() -> Task {
    Task::Runtime {
        id: TaskId::RuntimePreview,
        scenario: RuntimeScenario::Preview,
    }
}

const fn runtime_math() -> Task {
    Task::Runtime {
        id: TaskId::RuntimeMath,
        scenario: RuntimeScenario::Math,
    }
}

const fn runtime_assets() -> Task {
    Task::Runtime {
        id: TaskId::RuntimeAssets,
        scenario: RuntimeScenario::Assets,
    }
}

const fn runtime_resources() -> Task {
    Task::Runtime {
        id: TaskId::RuntimeResources,
        scenario: RuntimeScenario::Resources,
    }
}

const fn runtime_math_resources() -> Task {
    Task::Runtime {
        id: TaskId::RuntimeMathResources,
        scenario: RuntimeScenario::MathResources,
    }
}

const fn runtime_image_resources() -> Task {
    Task::Runtime {
        id: TaskId::RuntimeImageResources,
        scenario: RuntimeScenario::ImageResources,
    }
}

const fn runtime_window_shell() -> Task {
    Task::Runtime {
        id: TaskId::RuntimeWindowShell,
        scenario: RuntimeScenario::WindowShell,
    }
}

const fn runtime_window_resources() -> Task {
    Task::Runtime {
        id: TaskId::RuntimeWindowResources,
        scenario: RuntimeScenario::WindowResources,
    }
}

const fn runtime_startup() -> Task {
    Task::Runtime {
        id: TaskId::RuntimeStartup,
        scenario: RuntimeScenario::Startup,
    }
}

const fn runtime_phase10() -> Task {
    Task::Runtime {
        id: TaskId::RuntimePhase10,
        scenario: RuntimeScenario::Phase10,
    }
}

const fn runtime_phase11b() -> Task {
    Task::Runtime {
        id: TaskId::RuntimePhase11B,
        scenario: RuntimeScenario::Phase11B,
    }
}

const fn runtime_zoom_resources() -> Task {
    Task::Runtime {
        id: TaskId::RuntimeZoomResources,
        scenario: RuntimeScenario::ZoomResources,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Task, TaskId, build_plan, captured_failure_detail, refused_on_host,
        requires_full_readiness, tail_at_char_boundary,
    };
    use crate::cli::{CiShard, Options, ResourceModule, Selection};

    /// `phase 16` plans the macOS host tests (the four shared crates and the host, natively) on
    /// every host; no `all` plan does, so the Windows runs never carry them.
    #[test]
    fn phase_16_plans_the_macos_host_tests_and_no_all_plan_does() {
        let ids = |arguments: &[&str]| {
            build_plan(
                &Options::parse(arguments.iter().map(|argument| (*argument).to_owned())).unwrap(),
            )
            .unwrap()
            .iter()
            .map(Task::id)
            .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(&["phase", "16"]),
            [TaskId::Governance, TaskId::Phase16MacTests]
        );
        let tests = build_plan(&Options::parse(["phase", "16"].map(str::to_owned)).unwrap())
            .unwrap()
            .into_iter()
            .find_map(|task| match task {
                Task::Cargo {
                    id: TaskId::Phase16MacTests,
                    args,
                    ..
                } => Some(args),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            tests,
            [
                "test",
                "-p",
                "stickymd-core",
                "-p",
                "stickymd-render",
                "-p",
                "stickymd-app",
                "-p",
                "stickymd-desktop",
                "-p",
                "stickymd-posix",
                "-p",
                "stickymd-mac",
                "--locked"
            ]
        );
        for arguments in [
            vec!["all", "--ci"],
            vec!["all", "--ci", "--ci-shard=tests"],
            vec!["all", "--ci", "--ci-shard=performance"],
            vec!["all", "--performance"],
            vec!["phase", "15"],
            vec!["phase", "14"],
        ] {
            assert!(
                !ids(&arguments).contains(&TaskId::Phase16MacTests),
                "{arguments:?}"
            );
        }
        // Phase 16 has no runtime smoke.
        assert!(Options::parse(["phase", "16", "--runtime"].map(str::to_owned)).is_err());
    }

    /// Off macOS the host crate is a stub that cargo passes without a test: the task is refused
    /// there as NOT_TESTED, and only that task.
    #[test]
    fn the_macos_host_tests_are_refused_off_macos_and_only_there() {
        let message = refused_on_host(TaskId::Phase16MacTests, false).expect("refused");
        assert!(message.starts_with("NOT_TESTED: "), "{message}");
        assert_eq!(refused_on_host(TaskId::Phase16MacTests, true), None);
        for id in [
            TaskId::WorkspaceTests,
            TaskId::Phase15DesktopTests,
            TaskId::Phase15BaselineTests,
        ] {
            assert_eq!(refused_on_host(id, false), None);
        }
    }

    /// Whole-gate review A1: `phase 18` plans the ignored-test table check after the host tests,
    /// and it is refused off macOS like them, where the table's listings do not exist.
    #[test]
    fn phase_18_plans_the_ignored_test_table_check_and_refuses_it_off_macos() {
        let ids: Vec<TaskId> =
            build_plan(&Options::parse(["phase", "18"].map(str::to_owned)).unwrap())
                .unwrap()
                .iter()
                .map(Task::id)
                .collect();
        assert_eq!(
            ids,
            [
                TaskId::Governance,
                TaskId::Phase18ReleaseTests,
                TaskId::Phase18MacTests,
                TaskId::Phase18IgnoredTestTable
            ]
        );
        let message = refused_on_host(TaskId::Phase18IgnoredTestTable, false).expect("refused");
        assert!(message.starts_with("NOT_TESTED: "), "{message}");
        assert_eq!(refused_on_host(TaskId::Phase18IgnoredTestTable, true), None);
    }

    #[test]
    fn failed_task_replaces_stale_evidence_without_claiming_success() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after Unix epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "stickymd-failed-task-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&root).expect("create evidence fixture");
        let output = root.join("evidence.json");
        std::fs::write(&output, b"stale success").expect("seed stale evidence");
        let result = super::execute(
            &root,
            &Options {
                selection: Selection::All,
                ci: true,
                ci_shard: None,
                governance_in_tests_shard: false,
                performance: false,
                runtime: false,
                resources: false,
                resource_module: None,
                resource_resume: false,
                resource_plan: false,
                resource_failure_first: false,
                release: false,
                package: false,
                json: true,
                evidence_file: Some(output.clone()),
            },
        );
        let evidence = std::fs::read_to_string(&output).expect("read evidence");
        std::fs::remove_dir_all(&root).expect("remove owned fixture");

        assert!(result.is_err(), "invalid repository must fail governance");
        assert!(evidence.contains("\"status\":\"FAILED\""), "{evidence}");
        assert!(evidence.contains("governance contracts"), "{evidence}");
        assert!(!evidence.contains("PASSED"), "{evidence}");
        assert!(
            !evidence.contains("workspace tests"),
            "later tasks must not run"
        );
    }

    #[test]
    fn failed_task_retains_original_error_when_evidence_write_also_fails() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after Unix epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "stickymd-failed-evidence-write-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&root).expect("create owned fixture");
        let original_error = crate::governance::verify(&root).expect_err("invalid fixture");
        let options = Options::parse([
            "phase".to_owned(),
            "00".to_owned(),
            "--ci".to_owned(),
            format!("--evidence-file={}", root.display()),
        ])
        .expect("valid options with a directory as the evidence destination");
        let error = super::execute(&root, &options).expect_err("both operations must fail");
        std::fs::remove_dir_all(root).expect("remove owned fixture");

        assert!(error.starts_with(&original_error), "{error}");
        assert!(error.contains("evidence emission also failed:"), "{error}");
    }

    #[test]
    fn all_plan_uses_one_consolidated_workspace_test() {
        let tasks = build_plan(&Options {
            selection: Selection::All,
            ci: true,
            performance: false,
            runtime: false,
            resources: false,
            release: false,
            package: false,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid all plan");
        let ids: Vec<_> = tasks.iter().map(super::Task::id).collect();
        assert_eq!(
            ids.iter()
                .filter(|id| **id == TaskId::WorkspaceTests)
                .count(),
            1
        );
        assert!(!ids.contains(&TaskId::CoreTests));
        assert!(!ids.contains(&TaskId::RenderWinTests));
        assert!(!ids.contains(&TaskId::CoreWinTests));
    }

    #[test]
    fn captured_failure_keeps_test_stdout_and_cargo_stderr() {
        let detail = captured_failure_detail(
            b"failures:\nassertion failed: expected native projection",
            b"error: test failed, to rerun pass `-p render`",
        );
        assert!(detail.contains("assertion failed: expected native projection"));
        assert!(detail.contains("error: test failed"));
    }

    #[test]
    fn captured_failure_tail_preserves_utf8_boundaries_and_latest_diagnostic() {
        let source = format!("{}\n最后的断言", "x".repeat(40_000));
        let tail = tail_at_char_boundary(&source, 32 * 1024);
        assert!(tail.len() <= 32 * 1024);
        assert!(tail.ends_with("最后的断言"));
    }

    #[test]
    fn all_performance_plan_contains_each_measurement_once() {
        let tasks = build_plan(&Options {
            selection: Selection::All,
            ci: false,
            performance: true,
            runtime: false,
            resources: false,
            release: false,
            package: false,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid performance plan");
        let ids: BTreeSet<_> = tasks.iter().map(super::Task::id).collect();
        assert_eq!(ids.len(), tasks.len());
        assert!(ids.contains(&TaskId::Phase2Performance));
        assert!(ids.contains(&TaskId::Phase3Performance));
        assert!(ids.contains(&TaskId::SourceScrollbarPerformance));
        assert!(ids.contains(&TaskId::Phase4Performance));
        assert!(ids.contains(&TaskId::Phase5Performance));
        assert!(ids.contains(&TaskId::Phase6Performance));
        assert!(ids.contains(&TaskId::Phase7Performance));
        assert!(ids.contains(&TaskId::Phase8Performance));
        assert!(ids.contains(&TaskId::Phase11BPerformance));
        assert!(ids.contains(&TaskId::Phase14Performance));
        assert!(ids.contains(&TaskId::QualificationEnvironment));
    }

    #[test]
    fn ci_plan_includes_every_headless_performance_task_but_no_runtime_task() {
        let tasks = build_plan(&Options {
            selection: Selection::All,
            ci: true,
            performance: false,
            runtime: false,
            resources: false,
            release: false,
            package: false,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid CI plan");
        let ids: BTreeSet<_> = tasks.iter().map(super::Task::id).collect();
        for expected in [
            TaskId::Phase1MarkdownMathPerformance,
            TaskId::Phase1PersistencePerformance,
            TaskId::Phase2Performance,
            TaskId::Phase3Performance,
            TaskId::SourceScrollbarPerformance,
            TaskId::Phase4Performance,
            TaskId::Phase5Performance,
            TaskId::Phase6Performance,
            TaskId::Phase7Performance,
            TaskId::Phase8Performance,
            TaskId::Phase10Performance,
            TaskId::Phase11BPerformance,
            TaskId::Phase14Performance,
            TaskId::Phase14SearchPerformance,
            TaskId::Phase19Performance,
        ] {
            assert!(ids.contains(&expected));
        }
        assert!(!ids.contains(&TaskId::RuntimeLaunch));
        assert!(!ids.contains(&TaskId::RuntimePortable));
        assert!(!ids.contains(&TaskId::RuntimePreview));
        assert!(!ids.contains(&TaskId::RuntimeMath));
        assert!(!ids.contains(&TaskId::RuntimeAssets));
        assert!(!ids.contains(&TaskId::RuntimeResources));
        assert!(!ids.contains(&TaskId::RuntimeMathResources));
        assert!(!ids.contains(&TaskId::RuntimeImageResources));
        assert!(!ids.contains(&TaskId::RuntimeWindowShell));
        assert!(!ids.contains(&TaskId::RuntimeWindowResources));
        assert!(!ids.contains(&TaskId::RuntimeStartup));
        assert!(!ids.contains(&TaskId::RuntimePhase10));
        assert!(!ids.contains(&TaskId::RuntimePhase11B));
        assert!(!ids.contains(&TaskId::RuntimeZoomResources));
        assert!(!ids.contains(&TaskId::QualificationEnvironment));
        assert!(!requires_full_readiness(&Options {
            selection: Selection::All,
            ci: true,
            performance: false,
            runtime: false,
            resources: false,
            release: false,
            package: false,
            json: true,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        }));
    }

    #[test]
    fn ci_shard_union_equals_the_full_deduplicated_ci_plan() {
        let options = |ci_shard| Options {
            selection: Selection::All,
            ci: true,
            performance: false,
            runtime: false,
            resources: false,
            release: false,
            package: false,
            json: true,
            ci_shard,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        };
        let full: BTreeSet<_> = build_plan(&options(None))
            .expect("full CI plan")
            .iter()
            .map(super::Task::id)
            .collect();
        let tests = build_plan(&options(Some(CiShard::Tests))).expect("tests shard");
        let performance =
            build_plan(&options(Some(CiShard::Performance))).expect("performance shard");
        let union: BTreeSet<_> = tests
            .iter()
            .chain(performance.iter())
            .map(super::Task::id)
            .collect();
        assert_eq!(union, full);
        // CI leaves governance to the tests shard; a shard run on its own keeps it.
        let governance = |plan: &[super::Task]| plan.contains(&super::Task::Governance);
        assert!(governance(&tests) && governance(&performance));
        let in_ci = build_plan(&Options {
            governance_in_tests_shard: true,
            ..options(Some(CiShard::Performance))
        })
        .expect("performance shard beside the tests shard");
        assert!(!governance(&in_ci));
        assert_eq!(
            in_ci,
            performance
                .iter()
                .filter(|task| **task != super::Task::Governance)
                .cloned()
                .collect::<Vec<_>>()
        );
        let union: BTreeSet<_> = tests.iter().chain(&in_ci).map(super::Task::id).collect();
        assert_eq!(union, full);
        assert!(tests.iter().any(|task| task.id() == TaskId::WorkspaceTests));
        assert!(!tests.iter().any(|task| {
            matches!(
                task.id(),
                TaskId::Phase1MarkdownMathPerformance
                    | TaskId::Phase1PersistencePerformance
                    | TaskId::Phase2Performance
                    | TaskId::Phase3Performance
                    | TaskId::SourceScrollbarPerformance
                    | TaskId::Phase4Performance
                    | TaskId::Phase5Performance
                    | TaskId::Phase6Performance
                    | TaskId::Phase7Performance
                    | TaskId::Phase8Performance
                    | TaskId::Phase10Performance
                    | TaskId::Phase11BPerformance
                    | TaskId::Phase14Performance
                    | TaskId::Phase14SearchPerformance
                    | TaskId::Phase19Performance
            )
        }));
        assert!(!performance.iter().any(|task| {
            matches!(
                task.id(),
                TaskId::WorkspaceTests
                    | TaskId::Phase1MarkdownMathTests
                    | TaskId::Phase1PersistenceTests
            )
        }));
    }

    #[test]
    fn phase14_resource_module_runs_only_the_requested_measurement_family() {
        let tasks = build_plan(&Options {
            selection: Selection::Phase(crate::cli::Phase::P14),
            ci: false,
            performance: false,
            runtime: false,
            resources: true,
            release: false,
            package: false,
            json: true,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: Some(ResourceModule::Window),
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("targeted Phase 14 window resource plan");
        let runtime_ids = tasks
            .iter()
            .filter(|task| matches!(task, super::Task::Runtime { .. }))
            .map(super::Task::id)
            .collect::<Vec<_>>();
        assert_eq!(runtime_ids, [TaskId::RuntimeWindowResources]);
    }

    #[test]
    fn local_modes_retain_full_acceptance_readiness_gate() {
        assert!(requires_full_readiness(&Options {
            selection: Selection::Phase(crate::cli::Phase::P10),
            ci: false,
            performance: false,
            runtime: true,
            resources: false,
            release: false,
            package: false,
            json: true,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        }));
    }

    #[test]
    fn phase10_routes_headless_runtime_resources_and_performance_once() {
        let options = |performance, runtime, resources| Options {
            selection: Selection::Phase(crate::cli::Phase::P10),
            ci: false,
            performance,
            runtime,
            resources,
            release: false,
            package: false,
            json: true,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        };
        let headless = build_plan(&options(false, false, false)).expect("Phase 10 headless plan");
        assert_eq!(
            headless
                .iter()
                .filter(|task| task.id() == TaskId::Phase10UxTests)
                .count(),
            1
        );
        let runtime = build_plan(&options(false, true, false)).expect("Phase 10 runtime plan");
        assert_eq!(
            runtime
                .iter()
                .filter(|task| task.id() == TaskId::RuntimePhase10)
                .count(),
            1
        );
        let resources = build_plan(&options(false, false, true)).expect("Phase 10 resources plan");
        for expected in [
            TaskId::RuntimeResources,
            TaskId::RuntimeMathResources,
            TaskId::RuntimeImageResources,
            TaskId::RuntimeWindowResources,
            TaskId::RuntimeZoomResources,
        ] {
            assert_eq!(
                resources
                    .iter()
                    .filter(|task| task.id() == expected)
                    .count(),
                1
            );
        }
        let performance =
            build_plan(&options(true, false, false)).expect("Phase 10 performance plan");
        assert_eq!(
            performance
                .iter()
                .filter(|task| task.id() == TaskId::Phase10Performance)
                .count(),
            1
        );
        assert_eq!(
            performance
                .iter()
                .filter(|task| task.id() == TaskId::RuntimeStartup)
                .count(),
            1
        );
    }

    #[test]
    fn phase11_routes_convergence_runtime_resources_and_performance_once() {
        let options = |performance, runtime, resources| Options {
            selection: Selection::Phase(crate::cli::Phase::P11),
            ci: false,
            performance,
            runtime,
            resources,
            release: false,
            package: false,
            json: true,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        };
        let headless = build_plan(&options(false, false, false)).expect("Phase 11 headless plan");
        assert_eq!(
            headless
                .iter()
                .filter(|task| task.id() == TaskId::WorkspaceTests)
                .count(),
            1
        );
        let runtime = build_plan(&options(false, true, false)).expect("Phase 11 runtime plan");
        for expected in [
            TaskId::RuntimePortable,
            TaskId::RuntimePreview,
            TaskId::RuntimeMath,
            TaskId::RuntimeAssets,
            TaskId::RuntimeWindowShell,
            TaskId::RuntimePhase10,
        ] {
            assert_eq!(
                runtime.iter().filter(|task| task.id() == expected).count(),
                1
            );
        }
        let resources = build_plan(&options(false, false, true)).expect("Phase 11 resources plan");
        for expected in [
            TaskId::RuntimeResources,
            TaskId::RuntimeMathResources,
            TaskId::RuntimeImageResources,
            TaskId::RuntimeWindowResources,
            TaskId::RuntimeZoomResources,
        ] {
            assert_eq!(
                resources
                    .iter()
                    .filter(|task| task.id() == expected)
                    .count(),
                1
            );
        }
        let performance =
            build_plan(&options(true, false, false)).expect("Phase 11 performance plan");
        assert_eq!(
            performance
                .iter()
                .filter(|task| task.id() == TaskId::RuntimeStartup)
                .count(),
            1
        );
        assert_eq!(
            performance
                .iter()
                .filter(|task| task.id() == TaskId::Phase10Performance)
                .count(),
            1
        );
    }

    #[test]
    fn phase11b_routes_amendment_tests_runtime_and_release_performance_once() {
        let options = |performance, runtime| Options {
            selection: Selection::Phase(crate::cli::Phase::P11B),
            ci: false,
            performance,
            runtime,
            resources: false,
            release: false,
            package: false,
            json: true,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        };
        let headless = build_plan(&options(false, false)).expect("Phase 11-B headless plan");
        assert_eq!(
            headless
                .iter()
                .filter(|task| task.id() == TaskId::Phase11BTests)
                .count(),
            1
        );
        let runtime = build_plan(&options(false, true)).expect("Phase 11-B runtime plan");
        assert_eq!(
            runtime
                .iter()
                .filter(|task| task.id() == TaskId::RuntimePhase11B)
                .count(),
            1
        );
        let performance = build_plan(&options(true, false)).expect("Phase 11-B performance plan");
        assert_eq!(
            performance
                .iter()
                .filter(|task| task.id() == TaskId::Phase11BPerformance)
                .count(),
            1
        );
        assert_eq!(
            performance
                .iter()
                .filter(|task| task.id() == TaskId::RuntimeStartup)
                .count(),
            1
        );
    }

    #[test]
    fn phase12_routes_final_headless_runtime_resources_and_performance_once() {
        let options = |performance, runtime, resources| Options {
            selection: Selection::Phase(crate::cli::Phase::P12),
            ci: false,
            performance,
            runtime,
            resources,
            release: false,
            package: false,
            json: true,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        };
        let headless = build_plan(&options(false, false, false)).expect("Phase 12 headless plan");
        assert_eq!(
            headless
                .iter()
                .filter(|task| task.id() == TaskId::WorkspaceTests)
                .count(),
            1
        );
        let runtime = build_plan(&options(false, true, false)).expect("Phase 12 runtime plan");
        assert_eq!(
            runtime
                .iter()
                .filter(|task| task.id() == TaskId::RuntimePhase11B)
                .count(),
            1
        );
        let resources = build_plan(&options(false, false, true)).expect("Phase 12 resources plan");
        for expected in [
            TaskId::RuntimeResources,
            TaskId::RuntimeMathResources,
            TaskId::RuntimeImageResources,
            TaskId::RuntimeWindowResources,
            TaskId::RuntimeZoomResources,
        ] {
            assert_eq!(
                resources
                    .iter()
                    .filter(|task| task.id() == expected)
                    .count(),
                1
            );
        }
        let performance =
            build_plan(&options(true, false, false)).expect("Phase 12 performance plan");
        for expected in [
            TaskId::Phase10Performance,
            TaskId::Phase11BPerformance,
            TaskId::RuntimeStartup,
        ] {
            assert_eq!(
                performance
                    .iter()
                    .filter(|task| task.id() == expected)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn phase13_routes_environment_before_every_local_gui_campaign() {
        let options = |performance, runtime, resources| Options {
            selection: Selection::Phase(crate::cli::Phase::P13),
            ci: false,
            performance,
            runtime,
            resources,
            release: false,
            package: false,
            json: true,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        };
        for plan in [
            build_plan(&options(true, false, false)).expect("performance plan"),
            build_plan(&options(false, true, false)).expect("runtime plan"),
            build_plan(&options(false, false, true)).expect("resource plan"),
        ] {
            assert_eq!(plan[0].id(), TaskId::Governance);
            assert_eq!(plan[1].id(), TaskId::QualificationEnvironment);
            assert_eq!(
                plan.iter()
                    .filter(|task| task.id() == TaskId::QualificationEnvironment)
                    .count(),
                1
            );
        }

        let runtime = build_plan(&options(false, true, false)).expect("runtime plan");
        assert!(
            runtime
                .iter()
                .any(|task| task.id() == TaskId::RuntimePhase11B)
        );
        let resources = build_plan(&options(false, false, true)).expect("resource plan");
        for expected in [
            TaskId::RuntimeResources,
            TaskId::RuntimeMathResources,
            TaskId::RuntimeImageResources,
            TaskId::RuntimeWindowResources,
            TaskId::RuntimeZoomResources,
        ] {
            assert!(resources.iter().any(|task| task.id() == expected));
        }
    }

    #[test]
    fn phase14_routes_environment_before_every_local_gui_campaign() {
        let options = |performance, runtime, resources| Options {
            selection: Selection::Phase(crate::cli::Phase::P14),
            ci: false,
            performance,
            runtime,
            resources,
            release: false,
            package: false,
            json: true,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        };
        for plan in [
            build_plan(&options(true, false, false)).expect("performance plan"),
            build_plan(&options(false, true, false)).expect("runtime plan"),
            build_plan(&options(false, false, true)).expect("resource plan"),
        ] {
            assert_eq!(plan[0].id(), TaskId::Governance);
            assert_eq!(plan[1].id(), TaskId::QualificationEnvironment);
            assert_eq!(
                plan.iter()
                    .filter(|task| task.id() == TaskId::QualificationEnvironment)
                    .count(),
                1
            );
        }
        let performance = build_plan(&options(true, false, false)).expect("performance plan");
        assert_eq!(
            performance
                .iter()
                .filter(|task| task.id() == TaskId::Phase14Performance)
                .count(),
            1
        );
    }

    #[test]
    fn phase6_resources_select_the_math_matrix() {
        let tasks = build_plan(&Options {
            selection: Selection::Phase(crate::cli::Phase::P06),
            ci: false,
            performance: false,
            runtime: false,
            resources: true,
            release: false,
            package: false,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid Phase 6 resource plan");
        let ids: BTreeSet<_> = tasks.iter().map(super::Task::id).collect();
        assert!(ids.contains(&TaskId::RuntimeMathResources));
        assert!(!ids.contains(&TaskId::RuntimeResources));
    }

    #[test]
    fn phase7_resources_select_the_image_matrix() {
        let tasks = build_plan(&Options {
            selection: Selection::Phase(crate::cli::Phase::P07),
            ci: false,
            performance: false,
            runtime: false,
            resources: true,
            release: false,
            package: false,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid Phase 7 resource plan");
        let ids: BTreeSet<_> = tasks.iter().map(super::Task::id).collect();
        assert!(ids.contains(&TaskId::RuntimeImageResources));
        assert!(!ids.contains(&TaskId::RuntimeResources));
    }

    #[test]
    fn phase8_plan_routes_headless_runtime_and_resources_explicitly() {
        let headless = build_plan(&Options {
            selection: Selection::Phase(crate::cli::Phase::P08),
            ci: false,
            performance: false,
            runtime: false,
            resources: false,
            release: false,
            package: false,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid Phase 8 headless plan");
        assert!(
            headless
                .iter()
                .any(|task| task.id() == TaskId::Phase8WindowTests)
        );

        let runtime = build_plan(&Options {
            selection: Selection::Phase(crate::cli::Phase::P08),
            ci: false,
            performance: false,
            runtime: true,
            resources: false,
            release: false,
            package: false,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid Phase 8 runtime plan");
        assert!(
            runtime
                .iter()
                .any(|task| task.id() == TaskId::RuntimeWindowShell)
        );

        let resources = build_plan(&Options {
            selection: Selection::Phase(crate::cli::Phase::P08),
            ci: false,
            performance: false,
            runtime: false,
            resources: true,
            release: false,
            package: false,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid Phase 8 resource plan");
        assert!(
            resources
                .iter()
                .any(|task| task.id() == TaskId::RuntimeWindowResources)
        );
        assert!(!resources.iter().any(|task| {
            matches!(
                task.id(),
                TaskId::RuntimeResources
                    | TaskId::RuntimeMathResources
                    | TaskId::RuntimeImageResources
            )
        }));
    }

    #[test]
    fn phase9_performance_runs_existing_baselines_once_then_startup_runtime() {
        let tasks = build_plan(&Options {
            selection: Selection::Phase(crate::cli::Phase::P09),
            ci: false,
            performance: true,
            runtime: false,
            resources: false,
            release: false,
            package: false,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid Phase 9 performance plan");
        let ids: BTreeSet<_> = tasks.iter().map(super::Task::id).collect();
        assert_eq!(ids.len(), tasks.len());
        for expected in [
            TaskId::Phase2Performance,
            TaskId::Phase3Performance,
            TaskId::SourceScrollbarPerformance,
            TaskId::Phase4Performance,
            TaskId::Phase5Performance,
            TaskId::Phase6Performance,
            TaskId::Phase7Performance,
            TaskId::Phase8Performance,
            TaskId::ReleaseBuild,
            TaskId::RuntimeStartup,
        ] {
            assert!(ids.contains(&expected));
        }
    }

    #[test]
    fn phase9_package_mode_uses_the_checked_in_release_pipeline_once() {
        let tasks = build_plan(&Options {
            selection: Selection::Phase(crate::cli::Phase::P09),
            ci: false,
            performance: false,
            runtime: false,
            resources: false,
            release: false,
            package: true,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid Phase 9 package plan");
        let ids: Vec<_> = tasks.iter().map(super::Task::id).collect();
        assert_eq!(
            ids,
            vec![
                TaskId::Governance,
                TaskId::ReleaseBuild,
                TaskId::VerifyNativeRuntimeDependencies,
                TaskId::PackageArtifact,
                TaskId::GenerateSbom,
                TaskId::VerifyPackage,
            ]
        );
        assert_eq!(tasks.last(), Some(&super::Task::VerifyPackage));
    }

    #[test]
    fn phase9_release_mode_adds_quality_gates_without_runtime_or_manual_work() {
        let tasks = build_plan(&Options {
            selection: Selection::Phase(crate::cli::Phase::P09),
            ci: false,
            performance: false,
            runtime: false,
            resources: false,
            release: true,
            package: false,
            json: false,
            ci_shard: None,
            governance_in_tests_shard: false,
            resource_module: None,
            resource_resume: false,
            resource_plan: false,
            resource_failure_first: false,
            evidence_file: None,
        })
        .expect("valid Phase 9 release plan");
        let ids: BTreeSet<_> = tasks.iter().map(super::Task::id).collect();
        for expected in [
            TaskId::FormatCheck,
            TaskId::ClippyCheck,
            TaskId::WorkspaceTests,
            TaskId::DependencyPolicy,
            TaskId::ReleaseBuild,
            TaskId::VerifyNativeRuntimeDependencies,
            TaskId::PackageArtifact,
            TaskId::GenerateSbom,
            TaskId::VerifyPackage,
        ] {
            assert!(ids.contains(&expected));
        }
        assert!(!ids.iter().any(|id| {
            matches!(
                id,
                TaskId::RuntimeLaunch
                    | TaskId::RuntimePortable
                    | TaskId::RuntimePreview
                    | TaskId::RuntimeMath
                    | TaskId::RuntimeAssets
                    | TaskId::RuntimeStartup
            )
        }));
    }

    use std::collections::BTreeSet;
}
