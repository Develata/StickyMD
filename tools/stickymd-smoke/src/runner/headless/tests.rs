use super::*;
use crate::cli::{CiShard, CommandLine};
use crate::runner::TaskId;
use crate::runner::performance::share_test_build;

fn request(modules: &[Module], mode: Mode) -> Request {
    Request {
        modules: modules.to_vec(),
        mode,
        plan_only: true,
    }
}

#[test]
fn all_modules_preserve_the_existing_full_plan_and_shards_exactly() {
    for (mode, shard) in [
        (Mode::Tests, Some(CiShard::Tests)),
        (Mode::Performance, Some(CiShard::Performance)),
        (Mode::All, None),
    ] {
        let mut options = Options::parse(["all", "--ci"].map(str::to_owned)).unwrap();
        options.ci_shard = shard;
        assert_eq!(
            plan(&request(&Module::ALL, mode)).unwrap(),
            build_plan(&options).unwrap()
        );
    }
}

// Expand the original Cargo selectors into (module, task, command) coverage units.
// This is independent of the production narrowing loop, including argument order.
fn coverage(tasks: &[Task]) -> BTreeSet<(Module, TaskId, Vec<&'static str>)> {
    let mut units = BTreeSet::new();
    for task in tasks {
        let Task::Cargo { id, args, .. } = task else {
            continue;
        };
        let boundary = args
            .iter()
            .position(|arg| *arg == "--")
            .unwrap_or(args.len());
        let cargo_args = &args[..boundary];
        let selected: Vec<_> = Module::ALL
            .into_iter()
            .filter(|module| {
                (cargo_args.contains(&"--workspace") && module.package().is_some())
                    || cargo_args.windows(2).any(|pair| {
                        (pair[0] == "-p" && module.package() == Some(pair[1]))
                            || (pair[0] == "--manifest-path" && module.manifest() == Some(pair[1]))
                    })
            })
            .collect();
        assert!(!selected.is_empty(), "{task:?}");
        let command: Vec<_> = args
            .iter()
            .enumerate()
            .filter(|(index, arg)| {
                if *index >= boundary {
                    return true;
                }
                !matches!(**arg, "--workspace" | "-p" | "--manifest-path")
                    && !(*index > 0 && matches!(args[index - 1], "-p" | "--manifest-path"))
            })
            .map(|(_, arg)| *arg)
            .collect();
        for module in selected {
            assert!(
                units.insert((module, *id, command.clone())),
                "duplicate Cargo coverage"
            );
        }
    }
    units
}

/// The owner verification is narrowed like a Cargo task: kept whole when every workspace
/// package is selected, cut to the selected owning packages otherwise, and dropped (with its
/// discovery build) when no selected package owns an obligation.
#[test]
fn owner_verification_projects_onto_the_selected_owning_packages() {
    let full = Task::UnitTestOwners { packages: None };
    assert_eq!(
        project(full.clone(), &Module::ALL).unwrap(),
        Some(full.clone())
    );
    let owning = crate::qualification::unit_test_owners()
        .into_iter()
        .map(|owner| owner.package)
        .collect::<BTreeSet<_>>();
    assert!(owning.contains("stickymd-desktop"), "{owning:?}");
    assert_eq!(
        project(full.clone(), &[Module::Desktop, Module::Core]).unwrap(),
        Some(Task::UnitTestOwners {
            packages: Some(vec!["stickymd-desktop"])
        })
    );
    for module in Module::ALL {
        let projected = project(full.clone(), &[module]).unwrap();
        let owns = module
            .package()
            .is_some_and(|package| owning.contains(package));
        assert_eq!(projected.is_some(), owns, "{module:?}");
    }
}

#[test]
fn individual_modules_form_a_disjoint_complete_cover_of_headless_commands() {
    for mode in [Mode::Tests, Mode::Performance, Mode::All] {
        let full = coverage(&plan(&request(&Module::ALL, mode)).unwrap());
        let mut union = BTreeSet::new();
        for module in Module::ALL {
            let tasks = plan(&request(&[module], mode)).unwrap();
            assert_eq!(
                tasks
                    .iter()
                    .filter(|task| matches!(task, Task::Governance))
                    .count(),
                1
            );
            for unit in coverage(&tasks) {
                assert_eq!(unit.0, module);
                assert!(union.insert(unit), "task ran in two modules");
            }
        }
        assert_eq!(union, full);
    }
}

