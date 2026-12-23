//! Shared resource scenarios, cohort coverage and per-invocation deduplication.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-module-qualification

mod coverage;
pub(crate) mod diagnostic;
pub(crate) mod early_stop;
#[cfg(test)]
mod early_stop_tests;
pub(crate) mod input_method;
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) mod loaded_modules;
mod observations;
pub(crate) mod progress;
// Only the Windows executor takes these readings.
#[cfg(any(windows, test))]
pub(crate) mod readings;
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) mod saturation;
#[cfg(test)]
pub(crate) mod tests;
pub(crate) mod window_comparison;
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) mod window_stress;
pub(crate) mod zoom;

use crate::cli::ResourceModule;
#[cfg(windows)]
pub(crate) use coverage::cohort_coverage;
#[cfg(test)]
use coverage::coverage_measurements;
pub(crate) use coverage::{RESOURCE_PROTOCOL, validate_receipt, validate_receipt_value};
#[cfg(test)]
use observations::required_gates;

/// The runs of a case that does not end early (`early_stop`).
pub(crate) const REPETITIONS: usize = 5;
pub(crate) const WARMUP_SECONDS: u64 = 30;
pub(crate) const CPU_SECONDS: u64 = 60;
const IDLE_CPU_BUDGET_DIVISOR: u128 = 1_000;
pub(crate) const IDLE_CPU_PERCENT_LIMIT: f64 = 100.0 / IDLE_CPU_BUDGET_DIVISOR as f64;
pub(crate) const HIDDEN_PRIVATE_WORKING_SET_LIMIT: u64 = 36 * 1024 * 1024;
pub(crate) const ZOOM_PRIVATE_GROWTH_LIMIT: u64 = 8 * 1024 * 1024;
pub(crate) const GROUPS: [ResourceModule; 5] = [
    ResourceModule::SourcePreview,
    ResourceModule::Math,
    ResourceModule::Images,
    ResourceModule::Window,
    ResourceModule::Zoom,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageResourceFixture {
    None,
    FourK,
    SaturatedCache,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transition {
    Fresh,
    PreviewToSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ResourceCase {
    pub(crate) label: &'static str,
    pub(crate) view_mode: &'static str,
    pub(crate) formula_count: usize,
    pub(crate) image_count: usize,
    pub(crate) image_fixture: ImageResourceFixture,
    pub(crate) measure_cpu: bool,
    /// Preview was scrolled past every image before the warm-up (`saturation`).
    pub(crate) scrolled: bool,
    pub(crate) transition: Transition,
}

const fn case(
    label: &'static str,
    view: &'static str,
    math: usize,
    images: usize,
    cpu: bool,
) -> ResourceCase {
    ResourceCase {
        label,
        view_mode: view,
        formula_count: math,
        image_count: images,
        image_fixture: ImageResourceFixture::None,
        measure_cpu: cpu,
        scrolled: false,
        transition: Transition::Fresh,
    }
}

impl ResourceCase {
    const fn image(mut self, fixture: ImageResourceFixture) -> Self {
        self.image_fixture = fixture;
        self
    }
    /// The note that can fill the image cache, scrolled so that it does.
    const fn saturated(mut self) -> Self {
        self.scrolled = true;
        self.image(ImageResourceFixture::SaturatedCache)
    }
    const fn release(mut self) -> Self {
        self.transition = Transition::PreviewToSource;
        self
    }
    /// The view the case is sampled in, which a transition makes another than it opened in.
    #[cfg(any(windows, test))]
    pub(crate) fn sampled_view(self) -> &'static str {
        match self.transition {
            Transition::Fresh => self.view_mode,
            Transition::PreviewToSource => "source",
        }
    }
    pub(crate) fn equivalent(self, other: Self) -> bool {
        Self {
            label: other.label,
            ..self
        } == other
    }
    /// The fixed waits of a case that ends after two runs.
    pub(crate) fn minimum_wait_seconds(self) -> u64 {
        self.wait_seconds(early_stop::EARLY_RUNS)
    }
    pub(crate) fn maximum_wait_seconds(self) -> u64 {
        self.wait_seconds(REPETITIONS)
    }
    fn wait_seconds(self, gated_runs: usize) -> u64 {
        let runs = if self.measure_cpu || self.private_working_set_limit().is_some() {
            gated_runs
        } else {
            early_stop::EARLY_RUNS
        };
        runs as u64 * self.run_wait_seconds()
    }
    /// The fixed waits of one run.
    pub(crate) fn run_wait_seconds(self) -> u64 {
        WARMUP_SECONDS
            + self.scroll_wait_seconds()
            + if self.measure_cpu { CPU_SECONDS } else { 0 }
            + if self.transition == Transition::PreviewToSource {
                5
            } else {
                0
            }
    }

    pub(crate) fn scroll_wait_seconds(self) -> u64 {
        if self.scrolled {
            saturation::wait_seconds(self.view_mode)
        } else {
            0
        }
    }

    /// The plan's three 20 KiB baseline gates also apply to their exact aliases.
    /// Additional image/cache/stress fixtures are observations, not new gates.
    pub(crate) fn private_working_set_limit(self) -> Option<u64> {
        SOURCE
            .iter()
            .find(|case| self.equivalent(**case))
            .map(|case| {
                baseline_private_working_set_limit(case.view_mode)
                    .expect("registered baseline view")
            })
    }
}

pub(crate) fn baseline_private_working_set_limit(view: &str) -> Option<u64> {
    let mib = match view {
        "source" => 40,
        "preview" => 52,
        "split" => 64,
        _ => return None,
    };
    Some(mib * 1024 * 1024)
}

const SOURCE: &[ResourceCase] = &[
    case("source", "source", 20, 0, true),
    case("preview", "preview", 20, 0, true),
    case("split", "split", 20, 0, true),
];
const MATH: &[ResourceCase] = &[
    case("source-20-math-lazy", "source", 20, 0, true),
    case("preview-no-math", "preview", 0, 0, false),
    case("preview-1-math", "preview", 1, 0, false),
    case("preview-20-math", "preview", 20, 0, true),
    case("split-20-math", "split", 20, 0, true),
    case("preview-200-unique", "preview", 200, 0, false),
];
const IMAGES: &[ResourceCase] = &[
    case("source-no-images", "source", 0, 0, false),
    case("source-12-images-lazy", "source", 0, 12, true),
    case("preview-no-images", "preview", 0, 0, false),
    case("preview-1-image", "preview", 0, 1, false),
    case("preview-12-images", "preview", 0, 12, true),
    case("split-12-images", "split", 0, 12, true),
    case("preview-4k-image", "preview", 0, 0, false).image(ImageResourceFixture::FourK),
    case("preview-image-cache-saturated", "preview", 0, 0, true).saturated(),
    case("split-image-cache-saturated", "split", 0, 0, true).saturated(),
    case("source-after-preview-cache-release", "preview", 0, 0, true)
        .saturated()
        .release(),
];

impl ResourceModule {
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::SourcePreview => "source-preview",
            Self::Math => "math",
            Self::Images => "images",
            Self::Window => "window",
            Self::Zoom => "zoom",
        }
    }
    pub(crate) const fn ledger_id(self) -> &'static str {
        match self {
            Self::SourcePreview => "resources-source-preview",
            Self::Math => "resources-math",
            Self::Images => "resources-images",
            Self::Window => "resources-window",
            Self::Zoom => "resources-zoom",
        }
    }
    pub(crate) const fn receipt(self) -> &'static str {
        match self {
            Self::SourcePreview => "dist/evidence/resources/source-preview.json",
            Self::Math => "dist/evidence/resources/math.json",
            Self::Images => "dist/evidence/resources/images.json",
            Self::Window => "dist/evidence/resources/window.json",
            Self::Zoom => "dist/evidence/resources/zoom.json",
        }
    }
    pub(crate) const fn task_label(self) -> &'static str {
        match self {
            Self::SourcePreview => "copied Release Source/Preview/Split resource measurement",
            Self::Math => "copied Release Phase 6 math resource matrix",
            Self::Images => "copied Release Phase 7 image resource matrix",
            Self::Window => "copied Release Phase 8 hidden-window resource matrix",
            Self::Zoom => "copied Release Phase 10 zoom resource matrix",
        }
    }
    pub(crate) const fn cases(self) -> &'static [ResourceCase] {
        match self {
            Self::SourcePreview => SOURCE,
            Self::Math => MATH,
            Self::Images => IMAGES,
            _ => &[],
        }
    }
    pub(crate) fn cohorts(self) -> Vec<(&'static str, bool, u64)> {
        match self {
            Self::Window => early_stop::WINDOW_STATES
                .into_iter()
                .map(|name| (name, true, WARMUP_SECONDS))
                .chain(
                    window_comparison::CASES
                        .iter()
                        .map(|case| (case.label, true, WARMUP_SECONDS)),
                )
                .collect(),
            Self::Zoom => zoom::CASES
                .iter()
                .map(|case| (case.fixture.label, case.fixture.measure_cpu, WARMUP_SECONDS))
                .collect(),
            _ => self
                .cases()
                .iter()
                .map(|case| (case.label, case.measure_cpu, WARMUP_SECONDS))
                .collect(),
        }
    }
}

