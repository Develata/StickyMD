//! Resource plan regressions; fake drivers prove scheduling, never desktop acceptance.
use super::*;

#[test]
fn baseline_memory_over_limit_is_rejected_even_with_consistent_samples() {
    for (group, labels) in [
        (
            ResourceModule::SourcePreview,
            ["source", "preview", "split"],
        ),
        (
            ResourceModule::Math,
            ["source-20-math-lazy", "preview-20-math", "split-20-math"],
        ),
    ] {
        for (label, mib) in labels.into_iter().zip([40, 52, 64]) {
            let mut result = limit_resource_result(group);
            let over = (mib * 1024 * 1024 + 1) as f64;
            for sample in &mut result.samples {
                if sample.cohort == label {
                    sample.measurements[0].value = over;
                    sample.measurements[2].value = over;
                }
            }
            for metric in &mut result.measurements {
                if metric
                    .name
                    .starts_with(&format!("{label}.private_working_set_"))
                {
                    metric.value = over;
                }
            }
            let error = validate_receipt(&document(group, &result), group).unwrap_err();
            assert!(error.contains("exceeded"), "{label} {mib} MiB: {error}");
        }
    }
}

#[test]
fn baseline_case_cache_requires_the_same_memory_gate_as_group_recording() {
    use crate::release::json;
    for group in [ResourceModule::SourcePreview, ResourceModule::Math] {
        for &case in group.cases() {
            let Some(limit) = case.private_working_set_limit() else {
                continue;
            };
            let prefix = format!("{}.", case.label);
            let mut result = limit_resource_result(group);
            result.id = case.label.into();
            result.measurements.retain(|m| m.name.starts_with(&prefix));
            result.gates.retain(|g| g.metric.starts_with(&prefix));
            result.samples.retain(|s| s.cohort == case.label);
            for sample in &mut result.samples {
                sample.measurements[0].value = limit as f64;
                sample.measurements[2].value = limit as f64;
            }
            for metric in &mut result.measurements {
                if metric
                    .name
                    .starts_with(&format!("{prefix}private_working_set_"))
                {
                    metric.value = limit as f64;
                }
            }
            let validate = |result: &crate::evidence::EvidenceResult| {
                let root = json::parse(&document(group, result)).unwrap();
                diagnostic::Unit::Case(case)
                    .validate(&root.field("results").unwrap().array().unwrap()[0])
            };
            validate(&result).expect("memory at the hard boundary passes");
            result
                .gates
                .retain(|g| !g.metric.ends_with("private_working_set_max"));
            assert!(
                validate(&result).is_err(),
                "missing gate for {}",
                case.label
            );
        }
    }
}

#[test]
fn full_plan_preserves_nineteen_names_with_fifteen_executions_and_saves_shared_waits() {
    let mut cache = ScenarioCache::default();
    let mut executions = 0;
    let mut aliases = Vec::new();
    let mut names = Vec::new();
    for group in GROUPS {
        for &case in group.cases() {
            names.push(case.label);
            let (value, origin) = cache
                .measure(case, || {
                    executions += 1;
                    Ok(case.formula_count)
                })
                .unwrap();
            assert_eq!(value, case.formula_count);
            if let Some(origin) = origin {
                aliases.push((case.label, origin));
            }
        }
    }
    assert_eq!((names.len(), executions, aliases.len()), (19, 15, 4));
    assert_eq!(
        minimum_wait_seconds(&GROUPS, false, None) - minimum_wait_seconds(&GROUPS, true, None),
        600
    );
    assert_eq!(
        maximum_wait_seconds(&GROUPS, false, None) - maximum_wait_seconds(&GROUPS, true, None),
        // The fourth alias, `preview-no-images`, has no limit and never runs more than twice.
        1410
    );
    assert!(aliases.contains(&("preview-no-images", "preview-no-math")));
}

