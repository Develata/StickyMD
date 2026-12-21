//! Negative controls of the early stop in a `mac-resources` campaign: the reader derives each
//! scenario's run count again from its first two runs.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-early-stop

use super::model::{Run, SCENARIOS};
use super::report::Evidence;
use super::rows::{RowVerdict, from_evidence};
use super::tests::{IDLE_TICKS, evidence, hide, measured};
use crate::release::json;

/// 60 ms of CPU, the hard line, in raw ticks at 125/3; 70% of it is 1,008,000.
const BUDGET_TICKS: u64 = 1_440_000;
const LINE_TICKS: u64 = 1_008_000;

/// A run of scenario `index` at `footprint` bytes and `ticks` of CPU.
fn run(index: usize, repetition: usize, footprint: u64, ticks: u64) -> Run {
    let scenario = SCENARIOS[index];
    let mut run = measured(scenario.mode, repetition, footprint, ticks);
    if scenario.hidden {
        hide(&mut run);
    }
    run
}

/// A campaign whose scenarios all end after two quiet runs, except that scenario 1 (Preview) has
/// the given (footprint, ticks) runs.
fn campaign(preview: &[(u64, u64)]) -> Evidence {
    let mut evidence = evidence();
    for (index, runs) in evidence.scenarios.iter_mut().enumerate() {
        let quiet = [(1024, IDLE_TICKS); 2];
        let readings = if index == 1 { preview } else { &quiet[..] };
        *runs = readings
            .iter()
            .enumerate()
            .map(|(at, &(footprint, ticks))| run(index, at + 1, footprint, ticks))
            .collect();
    }
    evidence
}

fn read(evidence: &Evidence) -> Result<[RowVerdict; 2], String> {
    from_evidence(&json::parse(&evidence.json()).unwrap())
}

fn verdicts(evidence: &Evidence) -> [&'static str; 2] {
    read(evidence).unwrap().map(|row| row.verdict)
}

const QUIET: (u64, u64) = (1024, IDLE_TICKS);

#[test]
fn every_written_campaign_prefix_round_trips_with_the_same_row_reasons() {
    let mut prefix = campaign(&[]);
    prefix.scenarios.clear();
    prefix.finished = false;
    assert_eq!(read(&prefix), Ok(prefix.rows()));

    let loud = (1024, LINE_TICKS + 1);
    let complete = campaign(&[QUIET, loud, QUIET, QUIET, QUIET]);
    for (index, runs) in complete.scenarios.into_iter().enumerate() {
        for run in runs {
            if prefix.scenarios.len() == index {
                prefix.scenarios.push(Vec::new());
            }
            prefix.scenarios[index].push(run);
            assert_eq!(
                read(&prefix),
                Ok(prefix.rows()),
                "scenario {index}, run {}",
                prefix.scenarios[index].len()
            );
        }
    }
    prefix.finished = true;
    assert_eq!(read(&prefix), Ok(prefix.rows()));
    assert_eq!(verdicts(&prefix), ["PASS", "PASS"]);
}

#[test]
fn two_quiet_runs_pass_and_one_loud_reading_makes_five_due() {
    let limit = SCENARIOS[1].limit;
    // 96 MiB is not a multiple of ten: the last byte within 70% and the first one past it.
    let line = limit * 7 / 10;
    let quiet = campaign(&[QUIET; 2]);
    assert!(quiet.passed());
    assert_eq!(verdicts(&quiet), ["PASS", "PASS"]);
    assert_eq!(
        verdicts(&campaign(&[(line, LINE_TICKS); 2])),
        ["PASS", "PASS"]
    );
    for loud in [
        [(line + 1, IDLE_TICKS), QUIET],
        [QUIET, (line + 1, IDLE_TICKS)],
        [(1024, LINE_TICKS + 1), QUIET],
        [QUIET, (1024, LINE_TICKS + 1)],
    ] {
        let short = campaign(&loud);
        assert!(!short.passed(), "{loud:?}");
        let error = read(&short).unwrap_err();
        assert!(error.contains("make 5 due"), "{loud:?}: {error}");
        assert_eq!(
            verdicts(&campaign(&[loud[0], loud[1], QUIET, QUIET, QUIET])),
            ["PASS", "PASS"],
            "{loud:?}"
        );
    }
}

