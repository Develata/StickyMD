//! JSON evidence and a short per-scenario summary; incomplete acceptance stays explicit. Schema 8
//! names both byte identities of the bundle, the driver and the VM, takes three samples per run
//! (schema 6), records the view each run's product reported (review F7, schema 7) and may end a
//! quiet scenario after two runs (plan 11 #resource-early-stop), so `mac-ledger record` can keep
//! P16-R01 and P16-R02 for the release gate (plan 11 #phase-16-macos-host).
//! plan_ref: docs/plan/10_performance_reliability.md#macos-gates
//! plan_ref: docs/plan/11_testing_and_release.md#phase-16-macos-host

use super::model::{self, Run, Summary};
use super::rows::{self, Conditions, Reading, RowVerdict};

pub(super) fn quote(value: &str) -> String {
    format!("\"{}\"", crate::evidence::escape_json(value))
}
fn optional(value: Option<impl std::fmt::Display>) -> String {
    value.map_or_else(|| "null".into(), |value| value.to_string())
}

pub(super) struct Evidence {
    pub environment: String,
    /// The system version and display scale the rows are judged under (`10`).
    pub conditions: Conditions,
    pub app_hash: String,
    /// The bundle manifest SHA-256: the release gate binds evidence to both byte identities.
    pub bundle_hash: String,
    /// The product input fingerprint the bundle carries, when `build-app.sh` recorded it.
    pub inputs: Option<String>,
    /// This driver's own executable, so the ledger can tell which driver produced the evidence.
    pub driver: String,
    /// `--wrong-view`: the calibration bad sample, whose evidence mac-ledger never records.
    pub calibration: bool,
    /// True only on the write after the last run: a checkpoint, or a campaign stopped by a failed
    /// cleanup, is never taken for a finished one (mac-ledger records only finished runs).
    pub finished: bool,
    pub fixture_hash: String,
    /// The runs of a scenario that does not end early.
    pub repetitions: usize,
    /// Whether two quiet runs end a scenario (`rows::Repetitions`).
    pub early_stop: bool,
    pub timebase: (u32, u32),
    pub scenarios: Vec<Vec<Run>>,
}

/// A scenario that ended early has a maximum but no median (plan 11 #resource-early-stop).
fn summary(value: Option<Summary>, ended_early: bool) -> String {
    value.map_or_else(
        || "null".into(),
        |s| {
            if ended_early {
                format!("{{\"max\":{}}}", s.max)
            } else {
                format!("{{\"median\":{},\"max\":{}}}", s.median, s.max)
            }
        },
    )
}

fn run_json(run: &Run) -> String {
    let samples = run.samples.iter().map(|s| format!(
        "{{\"elapsed_seconds\":{},\"phys_footprint_bytes\":{},\"user_ticks\":{},\"system_ticks\":{},\"pkg_idle_wakeups\":{},\"interrupt_wakeups\":{}}}",
        s.elapsed_seconds, s.footprint_bytes, s.user_ticks, s.system_ticks, s.pkg_idle_wakeups, s.interrupt_wakeups
    )).collect::<Vec<_>>().join(",");
    let metrics = run.metrics.as_ref().map_or_else(
        || "null".into(),
        |m| {
            format!(
                "{{\"footprint_bytes\":{},\"idle_cpu_percent\":{},\"interrupt_wakeups_per_second\":{},\"idle_wakeups_per_second\":{}}}",
                m.footprint_bytes, m.idle_cpu_percent, m.interrupt_wakeups_per_second, m.idle_wakeups_per_second
            )
        },
    );
    format!(
        "{{\"repetition\":{},\"pid\":{},\"status\":{},\"reason\":{},\"ready_seconds\":{},\"status_item_wait_seconds\":{},\"hidden_seconds\":{},\"exit_observed_seconds\":{},\"exit_status\":{},\"samples\":[{}],\"metrics\":{},\"cleanup_error\":{},\"view\":{}}}",
        run.repetition,
        optional(run.pid),
        quote(run.status),
        quote(&run.reason),
        optional(run.ready_seconds),
        optional(run.status_item_wait_seconds),
        optional(run.hidden_seconds),
        optional(run.exit_seconds),
        optional(run.exit_status.as_deref().map(quote)),
        samples,
        metrics,
        optional(run.cleanup_error.as_deref().map(quote)),
        optional(run.view.as_deref().map(quote))
    )
}