#[test]
fn operation_history_and_cpu_protocol_are_part_of_measurement_identity() {
    let cases = ResourceModule::Images.cases();
    assert!(!cases[7].equivalent(cases[9]));
    // The release case opens in Preview and is measured after its switch to Source.
    assert_eq!(
        (cases[7].view_mode, cases[7].sampled_view()),
        ("preview", "preview")
    );
    assert_eq!(
        (cases[9].view_mode, cases[9].sampled_view()),
        ("preview", "source")
    );
    let first = cases[7];
    assert_eq!(
        minimum_wait_seconds(&[ResourceModule::Math], true, Some("preview-1-math")),
        60
    );
    assert_eq!(cases[9].minimum_wait_seconds(), 226);
    assert!(!first.equivalent(ResourceCase {
        measure_cpu: false,
        ..first
    }));
    let mut cache = ScenarioCache::<usize>::default();
    assert!(
        cache
            .measure(first, || Err("interrupted cohort".into()))
            .is_err()
    );
    assert_eq!(cache.measure(first, || Ok(5)).unwrap(), (5, None));
    assert_eq!(
        cache
            .measure(first, || panic!("must reuse complete cohort"))
            .unwrap(),
        (5, Some(first.label))
    );
}

/// A complete group whose cases all end after two quiet runs.
pub(crate) fn valid_resource_result(group: ResourceModule) -> crate::evidence::EvidenceResult {
    resource_result(group, false)
}

/// A complete group whose every gated reading sits exactly on its hard limit, so that each case
/// with a gate runs five times.
fn limit_resource_result(group: ResourceModule) -> crate::evidence::EvidenceResult {
    resource_result(group, true)
}

