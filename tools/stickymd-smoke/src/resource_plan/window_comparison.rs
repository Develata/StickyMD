//! The compact window's resource observations, against the base cases' memory limits.
//! The default-size and normal-style arms are no longer measured per release (USER 2026-12-21):
//! the first repeats the base cases, the second is not a product style.
//! plan_ref: docs/plan/10_performance_reliability.md#initial-engineering-targets

use super::{ResourceCase, case};

/// The smallest client size the window allows.
pub(crate) const WIDTH_DIP: u32 = 220;
pub(crate) const HEIGHT_DIP: u32 = 120;

/// The base cases' note, view, zoom and CPU protocol in the smallest window.
pub(crate) const CASES: &[ResourceCase] = &[
    case("source-compact-tool", "source", 20, 0, true),
    case("preview-compact-tool", "preview", 20, 0, true),
    case("split-compact-tool", "split", 20, 0, true),
];

/// The one judgement of the measured client size, in pixels, for the executor and the receipt.
/// The product multiplies its DIP size by the scale factor and rounds; the order matters, since
/// 120 DIP at 98 DPI falls just below 122.5 px that way.
pub(crate) fn validate_geometry(
    case: ResourceCase,
    width: f64,
    height: f64,
    dpi: f64,
) -> Result<(), String> {
    let expected = |dip: u32| (f64::from(dip) * (dpi / 96.0)).round();
    if !(96.0..=960.0).contains(&dpi)
        || width != expected(WIDTH_DIP)
        || height != expected(HEIGHT_DIP)
    {
        return Err(format!(
            "{} has unexpected client size or DPI: {width}x{height} px at {dpi} DPI",
            case.label
        ));
    }
    Ok(())
}

pub(crate) fn validate_matching_dpi(expected: f64, observed: f64) -> Result<(), String> {
    if !expected.is_finite() || expected != observed {
        return Err("comparison DPI changed".into());
    }
    Ok(())
}

pub(super) fn validate_facts(
    values: &super::observations::Measurements<'_>,
    runs: &impl Fn(&str) -> usize,
) -> Result<(), String> {
    let mut cohort_dpi = None;
    for &case in CASES {
        for run in 1..=runs(case.label) {
            for stage in ["before", "after"] {
                let read = |field: &str, unit: &str| {
                    let name = format!("{}.run_{run}.{stage}.{field}", case.label);
                    values
                        .get(name.as_str())
                        .filter(|(value, actual)| value.is_finite() && *actual == unit)
                        .map(|(value, _)| *value)
                        .ok_or_else(|| format!("missing comparison fact {name}"))
                };
                let dpi = read("dpi", "dpi")?;
                validate_geometry(case, read("width", "px")?, read("height", "px")?, dpi)?;
                validate_matching_dpi(*cohort_dpi.get_or_insert(dpi), dpi)?;
                if read("style_verified", "count")? != 1.0 {
                    return Err("comparison native style changed".into());
                }
                for name in ["handles", "gdi_objects", "user_objects"] {
                    let count = read(name, "count")?;
                    if count < 0.0 || count > f64::from(u32::MAX) || count.fract() != 0.0 {
                        return Err("invalid comparison object count".into());
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_compact_cases_are_the_base_cases_in_the_smallest_window() {
        let base = crate::cli::ResourceModule::SourcePreview.cases();
        assert_eq!(CASES.len(), base.len());
        for (compact, base) in CASES.iter().zip(base) {
            assert!(compact.equivalent(*base));
        }
    }
    #[test]
    fn observed_geometry_must_match_at_actual_dpi() {
        let compact = CASES[0];
        assert!(validate_geometry(compact, 330.0, 180.0, 144.0).is_ok());
        assert!(validate_geometry(compact, 225.0, 122.0, 98.0).is_ok());
        for (width, height, dpi) in [
            (780.0, 1020.0, 144.0),
            // One pixel off, which a tolerance in DIP let the executor pass and the receipt,
            // rounded to six decimals, refuse.
            (331.0, 180.0, 144.0),
            (330.0, 179.0, 144.0),
            (221.0, 120.0, 96.0),
            (220.0, 120.0, 0.0),
            (220.0, 120.0, f64::NAN),
            (f64::NAN, 120.0, 96.0),
        ] {
            assert!(validate_geometry(compact, width, height, dpi).is_err());
        }
        assert!(validate_matching_dpi(144.0, 144.0).is_ok());
        // Both geometries are valid individually, but their resource samples
        // cannot be compared across a monitor/DPI change.
        assert!(validate_geometry(compact, 440.0, 240.0, 192.0).is_ok());
        assert!(validate_matching_dpi(144.0, 192.0).is_err());
        assert!(validate_matching_dpi(f64::NAN, f64::NAN).is_err());
    }
    #[test]
    fn a_receipt_of_dip_sizes_or_one_pixel_off_is_refused() {
        use super::super::{tests, validate_receipt};
        let group = crate::cli::ResourceModule::Window;
        let complete = tests::valid_resource_result(group);
        for (unit, value) in [("dip", 220.0), ("px", 331.0)] {
            let mut result = complete.clone();
            let width = result
                .measurements
                .iter_mut()
                .find(|m| m.name == "split-compact-tool.run_1.after.width")
                .unwrap();
            (width.unit, width.value) = (unit.into(), value);
            assert!(validate_receipt(&tests::document(group, &result), group).is_err());
        }
    }
    #[test]
    fn old_or_mislabeled_window_observations_cannot_close_comparison_coverage() {
        use super::super::{tests, validate_receipt};
        use crate::cli::ResourceModule;
        let group = ResourceModule::Window;
        let complete = tests::valid_resource_result(group);
        validate_receipt(&tests::document(group, &complete), group).unwrap();
        for suffix in [
            "before.width",
            "after.dpi",
            "after.style_verified",
            "after.gdi_objects",
        ] {
            let mut result = complete.clone();
            let metric = result
                .measurements
                .iter_mut()
                .find(|m| m.name == format!("source-compact-tool.run_2.{suffix}"))
                .unwrap();
            metric.value = -1.0;
            assert!(
                validate_receipt(&tests::document(group, &result), group).is_err(),
                "{suffix}"
            );
        }
        let mut old = complete;
        old.measurements
            .retain(|m| !m.name.contains(".before.") && !m.name.contains(".after."));
        assert!(validate_receipt(&tests::document(group, &old), group).is_err());
    }
}
