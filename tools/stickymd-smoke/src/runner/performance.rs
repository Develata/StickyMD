//! Cargo recipes for serial headless Release measurements.
//! plan_ref: docs/plan/11_testing_and_release.md#phase-verification-harness

use std::collections::BTreeSet;

use super::{Task, TaskId, cargo, push_unique};
use crate::headless::Module;

// Each recipe names the packages that own its tests. `share_test_build` widens them to one
// selection when a run holds several recipes.
const WINDOWS: &[&str] = &["-p", "stickymd-win"];
// The shell's tests live in the Shared Desktop; selecting the host beside it keeps its graph.
const DESKTOP_WINDOWS: &[&str] = &["-p", "stickymd-desktop", "-p", "stickymd-win"];
const APP: &[&str] = &["-p", "stickymd-app"];
const APP_DESKTOP_WINDOWS: &[&str] = &[
    "-p",
    "stickymd-app",
    "-p",
    "stickymd-desktop",
    "-p",
    "stickymd-win",
];
const RENDER_LIBRARY: &[&str] = &["-p", "stickymd-render", "--lib"];
const RENDER_APP: &[&str] = &["-p", "stickymd-render", "-p", "stickymd-app"];
const RENDER_APP_DESKTOP_WINDOWS: &[&str] = &[
    "-p",
    "stickymd-render",
    "-p",
    "stickymd-app",
    "-p",
    "stickymd-desktop",
    "-p",
    "stickymd-win",
];
// The smoke CLI has no Phase 6/7 performance cases, so it is not selected.
const PRODUCT: &[&str] = &[
    "-p",
    "stickymd-core",
    "-p",
    "stickymd-render",
    "-p",
    "stickymd-app",
    "-p",
    "stickymd-desktop",
    "-p",
    "stickymd-win",
];

fn release_test(
    id: TaskId,
    label: &'static str,
    selector: &[&'static str],
    filter: &'static str,
) -> Task {
    let mut args = vec!["test"];
    args.extend_from_slice(selector);
    args.extend([
        "--release",
        "--locked",
        filter,
        "--",
        "--ignored",
        "--nocapture",
        "--test-threads=1",
    ]);
    Task::Cargo { id, label, args }
}

/// The packages a Release test recipe selects, or `None` for any other task.
fn release_test_packages(task: &Task) -> Option<BTreeSet<&'static str>> {
    let Task::Cargo { args, .. } = task else {
        return None;
    };
    if args.first() != Some(&"test") || !args.contains(&"--release") {
        return None;
    }
    Some(
        args.windows(2)
            .take_while(|pair| pair[0] != "--")
            .filter(|pair| pair[0] == "-p")
            .map(|pair| pair[1])
            .collect(),
    )
}

/// The tasks as they run: every Release test recipe selects the packages of all of them.
///
/// Cargo merges features over the selected packages, so recipes with different `-p` sets compile
/// the same crates again, each time with fat LTO. One set needs one build. The name filters still
/// pick the tests, and `runner/test_filters` proves that the added packages hold no match.
///
/// Only unit-test targets are built: an integration target would be linked for nothing, since
/// none holds a Release measurement (also checked there).
///
/// The recipes themselves keep the packages that own their tests, because module selection and
/// its reports are derived from them.
pub(super) fn share_test_build(mut tasks: Vec<Task>) -> Vec<Task> {
    let selected: BTreeSet<_> = tasks
        .iter()
        .filter_map(release_test_packages)
        .flatten()
        .collect();
    let mut selector = Vec::new();
    for package in Module::ALL.into_iter().filter_map(Module::package) {
        if selected.contains(package) {
            selector.extend(["-p", package]);
        }
    }
    // Cargo refuses `--lib` when no selected package has a library; the Windows host has none.
    if selected.iter().any(|package| *package != WINDOWS[1]) {
        selector.push("--lib");
    }
    if selected.contains(WINDOWS[1]) {
        selector.push("--bins");
    }
    for task in &mut tasks {
        if release_test_packages(task).is_none() {
            continue;
        }
        let Task::Cargo { args, .. } = task else {
            continue;
        };
        let mut shared = vec!["test"];
        shared.extend_from_slice(&selector);
        let mut own = args.iter().copied().skip(1);
        while let Some(arg) = own.next() {
            match arg {
                "-p" => {
                    own.next();
                }
                "--lib" => {}
                "--" => {
                    shared.push(arg);
                    shared.extend(own.by_ref());
                }
                _ => shared.push(arg),
            }
        }
        *args = shared;
    }
    tasks
}