fn resource_result(group: ResourceModule, at_the_limit: bool) -> crate::evidence::EvidenceResult {
    use crate::evidence::{EvidenceMeasurement, EvidenceResult, EvidenceSample, EvidenceStatus};
    let gates = required_gates(group);
    let limit = |name: &str, metric: &str| {
        let metric = format!("{name}.{metric}_max");
        gates
            .iter()
            .find(|gate| at_the_limit && gate.metric == metric)
            .map(|gate| gate.value)
    };
    let runs = |name: &str| {
        if ["private_working_set", "idle_cpu"]
            .iter()
            .any(|metric| limit(name, metric).is_some())
        {
            REPETITIONS
        } else {
            early_stop::EARLY_RUNS
        }
    };
    let mut measurements = coverage_measurements(group, runs);
    if group == ResourceModule::Window {
        for case in window_comparison::CASES {
            for run in 1..=runs(case.label) {
                for stage in ["before", "after"] {
                    measurements.extend(
                        [
                            ("width", 330.0, "px"),
                            ("height", 180.0, "px"),
                            ("dpi", 144.0, "dpi"),
                            ("style_verified", 1.0, "count"),
                            ("handles", 42.0, "count"),
                            ("gdi_objects", 12.0, "count"),
                            ("user_objects", 10.0, "count"),
                        ]
                        .into_iter()
                        .map(|(name, value, unit)| EvidenceMeasurement {
                            name: format!("{}.run_{run}.{stage}.{name}", case.label),
                            unit: unit.into(),
                            value,
                        }),
                    );
                }
            }
        }
    }
    let mut samples = Vec::new();
    for (name, cpu, _) in group.cohorts() {
        let memory = limit(name, "private_working_set").unwrap_or(1024.0);
        let mut values = vec![
            ("private_working_set", "bytes", memory),
            ("private_bytes", "bytes", 1024.0),
            ("peak_working_set", "bytes", 1024.0),
            ("peak_private_bytes", "bytes", 1024.0),
            (loaded_modules::METRIC, "count", 78.0),
        ];
        if cpu {
            values.push((
                "idle_cpu",
                "percent",
                limit(name, "idle_cpu").unwrap_or(0.0),
            ));
        }
        let values: Vec<_> = values
            .into_iter()
            .map(|(name, unit, value)| EvidenceMeasurement {
                name: name.into(),
                unit: unit.into(),
                value,
            })
            .collect();
        for run in 1..=runs(name) {
            samples.push(EvidenceSample {
                cohort: name.into(),
                run,
                shared_from: None,
                measurements: values.clone(),
            });
        }
        for metric in &values {
            let statistics: &[&str] = match metric.name.as_str() {
                "private_working_set" | "private_bytes" => &["median", "max"],
                "idle_cpu" => &["median", "p95", "max"],
                _ => &[],
            };
            for statistic in statistics {
                // Two runs have only a maximum.
                if *statistic == "max" || runs(name) == REPETITIONS {
                    measurements.push(EvidenceMeasurement {
                        name: format!("{name}.{}_{statistic}", metric.name),
                        ..metric.clone()
                    });
                }
            }
        }
    }
    if group == ResourceModule::Window {
        for run in 1..=runs("hidden-to-tray") {
            measurements.push(EvidenceMeasurement {
                name: format!("hidden-to-tray.run_{run}.fixture_bytes"),
                value: 20480.0,
                unit: "bytes".into(),
            });
        }
        measurements.extend(window_startup_measurements(runs("visible-source")));
        measurements.push(EvidenceMeasurement {
            name: "window.stress_completed".into(),
            value: 1.0,
            unit: "count".into(),
        });
        measurements.extend(window_stress::measurements(
            [16_408_576, 435, 19, 29],
            [17_309_696, 435, 19, 29],
        ));
        measurements.extend(loaded_modules::around(
            loaded_modules::WINDOW_STRESS,
            78,
            78,
        ));
    }
    for &case in group.cases().iter().filter(|case| case.scrolled) {
        for run in 1..=runs(case.label) {
            measurements.extend(saturation::measurements(case, run, [1024, 2048]));
        }
    }
    if group == ResourceModule::Zoom {
        measurements.push(EvidenceMeasurement {
            name: "zoom_cycles.private_growth".into(),
            value: 0.0,
            unit: "bytes".into(),
        });
        measurements.extend(loaded_modules::around(loaded_modules::ZOOM_STRESS, 78, 78));
    }
    EvidenceResult {
        id: group.task_label().into(),
        status: EvidenceStatus::Passed,
        detail: None,
        measurements,
        gates,
        samples,
        owners: Vec::new(),
        input_method: Some(crate::input_method::ActiveInputMethod {
            method: crate::input_method::InputMethod::TextService(
                crate::input_method::MICROSOFT_PINYIN,
            ),
            per_window: false,
        }),
    }
}

pub(super) fn window_startup_measurements(
    runs: usize,
) -> Vec<crate::evidence::EvidenceMeasurement> {
    use crate::evidence::EvidenceMeasurement;
    let mut measurements: Vec<_> = (1..=runs)
        .map(|run| EvidenceMeasurement {
            name: format!("window.run_{run}.startup_to_paper"),
            unit: "ms".into(),
            value: 10.0 * run as f64,
        })
        .collect();
    measurements.push(EvidenceMeasurement {
        name: "window.startup_to_paper.max".into(),
        unit: "ms".into(),
        value: 10.0 * runs as f64,
    });
    if runs == REPETITIONS {
        measurements.push(EvidenceMeasurement {
            name: "window.startup_to_paper.median".into(),
            unit: "ms".into(),
            value: 30.0,
        });
    }
    measurements
}

