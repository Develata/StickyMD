//! G5 exact-candidate case routing.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-verification-harness

pub(super) mod compact;
pub(super) mod presentation;
pub(super) mod rendering;
pub(super) mod shell;
mod support;

use std::path::Path;

use super::super::exact_desktop::CaseEvidence;

pub(super) struct Screenshots<'a> {
    pub(super) repository: &'a Path,
    // Exact receipts store repository-relative paths. Preflight logs absolute paths.
    pub(super) root: &'a Path,
}

impl<'a> Screenshots<'a> {
    pub(super) fn exact(repository: &'a Path) -> Self {
        Self {
            repository,
            root: Path::new("dist/evidence/g5-artifacts"),
        }
    }
}

pub(super) fn g5_01(repository: &Path, program: &Path) -> Result<CaseEvidence, String> {
    shell::run(&Screenshots::exact(repository), program)
}

pub(super) fn g5_02(repository: &Path, program: &Path) -> Result<CaseEvidence, String> {
    compact::run(&Screenshots::exact(repository), program)
}

pub(super) fn g5_03(repository: &Path, program: &Path) -> Result<CaseEvidence, String> {
    presentation::run(&Screenshots::exact(repository), program)
}

pub(super) fn g5_04(repository: &Path, program: &Path) -> Result<CaseEvidence, String> {
    rendering::run(&Screenshots::exact(repository), program)
}
