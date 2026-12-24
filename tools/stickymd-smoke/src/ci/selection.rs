//! Conservative input classification and reverse dependency closure.
//! plan_ref: docs/plan/11_testing_and_release.md#modular-headless-ci

use crate::headless::Module;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Selection {
    pub(crate) full: bool,
    pub(crate) modules: Vec<Module>,
    pub(crate) reasons: Vec<String>,
    /// A contract document changed: the tool's tests compare documents, so its lint and tests
    /// run beside governance even when no module is selected.
    pub(crate) contract: bool,
    module_reasons: BTreeMap<Module, BTreeSet<String>>,
}

impl Selection {
    pub(crate) fn full(reason: String) -> Self {
        Self {
            full: true,
            modules: Module::ALL.to_vec(),
            reasons: vec![reason],
            contract: false,
            module_reasons: BTreeMap::new(),
        }
    }

    pub(crate) fn reasons_for(&self, module: Module) -> Vec<&str> {
        if self.full {
            self.reasons.iter().map(String::as_str).collect()
        } else {
            self.module_reasons
                .get(&module)
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect()
        }
    }
}

pub(crate) fn select(paths: &[String]) -> Selection {
    let mut direct = BTreeSet::new();
    let mut contract = false;
    let mut module_reasons: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for path in paths {
        if is_shared(path) {
            return Selection::full(format!("shared input: {path}"));
        }
        if is_contract(path) {
            contract = true;
            continue;
        }
        // G5 embeds these bytes without a Cargo dependency on the render crate.
        // Validate the decoder and the embedding harness when a fixture changes.
        if path.starts_with("crates/stickymd-render/tests/fixtures/qualification-images/") {
            direct.extend([Module::Render, Module::Smoke]);
            for module in [Module::Render, Module::Smoke] {
                module_reasons
                    .entry(module)
                    .or_default()
                    .insert(format!("embedded fixture input: {path}"));
            }
            continue;
        }
        if let Some(module) = Module::ALL
            .into_iter()
            .find(|module| path.starts_with(module.root()))
        {
            direct.insert(module);
            module_reasons
                .entry(module)
                .or_default()
                .insert(format!("input: {path}"));
        } else if !is_documentation(path) {
            return Selection::full(format!("unknown input: {path}"));
        }
    }
    let mut modules = direct.clone();
    loop {
        let before = modules.len();
        for module in Module::ALL {
            for dependency in module.dependencies() {
                if modules.contains(dependency) {
                    modules.insert(module);
                    module_reasons.entry(module).or_default().insert(format!(
                        "reverse dependency: {} depends on {}",
                        module.name(),
                        dependency.name()
                    ));
                }
            }
        }
        if modules.len() == before {
            break;
        }
    }
    let reasons = if direct.is_empty() && contract {
        vec![
            "contract documents only; governance and the verification tool's lint and tests"
                .to_owned(),
        ]
    } else if direct.is_empty() {
        vec![
            "documentation-only or empty diff; shared governance checks remain required".to_owned(),
        ]
    } else {
        vec![format!(
            "direct modules: {}; selected modules include reverse dependencies",
            direct
                .iter()
                .map(|module| module.name())
                .collect::<Vec<_>>()
                .join(",")
        )]
    };
    Selection {
        full: false,
        modules: modules.into_iter().collect(),
        reasons,
        contract,
        module_reasons,
    }
}

/// Packaging-crate files the CI planner, governance and the evidence writers themselves run: a
/// change to them can change what CI selects or checks, so it selects everything.
const SHARED_PACKAGE_FILES: &[&str] = &[
    "tools/stickymd-package/src/json.rs",
    "tools/stickymd-package/src/repository.rs",
];

fn is_shared(path: &str) -> bool {
    if SHARED_PACKAGE_FILES.contains(&path) {
        return true;
    }
    // This fixture is also embedded by the Windows smoke/G5 harness, outside Cargo edges.
    if path == "crates/stickymd-render/tests/fixtures/rendering-stress.md" {
        return true;
    }
    let file = path.rsplit('/').next().unwrap_or(path);
    matches!(file, "Cargo.toml" | "Cargo.lock" | "AGENTS.md" | "build.rs")
        || matches!(
            path,
            "rust-toolchain.toml"
                | "rust-toolchain"
                | "deny.toml"
                | "clippy.toml"
                | "rustfmt.toml"
                | "docs/coverage-matrix.md"
        )
        || [
            ".cargo/",
            ".github/workflows/",
            ".github/actions/",
            "docs/features/",
            "docs/overview/",
            "tools/release/",
            "tools/smoke/",
        ]
        .iter()
        .any(|prefix| path.starts_with(prefix))
        || [
            "ci.rs",
            "ci/",
            "development.rs",
            "development/",
            "headless.rs",
            "headless/",
            "runner.rs",
            "runner/",
            "cli.rs",
            "cli/",
            "main.rs",
            "governance.rs",
            "governance/",
            "evidence.rs",
            "pe_dependencies.rs",
        ]
        .iter()
        .any(|name| {
            path.strip_prefix("tools/stickymd-smoke/src/")
                .is_some_and(|relative| {
                    if name.ends_with('/') {
                        relative.starts_with(name)
                    } else {
                        relative == *name
                    }
                })
        })
}

/// The engineering contract and the acceptance matrix. No build, module run or release step
/// reads them; governance and the verification tool's tests do. Their `AGENTS.md` never reaches
/// here: `is_shared` takes it first.
fn is_contract(path: &str) -> bool {
    path.ends_with(".md")
        && ["docs/plan/", "docs/acceptance-cases/"]
            .iter()
            .any(|prefix| path.starts_with(prefix))
}

/// Explanatory files that no build, test or release step reads. Governance, which every plan
/// runs, still checks their links and that required ones exist. Files that are packaged
/// (license texts, third-party notices) or compiled in (test seed notes) do not belong here.
fn is_documentation(path: &str) -> bool {
    // The pictures of the READMEs.
    (path.starts_with("assets/readme/") && (path.ends_with(".png") || path.ends_with(".gif")))
        || matches!(
            path,
            "README.md"
                | "README.en.md"
                | "README.zh-CN.md"
                | "docs/README.md"
                | "docs/release-checklist.md"
                | "experiments/phase-01/README.md"
                | "tests/fixtures/performance/README.md"
                | "CHANGELOG.md"
                | "CONTRIBUTING.md"
                | "SECURITY.md"
                | "LICENSE"
                | ".github/pull_request_template.md"
        )
        || (path.starts_with(".github/ISSUE_TEMPLATE/")
            && (path.ends_with(".yml") || path.ends_with(".md")))
        || (path.ends_with(".md")
            && [
                "docs/report/",
                "docs/tasks/",
                "docs/phases/",
                "docs/reference/",
                "docs/release-notes/",
                "docs/adr/",
                "tools/manual/",
            ]
            .iter()
            .any(|prefix| path.starts_with(prefix)))
}

#[cfg(test)]
mod tests;
