//! Input mutation regressions for qualification dependencies.

use super::{
    GLOBAL, PERFORMANCE_HARNESS, RUNTIME_HARNESS, calculate, is_manual_only, path_domains,
};
use crate::qualification::module_registry::ModuleId;
use std::fs;
use stickymd_package::test_sources::is_test_only;

#[test]
fn identical_clock_values_do_not_alias_temporary_inputs() {
    let paths = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..16)
            .map(|_| scope.spawn(|| super::temporary_path_at(42)))
            .collect();
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect::<std::collections::BTreeSet<_>>()
    });
    assert_eq!(paths.len(), 16);
}

#[test]
fn measurement_fixture_bytes_invalidate_only_their_qualification_module() {
    let root = fixture();
    let before_performance = calculate(&root, ModuleId::Performance).unwrap();
    let before_resources = calculate(
        &root,
        ModuleId::Resource(crate::cli::ResourceModule::SourcePreview),
    )
    .unwrap();
    let before_g4 = calculate(&root, ModuleId::G4).unwrap();
    fs::write(
        root.join("tests/fixtures/performance/resource-note-seed.md"),
        "new resource fixture",
    )
    .unwrap();
    let after_resources = calculate(
        &root,
        ModuleId::Resource(crate::cli::ResourceModule::SourcePreview),
    )
    .unwrap();
    assert_ne!(before_resources, after_resources);
    assert_eq!(
        before_performance,
        calculate(&root, ModuleId::Performance).unwrap()
    );
    assert_eq!(before_g4, calculate(&root, ModuleId::G4).unwrap());

    fs::write(
        root.join("tests/fixtures/performance/typical-note-seed.md"),
        "new startup fixture",
    )
    .unwrap();
    assert_ne!(
        before_performance,
        calculate(&root, ModuleId::Performance).unwrap()
    );
    assert_eq!(
        after_resources,
        calculate(
            &root,
            ModuleId::Resource(crate::cli::ResourceModule::SourcePreview)
        )
        .unwrap()
    );
    assert_eq!(before_g4, calculate(&root, ModuleId::G4).unwrap());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn g5_image_bytes_invalidate_g5_without_invalidating_other_groups() {
    let root = fixture();
    let before = crate::qualification::module_registry::modules()
        .map(|module| (module, calculate(&root, module).unwrap()))
        .collect::<Vec<_>>();
    fs::write(
        root.join("crates/stickymd-render/tests/fixtures/qualification-images/g5.png"),
        b"changed encoded image bytes",
    )
    .unwrap();
    for (module, fingerprint) in before {
        let changed = calculate(&root, module).unwrap() != fingerprint;
        assert_eq!(changed, module == ModuleId::G5, "{module:?}");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unrelated_group_harness_does_not_change_module_fingerprint() {
    let root = fixture();
    let before_g3 = calculate(&root, ModuleId::G3).expect("G3 fingerprint");
    let before_g4 = calculate(&root, ModuleId::G4).expect("G4 fingerprint");
    fs::write(
        root.join("tools/stickymd-smoke/src/qualification/g4/cases/dock.rs"),
        "changed",
    )
    .expect("change G4 harness");
    assert_eq!(before_g3, calculate(&root, ModuleId::G3).expect("G3 after"));
    assert_ne!(before_g4, calculate(&root, ModuleId::G4).expect("G4 after"));
    fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn report_text_is_not_a_behavior_input_but_contract_is_global() {
    assert_eq!(path_domains("docs/report/note.md"), 0);
    assert_eq!(path_domains("dist/evidence/module-success/g4.json"), 0);
    assert_ne!(
        path_domains("docs/plan/11_testing_and_release.md") & GLOBAL,
        0
    );
}

/// Reports of judgements are not inputs; the rules that make the judgements are global.
#[test]
fn status_and_readiness_reports_do_not_invalidate_but_acceptance_rules_do() {
    for path in [
        "tools/stickymd-smoke/src/qualification/module_ledger/status.rs",
        "tools/stickymd-smoke/src/qualification/readiness.rs",
    ] {
        assert_eq!(path_domains(path), 0, "{path}");
    }
    for path in [
        "tools/stickymd-smoke/src/qualification/module_evidence.rs",
        "tools/stickymd-smoke/src/qualification/module_registry.rs",
        "tools/stickymd-smoke/src/qualification/module_ledger.rs",
        "tools/stickymd-smoke/src/qualification/module_ledger/record.rs",
    ] {
        assert_eq!(path_domains(path), GLOBAL, "{path}");
    }
}

/// Manual observations are not ledger records and no functional module runs the recorder,
/// so manual-only code and guidance invalidate nothing; what they share stays classified.
#[test]
fn manual_acceptance_code_invalidates_no_functional_module() {
    for path in [
        "tools/manual/phase-14-guide.md",
        "tools/stickymd-smoke/src/qualification/manual.rs",
        "tools/stickymd-smoke/src/qualification/manual/flow.rs",
        "tools/stickymd-smoke/src/qualification/manual/instance.rs",
        "tools/stickymd-smoke/src/qualification/guided.rs",
        "tools/stickymd-smoke/src/qualification/manual_observation.rs",
        "tools/stickymd-smoke/src/qualification/manual_observation/store.rs",
        "tools/stickymd-smoke/src/qualification/manual_readiness.rs",
    ] {
        assert_eq!(path_domains(path), 0, "{path}");
    }
    for path in [
        "tools/stickymd-smoke/src/qualification/manual_receipt.rs",
        "tools/stickymd-smoke/src/qualification/manualish.rs",
        "tools/stickymd-smoke/src/qualification/exact_desktop.rs",
        "tools/stickymd-smoke/src/qualification/decisions.rs",
        "tools/stickymd-smoke/src/qualification/reserved_paths.rs",
    ] {
        assert_ne!(path_domains(path), 0, "{path}");
    }
}

/// The same through the fingerprints themselves: editing manual-only code changes no
/// module's fingerprint, while the reserved paths every evidence writer checks change all.
#[test]
fn manual_acceptance_edits_keep_every_module_fingerprint() {
    let root = fixture();
    for path in [
        "tools/manual/phase-14-guide.md",
        "tools/stickymd-smoke/src/qualification/manual/flow.rs",
        "tools/stickymd-smoke/src/qualification/manual_observation/store.rs",
        "tools/stickymd-smoke/src/qualification/reserved_paths.rs",
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, "initial").expect("write input");
    }
    assert!(
        crate::git_environment::git(&root)
            .args(["add", "."])
            .status()
            .expect("git add")
            .success()
    );
    let modules = crate::qualification::module_registry::modules().collect::<Vec<_>>();
    let fingerprints = || {
        modules
            .iter()
            .map(|module| calculate(&root, *module).expect("fingerprint"))
            .collect::<Vec<_>>()
    };
    let before = fingerprints();
    for path in [
        "tools/manual/phase-14-guide.md",
        "tools/stickymd-smoke/src/qualification/manual/flow.rs",
        "tools/stickymd-smoke/src/qualification/manual_observation/store.rs",
    ] {
        fs::write(root.join(path), "changed").expect("change manual code");
    }
    assert_eq!(fingerprints(), before);
    fs::write(
        root.join("tools/stickymd-smoke/src/qualification/reserved_paths.rs"),
        "changed",
    )
    .expect("change reserved paths");
    let after = fingerprints();
    for ((module, before), after) in modules.iter().zip(&before).zip(&after) {
        assert_ne!(before, after, "{}", module.as_str());
    }
    fs::remove_dir_all(root).expect("cleanup");
}

/// Code outside the manual-only set must not reach into it, or editing manual code would
/// change what a formal module run does without changing its fingerprint. The files that
/// may name manual modules (besides test modules), and why none lets manual code alter
/// module evidence:
/// - `qualification/mod.rs`: module declarations, the `acceptance manual` dispatch (local
///   commands and the standalone recorder) and the unit-test owner set of the manual
///   mapping, which only the headless owner verification (a receipt bound to the Source
///   Freeze commit, never to a module fingerprint, and planned by no functional module run)
///   and readiness read;
/// - `qualification/readiness.rs`: a judgement projection with no domains of its own;
/// - `qualification/decisions.rs`: decision-key validation. The formal-run output guard
///   calls only its `is_internal_path`, built from its own constants; the campaign projects
///   decisions before any module runs, so a validation failure aborts the campaign instead
///   of changing a module's evidence.
#[test]
fn only_listed_code_names_manual_only_modules() {
    let mut offenders = Vec::new();
    for (relative, text) in tool_sources() {
        if is_manual_only(&format!("tools/stickymd-smoke/src/{relative}"))
            || matches!(
                relative.as_str(),
                "qualification/readiness.rs" | "qualification/decisions.rs"
            )
        {
            continue;
        }
        for (line, uses) in manual_module_paths(&text) {
            // `mod.rs` declares the modules and dispatches `acceptance manual`.
            if relative == "qualification/mod.rs"
                && matches!(
                    uses.as_str(),
                    "manual::execute"
                        | "manual::record_standalone"
                        | "manual_observation::coverage"
                )
            {
                continue;
            }
            offenders.push(format!("{relative}:{line}: {uses}"));
        }
    }
    assert!(offenders.is_empty(), "{offenders:#?}");
}

/// Module code must not reach into the CI planner, or editing the planner would change what a
/// formal module run does without changing its fingerprint. Who may name it, and why: the
/// command line and its dispatch (the `ci` command is no part of a module run), the local
/// development commands, and the local headless plan only those commands build.
#[test]
fn only_listed_code_names_the_ci_planner() {
    let mut offenders = Vec::new();
    for (relative, text) in tool_sources() {
        if crate::qualification::is_ci_planner(&format!("tools/stickymd-smoke/src/{relative}"))
            || relative.starts_with("development/")
        {
            continue;
        }
        for (line, uses) in module_paths(&text, &[], &["ci"], &["ci/", "ci\\", "ci.rs"]) {
            if matches!(
                (relative.as_str(), uses.as_str()),
                ("cli.rs", "ci::Command")
                    | ("main.rs", "ci::execute")
                    | ("runner/headless/local.rs", "ci::Checks")
            ) {
                continue;
            }
            offenders.push(format!("{relative}:{line}: {uses}"));
        }
    }
    assert!(offenders.is_empty(), "{offenders:#?}");
}

/// The tool's sources, without its test-only files, which run in no formal module run.
fn tool_sources() -> Vec<(String, String)> {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut pending = vec![source.clone()];
    let mut sources = Vec::new();
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory).expect("list sources") {
            let path = entry.expect("source entry").path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let relative = path
                .strip_prefix(&source)
                .expect("under src")
                .to_string_lossy()
                .replace('\\', "/");
            if is_test_only(&format!("tools/stickymd-smoke/src/{relative}")) {
                continue;
            }
            let text = fs::read_to_string(&path).expect("read source");
            sources.push((relative, text));
        }
    }
    sources
}

#[test]
fn shared_window_and_process_adapters_invalidate_every_consumer() {
    let root = fixture();
    for path in [
        "tools/stickymd-smoke/src/managed_process.rs",
        "tools/stickymd-smoke/src/window_control/input.rs",
    ] {
        let before = crate::qualification::module_registry::modules()
            .map(|module| (module, calculate(&root, module).unwrap()))
            .collect::<Vec<_>>();
        fs::write(root.join(path), "changed adapter").unwrap();
        for (module, fingerprint) in before {
            assert_ne!(
                fingerprint,
                calculate(&root, module).unwrap(),
                "{path}: {module:?}"
            );
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn resource_group_harness_only_invalidates_its_group() {
    use crate::cli::ResourceModule::{Window, Zoom};
    let root = fixture();
    for (path, group) in [
        (
            "tools/stickymd-smoke/src/runtime/resources/window.rs",
            Window,
        ),
        ("tools/stickymd-smoke/src/runtime/resources/zoom.rs", Zoom),
        ("tools/stickymd-smoke/src/resource_plan/zoom.rs", Zoom),
        (
            "tools/stickymd-smoke/src/resource_plan/window_comparison.rs",
            Window,
        ),
        (
            "tools/stickymd-smoke/src/resource_plan/window_stress.rs",
            Window,
        ),
        (
            "tools/stickymd-smoke/src/runtime/resources/comparison.rs",
            Window,
        ),
        (
            "tools/stickymd-smoke/src/window_control/resource_comparison.rs",
            Window,
        ),
    ] {
        let before = crate::qualification::module_registry::modules()
            .map(|module| (module, calculate(&root, module).unwrap()))
            .collect::<Vec<_>>();
        fs::write(root.join(path), "changed").unwrap();
        for (module, fingerprint) in before {
            assert_eq!(
                fingerprint != calculate(&root, module).unwrap(),
                module == ModuleId::Resource(group),
                "{module:?}"
            );
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn candidate_planning_and_resource_cohort_changes_invalidate_their_consumers() {
    let root = fixture();
    for (path, resource_only) in [
        ("tools/stickymd-smoke/src/runtime/resources/cohort.rs", true),
        ("tools/stickymd-smoke/src/runner/candidate_input.rs", false),
    ] {
        let before = crate::qualification::module_registry::modules()
            .map(|module| (module, calculate(&root, module).unwrap()))
            .collect::<Vec<_>>();
        fs::write(root.join(path), "changed verification behavior").unwrap();
        for (module, fingerprint) in before {
            let affected = matches!(module, ModuleId::Resource(_))
                || (!resource_only && matches!(module, ModuleId::Runtime | ModuleId::Performance));
            assert_eq!(
                fingerprint != calculate(&root, module).unwrap(),
                affected,
                "{path}: {module:?}"
            );
        }
    }
    fs::remove_dir_all(root).unwrap();
}

fn fixture() -> std::path::PathBuf {
    let root = super::temporary_path()
        .expect("fixture path")
        .with_extension("fixture");
    fs::create_dir(&root).expect("exclusive fixture directory");
    for path in [
        "tools/stickymd-smoke/src/qualification/g3/cases.rs",
        "tools/stickymd-smoke/src/qualification/g4/cases/dock.rs",
        "tools/stickymd-smoke/src/managed_process.rs",
        "tools/stickymd-smoke/src/window_control/input.rs",
        "tools/stickymd-smoke/src/runtime/resources/window.rs",
        "tools/stickymd-smoke/src/runtime/resources/zoom.rs",
        "tools/stickymd-smoke/src/resource_plan/zoom.rs",
        "tools/stickymd-smoke/src/resource_plan/window_comparison.rs",
        "tools/stickymd-smoke/src/resource_plan/window_stress.rs",
        "tools/stickymd-smoke/src/runtime/resources/comparison.rs",
        "tools/stickymd-smoke/src/window_control/resource_comparison.rs",
        "tools/stickymd-smoke/src/runtime/resources/cohort.rs",
        "tools/stickymd-smoke/src/runner/candidate_input.rs",
        "docs/report/note.md",
        "tests/fixtures/performance/typical-note-seed.md",
        "tests/fixtures/performance/resource-note-seed.md",
        "crates/stickymd-render/tests/fixtures/qualification-images/g5.png",
    ] {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, "initial").expect("write fixture");
    }
    assert!(
        crate::git_environment::git(&root)
            .arg("init")
            .arg("--quiet")
            .status()
            .expect("git init")
            .success()
    );
    assert!(
        crate::git_environment::git(&root)
            .args(["add", "."])
            .status()
            .expect("git add")
            .success()
    );
    root
}

#[test]
fn planning_enumeration_preserves_digests_but_fresh_validation_detects_new_inputs() {
    let root = fixture();
    let inputs = super::PlanningInputs::read(&root).unwrap();
    let modules = crate::qualification::module_registry::modules().collect::<Vec<_>>();
    let planned = inputs.calculate_many(&root, &modules).unwrap();
    for (module, digest) in modules.into_iter().zip(planned.digests) {
        assert_eq!(digest, calculate(&root, module).unwrap());
    }
    let module = ModuleId::Resource(crate::cli::ResourceModule::Window);
    let before = calculate(&root, module).unwrap();
    fs::write(root.join("new-unclassified-input.bin"), b"new bytes").unwrap();
    assert_eq!(
        before,
        inputs.calculate_many(&root, &[module]).unwrap().digests[0]
    );
    assert_ne!(before, calculate(&root, module).unwrap());
    let existing = root.join("tools/stickymd-smoke/src/managed_process.rs");
    fs::write(&existing, "updated").unwrap(); // Same length as initial; bytes must be re-read.
    assert_ne!(
        before,
        inputs.calculate_many(&root, &[module]).unwrap().digests[0]
    );
    fs::remove_file(existing).unwrap();
    assert!(inputs.calculate_many(&root, &[module]).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn workspace_identity_binds_test_sources_and_execution_settings_even_when_module_ignored() {
    let root = fixture();
    let initial = super::workspace_inputs(&root, b"toolchain and settings A").unwrap();
    assert_ne!(
        initial,
        super::workspace_inputs(&root, b"toolchain and settings B").unwrap()
    );
    fs::write(root.join("docs/report/note.md"), "changed governance input").unwrap();
    assert_ne!(
        initial,
        super::workspace_inputs(&root, b"toolchain and settings A").unwrap()
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "explicit local planning profile; reads this checkout without qualifying a candidate"]
fn module_planning_profile() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let inputs = super::PlanningInputs::read(root).unwrap();
    // Every registered module, as readiness and `qualification modules` compute them.
    let modules = crate::qualification::module_registry::modules().collect::<Vec<_>>();
    let serial = || {
        let started = std::time::Instant::now();
        let values = modules
            .iter()
            .map(|m| legacy_digest(root, Some(*m), &inputs.tracked, &[]))
            .collect::<Vec<_>>();
        (values, started.elapsed().as_secs_f64())
    };
    let batched = || {
        let started = std::time::Instant::now();
        let values = inputs.calculate_many(root, &modules).unwrap();
        (values, started.elapsed().as_secs_f64())
    };
    for round in 0..3 {
        let (serial, batched) = if round % 2 == 0 {
            (serial(), batched())
        } else {
            let batched = batched();
            (serial(), batched)
        };
        for (legacy, digest) in serial.0.iter().zip(&batched.0.digests) {
            assert_eq!(&legacy.0, digest);
        }
        println!(
            "FINGERPRINT_PROFILE modules={} round={} legacy_seconds={:.6} batch_seconds={:.6} legacy_reads={} batch_reads={} legacy_bytes={} batch_bytes={}",
            modules.len(),
            round + 1,
            serial.1,
            batched.1,
            serial.0.iter().map(|v| v.1).sum::<usize>(),
            batched.0.input_files,
            serial.0.iter().map(|v| v.2).sum::<u64>(),
            batched.0.input_bytes,
        );
    }
}

/// The wiring of the projection: a recorded status leaves every module digest equal and still
/// changes the raw workspace identity; a change of the evidence changes the module digests.
#[test]
fn an_acceptance_status_is_not_a_module_input() {
    let root = fixture();
    let path = root.join("docs/acceptance-cases/phase-12.md");
    let write = |evidence: &str, status: &str| {
        let text = format!(
            "| ID | Requirement | Mode | Evidence | Status |\n| --- | --- | --- | --- | --- |\n| P12-M001 | act | Manual | {evidence} | {status} |\n"
        );
        fs::write(&path, text).unwrap();
    };
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    write("seen", "NOT TESTED");
    assert!(
        crate::git_environment::git(&root)
            .args(["add", "."])
            .status()
            .expect("git add")
            .success()
    );
    let modules = crate::qualification::module_registry::modules().collect::<Vec<_>>();
    let digests = || {
        let inputs = super::PlanningInputs::read(&root).unwrap();
        inputs.calculate_many(&root, &modules).unwrap().digests
    };
    let workspace = || super::workspace_inputs(&root, b"settings").unwrap();
    let (before, raw) = (digests(), workspace());
    write("seen", "BLOCKED [run](../report/run.md)");
    assert_eq!(before, digests());
    assert_ne!(raw, workspace());
    write("seen twice", "NOT TESTED");
    for (module, (old, new)) in modules.iter().zip(before.iter().zip(digests())) {
        assert_ne!(old, &new, "{module:?}");
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn batched_fingerprints_preserve_v1_bytes_with_bounded_shared_reads() {
    let root = fixture();
    fs::write(root.join("空文件.bin"), []).unwrap();
    fs::write(root.join("binary input.bin"), [0, 255, 13, 10, 0]).unwrap();
    fs::write(root.join("large.bin"), vec![137; 131_073]).unwrap();
    let inputs = super::PlanningInputs::read(&root).unwrap();
    let modules = crate::qualification::module_registry::modules().collect::<Vec<_>>();
    let batch = inputs.calculate_many(&root, &modules).unwrap();
    let mut expected_files = 0;
    let mut expected_bytes = 0;
    for path in &inputs.tracked {
        if modules
            .iter()
            .any(|m| path_domains(path) & super::domains(*m) != 0)
        {
            expected_files += 1;
            expected_bytes += root.join(path).metadata().unwrap().len();
        }
    }
    assert_eq!(batch.input_files, expected_files);
    assert_eq!(batch.input_bytes, expected_bytes);
    let mut serial_reads = 0;
    for (module, digest) in modules.iter().zip(batch.digests) {
        let legacy = legacy_digest(&root, Some(*module), &inputs.tracked, &[]);
        assert_eq!(digest, legacy.0, "{module:?}");
        serial_reads += legacy.1;
    }
    assert!(serial_reads > batch.input_files);
    let extra = b"toolchain\0execution identity";
    assert_eq!(
        super::workspace_inputs(&root, extra).unwrap(),
        legacy_digest(&root, None, &inputs.tracked, extra).0
    );
    let empty = inputs.calculate_many(&root, &[]).unwrap();
    assert!(empty.digests.is_empty());
    assert_eq!((empty.input_files, empty.input_bytes), (0, 0));
    fs::remove_dir_all(root).unwrap();
}

// Retain the previous serializer as a compatibility oracle and opt-in timing baseline.
// It deliberately uses the old unbuffered, one-module-at-a-time file stream and sync_all.
fn legacy_digest(
    root: &std::path::Path,
    module: Option<ModuleId>,
    tracked: &[String],
    extra: &[u8],
) -> (String, usize, u64) {
    use std::io::Write;
    let path = super::temporary_path().unwrap();
    let mut output = fs::File::create_new(&path).unwrap();
    // Module digests are v3 (release version and acceptance status projected out); these
    // fixtures contain no Cargo manifest or matrix, so only the header differs from the
    // original serializer.
    let header: &[u8] = if module.is_some() {
        b"StickyMD qualification module fingerprint v3\0"
    } else {
        b"StickyMD qualification module fingerprint v1\0"
    };
    output.write_all(header).unwrap();
    output
        .write_all(
            module
                .map_or("workspace-tests", ModuleId::as_str)
                .as_bytes(),
        )
        .unwrap();
    output.write_all(&[0]).unwrap();
    let mut files = 0;
    let mut bytes = 0;
    // Same v2 semantics as the batch: module digests see normalized manifests.
    let normalizer =
        module.and_then(|_| stickymd_package::app_inputs::VersionNormalizer::read(root, tracked));
    for relative in tracked {
        if module.is_some_and(|m| path_domains(relative) & super::domains(m) == 0) {
            continue;
        }
        let name = relative.as_bytes();
        output
            .write_all(&(name.len() as u64).to_le_bytes())
            .unwrap();
        output.write_all(name).unwrap();
        let source = root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(normalizer) = normalizer.as_ref()
            && stickymd_package::app_inputs::VersionNormalizer::applies_to(relative)
        {
            let raw = fs::read(&source).unwrap();
            let content = normalizer.normalize(relative, &raw);
            output
                .write_all(&(content.len() as u64).to_le_bytes())
                .unwrap();
            output.write_all(&content).unwrap();
            bytes += raw.len() as u64;
            files += 1;
            continue;
        }
        let length = source.metadata().unwrap().len();
        output.write_all(&length.to_le_bytes()).unwrap();
        let mut input = fs::File::open(source).unwrap();
        bytes += std::io::copy(&mut input, &mut output).unwrap();
        files += 1;
    }
    if module.is_none() {
        output
            .write_all(&(extra.len() as u64).to_le_bytes())
            .unwrap();
        output.write_all(extra).unwrap();
    }
    output.sync_all().unwrap();
    drop(output);
    let digest = crate::qualification::receipt::sha256(&path);
    fs::remove_file(path).unwrap();
    (digest.unwrap(), files, bytes)
}

#[test]
fn every_product_source_has_an_explicit_rule() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    super::verify_product_classification(root).unwrap();

    let fixture = fixture();
    let path = fixture.join("apps/stickymd-win/src/unclassified.rs");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "//! new product file").unwrap();
    let error = super::verify_product_classification(&fixture).unwrap_err();
    assert!(
        error.contains("apps/stickymd-win/src/unclassified.rs"),
        "{error}"
    );
    fs::remove_dir_all(fixture).unwrap();
}

/// The macOS host is not part of the Windows qualified artifact: one directory rule keeps every
/// file under it out of every module's fingerprint, so files added later need no rule, while a
/// crate no rule knows about is still refused and the rule does not reach the Windows host.
#[test]
fn the_macos_host_directory_is_no_input_of_any_module() {
    // Their manifests merge features into the Windows build, so they invalidate every module.
    for manifest in [
        "apps/stickymd-mac/Cargo.toml",
        "crates/stickymd-posix/Cargo.toml",
    ] {
        assert_eq!(path_domains(manifest), super::GLOBAL, "{manifest}");
    }
    for path in [
        "apps/stickymd-mac/src/main.rs",
        "apps/stickymd-mac/src/platform/mod.rs",
        "apps/stickymd-mac/src/platform/a_file_added_later.rs",
        "apps/stickymd-mac/packaging/Info.plist",
        "apps/stickymd-mac/tests/pasteboard.rs",
        "crates/stickymd-posix/src/lib.rs",
        "crates/stickymd-posix/src/file.rs",
        "crates/stickymd-posix/src/atomic_file.rs",
        "crates/stickymd-posix/src/instance.rs",
        "crates/stickymd-posix/src/sys/a_file_added_later.rs",
    ] {
        assert_eq!(path_domains(path), 0, "{path}");
        for module in crate::qualification::module_registry::modules() {
            assert_eq!(path_domains(path) & super::domains(module), 0, "{path}");
        }
    }
    // The rule is the directory, nothing wider: the Windows host and the shared crates the macOS
    // host builds on still invalidate modules, and so does the workspace manifest.
    for path in [
        "apps/stickymd-win/Cargo.toml",
        "apps/stickymd-win/src/main.rs",
        "crates/stickymd-desktop/src/lib.rs",
        "Cargo.toml",
        "Cargo.lock",
    ] {
        assert_ne!(path_domains(path), 0, "{path}");
    }
    assert_ne!(path_domains("apps/stickymd-mac-other/src/main.rs"), 0);
    assert_ne!(path_domains("crates/stickymd-posix-other/src/lib.rs"), 0);

    let fixture = fixture();
    for path in [
        "apps/stickymd-mac/src/platform/pasteboard.rs",
        "apps/stickymd-mac/src/storage.rs",
        "crates/stickymd-posix/src/file.rs",
    ] {
        let path = fixture.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "//! new macOS host file").unwrap();
    }
    // The fixture holds none of the files the other rules name, so it fails on them (stale
    // rules) and on nothing else: the macOS host is neither unclassified nor outside a root.
    let error = super::verify_product_classification(&fixture).unwrap_err();
    assert!(
        error.starts_with("product domain rules that match no tracked file"),
        "{error}"
    );
    assert!(!error.contains("stickymd-mac/"), "{error}");
    assert!(!error.contains("stickymd-posix/"), "{error}");
    // Editing the host changes the workspace-tests identity but no module's fingerprint.
    let before = calculate(&fixture, ModuleId::Runtime).unwrap();
    let workspace_before = super::workspace_inputs(&fixture, b"").unwrap();
    fs::write(
        fixture.join("apps/stickymd-mac/src/storage.rs"),
        "//! edited",
    )
    .unwrap();
    assert_eq!(before, calculate(&fixture, ModuleId::Runtime).unwrap());
    assert_ne!(
        workspace_before,
        super::workspace_inputs(&fixture, b"").unwrap()
    );
    let workspace_before = super::workspace_inputs(&fixture, b"").unwrap();
    fs::write(
        fixture.join("crates/stickymd-posix/src/file.rs"),
        "//! edited",
    )
    .unwrap();
    assert_eq!(before, calculate(&fixture, ModuleId::Runtime).unwrap());
    assert_ne!(
        workspace_before,
        super::workspace_inputs(&fixture, b"").unwrap()
    );
    fs::remove_dir_all(fixture).unwrap();
}

/// A source of a crate no rule knows about is refused, not silently taken as a global input.
#[test]
fn a_source_outside_every_product_root_is_refused() {
    let fixture = fixture();
    let path = fixture.join("crates/stickymd-new/src/lib.rs");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "//! new crate").unwrap();
    let error = super::verify_product_classification(&fixture).unwrap_err();
    assert!(error.contains("crates/stickymd-new/src/lib.rs"), "{error}");
    fs::remove_dir_all(fixture).unwrap();
}

/// Files the G5 cases reach without any G5-specific trigger: the note load, recovery
/// inspection, autosave after the paste case, reconciliation of that write, and the atomic
/// configuration publish the view and opacity cases wait for. Each must stay an input of
/// every module, not only of the persistence-facing ones.
#[test]
fn every_session_persistence_invalidates_every_module() {
    for path in [
        "apps/stickymd-win/src/startup/bootstrap.rs",
        "apps/stickymd-win/src/persistence/storage.rs",
        "apps/stickymd-win/src/persistence/adapter.rs",
        "crates/stickymd-app/src/execution/io_worker.rs",
        "crates/stickymd-app/src/ports/note.rs",
        "crates/stickymd-app/src/flow/note_guard.rs",
        "crates/stickymd-app/src/flow/note_io/save.rs",
        "crates/stickymd-app/src/flow/recovery.rs",
        "crates/stickymd-app/src/flow/save.rs",
        "crates/stickymd-app/src/flow/reconciliation.rs",
        "apps/stickymd-win/src/config/storage.rs",
        "apps/stickymd-win/src/platform/windows/atomic_file.rs",
        "apps/stickymd-win/src/assets/storage.rs",
    ] {
        for module in crate::qualification::module_registry::modules() {
            assert_ne!(
                path_domains(path) & super::domains(module),
                0,
                "{path}: {module:?}"
            );
        }
    }
}

/// The frame path, the view geometry and the title run in every session wherever they live, so
/// moving them out of the host must not narrow them.
#[test]
fn every_session_shared_desktop_code_invalidates_every_module() {
    for path in [
        "crates/stickymd-desktop/src/lib.rs",
        "crates/stickymd-desktop/src/geometry.rs",
        "crates/stickymd-desktop/src/host.rs",
        "crates/stickymd-desktop/src/testing.rs",
        "crates/stickymd-desktop/src/testing/portable_disk.rs",
        "crates/stickymd-desktop/src/shell/mod.rs",
        "crates/stickymd-desktop/src/shell/lifecycle.rs",
        "crates/stickymd-desktop/src/shell/storage_conformance.rs",
        "crates/stickymd-desktop/src/title.rs",
        "apps/stickymd-win/src/host.rs",
        "apps/stickymd-win/src/host/monitor_source.rs",
        "apps/stickymd-win/src/host/window.rs",
        "crates/stickymd-desktop/src/frame/mod.rs",
        "crates/stickymd-desktop/src/frame/convert.rs",
        "crates/stickymd-desktop/src/frame/ledger.rs",
        "crates/stickymd-desktop/src/frame/plan.rs",
        "crates/stickymd-desktop/src/frame/surface.rs",
    ] {
        for module in crate::qualification::module_registry::modules() {
            assert_ne!(
                path_domains(path) & super::domains(module),
                0,
                "{path}: {module:?}"
            );
        }
    }
}

/// A file holding only tests reaches the modules that execute it and no other; a file that only
/// supports tests stays a product input of every module.
#[test]
fn tests_and_the_planner_are_inputs_only_of_the_modules_that_execute_them() {
    use super::{G4_HARNESS, PERFORMANCE_HARNESS, RESOURCES_HARNESS, RUNTIME_HARNESS};
    let workspace = RUNTIME_HARNESS | PERFORMANCE_HARNESS;
    for (path, domains) in [
        ("crates/stickymd-core/tests/property.rs", workspace),
        (
            "crates/stickymd-desktop/src/shell/startup_tests.rs",
            workspace,
        ),
        ("tools/stickymd-smoke/src/ci.rs", workspace),
        ("tools/stickymd-smoke/src/ci/selection.rs", workspace),
        (".github/workflows/ci.yml", workspace),
        (
            "tools/stickymd-smoke/src/governance/product_boundary/tests.rs",
            workspace,
        ),
        (
            "crates/stickymd-app/src/session/tests.rs",
            workspace | G4_HARNESS,
        ),
        (
            "crates/stickymd-desktop/tests/image_cache_saturation.rs",
            workspace | RESOURCES_HARNESS,
        ),
    ] {
        assert_eq!(path_domains(path), domains, "{path}");
    }
    for module in crate::qualification::module_registry::modules() {
        assert_ne!(
            path_domains("crates/stickymd-desktop/src/testing.rs") & super::domains(module),
            0,
            "{module:?}"
        );
    }
}

/// The application session and the rules it applies run in every event of every session.
#[test]
fn every_session_application_session_invalidates_every_module() {
    for path in [
        "crates/stickymd-app/src/interaction/rules.rs",
        "crates/stickymd-app/src/session/mod.rs",
        "crates/stickymd-app/src/session/assets.rs",
        "crates/stickymd-app/src/session/clock.rs",
        "crates/stickymd-app/src/session/document.rs",
        "crates/stickymd-app/src/session/effects.rs",
        "crates/stickymd-app/src/session/events.rs",
        "crates/stickymd-app/src/session/io.rs",
        "crates/stickymd-app/src/session/note.rs",
        "crates/stickymd-app/src/session/turns.rs",
        "crates/stickymd-app/src/session/window.rs",
    ] {
        for module in crate::qualification::module_registry::modules() {
            assert_ne!(
                path_domains(path) & super::domains(module),
                0,
                "{path}: {module:?}"
            );
        }
    }
}

/// The formal Performance plan runs Release unit baselines by name filter wherever they live
/// (for example `phase7_export_release_baseline` in `export/mod.rs` and the Phase 8 window
/// reducer and control-layout baselines), so the files holding them are its inputs.
#[test]
fn performance_baselines_outside_its_features_invalidate_it() {
    for path in [
        "apps/stickymd-win/src/export/mod.rs",
        "apps/stickymd-win/src/assets/transaction.rs",
        "crates/stickymd-render/src/math/engine.rs",
        "crates/stickymd-render/src/image.rs",
        "crates/stickymd-app/src/flow/window/reducer.rs",
        "crates/stickymd-desktop/src/controls/tests.rs",
        "crates/stickymd-app/src/source_search.rs",
    ] {
        assert_ne!(
            path_domains(path) & super::domains(ModuleId::Performance),
            0,
            "{path}"
        );
    }
}

/// Where `text` may reach a manual-only module: the distinctive names
/// (`manual_observation`, `manual_readiness`) anywhere in code, including as a macro
/// argument; the generic ones (`manual`, `guided`) inside a `use` declaration (aliased,
/// grouped or spread over lines) or next to `::`; and any `#[path]` attribute. Comments,
/// string and character literals are skipped; `mod manual;` declares rather than uses.
/// A lexical guard: it does not expand macros or follow re-exports of listed files.
/// Returns the line and the name with the path segment that follows it.
fn manual_module_paths(text: &str) -> Vec<(usize, String)> {
    module_paths(
        text,
        &["manual_observation", "manual_readiness"],
        &["manual", "guided"],
        &[
            "manual_observation",
            "manual_readiness",
            "manual/",
            "manual\\",
            "manual.rs",
            "guided.rs",
        ],
    )
}

/// As `manual_module_paths`, for any modules: `distinctive` names anywhere, `generic` ones in a
/// path, and a `#[path]` whose target contains one of `targets`.
fn module_paths(
    text: &str,
    distinctive: &[&str],
    generic: &[&str],
    targets: &[&str],
) -> Vec<(usize, String)> {
    // (line, token) with comments and literals removed.
    let mut tokens: Vec<(usize, String)> = Vec::new();
    // Rust normalizes CRLF before lexing.
    let characters = text.replace("\r\n", "\n").chars().collect::<Vec<_>>();
    let (mut index, mut line) = (0, 1);
    while index < characters.len() {
        let character = characters[index];
        let next = characters.get(index + 1).copied();
        match character {
            '\n' => {
                line += 1;
                index += 1;
            }
            '/' if next == Some('/') => {
                while index < characters.len() && characters[index] != '\n' {
                    index += 1;
                }
            }
            '/' if next == Some('*') => {
                // Block comments nest in Rust.
                index += 2;
                let mut depth = 1;
                while index < characters.len() && depth > 0 {
                    match (characters[index], characters.get(index + 1)) {
                        ('/', Some('*')) => {
                            depth += 1;
                            index += 2;
                        }
                        ('*', Some('/')) => {
                            depth -= 1;
                            index += 2;
                        }
                        (character, _) => {
                            line += usize::from(character == '\n');
                            index += 1;
                        }
                    }
                }
            }
            '"' => {
                // Kept as one quoted token, so a `#[path]` target can be inspected.
                let (start, opening_line) = (index, line);
                index += 1;
                while index < characters.len() && characters[index] != '"' {
                    line += usize::from(characters[index] == '\n');
                    index += if characters[index] == '\\' { 2 } else { 1 };
                }
                index += 1;
                let end = index.min(characters.len());
                tokens.push((opening_line, characters[start..end].iter().collect()));
            }
            'r' if matches!(next, Some('"' | '#'))
                && !tokens.last().is_some_and(|(_, token)| token == "::") =>
            {
                let hashes = characters[index + 1..]
                    .iter()
                    .take_while(|character| **character == '#')
                    .count();
                if characters.get(index + 1 + hashes) != Some(&'"') {
                    // `r#ident` is a raw identifier: lex it as `ident`.
                    index += if hashes == 1 { 2 } else { 1 };
                    if hashes != 1 {
                        tokens.push((line, "r".to_owned()));
                    }
                    continue;
                }
                let opening_line = line;
                index += hashes + 2;
                let start = index;
                let close = std::iter::once('"')
                    .chain(std::iter::repeat_n('#', hashes))
                    .collect::<Vec<_>>();
                while index < characters.len() && !characters[index..].starts_with(&close) {
                    line += usize::from(characters[index] == '\n');
                    index += 1;
                }
                // Kept as a quoted token, like an ordinary string, for `#[path]` checks.
                let content = characters[start..index.min(characters.len())]
                    .iter()
                    .collect::<String>();
                tokens.push((opening_line, format!("r\"{content}\"")));
                index += close.len();
            }
            '\'' if next == Some('\\') || characters.get(index + 2) == Some(&'\'') => {
                index += 1;
                while index < characters.len() && characters[index] != '\'' {
                    index += if characters[index] == '\\' { 2 } else { 1 };
                }
                index += 1;
            }
            ':' if next == Some(':') => {
                tokens.push((line, "::".to_owned()));
                index += 2;
            }
            _ if character.is_alphanumeric() || character == '_' => {
                let start = index;
                while index < characters.len()
                    && (characters[index].is_alphanumeric() || characters[index] == '_')
                {
                    index += 1;
                }
                tokens.push((line, characters[start..index].iter().collect()));
            }
            // Rust's whitespace is `Pattern_White_Space`, not `char::is_whitespace`.
            '\t' | '\u{000B}' | '\u{000C}' | '\r' | ' ' | '\u{0085}' | '\u{200E}' | '\u{200F}'
            | '\u{2028}' | '\u{2029}' => index += 1,
            _ => {
                tokens.push((line, character.to_string()));
                index += 1;
            }
        }
    }
    let mut uses = Vec::new();
    let mut in_use = false;
    for (position, (line, token)) in tokens.iter().enumerate() {
        match token.as_str() {
            "use" => in_use = true,
            ";" => in_use = false,
            _ => {}
        }
        let before = position
            .checked_sub(1)
            .and_then(|previous| tokens.get(previous))
            .map(|(_, token)| token.as_str());
        let after = tokens.get(position + 1).map(|(_, token)| token.as_str());
        // `#[path = "…"]` naming manual code would compile it under another module name.
        if token == "path" && before == Some("[") && position >= 2 && tokens[position - 2].1 == "#"
        {
            let literal = tokens
                .get(position + 2)
                .map_or("", |(_, target)| target.as_str());
            // Compare the path Rust loads: ordinary strings decode their escapes.
            let target = literal
                .strip_prefix('r')
                .map_or_else(|| unescape(literal), str::to_owned);
            if targets.iter().any(|name| target.contains(name)) {
                uses.push((*line, format!("#[path = {literal}]")));
            }
            continue;
        }
        // `mod manual_observation;` declares the module rather than using it.
        if before == Some("mod") {
            continue;
        }
        let generic_path = generic.contains(&token.as_str())
            && (in_use || before == Some("::") || after == Some("::"));
        if distinctive.contains(&token.as_str()) || generic_path {
            let segment = match (after, tokens.get(position + 2)) {
                (Some("::"), Some((_, next))) => format!("{token}::{next}"),
                _ => token.clone(),
            };
            uses.push((*line, segment));
        }
    }
    uses
}

/// The value of an ordinary string literal's body (between its quotes), as Rust reads it:
/// `\\`, `\"`, `\'`, `\n`, `\r`, `\t`, `\0`, `\xHH`, `\u{...}` and line continuations.
fn unescape(literal: &str) -> String {
    let body = literal
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(literal);
    let mut value = String::new();
    let mut characters = body.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '\\' {
            value.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => value.push('\n'),
            Some('r') => value.push('\r'),
            Some('t') => value.push('\t'),
            Some('0') => value.push('\0'),
            Some('x') => {
                let hex = characters.by_ref().take(2).collect::<String>();
                if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                    value.push(char::from(byte));
                }
            }
            Some('u') => {
                let hex = characters
                    .by_ref()
                    .skip_while(|character| *character == '{')
                    .take_while(|character| *character != '}')
                    .filter(|character| *character != '_')
                    .collect::<String>();
                if let Some(decoded) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    value.push(decoded);
                }
            }
            Some('\n') => {
                // A continuation skips ASCII whitespace only.
                while characters
                    .next_if(|character| matches!(character, ' ' | '\t' | '\n' | '\r'))
                    .is_some()
                {}
            }
            Some(other) => value.push(other),
            None => {}
        }
    }
    value
}

/// Nested comments, Rust's own whitespace and continuations over CRLF line ends hide
/// nothing and invent nothing.
#[test]
fn the_source_guard_lexes_comments_whitespace_and_continuations_as_rust_does() {
    let nested = "#[path /* outer /* inner */ still */ = \"manual/flow.rs\"]\nmod hidden;\n\
                  /* outer /* inner */ manual_observation::store */\n";
    assert_eq!(
        manual_module_paths(nested),
        [(1, r#"#[path = "manual/flow.rs"]"#.to_owned())]
    );
    let marked = "#[\u{200E}path = \"manual/flow.rs\"]\nmod hidden;\n";
    assert_eq!(
        manual_module_paths(marked),
        [(1, r#"#[path = "manual/flow.rs"]"#.to_owned())]
    );
    let continued = "#[path = \"manu\\\r\n    al_observation/registry.rs\"]\r\nmod hidden;\r\n";
    assert_eq!(manual_module_paths(continued).len(), 1);
    // Only ASCII whitespace is skipped after a continuation: this names no manual module.
    let spaced = "#[path = \"manu\\\n\u{2003}al_observation.rs\"]\nmod other;\n";
    assert!(manual_module_paths(spaced).is_empty());
}

#[test]
fn the_source_guard_sees_aliases_groups_macros_and_paths() {
    let source = r##"
        use super::manual_observation as observations;
        use super::{
            decisions,
            guided,
        };
        mod manual;
        // manual::execute in a comment
        /* manual_observation::store */
        let text = "manual::execute";
        let raw = r#"guided::STEPS"#;
        let character = '"';
        manual::execute(root);
        let manual = 1;
        let _ = cases!(manual_observation);
        #[path = "../manual_observation/registry.rs"]
        mod hidden;
        #[path = "priority_tests.rs"]
        mod tests;
        pub(super) mod manual_readiness;
        #[path = r"..\manual\flow.rs"]
        mod raw;
        #[path = "manu\u{61}l_observation/registry.rs"]
        mod escaped;
        #[path = "manu\u{6_1}l_readiness.rs"]
        mod underscored;
        #[r#path = "guided.rs"]
        mod raw_identifier;
    "##;
    assert_eq!(
        manual_module_paths(source),
        [
            (2, "manual_observation".to_owned()),
            (5, "guided".to_owned()),
            (13, "manual::execute".to_owned()),
            (15, "manual_observation".to_owned()),
            (
                16,
                r#"#[path = "../manual_observation/registry.rs"]"#.to_owned()
            ),
            (21, r#"#[path = r"..\manual\flow.rs"]"#.to_owned()),
            (
                23,
                r#"#[path = "manu\u{61}l_observation/registry.rs"]"#.to_owned()
            ),
            (25, r#"#[path = "manu\u{6_1}l_readiness.rs"]"#.to_owned()),
            (27, r#"#[path = "guided.rs"]"#.to_owned()),
        ]
    );
}

/// Review B3: the workspace tests execute these files wherever they sit, also beside manual-only
/// or judgement code, so none of them is an input of no module. The two macOS-only hosts compile
/// no test on Windows.
#[test]
fn every_test_file_the_workspace_tests_execute_is_a_module_input() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = stickymd_package::app_inputs::tracked_files(&root).unwrap();
    files.extend(
        [
            "tools/stickymd-smoke/src/qualification/manual_observation/store/tests.rs",
            "tools/stickymd-smoke/src/qualification/manual_readiness/tests.rs",
            "tools/stickymd-smoke/src/qualification/readiness/tests.rs",
        ]
        .map(str::to_owned),
    );
    let mut seen = 0;
    for path in files {
        if !is_test_only(&path) || super::is_unqualified_host(&path) {
            continue;
        }
        seen += 1;
        let domains = path_domains(&path);
        assert_eq!(
            domains & (RUNTIME_HARNESS | PERFORMANCE_HARNESS),
            RUNTIME_HARNESS | PERFORMANCE_HARNESS,
            "{path}"
        );
    }
    assert!(seen > 20, "{seen}");
}