impl Evidence {
    fn repetitions(&self) -> rows::Repetitions {
        rows::Repetitions {
            full: self.repetitions,
            early_stop: self.early_stop,
        }
    }

    /// The runs scenario `index` must have, from the runs it has so far.
    pub fn runs_due(&self, index: usize) -> usize {
        self.judged()
            .get(index)
            .map_or(self.repetitions, |s| s.runs_due(self.repetitions()))
    }

    /// Whether scenario `index` is complete with two quiet runs.
    fn ended_early(&self, index: usize) -> bool {
        self.runs_due(index) < self.repetitions
    }

    /// The scenarios as the rows judge them.
    fn judged(&self) -> Vec<rows::Scenario> {
        model::SCENARIOS
            .iter()
            .enumerate()
            .map(|(index, scenario)| rows::Scenario {
                name: scenario.name,
                limit: scenario.limit,
                runs: self
                    .scenarios
                    .get(index)
                    .into_iter()
                    .flatten()
                    .map(|run| {
                        let metrics = run.metrics.as_ref()?;
                        // Valid: measured, cleaned up, and showing its scenario's view (F7).
                        (run.status == "VALID"
                            && run.cleanup_error.is_none()
                            && run.view.as_deref() == Some(scenario.mode))
                        .then(|| {
                            let [before, lower, after] = run.samples.as_slice() else {
                                return None;
                            };
                            Reading::of(metrics, before, lower, after, self.timebase)
                        })
                        .flatten()
                    })
                    .collect(),
            })
            .collect()
    }

    /// P16-R01 and P16-R02 from the runs, by the rule the ledger applies to the written bytes.
    pub fn rows(&self) -> [RowVerdict; 2] {
        rows::judge(&self.judged(), self.repetitions(), &self.conditions)
    }

    /// Both rows PASS.
    pub fn passed(&self) -> bool {
        self.rows().iter().all(|row| row.verdict == "PASS")
    }

    /// The `--wrong-view` calibration held (review F7): every scenario ran its repetitions, each
    /// run's product reported Source, the configuration the calibration writes, and the tool
    /// told it apart: `WRONG_VIEW` where the scenario configures another view, `VIEW_CHECKED`
    /// where it configures Source.
    pub fn calibration_held(&self) -> bool {
        self.scenarios.len() == model::SCENARIOS.len()
            && self
                .scenarios
                .iter()
                .zip(model::SCENARIOS)
                .all(|(runs, scenario)| {
                    let expected = if scenario.mode == "source" {
                        "VIEW_CHECKED"
                    } else {
                        "WRONG_VIEW"
                    };
                    runs.len() == self.repetitions
                        && runs.iter().all(|run| {
                            run.status == expected
                                && run.view.as_deref() == Some("source")
                                && run.cleanup_error.is_none()
                        })
                })
    }

