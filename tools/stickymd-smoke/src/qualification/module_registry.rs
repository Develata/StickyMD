//! The qualification module registry: stable module identities and their receipts.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#module-success-ledger

use std::path::Path;

use super::path_identity::matches_receipt;
use crate::cli::ResourceModule;

/// The CI planner and its workflow. No module run or `mac-gui` run plans or reads them; the
/// workspace tests and governance check both, so they stay inputs of Runtime and Performance.
/// `only_listed_code_names_the_ci_planner` keeps module code from reaching in.
pub(crate) fn is_ci_planner(path: &str) -> bool {
    path == ".github/workflows/ci.yml"
        || path == "tools/stickymd-smoke/src/ci.rs"
        || path.starts_with("tools/stickymd-smoke/src/ci/")
}

/// The package whose window tests G4 runs against its exact candidate.
pub(crate) const G4_TESTED_PACKAGE: &str = "stickymd-app";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ModuleId {
    Runtime,
    Performance,
    Resource(ResourceModule),
    G3,
    G4,
    G5,
}

pub(super) fn modules() -> impl Iterator<Item = ModuleId> {
    [ModuleId::Runtime, ModuleId::Performance]
        .into_iter()
        .chain(
            crate::resource_plan::GROUPS
                .into_iter()
                .map(ModuleId::Resource),
        )
        .chain([ModuleId::G3, ModuleId::G4, ModuleId::G5])
}

impl ModuleId {
    pub(super) const fn as_str(self) -> &'static str {
        match self {
            Self::Runtime => "runtime",
            Self::Performance => "performance",
            Self::Resource(group) => group.ledger_id(),
            Self::G3 => "g3",
            Self::G4 => "g4",
            Self::G5 => "g5",
        }
    }

    /// The name readiness reports use for the module.
    pub(super) const fn label(self) -> &'static str {
        match self {
            Self::Runtime => "runtime qualification",
            Self::Performance => "performance qualification",
            Self::Resource(group) => group.name(),
            Self::G3 => "G3",
            Self::G4 => "G4",
            Self::G5 => "G5",
        }
    }

    pub(super) const fn receipt(self) -> &'static str {
        match self {
            Self::Runtime => "dist/evidence/runtime-qualification.json",
            Self::Performance => "dist/evidence/performance-qualification.json",
            Self::Resource(group) => group.receipt(),
            Self::G3 => "dist/evidence/g3-exact-qualification.json",
            Self::G4 => "dist/evidence/g4-exact-qualification.json",
            Self::G5 => "dist/evidence/g5-exact-qualification.json",
        }
    }
}

pub(super) fn module_for_receipt(root: &Path, path: &Path) -> Option<ModuleId> {
    modules().find(|module| matches_receipt(root, path, module.receipt()))
}