#[test]
fn rendering_selection_preserves_performance_filters_and_serial_measurement() {
    // Exercise narrowing independently of maintenance edits to any real benchmark.
    let serialized = Task::Cargo {
        id: TaskId::Phase5Performance,
        label: "serialized performance regression",
        args: vec![
            "test",
            "--workspace",
            "--release",
            "--locked",
            "regression_filter",
            "--",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ],
    };
    let Some(Task::Cargo { args: narrowed, .. }) = project(serialized, &[Module::Render]).unwrap()
    else {
        panic!("selected performance task expected");
    };
    assert_eq!(
        narrowed,
        [
            "test",
            "--release",
            "--locked",
            "regression_filter",
            "-p",
            "stickymd-render",
            "--",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ]
    );
    let tasks = plan(&request(&[Module::Render], Mode::Performance)).unwrap();
    let args = |id| {
        tasks
            .iter()
            .find_map(|task| match task {
                Task::Cargo {
                    id: actual, args, ..
                } if *actual == id => Some(args.as_slice()),
                _ => None,
            })
            .unwrap()
    };
    assert!(args(TaskId::SourceScrollbarPerformance).contains(&"scrollbar_release_baseline"));
    for id in [
        TaskId::SourceScrollbarPerformance,
        TaskId::Phase5Performance,
        TaskId::Phase11BPerformance,
        TaskId::Phase14Performance,
    ] {
        assert!(
            args(id).contains(&"--lib"),
            "{id:?} must not link unused integration targets"
        );
        assert!(
            args(id).contains(&"--test-threads=1"),
            "{id:?} measurements must be serial"
        );
    }
    assert_eq!(
        args(TaskId::Phase6Performance),
        [
            "test",
            "--release",
            "--locked",
            "phase6_",
            "-p",
            "stickymd-render",
            "--",
            "--ignored",
            "--nocapture",
            "--test-threads=1"
        ]
    );
    assert!(
        !tasks
            .iter()
            .any(|task| task.id() == TaskId::Phase2Performance)
    );
}

#[test]
fn requesting_several_modules_deduplicates_shared_commands() {
    let tasks = plan(&request(&[Module::Core, Module::Render], Mode::Tests)).unwrap();
    // Whether an owner task is planned depends on the mapping; when it is, it is planned once.
    let (owners, tasks): (Vec<_>, Vec<_>) = tasks
        .into_iter()
        .partition(|task| matches!(task, Task::UnitTestOwners { .. }));
    assert!(owners.len() <= 1, "{owners:?}");
    assert_eq!(tasks.len(), 2);
    let Task::Cargo { args, .. } = &tasks[1] else {
        panic!("Cargo tests expected");
    };
    assert_eq!(
        args,
        &[
            "test",
            "--locked",
            "-p",
            "stickymd-core",
            "-p",
            "stickymd-render"
        ]
    );
}

#[test]
fn product_performance_does_not_link_empty_smoke_release_targets() {
    let smoke = plan(&request(&[Module::Smoke], Mode::Performance)).unwrap();
    assert_eq!(smoke, [Task::Governance]);
    let full = plan(&request(&Module::ALL, Mode::Performance)).unwrap();
    for id in [TaskId::Phase6Performance, TaskId::Phase7Performance] {
        let task = full.iter().find(|task| task.id() == id).unwrap();
        let Task::Cargo { args, .. } = task else {
            panic!("Cargo performance task expected");
        };
        assert_eq!(
            owners(args).unwrap(),
            [
                Module::Core,
                Module::Render,
                Module::App,
                Module::Desktop,
                Module::Windows
            ]
        );
        // Integration targets remain eligible, as do unit tests. Only the empty
        // tooling package is removed; no feature/profile override is introduced.
        assert!(!args.iter().any(|arg| matches!(
            *arg,
            "--lib" | "--bins" | "--features" | "--no-default-features"
        )));
        assert!(args.contains(&"--locked"));
        assert!(args.contains(&"--release"));
        assert!(args.contains(&"--test-threads=1"));
    }
}

