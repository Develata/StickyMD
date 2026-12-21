//! Opt-in G5 checks reuse the existing isolated, hash-bound local preflight runner.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-verification-harness

use std::path::{Path, PathBuf};

use super::super::{exact_checks, exact_desktop::CaseEvidence, g4};
use super::cases::{Screenshots, compact, presentation, rendering, shell};

fn screenshot_root(program: &Path) -> PathBuf {
    program.join("g5-artifacts")
}

fn run(index: usize, operation: fn(&Screenshots<'_>, &Path) -> Result<CaseEvidence, String>) {
    g4::preflight::run(&exact_checks::G5[index], |repository, program| {
        let root = screenshot_root(program);
        operation(
            &Screenshots {
                repository,
                root: &root,
            },
            program,
        )
    });
}

#[test]
#[ignore = "exclusive Windows desktop; explicitly supplied EXE; no formal candidate receipt"]
fn acceptance_automation_shell_local_preflight() {
    run(0, shell::run);
}

#[test]
#[ignore = "exclusive Windows desktop; explicitly supplied EXE; no formal candidate receipt"]
fn acceptance_automation_compact_local_preflight() {
    run(1, compact::run);
}

#[test]
#[ignore = "exclusive Windows desktop; explicitly supplied EXE; no formal candidate receipt"]
fn acceptance_automation_presentation_local_preflight() {
    run(2, presentation::run);
}

#[test]
#[ignore = "exclusive Windows desktop; explicitly supplied EXE; no formal candidate receipt"]
fn acceptance_automation_rendering_local_preflight() {
    run(3, rendering::run);
}

#[test]
fn screenshots_stay_in_the_fixture_and_exact_paths_stay_relative() {
    let fixture = stickymd_package::temporary::TemporaryDirectory::new("g5-paths").unwrap();
    let repository = fixture.path().join("checkout");
    let formal = repository.join("dist/evidence");
    std::fs::create_dir_all(&formal).unwrap();
    let redirected = formal.join("preflight");
    assert!(g4::preflight::create_fixture(&repository, &redirected, "G5-01").is_err());
    assert!(!redirected.exists());

    let program =
        g4::preflight::create_fixture(&repository, &fixture.path().join("preflight"), "G5-01")
            .unwrap();
    let root = screenshot_root(&program);
    assert!(!super::super::path_identity::reaches(
        &repository,
        &root,
        "dist/evidence",
    ));
    let path = Screenshots {
        repository: &repository,
        root: &root,
    }
    .artifact_path(42, "G5-01", "tool-window")
    .unwrap();
    assert!(repository.join(&path).starts_with(&program));
    let exact = Screenshots::exact(&repository)
        .artifact_path(42, "G5-01", "tool-window")
        .unwrap();
    assert_eq!(
        exact,
        Path::new("dist/evidence/g5-artifacts").join(path.strip_prefix(root).unwrap())
    );
}
