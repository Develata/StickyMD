//! Negative controls of the early stop on whole receipts: the run count is derived again from the
//! raw samples, so neither a shortened nor a padded case passes.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-early-stop

use super::tests::{document, valid_resource_result};
use super::*;
use crate::evidence::{EvidenceMeasurement, EvidenceResult};

/// `result` with `case` measured once per reading (private working set, idle CPU) and the
/// statistics that belong to that many runs.
fn with_runs(result: &EvidenceResult, case: &str, readings: &[(f64, f64)]) -> EvidenceResult {
    let mut result = result.clone();
    let template = result
        .samples
        .iter()
        .find(|sample| sample.cohort == case)
        .unwrap()
        .clone();
    result.samples.retain(|sample| sample.cohort != case);
    for (index, &(memory, cpu)) in readings.iter().enumerate() {
        let mut sample = template.clone();
        sample.run = index + 1;
        for metric in &mut sample.measurements {
            match metric.name.as_str() {
                "private_working_set" => metric.value = memory,
                "idle_cpu" => metric.value = cpu,
                _ => {}
            }
        }
        result.samples.push(sample);
    }
    result.measurements.retain(|metric| {
        metric.name.strip_prefix(case).is_none_or(|rest| {
            !["_median", "_p95", "_max"]
                .iter()
                .any(|end| rest.ends_with(end))
        })
    });
    for metric in &mut result.measurements {
        if metric.name == format!("{case}.memory_samples")
            || metric.name == format!("{case}.cpu_samples")
        {
            metric.value = readings.len() as f64;
        }
    }
    for name in ["private_working_set", "private_bytes", "idle_cpu"] {
        let mut values: Vec<(f64, String)> = result
            .samples
            .iter()
            .filter(|sample| sample.cohort == case)
            .flat_map(|sample| &sample.measurements)
            .filter(|metric| metric.name == name)
            .map(|metric| (metric.value, metric.unit.clone()))
            .collect();
        values.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (max, unit) = values.last().cloned().unwrap();
        let mut push = |statistic: &str, value: f64| {
            result.measurements.push(EvidenceMeasurement {
                name: format!("{case}.{name}_{statistic}"),
                unit: unit.clone(),
                value,
            });
        };
        push("max", max);
        if values.len() == REPETITIONS {
            push("median", values[REPETITIONS / 2].0);
            if name == "idle_cpu" {
                push("p95", max);
            }
        }
    }
    result
}

const QUIET: (f64, f64) = (1024.0, 0.0);
/// The hard limit of `source`, in bytes.
const LIMIT: f64 = 40.0 * 1024.0 * 1024.0;

#[test]
fn a_receipt_has_exactly_the_runs_its_first_two_make_due() {
    let group = ResourceModule::SourcePreview;
    let valid = valid_resource_result(group);
    let (line, over) = (0.7 * LIMIT, 0.7 * LIMIT + 1.0);
    let check = |readings: &[(f64, f64)]| {
        validate_receipt(
            &document(group, &with_runs(&valid, "source", readings)),
            group,
        )
    };
    check(&[QUIET; 2]).unwrap();
    // Exactly 70% still ends early.
    check(&[(line, 0.07); 2]).unwrap();
    // One reading slightly over, in either run and either metric, makes five due.
    for loud in [
        [(over, 0.0), QUIET],
        [QUIET, (over, 0.0)],
        [(1024.0, 0.0701), QUIET],
        [QUIET, (1024.0, 0.0701)],
    ] {
        let error = check(&loud).unwrap_err();
        assert!(error.contains("make 5 due"), "{loud:?}: {error}");
        check(&[loud[0], loud[1], QUIET, QUIET, QUIET]).unwrap();
        for count in 3..5 {
            let mut readings = loud.to_vec();
            readings.resize(count, QUIET);
            assert!(check(&readings).is_err(), "{loud:?} {count}");
        }
    }
    // A quiet case cannot be padded to five, whether or not a later run was loud.
    for later in [QUIET, (over, 0.0)] {
        let error = check(&[QUIET, QUIET, later, QUIET, QUIET]).unwrap_err();
        assert!(error.contains("make 2 due"), "{error}");
    }
    let error = check(&[QUIET]).unwrap_err();
    assert!(error.contains("make 5 due"), "{error}");
}

#[test]
fn a_run_over_the_hard_limit_never_passes_whatever_the_count() {
    let group = ResourceModule::SourcePreview;
    let valid = valid_resource_result(group);
    for reading in [(LIMIT + 1.0, 0.0), (1024.0, 0.11)] {
        for count in [2, 5] {
            let mut readings = vec![reading];
            readings.resize(count, QUIET);
            let result = with_runs(&valid, "source", &readings);
            let error = validate_receipt(&document(group, &result), group).unwrap_err();
            let reason = if count == 5 { "exceeded" } else { "make 5 due" };
            assert!(error.contains(reason), "{reading:?} {count}: {error}");
        }
    }
}