#[test]
fn window_startup_samples_and_summaries_are_required_for_receipts_and_cache() {
    use crate::evidence::{EvidenceMeasurement, EvidenceResult};
    let group = ResourceModule::Window;
    let check = |result: &EvidenceResult, expected_error: Option<&str>| {
        let document = document(group, result);
        let value = crate::release::json::parse(&document).unwrap();
        for outcome in [
            validate_receipt(&document, group),
            diagnostic::Unit::Group(group)
                .validate(&value.field("results").unwrap().array().unwrap()[0]),
        ] {
            if let Some(expected_error) = expected_error {
                let error = outcome.unwrap_err();
                assert!(error.contains(expected_error), "{error}");
            } else {
                outcome.unwrap();
            }
        }
    };
    for full in [false, true] {
        let valid = resource_result(group, full);
        check(&valid, None);
        let mut missing = valid.clone();
        missing
            .measurements
            .retain(|metric| !metric.name.contains("startup_to_paper"));
        check(&missing, Some("window startup observation"));

        for (name, unit, value, error) in [
            (
                "window.run_1.startup_to_paper",
                "ms",
                -1.0,
                "window startup observation",
            ),
            (
                "window.run_1.startup_to_paper",
                "seconds",
                10.0,
                "window startup observation",
            ),
            (
                "window.run_6.startup_to_paper",
                "ms",
                10.0,
                "unexpected window startup",
            ),
            (
                "window.startup_to_paper.max",
                "ms",
                999.0,
                "startup_to_paper.max",
            ),
            (
                "window.startup_to_paper.median",
                "ms",
                999.0,
                "startup_to_paper.median",
            ),
            (
                "window.startup_to_paper.p95",
                "ms",
                999.0,
                "startup_to_paper.p95",
            ),
        ] {
            let mut invalid = valid.clone();
            invalid.measurements.retain(|metric| metric.name != name);
            invalid.measurements.push(EvidenceMeasurement {
                name: name.into(),
                unit: unit.into(),
                value,
            });
            check(&invalid, Some(error));
        }
        if full {
            let mut missing_median = valid.clone();
            missing_median
                .measurements
                .retain(|metric| metric.name != "window.startup_to_paper.median");
            check(&missing_median, Some("startup_to_paper.median"));
        }
    }
}

pub(crate) fn document(group: ResourceModule, result: &crate::evidence::EvidenceResult) -> String {
    let base = crate::evidence::render_json(
        &"a".repeat(40),
        false,
        None,
        Some(&"c".repeat(64)),
        "phase-14",
        std::slice::from_ref(result),
        None,
    )
    .replace(
        "\"qualification_environment\":null",
        "\"qualification_environment\":{\"status\":\"VALID\"}",
    );
    format!(
        "{{\"resource_protocol\":{RESOURCE_PROTOCOL},\"resource_group\":\"{}\",{}",
        group.name(),
        &base[1..]
    )
}

#[test]
fn receipt_keeps_the_same_idle_cpu_boundary_as_the_integer_gate() {
    use std::time::Duration;

    let group = ResourceModule::SourcePreview;
    for processors in [28, 37] {
        let budget = Duration::from_millis(60 * processors as u64);
        for nanos in [0, 100] {
            let cpu = readings::IdleCpu::new(budget + Duration::from_nanos(nanos), processors);
            let mut result = limit_resource_result(group);
            for metric in result
                .measurements
                .iter_mut()
                .chain(
                    result
                        .samples
                        .iter_mut()
                        .flat_map(|sample| &mut sample.measurements),
                )
                .filter(|metric| metric.unit == "percent")
            {
                metric.value = cpu.percent();
            }
            let verdict = validate_receipt(&document(group, &result), group);
            if nanos == 0 {
                verdict.unwrap();
            } else {
                assert!(verdict.unwrap_err().contains("idle_cpu_max exceeded"));
            }
        }
    }
}

#[test]
fn complete_coverage_rejects_missing_duplicate_wrong_count_and_foreign_group() {
    for group in GROUPS {
        let result = valid_resource_result(group);
        validate_receipt(&document(group, &result), group).unwrap();
        let mut missing = result.clone();
        missing.measurements.remove(0);
        assert!(validate_receipt(&document(group, &missing), group).is_err());
        let mut duplicate = result.clone();
        duplicate
            .measurements
            .push(duplicate.measurements[0].clone());
        assert!(validate_receipt(&document(group, &duplicate), group).is_err());
        let mut count = result.clone();
        count.measurements[0].value = 1.0;
        assert!(validate_receipt(&document(group, &count), group).is_err());
    }
    let window = valid_resource_result(ResourceModule::Window);
    assert!(
        validate_receipt(
            &document(ResourceModule::Window, &window),
            ResourceModule::Math
        )
        .is_err()
    );
}

