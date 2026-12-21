//! Zoom observations share one case registry with coverage and wait budgeting.
//! plan_ref: docs/plan/10_performance_reliability.md#initial-engineering-targets

use super::{ResourceCase, case};

#[derive(Clone, Copy)]
pub(crate) struct ZoomCase {
    pub(crate) fixture: ResourceCase,
    // Only the Windows executor consumes the configured percentage at runtime.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    pub(crate) percent: u16,
}

const fn zoom(label: &'static str, view: &'static str, percent: u16) -> ZoomCase {
    ZoomCase {
        fixture: case(label, view, 20, 12, true),
        percent,
    }
}

pub(crate) const CASES: &[ZoomCase] = &[
    zoom("source-zoom-50", "source", 50),
    zoom("source-zoom-100", "source", 100),
    zoom("source-zoom-300", "source", 300),
    zoom("preview-zoom-50", "preview", 50),
    zoom("preview-zoom-100", "preview", 100),
    zoom("preview-zoom-300", "preview", 300),
    zoom("split-zoom-50", "split", 50),
    zoom("split-zoom-100", "split", 100),
    zoom("split-zoom-300", "split", 300),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg(any(windows, test))]
pub(crate) enum CycleStep {
    Press(super::readings::ZoomKey),
    /// Give the product time to handle the keys already sent.
    Settle,
    /// Wait until the product has written this zoom.
    Confirm(u16),
}

/// The growth check's key pairs, from 100%. A product that ignores the keys writes nothing and
/// already stands at 100%, so the first and the last pair must each show both zooms. Settling
/// before the last pair keeps an earlier pair's late write from standing in for it.
#[cfg(any(windows, test))]
pub(crate) fn zoom_cycles(
    mut act: impl FnMut(CycleStep) -> Result<(), String>,
) -> Result<(), String> {
    use super::readings::ZoomKey;
    const PAIRS: usize = 100;
    for pair in 1..=PAIRS {
        if pair == PAIRS {
            act(CycleStep::Settle)?;
            act(CycleStep::Confirm(100))?;
        }
        let confirmed = pair == 1 || pair == PAIRS;
        for (key, zoom) in [(ZoomKey::In, 110), (ZoomKey::Out, 100)] {
            act(CycleStep::Press(key))?;
            if confirmed {
                act(CycleStep::Confirm(zoom))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::readings::ZoomKey;
    use super::*;

    /// Runs the cycles against a product that handles keys while `responds` holds, given the
    /// number of keys sent so far. Returns the presses of each key.
    fn cycles(responds: impl Fn(usize) -> bool) -> Result<(usize, usize), String> {
        let (mut zoom, mut zoomed_in, mut zoomed_out) = (100_u16, 0, 0);
        zoom_cycles(|step| {
            match step {
                CycleStep::Press(key) => {
                    let works = responds(zoomed_in + zoomed_out);
                    match key {
                        ZoomKey::In => zoomed_in += 1,
                        ZoomKey::Out => zoomed_out += 1,
                    }
                    if works {
                        zoom = if key == ZoomKey::In {
                            zoom + 10
                        } else {
                            zoom - 10
                        };
                    }
                }
                CycleStep::Settle => {}
                CycleStep::Confirm(expected) if zoom != expected => {
                    return Err(format!("still at {zoom}, not {expected}"));
                }
                CycleStep::Confirm(_) => {}
            }
            Ok(())
        })
        .map(|()| (zoomed_in, zoomed_out))
    }

    #[test]
    fn a_product_that_ignores_the_keys_cannot_pass_the_growth_check() {
        assert_eq!(cycles(|_| true), Ok((100, 100)));
        assert!(cycles(|_| false).is_err());
        // It stops handling keys halfway, standing at 100%.
        assert!(cycles(|sent| sent < 100).is_err());
    }

    use crate::cli::ResourceModule;
    use crate::resource_plan::{maximum_wait_seconds, minimum_wait_seconds};

    #[test]
    fn all_views_have_independent_cohorts_at_each_zoom() {
        for view in ["source", "preview", "split"] {
            let percentages: Vec<_> = CASES
                .iter()
                .filter(|case| case.fixture.view_mode == view)
                .map(|case| case.percent)
                .collect();
            assert_eq!(percentages, [50, 100, 300]);
        }
        let cohorts = ResourceModule::Zoom.cohorts();
        let names: std::collections::BTreeSet<_> = cohorts.iter().map(|c| c.0).collect();
        assert_eq!(names.len(), 9);
        assert!(cohorts.iter().all(|(_, cpu, warmup)| *cpu && *warmup == 30));
        assert_eq!(
            minimum_wait_seconds(&[ResourceModule::Zoom], true, None),
            1620
        );
        assert_eq!(
            maximum_wait_seconds(&[ResourceModule::Zoom], true, None),
            4050
        );
    }

    #[test]
    fn split_only_or_short_warmup_receipts_cannot_claim_complete_zoom_coverage() {
        use crate::resource_plan::{tests, validate_receipt};
        let group = ResourceModule::Zoom;
        let complete = tests::valid_resource_result(group);
        for short_warmup in [false, true] {
            let mut result = complete.clone();
            if short_warmup {
                for metric in &mut result.measurements {
                    if metric.name.ends_with(".warmup_seconds") {
                        metric.value = 5.0;
                    }
                }
            } else {
                result
                    .samples
                    .retain(|sample| sample.cohort.starts_with("split-"));
            }
            assert!(validate_receipt(&tests::document(group, &result), group).is_err());
        }
    }
    #[test]
    fn memory_only_zoom_receipt_cannot_close_the_cpu_matrix() {
        use crate::resource_plan::{tests, validate_receipt};
        let group = ResourceModule::Zoom;
        let mut result = tests::valid_resource_result(group);
        validate_receipt(&tests::document(group, &result), group).unwrap();
        for sample in &mut result.samples {
            sample.measurements.retain(|m| m.name != "idle_cpu");
        }
        assert!(validate_receipt(&tests::document(group, &result), group).is_err());
    }
}
