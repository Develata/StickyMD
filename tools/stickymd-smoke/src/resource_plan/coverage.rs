//! Structural coverage checks shared by recording and readiness.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-module-qualification

use super::{CPU_SECONDS, input_method, loaded_modules};
use crate::{
    cli::ResourceModule,
    evidence::EvidenceMeasurement,
    release::json::{self, Value},
};
use std::collections::BTreeMap;

pub(crate) fn cohort_coverage(
    name: &str,
    memory_count: usize,
    cpu_count: usize,
    warmup: u64,
) -> Vec<EvidenceMeasurement> {
    [
        ("memory_samples", memory_count as f64, "count"),
        ("cpu_samples", cpu_count as f64, "count"),
        ("warmup_seconds", warmup as f64, "seconds"),
        (
            "cpu_interval_seconds",
            if cpu_count == 0 {
                0.0
            } else {
                CPU_SECONDS as f64
            },
            "seconds",
        ),
    ]
    .into_iter()
    .map(|(metric, value, unit)| EvidenceMeasurement {
        name: format!("{name}.{metric}"),
        unit: unit.into(),
        value,
    })
    .collect()
}

/// The markers of a group whose cases ran the counts given: the executor records them from the
/// actual sample vectors, and the validation counts the samples.
pub(super) fn coverage_measurements(
    group: ResourceModule,
    runs: impl Fn(&str) -> usize,
) -> Vec<EvidenceMeasurement> {
    group
        .cohorts()
        .iter()
        .flat_map(|(name, cpu, warmup)| {
            let runs = runs(name);
            cohort_coverage(name, runs, if *cpu { runs } else { 0 }, *warmup)
        })
        .collect()
}

/// The runs per case were always five in protocol 1; protocol 2 ends quiet cases after two;
/// protocol 3 records the input method and the loaded modules.
pub(crate) const RESOURCE_PROTOCOL: u64 = 3;

/// How many observations each case has; `observations` checks that the count is the due one.
fn sample_counts(result: &Value) -> Result<BTreeMap<&str, usize>, String> {
    let mut counts = BTreeMap::new();
    for sample in result.field("samples")?.array()? {
        *counts.entry(sample.field("cohort")?.string()?).or_insert(0) += 1;
    }
    Ok(counts)
}

pub(crate) fn validate_receipt(document: &str, group: ResourceModule) -> Result<(), String> {
    validate_receipt_value(&json::parse(document)?, group)
}

/// The same checks over an already strictly parsed receipt.
pub(crate) fn validate_receipt_value(root: &Value, group: ResourceModule) -> Result<(), String> {
    if root.field("schema_version")?.unsigned()? != 3
        || root.field("resource_protocol")?.unsigned()? != RESOURCE_PROTOCOL
        || root.field("resource_group")?.string()? != group.name()
        || root.field("suite")?.string()? != "phase-14"
        || root.field("worktree_dirty")? != &Value::Bool(false)
        || root
            .field("qualification_environment")?
            .field("status")?
            .string()?
            != "VALID"
    {
        return Err(format!(
            "{} resource receipt has incompatible scope/protocol",
            group.name()
        ));
    }
    let results = root.field("results")?.array()?;
    if results.len() != 1 {
        return Err("resource receipt must contain one result".into());
    }
    validate_group_result(&results[0], group)?;
    // A diagnostic may run under any input method, a formal receipt may not.
    match input_method::refusal(&input_method::of_result(&results[0])?) {
        Some(refused) => Err(refused),
        None => Ok(()),
    }
}

pub(crate) fn validate_group_result(result: &Value, group: ResourceModule) -> Result<(), String> {
    if result.field("id")?.string()? != group.task_label()
        || result.field("status")?.string()? != "PASSED"
    {
        return Err(format!(
            "{} resource receipt is not one complete successful group",
            group.name()
        ));
    }
    crate::evidence::require_no_owners(result)?;
    input_method::of_result(result)?;
    let values = super::observations::measurements(result.field("measurements")?)?;
    let counts = sample_counts(result)?;
    let runs = |name: &str| counts.get(name).copied().unwrap_or(0);
    for expected in coverage_measurements(group, runs) {
        if values.get(expected.name.as_str()) != Some(&(expected.value, expected.unit.as_str())) {
            return Err(format!(
                "{} missing or invalid required cohort measurement {}",
                group.name(),
                expected.name
            ));
        }
    }
    if group == ResourceModule::Window {
        super::window_comparison::validate_facts(&values, &runs)?;
        for run in 1..=runs("hidden-to-tray") {
            let name = format!("hidden-to-tray.run_{run}.fixture_bytes");
            if values.get(name.as_str()) != Some(&(20_480.0, "bytes")) {
                return Err(format!("missing or invalid restored window fixture {name}"));
            }
        }
        require(&values, "window.stress_completed", "count")?;
        if values["window.stress_completed"].0 != 1.0 {
            return Err("window stress is incomplete".into());
        }
        super::window_stress::validate(&values)?;
        loaded_modules::validate(&values, loaded_modules::WINDOW_STRESS)?;
    }
    if group == ResourceModule::Zoom {
        require(&values, "zoom_cycles.private_growth", "bytes")?;
        loaded_modules::validate(&values, loaded_modules::ZOOM_STRESS)?;
    }
    for case in group.cases() {
        super::saturation::validate(&values, *case, runs(case.label))?;
    }
    super::observations::validate(result, group, &values)?;
    if group == ResourceModule::Window {
        validate_window_startup(&values, runs(super::early_stop::WINDOW_STATES[0]))?;
    }
    Ok(())
}

fn validate_window_startup(
    values: &super::observations::Measurements<'_>,
    runs: usize,
) -> Result<(), String> {
    let mut samples = Vec::with_capacity(runs);
    for run in 1..=runs {
        let name = format!("window.run_{run}.startup_to_paper");
        match values.get(name.as_str()) {
            Some(&(value, "ms")) if value >= 0.0 => samples.push(value),
            _ => {
                return Err(format!(
                    "missing or invalid window startup observation {name}"
                ));
            }
        }
    }
    if values
        .keys()
        .filter(|name| name.starts_with("window.run_") && name.ends_with(".startup_to_paper"))
        .count()
        != runs
    {
        return Err("unexpected window startup observation outside the completed runs".into());
    }
    samples.sort_by(f64::total_cmp);
    for (name, expected) in [
        (
            "window.startup_to_paper.max",
            Some((samples[runs - 1], "ms")),
        ),
        (
            "window.startup_to_paper.median",
            (runs == super::REPETITIONS).then(|| (samples[runs / 2], "ms")),
        ),
        ("window.startup_to_paper.p95", None),
    ] {
        if values.get(name).copied() != expected {
            return Err(format!("{name} differs from its {runs} raw observations"));
        }
    }
    Ok(())
}

fn require(values: &BTreeMap<&str, (f64, &str)>, name: &str, unit: &str) -> Result<(), String> {
    if values.get(name).is_some_and(|(_, actual)| *actual == unit) {
        Ok(())
    } else {
        Err(format!(
            "missing required resource measurement {name} ({unit})"
        ))
    }
}
