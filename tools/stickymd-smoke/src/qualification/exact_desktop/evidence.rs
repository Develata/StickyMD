//! Exact desktop qualification receipt serialization.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-verification-harness

use crate::qualification::{json, receipt};
use std::path::Path;

use super::CaseResult;

pub(super) fn finish(
    repository: &Path,
    output: &Path,
    formal_group_run: bool,
    document: &str,
    outcome: Result<(), String>,
) -> Result<(), String> {
    let emitted = crate::qualification::validate_public_evidence_path(repository, output)
        .and_then(|()| crate::atomic_evidence::write(output, document.as_bytes()))
        .and_then(|()| {
            if formal_group_run && outcome.is_ok() {
                crate::qualification::record_last_success_for_evidence(repository, output)
            } else {
                Ok(())
            }
        });
    match (outcome, emitted) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
        (Err(case_error), Err(evidence_error)) => Err(format!(
            "{case_error}; evidence emission also failed: {evidence_error}"
        )),
    }
}

pub(super) fn render_receipt(
    candidate: &receipt::Candidate,
    harness_commit: &str,
    worktree_dirty: bool,
    windows_build: &str,
    environment: &str,
    results: &[CaseResult],
) -> String {
    let status = if !results.is_empty() && results.iter().all(|result| result.status == "PASSED") {
        "PASSED"
    } else {
        "FAILED"
    };
    let mut output = format!(
        concat!(
            "{{\"schema_version\":2,\"status\":\"{}\",",
            "\"source_commit\":\"{}\",\"harness_commit\":\"{}\",",
            "\"worktree_dirty\":{},",
            "\"version\":\"{}\",\"windows\":\"{}\",",
            "\"exe_sha256\":\"{}\",\"zip_sha256\":\"{}\",",
            "\"qualification_environment\":\"{}\",\"results\":["
        ),
        status,
        json::escape(&candidate.source_commit),
        json::escape(harness_commit),
        worktree_dirty,
        json::escape(&candidate.version),
        json::escape(windows_build),
        json::escape(&candidate.exe_sha256),
        json::escape(&candidate.zip_sha256),
        json::escape(environment),
    );
    for (index, result) in results.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        let detail = result
            .detail
            .as_deref()
            .map(|value| format!("\"{}\"", json::escape(value)))
            .unwrap_or_else(|| "null".to_owned());
        let checks = result
            .checks
            .iter()
            .map(|check| format!("\"{}\"", json::escape(check)))
            .collect::<Vec<_>>()
            .join(",");
        output.push_str(&format!(
            "{{\"id\":\"{}\",\"status\":\"{}\",\"detail\":{detail},\"checks\":[{checks}],\"artifacts\":[",
            result.id, result.status
        ));
        for (artifact_index, artifact) in result.artifacts.iter().enumerate() {
            if artifact_index > 0 {
                output.push(',');
            }
            output.push_str(&format!(
                "{{\"path\":\"{}\",\"sha256\":\"{}\"}}",
                json::escape(&artifact.path),
                json::escape(&artifact.sha256),
            ));
        }
        output.push_str("]}");
    }
    output.push_str("]}\n");
    output
}

#[cfg(test)]
mod tests {
    use super::render_receipt;
    use crate::qualification::exact_desktop::{ArtifactEvidence, CaseResult};
    use crate::qualification::receipt::Candidate;

