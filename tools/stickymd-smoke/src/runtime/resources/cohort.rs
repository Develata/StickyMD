//! Capture each complete sample before checking an irreversible any/max gate.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-module-qualification

use super::{super::*, Observer, Output, reading::Reading};
use crate::resource_plan::{
    early_stop::{self, EARLY_RUNS},
    loaded_modules,
};

pub(super) struct Cohort {
    label: String,
    warmup_seconds: u64,
    /// The private working set limit, for a case that has one.
    limit: Option<u64>,
    measures_cpu: bool,
    memory: Vec<process_metrics::MemorySample>,
    cpu: Vec<f64>,
}

impl Cohort {
    pub(super) fn new(
        label: &str,
        warmup_seconds: u64,
        limit: Option<u64>,
        measures_cpu: bool,
    ) -> Self {
        Self {
            label: label.into(),
            warmup_seconds,
            limit,
            measures_cpu,
            memory: Vec::new(),
            cpu: Vec::new(),
        }
    }

    pub(super) fn memory(&mut self, output: &mut Output, reading: Reading) -> Result<(), String> {
        let sample = reading.memory;
        self.memory.push(sample);
        output.samples.push(EvidenceSample {
            cohort: self.label.clone(),
            run: self.memory.len(),
            shared_from: None,
            measurements: [
                ("private_working_set", sample.private_working_set_bytes),
                ("private_bytes", sample.private_bytes),
                ("peak_working_set", sample.peak_working_set_bytes),
                ("peak_private_bytes", sample.peak_private_bytes),
            ]
            .into_iter()
            .map(|(name, value)| EvidenceMeasurement {
                name: name.into(),
                unit: "bytes".into(),
                value: value as f64,
            })
            .chain([loaded_modules::measurement(
                loaded_modules::METRIC.into(),
                reading.loaded_modules,
            )])
            .collect(),
        });
        if let Some(limit) = self.limit {
            check_max(
                output,
                &format!("{}.private_working_set_max", self.label),
                sample.private_working_set_bytes as f64,
                limit as f64,
                "bytes",
                "docs/plan/10_performance_reliability.md#initial-engineering-targets",
            )?;
        }
        Ok(())
    }

    // Call only after measure_idle_cpu has completed its entire 60-second window.
    pub(super) fn cpu(&mut self, output: &mut Output, reading: &IdleCpu) -> Result<(), String> {
        let value = reading.percent();
        self.cpu.push(value);
        let sample = output
            .samples
            .iter_mut()
            .rev()
            .find(|sample| sample.cohort == self.label && sample.run == self.cpu.len())
            .ok_or_else(|| {
                format!(
                    "{} CPU sample is missing its memory observation",
                    self.label
                )
            })?;
        sample.measurements.push(EvidenceMeasurement {
            name: "idle_cpu".into(),
            unit: "percent".into(),
            value,
        });
        let metric = format!("{}.idle_cpu_max", self.label);
        record_max_gate(
            output,
            &metric,
            IDLE_CPU_PERCENT_LIMIT,
            "percent",
            "docs/plan/10_performance_reliability.md#initial-engineering-targets",
        );
        if reading.exceeds_limit() {
            return Err(format!(
                "{metric} observed {value} percent exceeds {IDLE_CPU_PERCENT_LIMIT} percent; stopping resource sampling"
            ));
        }
        Ok(())
    }

    /// Whether every reading of run `run` (from 0) that has a hard limit was quiet; an unfinished
    /// run is not.
    fn quiet(&self, run: usize) -> bool {
        let memory = self.memory.get(run).is_some_and(|sample| {
            self.limit.is_none_or(|limit| {
                early_stop::quiet(sample.private_working_set_bytes as f64, limit as f64)
            })
        });
        let cpu = !self.measures_cpu
            || self
                .cpu
                .get(run)
                .is_some_and(|value| early_stop::quiet(*value, IDLE_CPU_PERCENT_LIMIT));
        memory && cpu
    }

    /// `required` is the unit's [`runs_required`].
    pub(super) fn finish(&self, output: &mut Output, required: usize) -> Result<(), String> {
        output
            .measurements
            .extend(crate::resource_plan::cohort_coverage(
                &self.label,
                self.memory.len(),
                self.cpu.len(),
                self.warmup_seconds,
            ));
        // Partial failures carry raw observations/counts, not full-cohort statistics.
        if self.memory.len() == required {
            output
                .measurements
                .extend(memory_measurements(&self.label, &self.memory));
        }
        if self.cpu.len() == required {
            output
                .measurements
                .extend(cpu_measurements(&self.label, &self.cpu));
        }
        if self.memory.len() == required && (!self.measures_cpu || self.cpu.len() == required) {
            print_resource_summary(&self.label, &self.memory, &self.cpu)?;
        }
        Ok(())
    }
}