#[test]
fn phase14_search_measurement_reaches_local_ci_and_app_module_plans() {
    let filter = "phase14_one_mib_unicode_case_insensitive_search_p95_is_bounded";
    let local = Options::parse(["phase", "14", "--performance"].map(str::to_owned)).unwrap();
    let ci = Options::parse(["all", "--ci", "--ci-shard=performance"].map(str::to_owned)).unwrap();
    for tasks in [
        build_plan(&local).unwrap(),
        build_plan(&ci).unwrap(),
        plan(&request(&[Module::App], Mode::Performance)).unwrap(),
    ] {
        let selected: Vec<_> = tasks
            .iter()
            .filter_map(|task| match task {
                Task::Cargo { args, .. } if args.contains(&filter) => Some(args),
                _ => None,
            })
            .collect();
        assert_eq!(
            selected.len(),
            1,
            "the search benchmark must run exactly once"
        );
        let args = selected[0];
        assert_eq!(owners(args).unwrap(), [Module::App]);
        for required in ["--release", "--locked", "--ignored", "--test-threads=1"] {
            assert!(args.contains(&required), "missing {required}");
        }
    }
    for (modules, mode) in [
        (&[Module::Render][..], Mode::Performance),
        (&Module::ALL[..], Mode::Tests),
    ] {
        assert!(
            plan(&request(modules, mode)).unwrap().iter().all(|task| {
                !matches!(task, Task::Cargo { args, .. } if args.contains(&filter))
            })
        );
    }
}

#[test]
fn unknown_or_mixed_package_selectors_are_rejected_instead_of_omitted() {
    for args in [
        vec!["test"],
        vec!["test", "-p", "unknown-crate"],
        vec!["test", "--manifest-path", "new/experiment/Cargo.toml"],
        vec!["test", "--workspace", "--exclude", "stickymd-smoke"],
        vec!["test", "--workspace", "-p", "stickymd-render"],
        vec!["test", "-p"],
        vec!["test", "--workspace", "-pnew-crate"],
    ] {
        let task = Task::Cargo {
            id: TaskId::WorkspaceTests,
            label: "test",
            args,
        };
        assert!(project(task, &[Module::Render]).is_err());
    }
    assert!(project(Task::NativeRuntimeDependencies, &Module::ALL).is_err());
}

#[test]
fn plans_are_explicitly_unexecuted_and_cannot_be_candidate_receipts() {
    let selected = request(&[Module::Render], Mode::Tests);
    let json = plan_json(&selected, &plan(&selected).unwrap());
    assert!(json.contains("\"kind\":\"selected-headless-plan\""));
    assert!(json.contains("\"status\":\"NOT_RUN\""));
    assert!(json.contains("\"modules\":[\"render\"]"));
    assert!(!json.contains("PASSED"));
    assert!(!json.contains("artifact_sha256"));
    let command =
        CommandLine::parse(["modules", "run", "render", "--plan"].map(str::to_owned)).unwrap();
    assert_eq!(command, CommandLine::Modules(Command::Run(selected)));
}

/// Asking for the macOS host off macOS is NOT_TESTED, never a run of its stub; asking for
/// anything else, or asking on macOS, is not refused.
#[test]
fn the_macos_host_is_refused_off_macos_and_only_there() {
    for (modules, macos, refused) in [
        (vec![Module::Mac], false, true),
        (vec![Module::Posix], false, true),
        (vec![Module::Posix], true, false),
        (vec![Module::Core, Module::Mac], false, true),
        (Module::ALL.to_vec(), false, true),
        (vec![Module::Mac], true, false),
        (vec![Module::Core, Module::Render], false, false),
        (vec![Module::Windows], false, false),
    ] {
        let refusal = host_refusal(&modules, macos);
        assert_eq!(refusal.is_some(), refused, "{modules:?} macos={macos}");
        if let Some(message) = refusal {
            assert!(message.starts_with("NOT_TESTED: "), "{message}");
        }
    }
}

/// `modules run mac` narrows the workspace tests to the macOS host's package alone, and the
/// reverse dependencies of a shared crate carry it along.
#[test]
fn the_macos_host_is_selected_by_package_and_narrows_like_any_module() {
    let mac = plan(&request(&[Module::Mac], Mode::Tests)).unwrap();
    let tests = mac
        .iter()
        .find_map(|task| match task {
            Task::Cargo { id, args, .. } if *id == TaskId::WorkspaceTests => Some(args.clone()),
            _ => None,
        })
        .expect("workspace tests are narrowed, not dropped");
    assert_eq!(tests, ["test", "--locked", "-p", "stickymd-mac"]);
    assert!(
        plan(&request(&[Module::Core], Mode::Tests))
            .unwrap()
            .iter()
            .all(|task| match task {
                Task::Cargo { args, .. } => !args.contains(&"stickymd-mac"),
                _ => true,
            })
    );
}

