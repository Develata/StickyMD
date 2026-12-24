//! The window stress procedure's growth: recorded, gated and recomputed from its raw readings.
//! plan_ref: docs/plan/10_performance_reliability.md#initial-engineering-targets

use super::observations::Measurements;
use crate::evidence::EvidenceMeasurement;

/// Name, unit and growth limit of each reading, in the order of [`Readings`].
pub(super) const LIMITS: [(&str, &str, u32); 4] = [
    ("private_bytes", "bytes", 8 * 1024 * 1024),
    ("handles", "count", 16),
    ("gdi_objects", "count", 8),
    ("user_objects", "count", 8),
];

/// The readings before or after the procedure, in the order of [`LIMITS`].
pub(crate) type Readings = [u64; LIMITS.len()];

pub(crate) struct Growth {
    pub(crate) metric: String,
    pub(crate) unit: &'static str,
    /// Negative when the procedure ended below its baseline.
    pub(crate) value: f64,
    pub(crate) limit: f64,
}

pub(super) fn growth_metric(name: &str) -> String {
    format!("window.stress.{name}.growth")
}

pub(crate) fn growths(before: Readings, after: Readings) -> Vec<Growth> {
    LIMITS
        .iter()
        .zip(before.into_iter().zip(after))
        .map(|(&(name, unit, limit), (before, after))| Growth {
            metric: growth_metric(name),
            unit,
            value: after as f64 - before as f64,
            limit: f64::from(limit),
        })
        .collect()
}

/// The readings and their growth, as the receipt records them.
pub(crate) fn measurements(before: Readings, after: Readings) -> Vec<EvidenceMeasurement> {
    let raw = LIMITS.iter().zip(before.into_iter().zip(after)).flat_map(
        |(&(name, unit, _), (before, after))| {
            [("before", before), ("after", after)].map(|(stage, value)| EvidenceMeasurement {
                name: format!("window.stress.{name}.{stage}"),
                unit: unit.into(),
                value: value as f64,
            })
        },
    );
    let growth = growths(before, after)
        .into_iter()
        .map(|growth| EvidenceMeasurement {
            name: growth.metric,
            unit: growth.unit.into(),
            value: growth.value,
        });
    raw.chain(growth).collect()
}

/// The growth must be the difference of the recorded readings; `observations` checks its gate.
pub(super) fn validate(values: &Measurements<'_>) -> Result<(), String> {
    for (name, unit, _) in LIMITS {
        let read = |stage: &str| {
            let metric = format!("window.stress.{name}.{stage}");
            values
                .get(metric.as_str())
                .filter(|(_, actual)| *actual == unit)
                .map(|(value, _)| *value)
                .ok_or_else(|| format!("missing window stress reading {metric}"))
        };
        let (before, after) = (read("before")?, read("after")?);
        if [before, after]
            .iter()
            .any(|value| *value < 0.0 || value.fract() != 0.0)
            || read("growth")? != after - before
        {
            return Err(format!("inconsistent window stress readings of {name}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{ResourceModule, tests, validate_receipt};
    use super::*;

    const BEFORE: Readings = [16_408_576, 435, 19, 29];

    fn receipt(before: Readings, after: Readings) -> crate::evidence::EvidenceResult {
        let mut result = tests::valid_resource_result(ResourceModule::Window);
        result.measurements.retain(|m| {
            !LIMITS
                .iter()
                .any(|(name, ..)| m.name.starts_with(&format!("window.stress.{name}.")))
        });
        result.measurements.extend(measurements(before, after));
        result
    }

    fn check(result: &crate::evidence::EvidenceResult) -> Result<(), String> {
        let group = ResourceModule::Window;
        validate_receipt(&tests::document(group, result), group)
    }

    #[test]
    fn growth_up_to_each_limit_and_a_shrinking_process_are_complete() {
        let at_limit = std::array::from_fn(|i| BEFORE[i] + u64::from(LIMITS[i].2));
        check(&receipt(BEFORE, at_limit)).unwrap();
        check(&receipt(BEFORE, [16_000_000, 430, 18, 28])).unwrap();
    }

    #[test]
    fn growth_past_any_limit_is_refused() {
        for index in 0..LIMITS.len() {
            let mut after = BEFORE;
            after[index] += u64::from(LIMITS[index].2) + 1;
            assert!(
                check(&receipt(BEFORE, after))
                    .unwrap_err()
                    .contains("exceeded"),
                "{}",
                LIMITS[index].0
            );
            assert_eq!(
                growths(BEFORE, after)
                    .iter()
                    .filter(|growth| growth.value > growth.limit)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn a_missing_reading_a_missing_gate_or_a_growth_that_does_not_add_up_is_refused() {
        let complete = receipt(BEFORE, BEFORE);
        for measurement in measurements(BEFORE, BEFORE) {
            let mut missing = complete.clone();
            missing.measurements.retain(|m| m.name != measurement.name);
            assert!(check(&missing).is_err(), "{}", measurement.name);
        }
        for (name, _, _) in LIMITS {
            let metric = growth_metric(name);
            let mut ungated = complete.clone();
            ungated.gates.retain(|gate| gate.metric != metric);
            assert!(check(&ungated).is_err(), "{metric}");
            let mut wrong = complete.clone();
            let growth = wrong.measurements.iter_mut().find(|m| m.name == metric);
            growth.unwrap().value = 1.0;
            assert!(check(&wrong).unwrap_err().contains("inconsistent"));
        }
    }
}
