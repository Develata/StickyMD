//! The saturated-image-cache cases: their note and images, the scroll that brings every image
//! through Preview before the sample, and what each run records of it.
//!
//! That this scroll fills the cache is proven where the pipeline can be read, by
//! `crates/stickymd-desktop/tests/image_cache_saturation.rs`; a run proves only that it turned the
//! wheel. The readings around the scroll are observations and have no limit.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#resource-image-saturation

use super::ResourceCase;
use super::observations::Measurements;
use crate::evidence::EvidenceMeasurement;
use std::fs;
use std::path::Path;

#[path = "../../../../tests/fixtures/performance/image_cache_saturation.rs"]
pub(crate) mod fixture;

/// How long Preview gets to draw its first frame, before which it ignores the wheel, and its last
/// one after the scroll. Nothing outside the product tells when either is there; the first one reads
/// the size of every image.
pub(crate) const FIRST_FRAME_SECONDS: u64 = 5;
pub(crate) const LAST_FRAME_SECONDS: u64 = 2;

/// The notches that pass every image in the pane `view` gives Preview.
pub(crate) fn notches(view: &str) -> u32 {
    if view == "split" {
        fixture::SPLIT_NOTCHES
    } else {
        fixture::PREVIEW_NOTCHES
    }
}

/// The fixed waits of the scroll: its pauses and the settling before and after it.
pub(super) fn wait_seconds(view: &str) -> u64 {
    let steps = u64::from(notches(view).div_ceil(fixture::NOTCHES_PER_STEP));
    FIRST_FRAME_SECONDS + (steps * fixture::STEP_PAUSE_MS).div_ceil(1_000) + LAST_FRAME_SECONDS
}

/// Writes the images and returns the note that shows them.
pub(crate) fn write(note_directory: &Path, padding: &str) -> Result<String, String> {
    let directory = note_directory.join(fixture::IMAGE_DIRECTORY);
    fs::create_dir_all(&directory)
        .map_err(|error| format!("cannot create the image fixture directory: {error}"))?;
    for index in 0..fixture::IMAGE_COUNT {
        fs::write(
            directory.join(fixture::image_name(index)),
            fixture::image(index),
        )
        .map_err(|error| format!("cannot write image fixture {index}: {error}"))?;
    }
    Ok(fixture::note(padding))
}

/// What run `run` (from 1) records of its scroll: the notches turned, and the private working set
/// before the first and after the last of them.
pub(crate) fn measurements(
    case: ResourceCase,
    run: usize,
    private_working_set: [u64; 2],
) -> [EvidenceMeasurement; 3] {
    let [before, after] = private_working_set;
    [
        ("notches", "count", f64::from(notches(case.view_mode))),
        ("before.private_working_set", "bytes", before as f64),
        ("after.private_working_set", "bytes", after as f64),
    ]
    .map(|(name, unit, value)| EvidenceMeasurement {
        name: metric(case.label, run, name),
        unit: unit.into(),
        value,
    })
}

fn metric(label: &str, run: usize, name: &str) -> String {
    format!("{label}.run_{run}.scroll.{name}")
}