/// One command, one candidate and one sampling protocol. Failed executions never enter this cache.
#[cfg(any(windows, test))]
pub(crate) struct ScenarioCache<T> {
    entries: Vec<(ResourceCase, T)>,
}
#[cfg(any(windows, test))]
impl<T> Default for ScenarioCache<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}
#[cfg(any(windows, test))]
impl<T: Clone> ScenarioCache<T> {
    #[cfg(windows)]
    pub(crate) fn contains(&self, case: ResourceCase) -> bool {
        self.entries
            .iter()
            .any(|(origin, _)| origin.equivalent(case))
    }
    pub(crate) fn measure(
        &mut self,
        case: ResourceCase,
        run: impl FnOnce() -> Result<T, String>,
    ) -> Result<(T, Option<&'static str>), String> {
        if let Some((origin, value)) = self
            .entries
            .iter()
            .find(|(origin, _)| origin.equivalent(case))
        {
            return Ok((value.clone(), Some(origin.label)));
        }
        let value = run()?;
        self.entries.push((case, value.clone()));
        Ok((value, None))
    }
}

/// The fixed waits when every case ends after two runs. A case that goes on to five adds its
/// other three runs when it does.
pub(crate) fn minimum_wait_seconds(
    groups: &[ResourceModule],
    deduplicate: bool,
    filter: Option<&str>,
) -> u64 {
    wait_seconds(groups, deduplicate, filter, early_stop::EARLY_RUNS)
}