/// The runs the cases of one stop unit must have, from the runs made so far (plan 11
/// #resource-early-stop).
pub(super) fn runs_required(unit: &[&Cohort]) -> usize {
    let first: Vec<bool> = (0..EARLY_RUNS)
        .map(|run| unit.iter().all(|cohort| cohort.quiet(run)))
        .collect();
    early_stop::runs_required(&first, RESOURCE_REPETITIONS)
}

/// Whether the unit's run `repetition` (from 0) is due.
pub(super) fn due(unit: &[&Cohort], repetition: usize) -> bool {
    repetition < EARLY_RUNS || repetition < runs_required(unit)
}

/// Charge extra waits when the second run finishes, before another unit may run.
pub(super) fn extend_after_second_run(
    unit: &[&Cohort],
    completed: usize,
    run_wait_seconds: u64,
    observer: &mut dyn Observer,
) {
    if completed == EARLY_RUNS {
        let extra_runs = runs_required(unit) - EARLY_RUNS;
        if extra_runs > 0 {
            observer.extended(extra_runs as u64 * run_wait_seconds);
        }
    }
}

pub(super) fn check_max(
    output: &mut Output,
    metric: &str,
    observed: f64,
    limit: f64,
    unit: &str,
    source: &str,
) -> Result<(), String> {
    record_max_gate(output, metric, limit, unit, source);
    if !observed.is_finite() || observed > limit {
        Err(format!(
            "{metric} observed {observed} {unit} exceeds {limit} {unit}; stopping resource sampling"
        ))
    } else {
        Ok(())
    }
}

