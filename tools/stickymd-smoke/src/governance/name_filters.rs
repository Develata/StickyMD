//! The test names that filtered `cargo test` tasks select, read from the sources on every
//! platform. It reads the source of the product packages, so it also sees tests another platform
//! compiles. It scans literal declarations without expanding macros or evaluating cfg; Windows
//! verifies the real test lists.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-15-shared-core-migration

use std::fs;
use std::path::Path;

use super::rust_source;
use crate::headless::Module;
use crate::runner::filtered_tasks::{FilteredTask, all};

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
pub(crate) fn declares_test(
    file: &Path,
    text: &str,
    filter: &str,
    ignored: bool,
) -> Result<bool, String> {
    if !text.contains(filter) {
        return Ok(false);
    }
    let tokens = rust_source::tokens(text).map_err(|error| {
        format!(
            "cannot inspect test attributes in {}: {error}",
            file.display()
        )
    })?;
    if tokens.iter().enumerate().any(|(index, token)| {
        if *token != "fn" {
            return false;
        }
        let name = &tokens[index + 1..];
        let name = name.strip_prefix(&["r", "#"]).unwrap_or(name);
        name.first().is_some_and(|name| name.contains(filter))
            && test_mode(&tokens[..index]) == Some(ignored)
    }) {
        return Ok(true);
    }
    let lines = text.lines().map(str::trim).collect::<Vec<_>>();
    Ok(lines.iter().enumerate().any(|(index, line)| {
        declared_module(line).is_some_and(|name| {
            name.contains(filter) && module_holds_test(file, &lines, index, name)
        })
    }))
}

/// Whether a source under `directory` of the package at `root` declares a test `task` would run.
/// With `unit_only` the package's integration tests are left out, as `--lib` leaves them.
pub(crate) fn declared_in(
    root: &Path,
    directory: &Path,
    task: &FilteredTask,
    unit_only: bool,
) -> Result<bool, String> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Ok(false);
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let found = if path.is_dir() {
            !(unit_only && path == root.join("tests")) && declared_in(root, &path, task, unit_only)?
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            match fs::read_to_string(&path) {
                Ok(text) => declares_test(&path, &text, task.filter, task.ignored)?,
                Err(_) => false,
            }
        } else {
            false
        };
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The product packages, by package name, with their directory.
pub(crate) fn products() -> impl Iterator<Item = (&'static str, &'static str)> {
    Module::ALL
        .into_iter()
        .filter(|module| *module != Module::Smoke)
        .filter_map(|module| module.package().map(|package| (package, module.root())))
}

/// Every name-filtered task of the whole plans still selects a test. Module runs narrow those
/// plans, so a pull request that changes one module and renames its measurement would otherwise
/// run none and pass. A prefix that keeps at least one of its tests is not noticed.
pub(super) fn verify(root: &Path) -> Result<(), String> {
    verify_selected(root, &all()?)
}

fn verify_selected(repository: &Path, tasks: &[FilteredTask]) -> Result<(), String> {
    for task in tasks {
        let mut selected = false;
        for (_, directory) in products().filter(|(package, _)| task.packages.contains(package)) {
            let root = repository.join(directory);
            // Release measurements build unit-test targets only (`share_test_build`).
            if declared_in(&root, &root, task, task.lib_only || task.ignored)? {
                selected = true;
                break;
            }
        }
        if !selected {
            return Err(format!(
                "{}: `{}` selects no test in {:?}",
                task.label, task.filter, task.packages
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn a_prefix_that_selects_no_test_is_refused() {
        let fixture = stickymd_package::temporary::TemporaryDirectory::new("name-filters").unwrap();
        let root = fixture.path().join(Module::Core.root());
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("tests")).unwrap();
        let task = FilteredTask {
            label: "measurement",
            packages: BTreeSet::from(["stickymd-core"]),
            unselected: BTreeSet::new(),
            filter: "phase6_",
            ignored: true,
            lib_only: false,
        };
        let source = |name: &str| format!("#[test]\n#[ignore]\nfn {name}() {{}}\n");
        let check = || verify_selected(fixture.path(), std::slice::from_ref(&task));

        fs::write(root.join("src/lib.rs"), source("phase6_layout")).unwrap();
        check().unwrap();
        fs::write(root.join("src/lib.rs"), source("layout")).unwrap();
        assert_eq!(
            check().unwrap_err(),
            "measurement: `phase6_` selects no test in {\"stickymd-core\"}"
        );
        // A Release measurement never runs from an integration test.
        fs::write(root.join("tests/layout.rs"), source("phase6_layout")).unwrap();
        check().unwrap_err();
    }
}
