//! How many runs a resource case takes: two when both stay far from every hard limit that is
//! checked on each run, otherwise five. The one place this is decided: the Windows executor, the
//! receipt validation, the diagnostic cache and `mac-resources` all ask here, and a reader derives
//! the count again from the raw samples instead of trusting a statement about why a case ended.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-early-stop

/// The runs after which a quiet case ends.
pub(crate) const EARLY_RUNS: usize = 2;
/// A reading is quiet at or below this share of its hard limit, in percent.
const QUIET_PERCENT: u32 = 70;

/// The Windows window states are measured one after another in one process, so they end together.
pub(crate) const WINDOW_STATES: [&str; 3] =
    ["visible-source", "docked-collapsed", "hidden-to-tray"];

/// Whether a reading is at most 70% of its hard limit. Both are taken as evidence writes them, to
/// six decimals, and compared as integers: the executor holds the unrounded reading and the reader
/// the written one, and near the line they must agree on the run count.
pub(crate) fn quiet(value: f64, limit: f64) -> bool {
    let millionths = |value: f64| -> Option<u128> {
        // A negative or non-finite reading does not parse, so it is never quiet.
        format!("{value:.6}").replace('.', "").parse().ok()
    };
    match (millionths(value), millionths(limit)) {
        (Some(value), Some(limit)) => quiet_exact(value, limit),
        _ => false,
    }
}

/// The same for exact integers (`mac-resources` compares raw Mach ticks).
pub(crate) fn quiet_exact(value: u128, limit: u128) -> bool {
    let percent = u128::from(QUIET_PERCENT);
    // Split before multiplying so even a malformed, huge reading cannot overflow.
    value <= (limit / 100) * percent + (limit % 100) * percent / 100
}

/// The runs a case must have, given for each run made so far whether every reading that has a
/// hard limit was quiet; `full` is the count without an early stop. Only the first two runs
/// decide: a later loud run cannot undo an early stop, and later quiet ones cannot earn one.
pub(crate) fn runs_required(quiet_runs: &[bool], full: usize) -> usize {
    match quiet_runs.get(..EARLY_RUNS) {
        Some(first) if first.iter().all(|quiet| *quiet) => EARLY_RUNS,
        _ => full,
    }
}

/// The cases that end together with `name`, itself included.
pub(crate) fn stop_unit(name: &str) -> Vec<&str> {
    if WINDOW_STATES.contains(&name) {
        WINDOW_STATES.to_vec()
    } else {
        vec![name]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_two_quiet_first_runs_end_a_case_early() {
        for (runs, expected) in [
            (&[][..], 5),
            (&[true][..], 5),
            (&[true, false][..], 5),
            (&[false, true][..], 5),
            (&[false, true, true][..], 5),
            (&[true, true][..], 2),
            // Later runs change nothing: the verifier sees the same first two as the executor did.
            (&[true, true, false][..], 2),
        ] {
            assert_eq!(runs_required(runs, 5), expected, "{runs:?}");
        }
        assert_eq!(runs_required(&[true, false], 20), 20);
    }

    #[test]
    fn the_line_is_seventy_percent_of_the_limit_and_equality_is_quiet() {
        let mib = 1024.0 * 1024.0;
        assert!(quiet(28.0 * mib, 40.0 * mib));
        assert!(!quiet(28.0 * mib + 1.0, 40.0 * mib));
        assert!(quiet(0.07, 0.1) && !quiet(0.0701, 0.1));
        // The reader sees six decimals: what rounds to the line is on it for the executor too.
        for reading in [0.070_000_4, 0.070_000_6, 0.069_999_6, 0.07] {
            let written: f64 = format!("{reading:.6}").parse().unwrap();
            assert_eq!(quiet(reading, 0.1), quiet(written, 0.1), "{reading}");
        }
        assert!(quiet(0.070_000_4, 0.1) && !quiet(0.070_000_6, 0.1));
        assert!(!quiet(-1.0, 0.1));
        assert!(!quiet(f64::NAN, 0.1) && !quiet(f64::INFINITY, 0.1));
        assert!(quiet_exact(42, 60) && !quiet_exact(43, 60));
        assert!(!quiet(1e31, 40.0 * mib));
        let limit = u128::MAX;
        let line = 238_197_656_844_656_924_424_362_225_202_237_748_018;
        assert!(quiet_exact(line, limit) && !quiet_exact(line + 1, limit));
    }

    #[test]
    fn only_the_window_states_share_a_unit() {
        for name in WINDOW_STATES {
            assert_eq!(stop_unit(name), WINDOW_STATES);
        }
        assert_eq!(stop_unit("source-compact-tool"), ["source-compact-tool"]);
        assert_eq!(stop_unit("preview"), ["preview"]);
    }
}