pub(super) fn phase1_markdown_performance() -> Task {
    cargo(
        TaskId::Phase1MarkdownMathPerformance,
        "Phase 1 Markdown/Math Release measurement",
        &[
            "run",
            "--release",
            "--manifest-path",
            "experiments/phase-01/markdown-math/Cargo.toml",
            "--locked",
        ],
    )
}

pub(super) fn phase1_persistence_performance() -> Task {
    cargo(
        TaskId::Phase1PersistencePerformance,
        "Phase 1 persistence Release smoke",
        &[
            "run",
            "--release",
            "--manifest-path",
            "experiments/phase-01/persistence/Cargo.toml",
            "--locked",
        ],
    )
}

pub(super) fn phase2_performance() -> Task {
    cargo(
        TaskId::Phase2Performance,
        "Phase 2 core Release baseline",
        &[
            "bench",
            "-p",
            "stickymd-core",
            "--bench",
            "release_baseline",
            "--locked",
        ],
    )
}

pub(super) fn phase3_performance() -> Task {
    release_test(
        TaskId::Phase3Performance,
        "Phase 3 source-pipeline Release baseline",
        DESKTOP_WINDOWS,
        "phase3_source_pipeline_release_baseline",
    )
}

pub(super) fn phase4_performance() -> Task {
    release_test(
        TaskId::Phase4Performance,
        "Phase 4 persistence Release baseline",
        WINDOWS,
        "phase4_persistence_release_baseline",
    )
}

pub(super) fn phase5_performance() -> Task {
    release_test(
        TaskId::Phase5Performance,
        "Phase 5 native-preview Release baseline",
        RENDER_LIBRARY,
        "phase5_preview_release_baseline",
    )
}

pub(super) fn phase6_performance() -> Task {
    release_test(
        TaskId::Phase6Performance,
        "Phase 6 native-math Release baseline",
        PRODUCT,
        "phase6_",
    )
}

pub(super) fn phase7_performance() -> Task {
    release_test(
        TaskId::Phase7Performance,
        "Phase 7 image/export Release baseline",
        PRODUCT,
        "phase7_",
    )
}

pub(super) fn phase8_performance() -> Task {
    release_test(
        TaskId::Phase8Performance,
        "Phase 8 native-window Release baseline",
        APP_DESKTOP_WINDOWS,
        "phase8_",
    )
}

pub(super) fn phase10_performance() -> Task {
    release_test(
        TaskId::Phase10Performance,
        "Phase 10 zoom/window Release baseline",
        RENDER_APP_DESKTOP_WINDOWS,
        "phase10_",
    )
}

pub(super) fn phase11b_performance() -> Task {
    release_test(
        TaskId::Phase11BPerformance,
        "Phase 11-B semantic-conversion Release baseline",
        RENDER_LIBRARY,
        "phase11b_performance_",
    )
}

pub(super) fn phase14_performance() -> Task {
    release_test(
        TaskId::Phase14Performance,
        "Phase 14 viewport selection Release baseline",
        RENDER_LIBRARY,
        "phase14_preview_selection_geometry_release_baseline",
    )
}

pub(super) fn phase14_search_performance() -> Task {
    release_test(
        TaskId::Phase14SearchPerformance,
        "Phase 14 source-search Release baseline",
        APP,
        "phase14_one_mib_unicode_case_insensitive_search_p95_is_bounded",
    )
}

pub(super) fn phase19_performance() -> Task {
    release_test(
        TaskId::Phase19Performance,
        "Phase 19 list and word operations against related work",
        RENDER_APP,
        "phase19_",
    )
}

pub(super) fn push_source_performance(tasks: &mut Vec<Task>) {
    push_unique(tasks, phase3_performance());
    push_unique(
        tasks,
        release_test(
            TaskId::SourceScrollbarPerformance,
            "Phase 3 source scrollbar Release baseline",
            RENDER_LIBRARY,
            "scrollbar_release_baseline",
        ),
    );
}