    pub fn json(&self) -> String {
        let mut scenarios = Vec::new();
        for (index, scenario) in model::SCENARIOS.iter().enumerate() {
            let runs = self.scenarios.get(index).map(Vec::as_slice).unwrap_or(&[]);
            let valid = || {
                runs.iter()
                    .filter(|r| r.status == "VALID" && r.cleanup_error.is_none())
                    .filter_map(|r| r.metrics.as_ref())
            };
            let early = self.ended_early(index);
            let status = if model::passed(runs, self.runs_due(index), scenario.limit) {
                "PASS"
            } else {
                "INCOMPLETE_OR_FAILED"
            };
            scenarios.push(format!("{{\"scenario\":{},\"config\":{},\"hidden_through_menu_bar\":{},\"memory_status\":{},\"valid_runs\":{},\"memory_limit_bytes\":{},\"footprint_bytes\":{},\"idle_cpu_percent\":{},\"interrupt_wakeups_per_second\":{},\"idle_wakeups_per_second\":{},\"runs\":[{}]}}",
                quote(scenario.name), quote(&model::config(scenario.mode)), scenario.hidden, quote(status), valid().count(), scenario.limit,
                summary(model::summarize(valid().map(|m| m.footprint_bytes as f64)), early),
                summary(model::summarize(valid().map(|m| m.idle_cpu_percent)), early),
                summary(model::summarize(valid().map(|m| m.interrupt_wakeups_per_second)), early),
                summary(model::summarize(valid().map(|m| m.idle_wakeups_per_second)), early),
                runs.iter().map(run_json).collect::<Vec<_>>().join(",")));
        }
        let rows = self
            .rows()
            .iter()
            .map(|row| {
                format!(
                    "{{\"id\":{},\"verdict\":{},\"detail\":{}}}",
                    quote(&format!("P16-{}", row.row)),
                    quote(row.verdict),
                    quote(&row.detail)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let calibration = if self.calibration {
            ",\"calibration\":\"wrong-view\"".to_owned()
        } else {
            String::new()
        };
        let inputs = self.inputs.as_ref().map_or_else(String::new, |inputs| {
            format!(",\"app_inputs\":{}", quote(inputs))
        });
        format!(
            "{{\"schema_version\":8,\"tool\":\"mac-resources\"{calibration},\"status\":\"{}\",\"acceptance_status\":\"INCOMPLETE\",\"finished\":{},\"environment\":{}{inputs},\"app_executable_sha256\":{},\"app_bundle_manifest_sha256\":{},\"driver_sha256\":{},\"fixture_sha256\":{},\"fixture_bytes\":20480,\"formula_count\":20,\"repetitions\":{},\"early_stop\":{},\"warmup_seconds\":{},\"idle_seconds\":{},\"mach_timebase\":{{\"numer\":{},\"denom\":{}}},\"cpu_gate\":{{\"statistic\":\"median of the valid runs per scenario (USER 2026-11-24)\",\"hard_failure_above_percent\":{}}},\"wakeups_gate\":null,\"cpu_normalization\":\"one logical CPU = 100 percent\",\"rows\":[{rows}],\"scenarios\":[{}]}}\n",
            if self.passed() {
                "SCENARIOS_PASS"
            } else {
                "INCOMPLETE_OR_FAILED"
            },
            // A calibration is never marked finished, so a reader that does not know
            // `calibration` refuses it too (as for mac-gui's, review fix round B1).
            self.finished && !self.calibration,
            self.environment,
            quote(&self.app_hash),
            quote(&self.bundle_hash),
            quote(&self.driver),
            quote(&self.fixture_hash),
            self.repetitions,
            self.early_stop,
            crate::resource_plan::WARMUP_SECONDS,
            crate::resource_plan::CPU_SECONDS,
            self.timebase.0,
            self.timebase.1,
            rows::CPU_HARD_FAILURE_PERCENT,
            scenarios.join(",")
        )
    }

    pub fn print_summary(&self) {
        for (index, scenario) in model::SCENARIOS.iter().enumerate() {
            let (mode, limit) = (scenario.name, &scenario.limit);
            let early = self.ended_early(index);
            let runs = self.scenarios.get(index).map(Vec::as_slice).unwrap_or(&[]);
            let valid = || {
                runs.iter()
                    .filter(|r| r.status == "VALID" && r.cleanup_error.is_none())
                    .filter_map(|r| r.metrics.as_ref())
            };
            let memory = model::summarize(valid().map(|m| m.footprint_bytes as f64 / 1048576.0));
            let cpu = model::summarize(valid().map(|m| m.idle_cpu_percent));
            let idle_wakeups = model::summarize(valid().map(|m| m.idle_wakeups_per_second));
            let wakeups = model::summarize(valid().map(|m| m.interrupt_wakeups_per_second));
            println!(
                "{mode}: {} valid runs; footprint median/max={} MiB (limit {} MiB); idle CPU median/max={}%; interrupt wake-ups median/max={}/s; idle wake-ups median/max={}/s; {}",
                valid().count(),
                readable(memory, 3, early),
                limit / 1048576,
                // Six decimals, as the rows judge it (review round 3).
                readable(cpu, 6, early),
                readable(wakeups, 3, early),
                readable(idle_wakeups, 3, early),
                if model::passed(runs, self.runs_due(index), *limit) {
                    "memory PASS"
                } else {
                    "memory INCOMPLETE_OR_FAILED: missing/invalid run or memory gate exceeded"
                }
            );
        }
        for row in self.rows() {
            println!("P16-{}: {} ({})", row.row, row.verdict, row.detail);
        }
        println!(
            "Wake-ups are observations only. R02 compares each scenario's median idle CPU (USER 2026-11-24)."
        );
    }
}

fn readable(summary: Option<Summary>, decimals: usize, ended_early: bool) -> String {
    summary.map_or_else(
        || "unavailable".into(),
        |s| {
            let median = if ended_early {
                "-".into()
            } else {
                format!("{:.decimals$}", s.median)
            };
            format!("{median}/{:.decimals$}", s.max)
        },
    )
}
