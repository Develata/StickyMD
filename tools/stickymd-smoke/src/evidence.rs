//! Stable std-only machine-readable evidence projection.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::input_method::ActiveInputMethod;
use crate::qualification_environment::QualificationEnvironment;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EvidenceResult {
    pub(crate) id: String,
    pub(crate) status: EvidenceStatus,
    pub(crate) detail: Option<String>,
    pub(crate) measurements: Vec<EvidenceMeasurement>,
    pub(crate) gates: Vec<EvidenceGate>,
    pub(crate) samples: Vec<EvidenceSample>,
    /// Verified unit-test owners (`package/target/path`), ascending; only the owner
    /// verification task's result lists any.
    pub(crate) owners: Vec<String>,
    /// Only a resource group has one: what it was measured under (plan 11 #resource-input-method).
    pub(crate) input_method: Option<ActiveInputMethod>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EvidenceMeasurement {
    pub(crate) name: String,
    pub(crate) unit: String,
    pub(crate) value: f64,
}

impl EvidenceMeasurement {
    fn json(&self) -> String {
        let metric = self.name.rsplit('.').next().unwrap_or(&self.name);
        // Round-trip idle CPU observations and summaries so a tick over the gate
        // is not rounded down to the limit in the receipt.
        let value = if self.unit == "percent"
            && matches!(
                metric,
                "idle_cpu" | "idle_cpu_max" | "idle_cpu_median" | "idle_cpu_p95"
            ) {
            self.value.to_string()
        } else {
            format!("{:.6}", self.value)
        };
        format!(
            "{{\"name\":\"{}\",\"unit\":\"{}\",\"value\":{value}}}",
            escape_json(&self.name),
            escape_json(&self.unit),
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EvidenceGate {
    pub(crate) metric: String,
    pub(crate) comparator: String,
    pub(crate) value: f64,
    pub(crate) unit: String,
    pub(crate) source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EvidenceSample {
    pub(crate) cohort: String,
    pub(crate) run: usize,
    pub(crate) shared_from: Option<String>,
    pub(crate) measurements: Vec<EvidenceMeasurement>,
}

/// Runtime results retain measurements even when the final cleanup fails.
#[cfg(any(windows, test))]
pub(crate) mod runtime_result {
    use super::{ActiveInputMethod, EvidenceGate, EvidenceMeasurement, EvidenceSample};

    pub(crate) struct RuntimeEvidence {
        pub(crate) measurements: Vec<EvidenceMeasurement>,
        pub(crate) gates: Vec<EvidenceGate>,
        pub(crate) samples: Vec<EvidenceSample>,
        pub(crate) gate_failure: Option<String>,
        /// See `EvidenceResult::input_method`.
        pub(crate) input_method: Option<ActiveInputMethod>,
    }

    impl RuntimeEvidence {
        pub(crate) fn passed(measurements: Vec<EvidenceMeasurement>) -> Self {
            Self {
                measurements,
                gates: Vec::new(),
                samples: Vec::new(),
                gate_failure: None,
                input_method: None,
            }
        }
    }

    /// A failed cleanup fails the task, but never hides the error that came first.
    pub(crate) fn with_cleanup<T>(
        outcome: Result<T, String>,
        cleanup: Result<(), String>,
    ) -> Result<T, String> {
        match (outcome, cleanup) {
            (outcome, Ok(())) => outcome,
            (Ok(_), Err(error)) => Err(error),
            (Err(original), Err(error)) => Err(format!("{original}; cleanup also failed: {error}")),
        }
    }

    pub(crate) fn with_runtime_cleanup(
        result: Result<RuntimeEvidence, String>,
        cleanup: Result<(), String>,
    ) -> Result<RuntimeEvidence, String> {
        match (result, cleanup) {
            (Ok(mut evidence), Err(error)) => {
                evidence.gate_failure =
                    with_cleanup(evidence.gate_failure.take().map_or(Ok(()), Err), Err(error))
                        .err();
                Ok(evidence)
            }
            (result, cleanup) => with_cleanup(result, cleanup),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_failed_cleanup_is_reported_without_hiding_the_first_error() {
            let failed = |text: &str| Err::<(), _>(text.to_owned());
            assert_eq!(with_cleanup(Ok(7), Ok(())), Ok(7));
            assert_eq!(with_cleanup(Ok(7), failed("stuck")), Err("stuck".into()));
            assert_eq!(with_cleanup(failed("over"), Ok(())), failed("over"));
            assert_eq!(
                with_cleanup(failed("over"), failed("stuck")),
                failed("over; cleanup also failed: stuck")
            );
        }

        #[test]
        fn cleanup_failure_keeps_samples_for_both_passing_and_failing_measurements() {
            let measurements = vec![EvidenceMeasurement {
                name: "ready".into(),
                unit: "ms".into(),
                value: 123.0,
            }];
            let gates = vec![EvidenceGate {
                metric: "ready".into(),
                comparator: "<=".into(),
                value: 550.0,
                unit: "ms".into(),
                source: "startup budget".into(),
            }];
            let samples = vec![EvidenceSample {
                cohort: "warm".into(),
                run: 1,
                shared_from: None,
                measurements: measurements.clone(),
            }];
            for (gate_failure, expected) in [
                (None, "stuck"),
                (Some("over"), "over; cleanup also failed: stuck"),
            ] {
                let mut evidence = RuntimeEvidence::passed(measurements.clone());
                evidence.gates = gates.clone();
                evidence.samples = samples.clone();
                let input_method = Some(ActiveInputMethod {
                    method: crate::input_method::US_KEYBOARD,
                    per_window: false,
                });
                evidence.input_method = input_method;
                evidence.gate_failure = gate_failure.map(str::to_owned);
                let result = with_runtime_cleanup(Ok(evidence), Err("stuck".into())).unwrap();
                assert_eq!(result.measurements, measurements);
                assert_eq!(result.gates, gates);
                assert_eq!(result.samples, samples);
                assert_eq!(result.input_method, input_method);
                assert_eq!(result.gate_failure.as_deref(), Some(expected));
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum EvidenceStatus {
    Passed,
    Failed,
    NotTested,
}

impl EvidenceStatus {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "PASSED",
            Self::Failed => "FAILED",
            Self::NotTested => "NOT_TESTED",
        }
    }
}

/// A schema 3 result that is not the owner verification: its `owners` must be present and
/// empty, so every reader judges the same document the same way (plan 11).
pub(crate) fn require_no_owners(result: &crate::release::json::Value) -> Result<(), String> {
    if result.field("owners")?.array()?.is_empty() {
        Ok(())
    } else {
        Err("only the unit-test owner verification may list owners".to_owned())
    }
}

/// The source a run is about: HEAD and whether the worktree was clean. A runner captures it
/// when it starts; the evidence records that capture, never a later reading.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SourceIdentity {
    pub(crate) commit: String,
    pub(crate) worktree_dirty: bool,
}

impl SourceIdentity {
    /// The current identity; an unreadable repository is `UNKNOWN` and dirty.
    pub(crate) fn capture(root: &Path) -> Self {
        Self {
            commit: current_commit(root).unwrap_or_else(|_| "UNKNOWN".to_owned()),
            worktree_dirty: current_worktree_dirty(root).unwrap_or(true),
        }
    }

    /// An error naming `stage` when the source no longer matches this capture. It detects
    /// drift at the moments it is called; it cannot prove the source stayed unchanged between
    /// them (plan 11: formal receipts need an exclusive checkout).
    pub(crate) fn unchanged(&self, root: &Path, stage: &str) -> Result<(), String> {
        let now = Self::capture(root);
        if now == *self {
            Ok(())
        } else {
            Err(format!(
                "source identity changed {stage}: the run started at {} (dirty {}), now {} (dirty {})",
                self.commit, self.worktree_dirty, now.commit, now.worktree_dirty
            ))
        }
    }
}

/// Writes or prints the evidence of `results`. With `identity` (the runner's start capture)
/// the source is rechecked first: on drift a FAILED `source identity` result is appended,
/// the document is still written as a diagnostic, and the drift is returned as the error.
/// Without it the identity is read now, for interim and single-step receipts.
pub(crate) fn emit(
    root: &Path,
    suite: &str,
    results: &[EvidenceResult],
    environment: Option<&QualificationEnvironment>,
    output_file: Option<&Path>,
    identity: Option<&SourceIdentity>,
) -> Result<(), String> {
    let (identity, drift) = match identity {
        Some(identity) => (
            identity.clone(),
            identity
                .unchanged(root, "before the evidence was written")
                .err(),
        ),
        None => (SourceIdentity::capture(root), None),
    };
    let with_drift;
    let results = match &drift {
        Some(error) => {
            with_drift = results
                .iter()
                .cloned()
                .chain(std::iter::once(EvidenceResult {
                    id: "source identity".to_owned(),
                    status: EvidenceStatus::Failed,
                    detail: Some(error.clone()),
                    measurements: Vec::new(),
                    gates: Vec::new(),
                    samples: Vec::new(),
                    owners: Vec::new(),
                    input_method: None,
                }))
                .collect::<Vec<_>>();
            &with_drift[..]
        }
        None => results,
    };
    let commit = identity.commit;
    let worktree_dirty = identity.worktree_dirty;
    let artifact = verified_artifact_sha256(root, results);
    let executable = (suite != "qualification-environment")
        .then(|| executable_sha256(root))
        .flatten();
    let json = render_json(
        &commit,
        worktree_dirty,
        artifact.as_deref(),
        executable.as_deref(),
        suite,
        results,
        environment,
    );
    if let Some(path) = output_file {
        crate::qualification::validate_public_evidence_path(root, path)?;
        let path = if path.is_absolute() {
            path.to_path_buf()
        } else {
            root.join(path)
        };
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| {
                format!(
                    "cannot create evidence directory `{}`: {error}",
                    parent.display()
                )
            })?;
        }
        crate::atomic_evidence::write(&path, json.as_bytes())?;
        if !results.is_empty()
            && results
                .iter()
                .all(|result| result.status == EvidenceStatus::Passed)
        {
            crate::qualification::record_last_success_for_evidence(root, &path)?;
        }
    } else {
        println!("{json}");
    }
    drift.map_or(Ok(()), Err)
}

fn executable_sha256(root: &Path) -> Option<String> {
    let executable = crate::qualification::release_executable(root).ok()?;
    if !executable.is_file() {
        return None;
    }
    crate::integrity::sha256(&executable).ok()
}

fn verified_artifact_sha256(root: &Path, results: &[EvidenceResult]) -> Option<String> {
    let verified = results.iter().any(|result| {
        result.id == "portable package verification" && result.status == EvidenceStatus::Passed
    });
    if !verified {
        return None;
    }
    let manifest = fs::read_to_string(root.join("dist/SHA256SUMS.txt")).ok()?;
    let mut artifacts = crate::integrity::parse_checksums(&manifest)
        .ok()?
        .into_iter()
        .filter_map(|(name, hash)| name.ends_with("-windows-x64-portable.zip").then_some(hash));
    match (artifacts.next(), artifacts.next()) {
        (Some(hash), None) => Some(hash),
        _ => None,
    }
}

fn current_commit(root: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot start git rev-parse: {error}"))?;
    if !output.status.success() {
        return Err("git rev-parse HEAD failed".to_owned());
    }
    String::from_utf8(output.stdout)
        .map(|value| value.trim().to_owned())
        .map_err(|error| format!("git commit output is not UTF-8: {error}"))
}

fn current_worktree_dirty(root: &Path) -> Result<bool, String> {
    let output = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=normal"])
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot start git status: {error}"))?;
    if !output.status.success() {
        return Err("git status --porcelain failed".to_owned());
    }
    Ok(!output.stdout.is_empty())
}

pub(crate) fn render_json(
    commit: &str,
    worktree_dirty: bool,
    artifact_sha256: Option<&str>,
    executable_sha256: Option<&str>,
    suite: &str,
    results: &[EvidenceResult],
    environment: Option<&QualificationEnvironment>,
) -> String {
    let mut output = format!(
        "{{\"schema_version\":3,\"suite_version\":\"2\",\"commit\":\"{}\",\"worktree_dirty\":{},\"artifact_sha256\":{},\"executable_sha256\":{},\"suite\":\"{}\",\"qualification_environment\":{},\"results\":[",
        escape_json(commit),
        worktree_dirty,
        artifact_sha256
            .map(|hash| format!("\"{}\"", escape_json(hash)))
            .unwrap_or_else(|| "null".to_owned()),
        executable_sha256
            .map(|hash| format!("\"{}\"", escape_json(hash)))
            .unwrap_or_else(|| "null".to_owned()),
        escape_json(suite),
        environment_json(environment),
    );
    for (index, result) in results.iter().enumerate() {
        if index > 0 {
            output.push(',');
        }
        output.push_str(&format!(
            "{{\"id\":\"{}\",\"status\":\"{}\",\"detail\":{},\"measurements\":[",
            escape_json(&result.id),
            result.status.as_str(),
            result
                .detail
                .as_deref()
                .map(|detail| format!("\"{}\"", escape_json(detail)))
                .unwrap_or_else(|| "null".to_owned())
        ));
        for (measurement_index, measurement) in result.measurements.iter().enumerate() {
            if measurement_index > 0 {
                output.push(',');
            }
            output.push_str(&measurement.json());
        }
        output.push_str("],\"gates\":[");
        for (gate_index, gate) in result.gates.iter().enumerate() {
            if gate_index > 0 {
                output.push(',');
            }
            output.push_str(&format!(
                "{{\"metric\":\"{}\",\"comparator\":\"{}\",\"value\":{:.6},\"unit\":\"{}\",\"source\":\"{}\"}}",
                escape_json(&gate.metric),
                escape_json(&gate.comparator),
                gate.value,
                escape_json(&gate.unit),
                escape_json(&gate.source),
            ));
        }
        output.push_str("],\"samples\":[");
        for (sample_index, sample) in result.samples.iter().enumerate() {
            if sample_index > 0 {
                output.push(',');
            }
            output.push_str(&format!(
                "{{\"cohort\":\"{}\",\"run\":{},",
                escape_json(&sample.cohort),
                sample.run,
            ));
            if let Some(origin) = &sample.shared_from {
                output.push_str(&format!("\"shared_from\":\"{}\",", escape_json(origin)));
            }
            output.push_str("\"measurements\":[");
            for (measurement_index, measurement) in sample.measurements.iter().enumerate() {
                if measurement_index > 0 {
                    output.push(',');
                }
                output.push_str(&measurement.json());
            }
            output.push_str("]}");
        }
        output.push_str("],\"owners\":[");
        for (owner_index, owner) in result.owners.iter().enumerate() {
            if owner_index > 0 {
                output.push(',');
            }
            output.push_str(&format!("\"{}\"", escape_json(owner)));
        }
        output.push(']');
        if let Some(input_method) = &result.input_method {
            output.push_str(&format!(",\"input_method\":{}", input_method.json()));
        }
        output.push('}');
    }
    output.push_str("]}");
    output
}

fn environment_json(environment: Option<&QualificationEnvironment>) -> String {
    environment.map_or_else(
        || "null".to_owned(),
        |environment| {
            format!(
                concat!(
                    "{{\"status\":\"{}\",",
                    "\"interactive\":{},",
                    "\"input_desktop_usable\":{},",
                    "\"locked\":{},",
                    "\"interactive_shell_present\":{},",
                    "\"foreground_available\":{},",
                    "\"display_count\":{}}}"
                ),
                environment.status.as_str(),
                environment.interactive_session,
                environment.input_desktop_usable,
                environment.workstation_locked,
                environment.interactive_shell_present,
                environment.foreground_available,
                environment.display_count,
            )
        },
    )
}

pub(crate) use stickymd_package::json::escape as escape_json;

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{
        EvidenceGate, EvidenceMeasurement, EvidenceResult, EvidenceSample, EvidenceStatus,
        render_json, verified_artifact_sha256,
    };
    use crate::qualification_environment::{
        QualificationEnvironment, QualificationEnvironmentStatus,
    };

    #[test]
    fn failed_receipt_keeps_measurements_without_touching_success_ledger() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after Unix epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "stickymd-failed-evidence-{}-{nonce}",
            std::process::id()
        ));
        let ledger = root.join("dist/evidence/module-success/performance.json");
        fs::create_dir_all(ledger.parent().unwrap()).expect("create fixture");
        fs::write(&ledger, b"previous immutable success").expect("seed ledger");
        fs::write(
            root.join("dist/evidence/release-candidate.json"),
            b"invalid",
        )
        .expect("seed invalid candidate");
        let output = root.join("dist/evidence/performance-qualification.json");
        let measurement = EvidenceMeasurement {
            name: "cold.p95".to_owned(),
            unit: "ms".to_owned(),
            value: 3_340.666,
        };
        for status in [EvidenceStatus::Failed, EvidenceStatus::NotTested] {
            let result = EvidenceResult {
                id: "startup matrix".to_owned(),
                status,
                detail: Some("startup gate failed".to_owned()),
                measurements: vec![measurement.clone()],
                gates: vec![EvidenceGate {
                    metric: "cold.p95".to_owned(),
                    comparator: "<=".to_owned(),
                    value: 550.0,
                    unit: "ms".to_owned(),
                    source: "approved startup boundary".to_owned(),
                }],
                samples: vec![EvidenceSample {
                    cohort: "cold".to_owned(),
                    run: 1,
                    shared_from: None,
                    measurements: vec![measurement.clone()],
                }],
                owners: Vec::new(),
                input_method: None,
            };
            super::emit(&root, "phase-14", &[result], None, Some(&output), None)
                .expect("failure evidence does not require a valid success candidate");
            let document = fs::read_to_string(&output).expect("read failure evidence");
            assert!(document.contains(status.as_str()), "{document}");
            assert!(document.contains("3340.666000"), "{document}");
            assert!(document.contains("\"gates\":[{"), "{document}");
            assert!(document.contains("\"cohort\":\"cold\""), "{document}");
            assert_eq!(fs::read(&ledger).unwrap(), b"previous immutable success");
        }
        fs::remove_dir_all(root).expect("remove owned fixture");
    }

    #[test]
    fn phase11_json_schema_exposes_gates_samples_and_suite_identity() {
        let json = render_json(
            "abc",
            true,
            None,
            Some(&"b".repeat(64)),
            "phase-10",
            &[
                EvidenceResult {
                    id: "task\"one".to_owned(),
                    status: EvidenceStatus::Failed,
                    detail: Some("line\nfailed".to_owned()),
                    measurements: vec![EvidenceMeasurement {
                        name: "p95".to_owned(),
                        unit: "ms".to_owned(),
                        value: 12.5,
                    }],
                    gates: vec![EvidenceGate {
                        metric: "warm.p95".to_owned(),
                        comparator: "<=".to_owned(),
                        value: 400.0,
                        unit: "ms".to_owned(),
                        source: "docs/plan/10_performance_reliability.md".to_owned(),
                    }],
                    samples: vec![EvidenceSample {
                        cohort: "warm".to_owned(),
                        run: 1,
                        shared_from: None,
                        measurements: vec![EvidenceMeasurement {
                            name: "external".to_owned(),
                            unit: "ms".to_owned(),
                            value: 12.5,
                        }],
                    }],
                    owners: Vec::new(),
                    input_method: None,
                },
                EvidenceResult {
                    id: "manual capability".to_owned(),
                    status: EvidenceStatus::NotTested,
                    detail: Some("capability unavailable".to_owned()),
                    measurements: Vec::new(),
                    gates: Vec::new(),
                    samples: Vec::new(),
                    owners: Vec::new(),
                    input_method: None,
                },
            ],
            None,
        );
        assert!(json.starts_with("{\"schema_version\":3,\"suite_version\":\"2\","));
        assert!(json.contains("\"worktree_dirty\":true"));
        assert!(json.contains("\"artifact_sha256\":null"));
        assert!(json.contains(&format!("\"executable_sha256\":\"{}\"", "b".repeat(64))));
        assert!(json.contains("\"suite\":\"phase-10\""));
        assert!(json.contains("\"qualification_environment\":null"));
        assert!(json.contains("task\\\"one"));
        assert!(json.contains("line\\nfailed"));
        assert!(json.contains("\"status\":\"NOT_TESTED\""));
        assert!(
            json.contains(
                "\"measurements\":[{\"name\":\"p95\",\"unit\":\"ms\",\"value\":12.500000}]"
            )
        );
        assert!(json.contains("\"metric\":\"warm.p95\""));
        assert!(json.contains("\"cohort\":\"warm\",\"run\":1"));
        assert!(json.ends_with("]}"));
    }

    /// A run whose source changed before the evidence was written still writes it, with a
    /// FAILED `source identity` result and the start identity, and fails.
    #[test]
    fn evidence_records_the_start_identity_and_fails_on_drift() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "stickymd-identity-drift-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let output = root.join("dist/evidence/drift.json");
        // Not a repository: the current identity is UNKNOWN and dirty, unlike the start.
        let started = super::SourceIdentity {
            commit: "a".repeat(40),
            worktree_dirty: false,
        };
        let passed = EvidenceResult {
            id: "task".to_owned(),
            status: EvidenceStatus::Passed,
            detail: None,
            measurements: Vec::new(),
            gates: Vec::new(),
            samples: Vec::new(),
            owners: vec!["p/bin:p/a::b".to_owned()],
            input_method: None,
        };
        let error = super::emit(
            &root,
            "all",
            std::slice::from_ref(&passed),
            None,
            Some(&output),
            Some(&started),
        )
        .unwrap_err();
        assert!(error.contains("source identity changed"), "{error}");
        let document = fs::read_to_string(&output).unwrap();
        assert!(document.contains(&format!("\"commit\":\"{}\"", "a".repeat(40))));
        assert!(document.contains("\"worktree_dirty\":false"));
        assert!(document.contains("\"owners\":[\"p/bin:p/a::b\"]"));
        assert!(document.contains("\"id\":\"source identity\",\"status\":\"FAILED\""));
        // Unchanged, the same run writes only its own results and succeeds.
        let current = super::SourceIdentity::capture(&root);
        super::emit(
            &root,
            "all",
            std::slice::from_ref(&passed),
            None,
            Some(&output),
            Some(&current),
        )
        .unwrap();
        assert!(
            !fs::read_to_string(&output)
                .unwrap()
                .contains("source identity")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn artifact_hash_is_emitted_only_after_package_verification_passes() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after Unix epoch")
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("stickymd-evidence-{}-{nonce}", std::process::id()));
        fs::create_dir_all(root.join("dist")).expect("create evidence fixture");
        let hash = "a".repeat(64);
        fs::write(
            root.join("dist/SHA256SUMS.txt"),
            format!("{hash} *StickyMD-0.1.0-local-rc-windows-x64-portable.zip\n"),
        )
        .expect("write evidence fixture");
        let failed = [EvidenceResult {
            id: "portable package verification".to_owned(),
            status: EvidenceStatus::Failed,
            detail: None,
            measurements: Vec::new(),
            gates: Vec::new(),
            samples: Vec::new(),
            owners: Vec::new(),
            input_method: None,
        }];
        assert_eq!(verified_artifact_sha256(&root, &failed), None);
        let passed = [EvidenceResult {
            id: "portable package verification".to_owned(),
            status: EvidenceStatus::Passed,
            detail: None,
            measurements: Vec::new(),
            gates: Vec::new(),
            samples: Vec::new(),
            owners: Vec::new(),
            input_method: None,
        }];
        assert_eq!(verified_artifact_sha256(&root, &passed), Some(hash));
        fs::remove_dir_all(root).expect("remove evidence fixture");
    }

    #[test]
    fn qualification_environment_json_omits_private_desktop_details() {
        let environment = QualificationEnvironment {
            status: QualificationEnvironmentStatus::EnvironmentBlocked,
            interactive_session: true,
            input_desktop_usable: false,
            workstation_locked: true,
            interactive_shell_present: true,
            foreground_available: false,
            display_count: 2,
            detail: Some("private diagnostic must not be serialized".to_owned()),
        };
        let json = render_json(
            "abc",
            false,
            None,
            None,
            "phase-13",
            &[EvidenceResult {
                id: "resource qualification campaign".to_owned(),
                status: EvidenceStatus::NotTested,
                detail: None,
                measurements: Vec::new(),
                gates: Vec::new(),
                samples: Vec::new(),
                owners: Vec::new(),
                input_method: None,
            }],
            Some(&environment),
        );
        assert!(json.contains("\"status\":\"ENVIRONMENT_BLOCKED\""));
        assert!(json.contains("\"locked\":true"));
        assert!(json.contains("\"display_count\":2"));
        assert!(json.contains("\"status\":\"NOT_TESTED\""));
        assert!(!json.contains("private diagnostic"));
        assert!(!json.contains("desktop_name"));
    }
}