    #[test]
    fn exact_diagnostic_output_cannot_replace_internal_success_files() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "stickymd-exact-output-{}-{nonce}",
            std::process::id()
        ));
        for path in [
            "dist/evidence/module-success/resources-window.json",
            "dist/evidence/module-success/evidence/resources-window-fixture.json",
            crate::qualification::workspace_prerequisite::RECEIPT,
            crate::cli::ResourceModule::Window.receipt(),
        ] {
            let output = root.join(path);
            crate::atomic_evidence::write(&output, b"preserved success").unwrap();
            let group = crate::qualification::exact_desktop::ExactGroup {
                name: "G4",
                default_receipt: "dist/evidence/g4-exact-qualification.json",
                cases: &[],
                operations: &[],
                selected_case: None,
                injects_input: true,
            };
            let error = super::super::run(&root, None, Some(&output), group).unwrap_err();
            assert!(
                error.contains("coordinator-owned"),
                "must reject before desktop checks: {error}"
            );
            let error = super::finish(
                &root,
                &output,
                false,
                "failed diagnostic",
                Err("original failure".into()),
            )
            .unwrap_err();
            assert!(error.starts_with("original failure"));
            assert!(error.contains("coordinator-owned"), "{error}");
            assert_eq!(std::fs::read(&output).unwrap(), b"preserved success");
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn exact_failure_replaces_stale_receipt_without_replacing_success_ledger() {
        use std::fs;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "stickymd-exact-failure-{}-{nonce}",
            std::process::id()
        ));
        let output = root.join("dist/evidence/g4-exact-qualification.json");
        let ledger = root.join("dist/evidence/module-success/g4.json");
        fs::create_dir_all(ledger.parent().unwrap()).unwrap();
        fs::write(&ledger, "last complete success").unwrap();
        fs::write(&output, "stale successful receipt").unwrap();
        let candidate = candidate();
        let document = render_receipt(
            &candidate,
            &candidate.source_commit,
            false,
            "Windows test",
            "VALID",
            &[
                CaseResult {
                    id: "G4-01",
                    status: "FAILED",
                    detail: Some("tray probe failed".to_owned()),
                    checks: Vec::new(),
                    artifacts: Vec::new(),
                },
                CaseResult {
                    id: "G4-02",
                    status: "PASSED",
                    detail: None,
                    checks: vec!["dock-snap:edge=left,pin=off".to_owned()],
                    artifacts: Vec::new(),
                },
            ],
        );
        let error = super::finish(
            &root,
            &output,
            true,
            &document,
            Err("G4 failed 1/2".to_owned()),
        )
        .unwrap_err();
        assert_eq!(error, "G4 failed 1/2");
        assert_eq!(fs::read_to_string(&output).unwrap(), document);
        assert!(document.contains("\"status\":\"FAILED\""));
        assert!(document.contains("tray probe failed"));
        assert!(document.contains("\"id\":\"G4-02\",\"status\":\"PASSED\""));
        assert!(document.contains("\"checks\":[\"dock-snap:edge=left,pin=off\"]"));
        assert_eq!(
            fs::read_to_string(&ledger).unwrap(),
            "last complete success"
        );

        let error = super::finish(
            &root,
            &root,
            true,
            &document,
            Err("original case failure".to_owned()),
        )
        .unwrap_err();
        assert!(
            error.starts_with("original case failure; evidence emission also failed:"),
            "{error}"
        );
        assert_eq!(
            fs::read_to_string(&ledger).unwrap(),
            "last complete success"
        );
        fs::remove_dir_all(root).unwrap();
    }

    fn candidate() -> Candidate {
        Candidate {
            source_commit: "a".repeat(40),
            version: "0.1.1".to_owned(),
            cargo_lock_sha256: "b".repeat(64),
            exe_sha256: "c".repeat(64),
            zip_sha256: "d".repeat(64),
            sbom_sha256: "e".repeat(64),
            target: "x86_64-pc-windows-msvc".to_owned(),
            workflow_run_id: 1,
            workflow_attempt: 1,
            artifact_id: 2,
            artifact_name: crate::qualification::receipt::RELEASE_ARTIFACT_NAME.to_owned(),
            zip_name: "StickyMD-0.1.1-windows-x64-portable.zip".to_owned(),
        }
    }

    #[test]
    fn exact_receipt_binds_candidate_harness_and_results() {
        let candidate = Candidate {
            source_commit: "a".repeat(40),
            version: "0.1.0".to_owned(),
            cargo_lock_sha256: "b".repeat(64),
            exe_sha256: "c".repeat(64),
            zip_sha256: "d".repeat(64),
            sbom_sha256: "e".repeat(64),
            target: "x86_64-pc-windows-msvc".to_owned(),
            workflow_run_id: 1,
            workflow_attempt: 1,
            artifact_id: 2,
            artifact_name: crate::qualification::receipt::RELEASE_ARTIFACT_NAME.to_owned(),
            zip_name: "StickyMD-0.1.0-windows-x64-portable.zip".to_owned(),
        };
        let document = render_receipt(
            &candidate,
            &candidate.source_commit,
            false,
            "Windows test",
            "VALID",
            &[CaseResult {
                id: "GX-01",
                status: "PASSED",
                detail: None,
                checks: Vec::new(),
                artifacts: vec![ArtifactEvidence {
                    path: "dist/evidence/gx.png".to_owned(),
                    sha256: "f".repeat(64),
                }],
            }],
        );
        assert!(document.contains("\"schema_version\":2,\"status\":\"PASSED\""));
        assert!(document.contains("\"checks\":[],\"artifacts\":["));
        assert!(document.contains(&format!("\"zip_sha256\":\"{}\"", candidate.zip_sha256)));
        assert_eq!(document.matches("\"id\":\"GX-").count(), 1);
        assert!(document.contains("\"path\":\"dist/evidence/gx.png\""));
        assert!(document.contains(&format!("\"sha256\":\"{}\"", "f".repeat(64))));
    }
}