#[test]
fn a_two_run_case_reports_no_median_or_p95_and_needs_every_gated_reading() {
    let group = ResourceModule::SourcePreview;
    let valid = valid_resource_result(group);
    for (statistic, unit, value) in [
        ("private_working_set_median", "bytes", 1024.0),
        ("idle_cpu_median", "percent", 0.0),
        ("idle_cpu_p95", "percent", 0.0),
    ] {
        let mut result = valid.clone();
        result.measurements.push(EvidenceMeasurement {
            name: format!("source.{statistic}"),
            unit: unit.into(),
            value,
        });
        let error = validate_receipt(&document(group, &result), group).unwrap_err();
        assert!(error.contains(statistic), "{error}");
    }
    for missing in ["private_working_set", "idle_cpu"] {
        let mut result = valid.clone();
        let sample = result
            .samples
            .iter_mut()
            .find(|sample| sample.cohort == "source" && sample.run == 2)
            .unwrap();
        sample.measurements.retain(|metric| metric.name != missing);
        assert!(
            validate_receipt(&document(group, &result), group).is_err(),
            "{missing}"
        );
    }
}

/// The three states share one process: one loud state makes five runs due for all of them.
#[test]
fn the_window_states_stop_together() {
    let group = ResourceModule::Window;
    let valid = valid_resource_result(group);
    let quiet = [QUIET; 5];
    let mut loud = quiet;
    loud[1].1 = 0.08;
    let states = |first: &[(f64, f64)], others: &[(f64, f64)]| {
        let [one, two, three] = early_stop::WINDOW_STATES;
        let mut result = with_runs(&valid, one, first);
        result = with_runs(&result, two, others);
        result = with_runs(&result, three, others);
        result.measurements.retain(|metric| {
            !metric.name.ends_with(".fixture_bytes") && !metric.name.contains("startup_to_paper")
        });
        result
            .measurements
            .extend(super::tests::window_startup_measurements(first.len()));
        for run in 1..=others.len() {
            result.measurements.push(EvidenceMeasurement {
                name: format!("hidden-to-tray.run_{run}.fixture_bytes"),
                unit: "bytes".into(),
                value: 20480.0,
            });
        }
        validate_receipt(&document(group, &result), group)
    };
    states(&quiet[..2], &quiet[..2]).unwrap();
    states(&loud, &quiet).unwrap();
    for (first, others) in [
        (&loud[..], &quiet[..2]),
        (&loud[..2], &quiet[..2]),
        (&loud[..2], &quiet[..]),
        (&quiet[..], &quiet[..]),
    ] {
        let error = states(first, others).unwrap_err();
        assert!(error.contains("due"), "{error}");
    }
}

#[test]
fn a_receipt_of_another_protocol_is_refused() {
    let group = ResourceModule::Math;
    let current = document(group, &valid_resource_result(group));
    validate_receipt(&current, group).unwrap();
    // Plan 11 #resource-early-stop names it.
    assert_eq!(RESOURCE_PROTOCOL, 3);
    for protocol in [RESOURCE_PROTOCOL - 1, RESOURCE_PROTOCOL + 1] {
        let other = current.replace(
            &format!("\"resource_protocol\":{RESOURCE_PROTOCOL}"),
            &format!("\"resource_protocol\":{protocol}"),
        );
        assert_ne!(other, current);
        let error = validate_receipt(&other, group).unwrap_err();
        assert!(error.contains("scope/protocol"), "{error}");
    }
}

/// Worked out by hand from the registry. Math alone holds only cases without a limit once its
/// shared ones are taken out, and Images has three of them. The scrolls of Images add 18, 52 and 18
/// seconds a run.
#[test]
fn the_fixed_waits_match_the_registry_by_hand() {
    for (module, minimum, maximum) in [
        (ResourceModule::SourcePreview, 540, 1350),
        (ResourceModule::Math, 180, 180),
        (ResourceModule::Images, 1446, 3345),
        (ResourceModule::Window, 1080, 2700),
        (ResourceModule::Zoom, 1620, 4050),
    ] {
        // What the group adds after the ones before it, whose equal cases it shares.
        let at = GROUPS.iter().position(|group| *group == module).unwrap();
        let added = |wait: fn(&[ResourceModule], bool, Option<&str>) -> u64| {
            wait(&GROUPS[..=at], true, None) - wait(&GROUPS[..at], true, None)
        };
        assert_eq!(added(minimum_wait_seconds), minimum, "{}", module.name());
        assert_eq!(added(maximum_wait_seconds), maximum, "{}", module.name());
    }
    assert_eq!(minimum_wait_seconds(&GROUPS, true, None), 4866);
    assert_eq!(maximum_wait_seconds(&GROUPS, true, None), 11625);
}