/// The fixed waits when every case that can go on to five runs does. A case without a limit that
/// is checked on each run always ends after two.
pub(crate) fn maximum_wait_seconds(
    groups: &[ResourceModule],
    deduplicate: bool,
    filter: Option<&str>,
) -> u64 {
    wait_seconds(groups, deduplicate, filter, REPETITIONS)
}

fn wait_seconds(
    groups: &[ResourceModule],
    deduplicate: bool,
    filter: Option<&str>,
    gated_runs: usize,
) -> u64 {
    let mut seen: Vec<ResourceCase> = Vec::new();
    let mut seconds = 0;
    for group in groups {
        if group.cases().is_empty() {
            // Every Window unit and Zoom case has such a limit.
            seconds += gated_runs as u64
                * group
                    .cohorts()
                    .iter()
                    .map(|(_, cpu, warmup)| warmup + if *cpu { CPU_SECONDS } else { 0 })
                    .sum::<u64>();
        }
        for &case in group.cases() {
            if filter.is_some_and(|filter| !filter.is_empty() && case.label != filter) {
                continue;
            }
            if !deduplicate || !seen.iter().any(|other| other.equivalent(case)) {
                seconds += case.wait_seconds(gated_runs);
                seen.push(case);
            }
        }
    }
    seconds
}