#[test]
fn the_posix_module_narrows_tests_to_its_package() {
    let tasks = plan(&request(&[Module::Posix], Mode::Tests)).unwrap();
    let tests = tasks
        .iter()
        .find_map(|task| match task {
            Task::Cargo {
                id: TaskId::WorkspaceTests,
                args,
                ..
            } => Some(args),
            _ => None,
        })
        .unwrap();
    assert_eq!(tests, &["test", "--locked", "-p", "stickymd-posix"]);
}

#[test]
fn workspace_membership_drift_fails_closed() {
    let listing = "stickymd-core v0.1.0 (path with spaces)\n\nstickymd-render v0.1.0\n\nstickymd-app v0.1.0\n\nstickymd-desktop v0.1.0\n\nstickymd-win v0.1.0\n\nstickymd-mac v0.1.0\n\nstickymd-posix v0.1.0\n\nstickymd-package v0.1.0\n\nstickymd-smoke v0.1.0\n";
    assert!(verify_workspace_listing(listing).is_ok());
    assert!(verify_workspace_listing("").is_err());
    assert!(verify_workspace_listing(&listing.replace("stickymd-core", "renamed-core")).is_err());
    assert!(verify_workspace_listing(&format!("{listing}new-crate v0.1.0\n")).is_err());
}

/// The Cargo part of a Release test command: its selector, and everything else in order.
fn split_release_test(args: &[&'static str]) -> Option<(Vec<&'static str>, Vec<&'static str>)> {
    if args.first() != Some(&"test") || !args.contains(&"--release") {
        return None;
    }
    let (mut selector, mut rest) = (Vec::new(), Vec::new());
    let mut iter = args.iter().copied();
    while let Some(arg) = iter.next() {
        match arg {
            "-p" => selector.extend([arg, iter.next().unwrap()]),
            "--lib" | "--bins" => selector.push(arg),
            _ => rest.push(arg),
        }
    }
    Some((selector, rest))
}

#[test]
fn release_recipes_run_from_one_build_and_change_nothing_else() {
    let mut plans = Vec::new();
    for arguments in [
        &["all", "--ci"][..],
        &["all", "--ci", "--ci-shard=performance"],
        &["all", "--performance"],
        &["phase", "14", "--performance"],
        &["phase", "05", "--performance"],
    ] {
        let options = Options::parse(arguments.iter().map(|a| (*a).to_owned())).unwrap();
        plans.push(build_plan(&options).unwrap());
    }
    for modules in [&[Module::Render][..], &[Module::App, Module::Windows]] {
        plans.push(plan(&request(modules, Mode::Performance)).unwrap());
    }
    for original in plans {
        let shared = share_test_build(original.clone());
        assert_eq!(shared.len(), original.len());
        let mut selectors = BTreeSet::new();
        for (before, after) in original.iter().zip(&shared) {
            let (Task::Cargo { args: old, .. }, Task::Cargo { args: new, .. }) = (before, after)
            else {
                assert_eq!(before, after);
                continue;
            };
            assert_eq!(before.id(), after.id());
            assert_eq!(task_label(before), task_label(after));
            let Some((old_selector, old_rest)) = split_release_test(old) else {
                assert_eq!(before, after, "only Release test recipes may change");
                continue;
            };
            let (selector, rest) = split_release_test(new).unwrap();
            assert_eq!(rest, old_rest, "filter and harness arguments must survive");
            for package in old_selector.iter().filter(|arg| !arg.starts_with('-')) {
                assert!(selector.contains(package), "{package} was dropped");
            }
            selectors.insert(selector);
        }
        assert_eq!(
            selectors.len(),
            1,
            "every recipe must select the same build"
        );
    }
}

#[test]
fn a_shared_build_names_only_target_kinds_its_packages_have() {
    let selector = |modules: &[Module]| {
        share_test_build(plan(&request(modules, Mode::Performance)).unwrap())
            .iter()
            .find_map(|task| match task {
                Task::Cargo { args, .. } => split_release_test(args),
                _ => None,
            })
            .unwrap()
            .0
    };
    // The Windows host is a binary: Cargo refuses `--lib` for it alone.
    assert_eq!(
        selector(&[Module::Windows]),
        ["-p", "stickymd-win", "--bins"]
    );
    assert_eq!(
        selector(&[Module::Render]),
        ["-p", "stickymd-render", "--lib"]
    );
    assert_eq!(
        selector(&[Module::Render, Module::Windows]),
        [
            "-p",
            "stickymd-render",
            "-p",
            "stickymd-win",
            "--lib",
            "--bins"
        ]
    );
}