/// Every run of a scrolled case has its three records, with the notches the case turns; a case that
/// was not scrolled has none, nor has a run that is not there.
pub(super) fn validate(
    values: &Measurements<'_>,
    case: ResourceCase,
    runs: usize,
) -> Result<(), String> {
    let runs = if case.scrolled { runs } else { 0 };
    for run in 1..=runs {
        for expected in measurements(case, run, [0, 0]) {
            let wanted = |value: f64| match expected.unit.as_str() {
                "count" => value == expected.value,
                _ => value > 0.0,
            };
            if !values
                .get(expected.name.as_str())
                .is_some_and(|(value, unit)| *unit == expected.unit && wanted(*value))
            {
                return Err(format!(
                    "missing or invalid scroll record {}",
                    expected.name
                ));
            }
        }
    }
    let prefix = format!("{}.run_", case.label);
    let records = values
        .keys()
        .filter(|name| name.starts_with(&prefix) && name.contains(".scroll."))
        .count();
    if records != runs * 3 {
        return Err(format!("{} has {records} scroll records", case.label));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{ResourceModule, coverage, diagnostic, tests, validate_receipt};
    use super::*;

    const GROUP: ResourceModule = ResourceModule::Images;

    fn scrolled() -> Vec<ResourceCase> {
        let cases = GROUP.cases().iter().copied();
        cases.filter(|case| case.scrolled).collect()
    }

    #[test]
    fn the_saturated_and_the_release_cases_are_scrolled_and_no_other() {
        let labels: Vec<_> = scrolled().iter().map(|case| case.label).collect();
        assert_eq!(
            labels,
            [
                "preview-image-cache-saturated",
                "split-image-cache-saturated",
                "source-after-preview-cache-release"
            ]
        );
        for case in scrolled() {
            let still = ResourceCase {
                scrolled: false,
                ..case
            };
            assert!(!case.equivalent(still), "{}", case.label);
            assert_eq!(
                case.run_wait_seconds() - still.run_wait_seconds(),
                if case.view_mode == "split" { 52 } else { 18 }
            );
        }
    }

    #[test]
    fn the_fixture_is_written_as_the_note_names_it() {
        let root =
            stickymd_package::temporary::TemporaryDirectory::new("image-saturation").unwrap();
        let note = write(root.path(), "padding ").unwrap();
        for index in [0, 255, 256, fixture::IMAGE_COUNT - 1] {
            let path = format!(
                "{}/{}",
                fixture::IMAGE_DIRECTORY,
                fixture::image_name(index)
            );
            assert!(note.contains(&format!("![]({path})")));
            assert_eq!(
                fs::read(root.path().join(path)).unwrap(),
                fixture::image(index)
            );
        }
        assert_ne!(fixture::image(0), fixture::image(256));
        assert!((fixture::NOTE_BYTES - 3..=fixture::NOTE_BYTES).contains(&note.len()));
    }

    #[test]
    fn a_receipt_without_the_whole_record_of_a_scroll_is_refused() {
        let complete = tests::valid_resource_result(GROUP);
        let check = |result: &crate::evidence::EvidenceResult| {
            validate_receipt(&tests::document(GROUP, result), GROUP)
        };
        check(&complete).unwrap();
        for case in scrolled() {
            for record in measurements(case, 2, [1, 1]) {
                let mut missing = complete.clone();
                missing.measurements.retain(|m| m.name != record.name);
                assert!(check(&missing).is_err(), "{}", record.name);
                let mut wrong = complete.clone();
                let found = wrong
                    .measurements
                    .iter_mut()
                    .find(|m| m.name == record.name);
                found.unwrap().value = 0.0;
                assert!(check(&wrong).is_err(), "{}", record.name);
            }
            // A record of a run that is not there, or of a case that turns no wheel.
            let mut extra = complete.clone();
            extra.measurements.extend(measurements(case, 3, [1, 1]));
            assert!(check(&extra).is_err());
        }
        let mut still = complete;
        let case = GROUP.cases()[0];
        still.measurements.extend(measurements(case, 1, [1, 1]));
        assert!(check(&still).is_err());
    }

    /// The diagnostic cache accepts a single case by the same rule.
    #[test]
    fn a_cached_case_needs_the_record_of_its_scroll_too() {
        for case in scrolled() {
            let prefix = format!("{}.", case.label);
            let mut result = tests::valid_resource_result(GROUP);
            result.id = case.label.into();
            result.measurements.retain(|m| m.name.starts_with(&prefix));
            result.gates.retain(|g| g.metric.starts_with(&prefix));
            result.samples.retain(|s| s.cohort == case.label);
            let check = |result: &crate::evidence::EvidenceResult| {
                let document = tests::document(GROUP, result);
                let root = crate::release::json::parse(&document).unwrap();
                diagnostic::Unit::Case(case)
                    .validate(&root.field("results").unwrap().array().unwrap()[0])
            };
            check(&result).unwrap();
            result.measurements.retain(|m| !m.name.contains(".scroll."));
            assert!(check(&result).is_err(), "{}", case.label);
        }
        assert_eq!(coverage::RESOURCE_PROTOCOL, 2);
    }
}
