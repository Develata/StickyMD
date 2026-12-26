//! Name-filtered `cargo test` tasks against the sources, on every platform: the scan of
//! `governance/name_filters`, which also refuses a filter that selects nothing.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-15-shared-core-migration

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use super::filtered_tasks::{FilteredTask, all};
use crate::governance::name_filters::{declared_in, declares_test, products};
use crate::headless::Module;

#[test]
fn every_name_filter_selects_all_of_its_tests() {
    let repository =
        crate::governance::find_repository_root(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let products = products().collect::<Vec<_>>();
    let tasks = all().unwrap();
    let mut errors = Vec::new();
    for task in &tasks {
        let holders = products
            .iter()
            .filter(|(_, root)| {
                let root = repository.join(root);
                declared_in(&root, &root, task, task.lib_only).unwrap()
            })
            .map(|(package, _)| *package)
            .collect::<BTreeSet<_>>();
        let (label, filter, selected) = (task.label, task.filter, &task.packages);
        if holders.is_disjoint(selected) {
            errors.push(format!(
                "{label}: `{filter}` selects no test in {selected:?}"
            ));
        }
        let missed = holders.intersection(&task.unselected).collect::<Vec<_>>();
        if !missed.is_empty() {
            errors.push(format!(
                "{label}: `{filter}` selects {selected:?} but {missed:?} also hold matching tests"
            ));
        }
    }
    assert!(!tasks.is_empty(), "no filtered test task was found");
    assert!(errors.is_empty(), "{errors:#?}");
}

/// `share_test_build` compiles unit-test targets only, so a measurement placed in an integration
/// test would never run while its task stays green.
#[test]
fn no_release_measurement_is_an_integration_test() {
    let repository =
        crate::governance::find_repository_root(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let measurements = all()
        .unwrap()
        .into_iter()
        .filter(|task| task.ignored)
        .collect::<Vec<_>>();
    assert!(measurements.iter().any(|task| task.filter == "phase6_"));
    let errors = integration_measurement_errors(&repository, &measurements);
    assert!(errors.is_empty(), "{errors:#?}");
}

fn integration_measurement_errors(repository: &Path, measurements: &[FilteredTask]) -> Vec<String> {
    let mut errors = Vec::new();
    for package in Module::ALL.into_iter().filter(|m| m.package().is_some()) {
        let root = repository.join(package.root());
        for task in measurements {
            if declared_in(&root, &root.join("tests"), task, false).unwrap() {
                errors.push(format!(
                    "{}: `{}` also matches an ignored test in {}tests",
                    task.label,
                    task.filter,
                    package.root()
                ));
            }
        }
    }
    errors
}

fn declares(text: &str, filter: &str) -> bool {
    declares_test(Path::new("no-such-directory/lib.rs"), text, filter, false).unwrap()
}

fn declares_ignored(text: &str, filter: &str) -> bool {
    declares_test(Path::new("no-such-directory/lib.rs"), text, filter, true).unwrap()
}

const MULTILINE_IGNORE: &str = r#"
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "Release-only measurement requiring exclusive access to the performance fixtures"
)]
fn phase6_new() {}
"#;

#[test]
fn only_the_attribute_name_counts_as_conditional_ignore() {
    assert!(declares_ignored(MULTILINE_IGNORE, "phase6_"));
    let expected_panic = r#"
#[test]
#[cfg_attr(windows, should_panic(expected = "ignore"))]
fn phase6_expected_panic() {
    panic!("ignore");
}
"#;
    assert!(declares(expected_panic, "phase6_"));
    assert!(!declares_ignored(expected_panic, "phase6_"));

    let predicate_and_comments = r##"
#[test]
#[cfg_attr(
    any(ignore, feature = "ignore"),
    /* ignore, ] */ should_panic(expected = r#"ignore, )]"#), // ignore
)]
fn phase6_expected_panic() {}
"##;
    assert!(declares(predicate_and_comments, "phase6_"));
    assert!(!declares_ignored(predicate_and_comments, "phase6_"));

    let nested = "#[test]\n#[cfg_attr(windows, cfg_attr(ignore, ignore), should_panic)]\npub(crate) const fn phase6_nested() {}";
    assert!(declares_ignored(nested, "phase6_"));

    let non_ascii = "#[test]\n#[ignore]\nfn 测量_phase6_x() {}";
    assert!(declares_ignored(non_ascii, "phase6_"));
}

#[test]
fn integration_guard_rejects_a_multiline_conditional_ignore() {
    let fixture = stickymd_package::temporary::TemporaryDirectory::new("test-filters").unwrap();
    let tests = fixture.path().join(Module::Render.root()).join("tests");
    fs::create_dir_all(&tests).unwrap();
    fs::write(tests.join("measurement.rs"), MULTILINE_IGNORE).unwrap();
    let measurements = all()
        .unwrap()
        .into_iter()
        .filter(|task| task.ignored)
        .collect::<Vec<_>>();
    assert_eq!(
        integration_measurement_errors(fixture.path(), &measurements),
        [
            "Phase 6 native-math Release baseline: `phase6_` also matches an ignored test in crates/stickymd-render/tests"
        ]
    );
}

#[test]
fn only_a_test_function_or_a_module_holding_one_counts() {
    assert!(declares("#[test]\nfn phase8_one() {}", "phase8_"));
    // Ignored only in Release: a measurement as far as the Release recipes go.
    let release_only = "#[test]\n#[cfg_attr(not(debug_assertions), ignore)]\nfn phase8_one() {}";
    assert!(declares_ignored(release_only, "phase8_"));
    let unrelated = "#[test]\n#[cfg_attr(windows, should_panic)]\nfn phase8_one() {}";
    assert!(!declares_ignored(unrelated, "phase8_"));
    let ignored = "#[test]\n#[ignore = \"Release\"]\n/// Why.\nfn phase8_one() {}";
    assert!(declares_ignored(ignored, "phase8_"));
    assert!(!declares(ignored, "phase8_"));
    assert!(!declares_ignored("#[test]\nfn phase8_one() {}", "phase8_"));
    assert!(declares(
        "pub mod phase8_tests {\n    #[test]\n    fn one() {}\n}",
        "phase8_"
    ));
    assert!(!declares("fn phase8_helper() {}", "phase8_"));
    assert!(!declares(
        "#[test]\nfn other() {}\nfn phase8_helper() {}",
        "phase8_"
    ));
    assert!(!declares("mod phase8_tests {}", "phase8_"));
    assert!(!declares("mod phase8_tests;", "phase8_"));
    assert!(!declares("// fn phase8_one()", "phase8_"));
    assert!(!declares(
        "#[test]\nfn other() { phase8_one(); }",
        "phase8_"
    ));
}
