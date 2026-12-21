//! Name-filtered `cargo test` tasks against the sources, on every platform. It reads the source of
//! every product package, so it also sees tests another platform compiles. It scans literal
//! declarations without expanding macros or evaluating cfg; Windows verifies the real test lists.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-15-shared-core-migration

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use super::filtered_tasks::{FilteredTask, all};
use crate::governance::rust_source;
use crate::headless::Module;

fn declared_module(line: &str) -> Option<&str> {
    let line = line.strip_prefix("pub ").unwrap_or(line);
    line.strip_prefix("mod ")?
        .split(|character: char| !character.is_alphanumeric() && character != '_')
        .next()
}

/// Treat a conditional attribute as possible in Release. Only arguments after the predicate
/// are attributes, and only commas outside nested delimiters separate them.
fn has_attribute(tokens: &[&str], expected: &str) -> bool {
    let tokens = tokens.strip_prefix(&["r", "#"]).unwrap_or(tokens);
    if let ["cfg_attr", "(", arguments @ .., ")"] = tokens {
        let mut depth = 0;
        return arguments
            .split(|token| match *token {
                "(" | "[" | "{" => {
                    depth += 1;
                    false
                }
                ")" | "]" | "}" => {
                    depth -= 1;
                    false
                }
                "," => depth == 0,
                _ => false,
            })
            .skip(1)
            .any(|attribute| has_attribute(attribute, expected));
    }
    tokens.first() == Some(&expected)
}

fn opening_delimiter(tokens: &[&str], open: &str, close: &str) -> Option<usize> {
    let mut depth = 0;
    tokens.iter().rposition(|token| {
        if *token == close {
            depth += 1;
        } else if *token == open {
            if depth == 0 {
                return true;
            }
            depth -= 1;
        }
        false
    })
}

/// Whether a literal function declaration is a test and whether it may be ignored.
fn test_mode(mut before: &[&str]) -> Option<bool> {
    if let [prefix @ .., "extern", abi] = before
        && abi.contains('"')
    {
        before = prefix;
    }
    while let [prefix @ .., "const" | "async" | "unsafe" | "extern"] = before {
        before = prefix;
    }
    if let Some(prefix) = before.strip_suffix(&["pub"]) {
        before = prefix;
    } else if let Some(inner) = before.strip_suffix(&[")"])
        && let Some(open) = opening_delimiter(inner, "(", ")")
        && let Some(prefix) = inner[..open].strip_suffix(&["pub"])
    {
        before = prefix;
    }
    let mut test = false;
    let mut ignored = false;
    while let Some(inner) = before.strip_suffix(&["]"])
        && let Some(open) = opening_delimiter(inner, "[", "]")
        && let Some(prefix) = inner[..open].strip_suffix(&["#"])
    {
        let attribute = &inner[open + 1..];
        test |= has_attribute(attribute, "test");
        ignored |= has_attribute(attribute, "ignore");
        before = prefix;
    }
    test.then_some(ignored)
}

/// Whether the module declared at `lines[index]` of `file` holds a test: in its own body, or in
/// the file an out-of-line `mod name;` loads. A non-empty inline body is searched to the end of
/// the file, which is one of this check's approximations.
fn module_holds_test(file: &Path, lines: &[&str], index: usize, name: &str) -> bool {
    if lines[index].ends_with("{}") {
        return false;
    }
    if !lines[index].ends_with(';') {
        return lines[index..].contains(&"#[test]");
    }
    let Some(directory) = file.parent() else {
        return false;
    };
    let stem = file.file_stem().unwrap_or_default();
    [
        directory.join(format!("{name}.rs")),
        directory.join(name).join("mod.rs"),
        directory.join(stem).join(format!("{name}.rs")),
    ]
    .iter()
    .any(|path| fs::read_to_string(path).is_ok_and(|text| text.contains("#[test]")))
}

/// Whether `text`, the source of `file`, declares a test a task would run: a `#[test]` function of
/// the task's mode with `filter` in its name, or a module with it in its name that holds a test.
fn declares_test(file: &Path, text: &str, filter: &str, ignored: bool) -> bool {
    if !text.contains(filter) {
        return false;
    }
    let tokens = rust_source::tokens(text).unwrap_or_else(|error| {
        panic!(
            "cannot inspect test attributes in {}: {error}",
            file.display()
        )
    });
    if tokens.iter().enumerate().any(|(index, token)| {
        if *token != "fn" {
            return false;
        }
        let name = &tokens[index + 1..];
        let name = name.strip_prefix(&["r", "#"]).unwrap_or(name);
        name.first().is_some_and(|name| name.contains(filter))
            && test_mode(&tokens[..index]) == Some(ignored)
    }) {
        return true;
    }
    let lines = text.lines().map(str::trim).collect::<Vec<_>>();
    lines.iter().enumerate().any(|(index, line)| {
        declared_module(line).is_some_and(|name| {
            name.contains(filter) && module_holds_test(file, &lines, index, name)
        })
    })
}

/// Whether a source under `directory` of the package at `root` declares a test `task` would run.
/// A `--lib` task never runs the package's integration tests.
fn declared_in(root: &Path, directory: &Path, task: &FilteredTask) -> bool {
    let Ok(entries) = fs::read_dir(directory) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        if path.is_dir() {
            !(task.lib_only && path == root.join("tests")) && declared_in(root, &path, task)
        } else {
            path.extension().is_some_and(|extension| extension == "rs")
                && fs::read_to_string(&path)
                    .is_ok_and(|text| declares_test(&path, &text, task.filter, task.ignored))
        }
    })
}

#[test]
fn every_name_filter_selects_all_of_its_tests() {
    let repository =
        crate::governance::find_repository_root(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
    let products = Module::ALL
        .into_iter()
        .filter(|module| *module != Module::Smoke)
        .filter_map(|module| module.package().map(|package| (package, module.root())))
        .collect::<Vec<_>>();
    let tasks = all().unwrap();
    let mut errors = Vec::new();
    for task in &tasks {
        let holders = products
            .iter()
            .filter(|(_, root)| {
                let root = repository.join(root);
                declared_in(&root, &root, task)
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
            if declared_in(&root, &root.join("tests"), task) {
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
    declares_test(Path::new("no-such-directory/lib.rs"), text, filter, false)
}

fn declares_ignored(text: &str, filter: &str) -> bool {
    declares_test(Path::new("no-such-directory/lib.rs"), text, filter, true)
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