/// A finished campaign is refused; the same runs in a checkpoint too, as the tool never makes them.
#[test]
fn a_quiet_scenario_cannot_be_padded_and_one_run_is_not_enough() {
    let limit = SCENARIOS[1].limit;
    for later in [QUIET, (limit, BUDGET_TICKS)] {
        for finished in [true, false] {
            let mut padded = campaign(&[QUIET, QUIET, later, QUIET, QUIET]);
            padded.finished = finished;
            assert!(!padded.passed());
            let error = read(&padded).unwrap_err();
            assert!(error.contains("make 2 due"), "{error}");
        }
    }
    let mut one = campaign(&[QUIET]);
    assert!(read(&one).unwrap_err().contains("make 5 due"));
    // While the campaign runs, one run is what the tool has written so far.
    one.finished = false;
    assert_eq!(verdicts(&one), ["NOT_TESTED", "NOT_TESTED"]);
}

#[test]
fn a_violation_or_an_invalid_run_among_the_first_two_is_never_an_early_pass() {
    let limit = SCENARIOS[1].limit;
    // Over the memory gate: five runs are due and R01 fails.
    let over = campaign(&[(limit + 1, IDLE_TICKS), QUIET, QUIET, QUIET, QUIET]);
    assert_eq!(verdicts(&over), ["FAIL", "PASS"]);
    // R02 is a median: one run over the budget makes five due, and four quiet ones hold it.
    let spike = campaign(&[(1024, BUDGET_TICKS + 1), QUIET, QUIET, QUIET, QUIET]);
    assert_eq!(verdicts(&spike), ["PASS", "PASS"]);
    // One invalid run: the scenario goes on to five and stays NOT_TESTED, as before.
    let invalid = |runs: usize| {
        let mut evidence = campaign(&vec![QUIET; runs]);
        evidence.scenarios[1][0].exited(3.0, "signal: 9".into());
        evidence
    };
    assert!(read(&invalid(2)).unwrap_err().contains("make 5 due"));
    assert_eq!(verdicts(&invalid(5)), ["NOT_TESTED", "NOT_TESTED"]);
}

/// The campaign asks this after every run, so it stops where the reader expects it to.
#[test]
fn the_tool_asks_the_reader_s_rule_after_every_run() {
    let mut evidence = campaign(&[]);
    for (ran, due) in [(0, 5), (1, 5), (2, 2)] {
        assert_eq!(evidence.scenarios[1].len(), ran);
        assert_eq!(evidence.runs_due(1), due);
        evidence.scenarios[1].push(run(1, ran + 1, QUIET.0, QUIET.1));
    }
    let loud = SCENARIOS[1].limit;
    let evidence = campaign(&[QUIET, (loud, IDLE_TICKS)]);
    assert_eq!(evidence.runs_due(1), 5);
}

#[test]
fn an_explicit_count_is_exact_and_its_evidence_says_so() {
    // Five quiet runs asked for with --repetitions 5: refused under the default rule, taken here.
    let mut explicit = campaign(&[QUIET; 5]);
    explicit.early_stop = false;
    for (index, runs) in explicit.scenarios.iter_mut().enumerate() {
        *runs = (1..=5).map(|at| run(index, at, QUIET.0, QUIET.1)).collect();
    }
    assert_eq!(verdicts(&explicit), ["PASS", "PASS"]);
    explicit.scenarios[1].truncate(2);
    assert!(read(&explicit).unwrap_err().contains("make 5 due"));
    // The rule is part of the evidence: changing or dropping it is refused.
    let good = campaign(&[QUIET; 2]).json();
    let parse = |text: &str| from_evidence(&json::parse(text).unwrap());
    parse(&good).unwrap();
    for (from, to, words) in [
        ("\"early_stop\":true", "\"early_stop\":false", "make 5 due"),
        ("\"early_stop\":true,", "", "early_stop"),
        ("\"early_stop\":true", "\"early_stop\":1", "early_stop"),
        (
            "\"repetitions\":5",
            "\"repetitions\":6",
            "early_stop with 6 repetitions",
        ),
    ] {
        let text = good.replacen(from, to, 1);
        assert_ne!(text, good);
        let error = parse(&text).unwrap_err();
        assert!(error.contains(words), "{to}: {error}");
    }
}

#[test]
fn a_scenario_that_ended_early_reports_a_maximum_and_no_median() {
    let text = campaign(&[(SCENARIOS[1].limit, IDLE_TICKS); 5]).json();
    let root = json::parse(&text).unwrap();
    let scenarios = root.field("scenarios").unwrap().array().unwrap();
    for (scenario, five) in scenarios.iter().zip([false, true, false, false]) {
        for name in [
            "footprint_bytes",
            "idle_cpu_percent",
            "interrupt_wakeups_per_second",
            "idle_wakeups_per_second",
        ] {
            let summary = scenario.field(name).unwrap();
            assert!(summary.field("max").is_ok(), "{name}");
            assert_eq!(summary.field("median").is_ok(), five, "{name}");
        }
    }
}