fn record_max_gate(output: &mut Output, metric: &str, limit: f64, unit: &str, source: &str) {
    if !output.gates.iter().any(|gate| gate.metric == metric) {
        output.gates.push(EvidenceGate {
            metric: metric.into(),
            comparator: "<=".into(),
            value: limit,
            unit: unit.into(),
            source: source.into(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpu_at_percent(percent: f64) -> IdleCpu {
        IdleCpu::new(Duration::from_secs_f64(percent * 0.6), 1)
    }

    fn memory(bytes: u64) -> Reading {
        Reading {
            memory: process_metrics::MemorySample {
                private_working_set_bytes: bytes,
                private_bytes: bytes + 1,
                peak_working_set_bytes: bytes + 2,
                peak_private_bytes: bytes + 3,
            },
            loaded_modules: 78,
        }
    }

    #[derive(Default)]
    struct Budget(u64);
    impl Observer for Budget {
        fn stage(&mut self, _: &str, _: usize, _: &str, _: u64) -> Result<(), String> {
            Ok(())
        }
        fn waited(&mut self, _: u64) {}
        fn extended(&mut self, seconds: u64) {
            self.0 += seconds;
        }
        fn checkpoint(&mut self, _: crate::evidence::EvidenceResult) -> Result<(), String> {
            Ok(())
        }
    }

    fn collect_cpu(values: &[f64]) -> Output {
        let mut output = Output::default();
        let mut cohort = Cohort::new("source", RESOURCE_WARMUP.as_secs(), None, true);
        let mut budget = Budget::default();
        let result = (|| {
            for (repetition, &value) in values.iter().enumerate() {
                if !due(&[&cohort], repetition) {
                    break;
                }
                cohort.memory(&mut output, memory(1024))?;
                cohort.cpu(&mut output, &cpu_at_percent(value))?;
                extend_after_second_run(&[&cohort], repetition + 1, 90, &mut budget);
            }
            Ok::<_, String>(())
        })();
        cohort
            .finish(&mut output, runs_required(&[&cohort]))
            .unwrap();
        output.failure = result.err();
        output
    }

    fn value(output: &Output, name: &str) -> f64 {
        output
            .measurements
            .iter()
            .find(|m| m.name == name)
            .unwrap()
            .value
    }

    #[test]
    fn interleaved_units_charge_their_extension_before_the_next_unit_runs() {
        let mut budget = Budget::default();
        let mut output = Output::default();
        let mut units =
            ["source", "preview", "split"].map(|label| Cohort::new(label, 30, None, true));
        for repetition in 0..RESOURCE_REPETITIONS {
            for (index, unit) in units.iter_mut().enumerate() {
                if !due(&[unit], repetition) {
                    continue;
                }
                unit.memory(&mut output, memory(1024)).unwrap();
                let cpu = if index == 0 && repetition == 1 {
                    0.08
                } else {
                    0.01
                };
                unit.cpu(&mut output, &cpu_at_percent(cpu)).unwrap();
                extend_after_second_run(&[unit], repetition + 1, 90, &mut budget);
                assert_eq!(budget.0, if repetition == 0 { 0 } else { 270 });
            }
        }
        assert_eq!(units.map(|unit| unit.cpu.len()), [5, 2, 2]);
    }

    #[test]
    fn cpu_failure_stops_at_the_first_complete_over_limit_sample_and_keeps_it() {
        for (values, expected) in [
            ([0.11, 0.0, 0.0, 0.0, 0.0], 1),
            ([0.05, 0.11, 0.0, 0.0, 0.0], 2),
            ([0.05, 0.08, 0.05, 0.05, 0.11], 5),
        ] {
            let output = collect_cpu(&values);
            assert!(output.failure.as_ref().unwrap().contains("0.11"));
            assert_eq!(output.samples.len(), expected);
            assert_eq!(value(&output, "source.memory_samples"), expected as f64);
            assert_eq!(value(&output, "source.cpu_samples"), expected as f64);
            assert_eq!(value(&output, "source.cpu_interval_seconds"), 60.0);
            assert_eq!(value(&output, "source.warmup_seconds"), 30.0);
            let last = output.samples.last().unwrap();
            assert_eq!(last.run, expected);
            assert_eq!(last.measurements.last().unwrap().value, 0.11);
            assert_eq!(output.gates.len(), 1);
            assert_eq!(output.gates[0].value, 0.1);
            if expected < 5 {
                assert!(!output.measurements.iter().any(|m| m.name.ends_with("p95")));
            }
        }
    }

    #[test]
    fn passing_at_the_cpu_boundary_keeps_all_five_samples_and_original_statistics() {
        let output = collect_cpu(&[0.1; RESOURCE_REPETITIONS]);
        assert!(output.failure.is_none());
        assert_eq!(output.samples.len(), 5);
        assert_eq!(value(&output, "source.cpu_samples"), 5.0);
        assert_eq!(value(&output, "source.idle_cpu_max"), 0.1);
        assert_eq!(value(&output, "source.idle_cpu_p95"), 0.1);
        assert_eq!(value(&output, "source.private_working_set_max"), 1024.0);
    }

    #[test]
    fn two_quiet_runs_end_the_case_with_a_maximum_and_no_median_or_p95() {
        let output = collect_cpu(&[0.07, 0.01, 0.11, 0.0, 0.0]);
        assert!(output.failure.is_none());
        assert_eq!(output.samples.len(), 2);
        assert_eq!(value(&output, "source.cpu_samples"), 2.0);
        assert_eq!(value(&output, "source.idle_cpu_max"), 0.07);
        assert!(
            !output
                .measurements
                .iter()
                .any(|m| { m.name.ends_with("_median") || m.name.ends_with("_p95") })
        );
    }

    #[test]
    fn a_unit_ends_early_only_when_all_its_cases_are_quiet() {
        let mut output = Output::default();
        let mut visible = Cohort::new("visible-source", 30, None, true);
        let mut hidden = Cohort::new("hidden-to-tray", 30, Some(100), true);
        for bytes in [70, 71] {
            visible.memory(&mut output, memory(1024)).unwrap();
            visible.cpu(&mut output, &cpu_at_percent(0.0)).unwrap();
            hidden.memory(&mut output, memory(bytes)).unwrap();
            hidden.cpu(&mut output, &cpu_at_percent(0.0)).unwrap();
        }
        assert_eq!(runs_required(&[&visible]), 2);
        assert_eq!(runs_required(&[&visible, &hidden]), 5);
        // A run whose CPU is still missing is not a quiet one.
        let mut partial = Cohort::new("split", 30, None, true);
        for _ in 0..2 {
            partial.memory(&mut output, memory(1)).unwrap();
        }
        assert_eq!(runs_required(&[&partial]), 5);
    }

    #[test]
    fn memory_max_gates_keep_the_failing_observation_and_accept_equality() {
        for (label, limit) in [
            ("source", 40 * 1024 * 1024),
            ("preview", 52 * 1024 * 1024),
            ("split", 64 * 1024 * 1024),
            ("hidden-to-tray", HIDDEN_PRIVATE_WORKING_SET_LIMIT),
            ("split-zoom-50", 64 * 1024 * 1024),
        ] {
            let mut output = Output::default();
            let mut cohort = Cohort::new(label, 30, Some(limit), false);
            cohort.memory(&mut output, memory(limit)).unwrap();
            assert!(cohort.memory(&mut output, memory(limit + 1)).is_err());
            cohort
                .finish(&mut output, runs_required(&[&cohort]))
                .unwrap();
            assert_eq!(output.samples.len(), 2);
            assert_eq!(output.samples[1].measurements[0].value, (limit + 1) as f64);
            assert_eq!(value(&output, &format!("{label}.memory_samples")), 2.0);
            assert_eq!(value(&output, &format!("{label}.cpu_samples")), 0.0);
        }
    }

    #[test]
    fn growth_gate_allows_a_decrease_but_rejects_more_than_eight_mib() {
        let mut output = Output::default();
        let limit = ZOOM_RESOURCE_PRIVATE_GROWTH_LIMIT as f64;
        for growth in [-1024.0, 0.0, limit] {
            check_max(
                &mut output,
                "zoom_cycles.private_growth",
                growth,
                limit,
                "bytes",
                "existing zoom harness limit",
            )
            .unwrap();
        }
        assert!(
            check_max(
                &mut output,
                "zoom_cycles.private_growth",
                limit + 1.0,
                limit,
                "bytes",
                "existing zoom harness limit",
            )
            .is_err()
        );
    }
}