#[test]
fn complete_coverage_rejects_missing_raw_samples_and_gates() {
    for group in GROUPS {
        let mut result = valid_resource_result(group);
        result.samples.clear();
        assert!(
            validate_receipt(&document(group, &result), group).is_err(),
            "{group:?} accepted no samples"
        );
        let mut result = valid_resource_result(group);
        result.gates.clear();
        assert!(
            validate_receipt(&document(group, &result), group).is_err(),
            "{group:?} accepted no gates"
        );
    }
}

#[test]
fn resource_observations_reject_duplicate_runs_wrong_statistics_units_and_false_aliases() {
    let group = ResourceModule::Math;
    let valid = valid_resource_result(group);
    for change in 0..5 {
        let mut result = valid.clone();
        match change {
            0 => result.samples[1].run = result.samples[0].run,
            1 => result.samples[0].measurements[0].value += 1.0,
            2 => result.samples[0].measurements[0].unit = "percent".into(),
            3 => result.samples[0].shared_from = Some("preview-1-math".into()),
            _ => result.samples[0].shared_from = Some("source".into()),
        }
        assert!(
            validate_receipt(&document(group, &result), group).is_err(),
            "mutation {change}"
        );
    }
    let mut aliased = valid.clone();
    for sample in &mut aliased.samples {
        if sample.cohort == "source-20-math-lazy" {
            sample.shared_from = Some("source".into());
        }
    }
    validate_receipt(&document(group, &aliased), group).unwrap();
}

#[test]
fn existing_resource_gates_reject_over_limit_observations_and_changed_limits() {
    for group in GROUPS {
        let valid = limit_resource_result(group);
        validate_receipt(&document(group, &valid), group).unwrap();
        for gate in required_gates(group) {
            let mut over = valid.clone();
            let excess = gate.value + 1.0;
            if let Some(stress) = gate.metric.strip_suffix("growth") {
                for measurement in &mut over.measurements {
                    if measurement.name == format!("{stress}after") {
                        // The readings must still add up, or they are refused for that instead.
                        let before = format!("{stress}before");
                        let before = valid.measurements.iter().find(|m| m.name == before);
                        measurement.value = before.unwrap().value + excess;
                    } else if measurement.name == gate.metric {
                        measurement.value = excess;
                    }
                }
            } else {
                let (name, metric) = gate.metric.rsplit_once('.').unwrap();
                let raw = metric.strip_suffix("_max").unwrap();
                for sample in &mut over.samples {
                    if sample.cohort == name {
                        sample
                            .measurements
                            .iter_mut()
                            .find(|m| m.name == raw)
                            .unwrap()
                            .value = excess;
                    }
                }
                for value in &mut over.measurements {
                    if value.name.starts_with(&format!("{name}.{raw}_")) {
                        value.value = excess;
                    }
                }
            }
            let error = validate_receipt(&document(group, &over), group).unwrap_err();
            assert!(error.contains("exceeded"), "{}: {error}", gate.metric);
        }
        let mut wrong = valid.clone();
        wrong.gates[0].value += 1.0;
        assert!(validate_receipt(&document(group, &wrong), group).is_err());
    }
    let group = ResourceModule::Zoom;
    let mut negative_growth = valid_resource_result(group);
    negative_growth
        .measurements
        .iter_mut()
        .find(|m| m.name == "zoom_cycles.private_growth")
        .unwrap()
        .value = -1024.0;
    validate_receipt(&document(group, &negative_growth), group).unwrap();
}
