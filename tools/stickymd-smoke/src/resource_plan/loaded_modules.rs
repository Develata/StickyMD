//! The loaded module count of the measured process: in each sample, and around a stress procedure.
//! It has no limit. A change around the procedure says that a module was loaded or unloaded
//! meanwhile, which the growth readings then include.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-input-method

use super::observations::Measurements;
use crate::evidence::EvidenceMeasurement;

/// The count's name in each sample.
pub(crate) const METRIC: &str = "loaded_modules";
pub(crate) const WINDOW_STRESS: &str = "window.stress";
pub(crate) const ZOOM_STRESS: &str = "zoom_cycles";

pub(crate) fn measurement(name: String, count: u32) -> EvidenceMeasurement {
    EvidenceMeasurement {
        name,
        unit: "count".into(),
        value: f64::from(count),
    }
}

pub(crate) fn around(procedure: &str, before: u32, after: u32) -> [EvidenceMeasurement; 2] {
    [("before", before), ("after", after)]
        .map(|(stage, count)| measurement(metric(procedure, stage), count))
}

fn metric(procedure: &str, stage: &str) -> String {
    format!("{procedure}.{METRIC}.{stage}")
}

pub(super) fn validate(values: &Measurements<'_>, procedure: &str) -> Result<(), String> {
    for stage in ["before", "after"] {
        require(values, &metric(procedure, stage))?;
    }
    Ok(())
}

/// A running process has at least its own image loaded.
pub(super) fn require(values: &Measurements<'_>, name: &str) -> Result<(), String> {
    match values.get(name) {
        Some(&(value, "count")) if value >= 1.0 && value.fract() == 0.0 => Ok(()),
        _ => Err(format!("missing or invalid module count {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ResourceModule, tests, validate_receipt};
    use super::*;

    fn check(group: ResourceModule, result: &crate::evidence::EvidenceResult) -> bool {
        validate_receipt(&tests::document(group, result), group).is_ok()
    }

    #[test]
    fn every_sample_and_both_sides_of_a_stress_need_a_count() {
        for group in super::super::GROUPS {
            let complete = tests::valid_resource_result(group);
            assert!(check(group, &complete));
            for index in 0..complete.samples.len() {
                let mut missing = complete.clone();
                missing.samples[index]
                    .measurements
                    .retain(|m| m.name != METRIC);
                assert!(!check(group, &missing), "{group:?} sample {index}");
            }
            for value in [0.0, 1.5] {
                let mut wrong = complete.clone();
                let metrics = &mut wrong.samples[0].measurements;
                metrics.iter_mut().find(|m| m.name == METRIC).unwrap().value = value;
                assert!(!check(group, &wrong), "{group:?} {value}");
            }
        }
        for (group, procedure) in [
            (ResourceModule::Window, WINDOW_STRESS),
            (ResourceModule::Zoom, ZOOM_STRESS),
        ] {
            for stage in ["before", "after"] {
                let mut missing = tests::valid_resource_result(group);
                let count = missing.measurements.len();
                let name = metric(procedure, stage);
                missing.measurements.retain(|m| m.name != name);
                assert_eq!(missing.measurements.len(), count - 1);
                assert!(!check(group, &missing), "{name}");
            }
        }
    }

    #[test]
    fn a_count_that_changes_around_the_stress_is_recorded_and_not_refused() {
        let mut result = tests::valid_resource_result(ResourceModule::Zoom);
        let name = metric(ZOOM_STRESS, "after");
        let after = result.measurements.iter_mut().find(|m| m.name == name);
        after.unwrap().value += 14.0;
        assert!(check(ResourceModule::Zoom, &result));
    }
}
