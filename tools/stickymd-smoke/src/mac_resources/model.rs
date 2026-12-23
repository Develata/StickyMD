//! Deterministic inputs, raw observations, and resource calculations.
//! plan_ref: docs/plan/10_performance_reliability.md#macos-gates

/// The PID `proc_pid_rusage` is called with: the `u32` `Child::id` gives, converted to `c_int`
/// as the sampler converts it; `None` when it does not fit. The reader takes a recorded PID the
/// same way (gate review round 2, R2-7).
pub(super) fn sampled_pid(pid: u32) -> Option<std::ffi::c_int> {
    std::ffi::c_int::try_from(pid).ok()
}

/// One measured scenario: the view the note opens in, its memory gate, and whether the window is
/// hidden through the menu-bar menu before the warm-up.
#[derive(Clone, Copy, Debug)]
pub(super) struct Scenario {
    pub name: &'static str,
    pub mode: &'static str,
    pub limit: u64,
    pub hidden: bool,
}

pub(super) const SCENARIOS: [Scenario; 4] = [
    Scenario {
        name: "source",
        mode: "source",
        limit: 72 * 1024 * 1024,
        hidden: false,
    },
    Scenario {
        name: "preview",
        mode: "preview",
        limit: 96 * 1024 * 1024,
        hidden: false,
    },
    Scenario {
        name: "split",
        mode: "split",
        limit: 128 * 1024 * 1024,
        hidden: false,
    },
    // `10`: "Hidden to tray", 48 MiB. It opens in Source, as a first launch does.
    Scenario {
        name: "hidden",
        mode: "source",
        limit: 48 * 1024 * 1024,
        hidden: true,
    },
];
/// The menu-bar item that hides the window.
pub(super) const HIDE_ITEM: &str = "隐藏";
/// How long the window may stay on screen after the menu-bar command.
#[cfg(target_os = "macos")]
pub(super) const HIDE_SECONDS: u64 = 5;

pub(super) fn fixture() -> String {
    let mut note = String::from("# Resource fixture / 资源测量\n\n");
    for index in 1..=20 {
        note.push_str(&format!("## Section {index} / 章节\n\n$$\nx_{{{index}}} = \\frac{{{index}}}{{1 + {index}}}\n$$\n\n"));
        for _ in 0..8 {
            note.push_str("中文草稿与 Latin text: a deterministic paragraph for layout, editing and preview.\n\n");
        }
    }
    const PADDING: &str = "中文与 English text for the resource baseline.\n";
    while note.len() + PADDING.len() < 20 * 1024 {
        note.push_str(PADDING);
    }
    note.extend(std::iter::repeat_n(' ', 20 * 1024 - note.len() - 1));
    note.push('\n');
    note
}

pub(super) fn config(mode: &str) -> String {
    format!("version = 1\ntheme = \"light\"\nview_mode = \"{mode}\"\n")
}

#[derive(Clone, Debug)]
pub(super) struct Sample {
    pub elapsed_seconds: f64,
    pub footprint_bytes: u64,
    pub user_ticks: u64,
    pub system_ticks: u64,
    pub pkg_idle_wakeups: u64,
    pub interrupt_wakeups: u64,
}

#[derive(Debug, PartialEq)]
pub(super) struct Metrics {
    pub footprint_bytes: u64,
    pub idle_cpu_percent: f64,
    pub interrupt_wakeups_per_second: f64,
    pub idle_wakeups_per_second: f64,
}

#[derive(Debug)]
pub(super) struct Run {
    pub repetition: usize,
    pub pid: Option<u32>,
    pub status: &'static str,
    pub reason: String,
    pub ready_seconds: Option<f64>,
    /// How long the status item took to appear in the AX tree before the hide (Hidden only).
    pub status_item_wait_seconds: Option<f64>,
    /// When the window was first seen off screen after the menu-bar command (Hidden only).
    pub hidden_seconds: Option<f64>,
    pub exit_seconds: Option<f64>,
    pub exit_status: Option<String>,
    pub samples: Vec<Sample>,
    pub metrics: Option<Metrics>,
    pub cleanup_error: Option<String>,
    /// The view the product reported for its first complete frame (`view`).
    pub view: Option<String>,
}

impl Run {
    pub fn new(repetition: usize) -> Self {
        Self {
            repetition,
            pid: None,
            status: "ERROR",
            reason: String::new(),
            ready_seconds: None,
            status_item_wait_seconds: None,
            hidden_seconds: None,
            exit_seconds: None,
            exit_status: None,
            samples: Vec::new(),
            metrics: None,
            cleanup_error: None,
            view: None,
        }
    }
    pub fn exited(&mut self, elapsed: f64, status: String) {
        self.status = "EXITED_EARLY";
        self.reason =
            "Process exited before sampling completed; exit time is the poll observation time"
                .into();
        self.exit_seconds = Some(elapsed);
        self.exit_status = Some(status);
        self.metrics = None;
    }
}

/// How far past `10`'s 60 s window the second sample may land: scheduling only. Every VM run
/// from 2026-11-10 to 2026-11-14 overshot by at most 20 ms; an idle tail longer than this would
/// dilute the average a hard line is judged on.
pub(super) const WINDOW_TOLERANCE_SECONDS: f64 = 0.5;

/// When, after the first sample, the middle sample is taken (USER 2026-11-24, option A of review
/// round 3 B3): just before `10`'s 60 s, so the CPU between the first two samples is a lower
/// bound of the first 60 s window's whenever the middle sample lands at or before 60 s. The VM's
/// sleeps overshoot by at most 20 ms, so 0.1 s leaves room.
pub(super) const LOWER_SAMPLE_SECONDS: f64 = 59.9;

/// How far a sample's recorded instant may lie after its counters were read.
pub(super) const READ_GAP_SECONDS: f64 = 0.005;

/// Reads the counters between two looks at the clock and gives the later one as their instant.
/// A pause between the read and the clock would misstate the window the CPU was spent in, so a
/// wider gap is read again, and a reading that never gets a narrow one is an error.
pub(super) fn timed<T>(
    mut clock: impl FnMut() -> f64,
    mut read: impl FnMut() -> Result<T, String>,
) -> Result<(f64, T), String> {
    const ATTEMPTS: usize = 5;
    for _ in 0..ATTEMPTS {
        let before = clock();
        let value = read()?;
        let after = clock();
        if after - before <= READ_GAP_SECONDS {
            return Ok((after, value));
        }
    }
    Err(format!(
        "the counters took more than {READ_GAP_SECONDS} s to read, {ATTEMPTS} times in a row"
    ))
}

/// The readings between two samples. The window must be `10`'s 60 s, overshooting by at most
/// [`WINDOW_TOLERANCE_SECONDS`].
pub(super) fn metrics(
    before: &Sample,
    after: &Sample,
    numer: u32,
    denom: u32,
) -> Result<Metrics, String> {
    let seconds = after.elapsed_seconds - before.elapsed_seconds;
    let window = crate::resource_plan::CPU_SECONDS as f64;
    if !seconds.is_finite()
        || seconds < window
        || seconds > window + WINDOW_TOLERANCE_SECONDS
        || before.footprint_bytes == 0
        || after.footprint_bytes == 0
        || numer == 0
        || denom == 0
    {
        return Err("Invalid sampling interval, footprint or Mach timebase".into());
    }
    let delta = |a: u64, b: u64| b.checked_sub(a).ok_or("Resource counter decreased");
    let cpu = u128::from(delta(before.user_ticks, after.user_ticks)?)
        + u128::from(delta(before.system_ticks, after.system_ticks)?);
    // XNU credits package-idle wakeups inside the interrupt branch of thread_unblock:
    // idle is a subset, not an additional source to add to the total.
    Ok(Metrics {
        footprint_bytes: before.footprint_bytes,
        idle_cpu_percent: cpu as f64 * f64::from(numer) / f64::from(denom) / 1e9 / seconds * 100.0,
        interrupt_wakeups_per_second: delta(before.interrupt_wakeups, after.interrupt_wakeups)?
            as f64
            / seconds,
        idle_wakeups_per_second: delta(before.pkg_idle_wakeups, after.pkg_idle_wakeups)? as f64
            / seconds,
    })
}

#[derive(Debug, PartialEq)]
pub(super) struct Summary {
    pub median: f64,
    pub max: f64,
}

pub(super) fn summarize(values: impl Iterator<Item = f64>) -> Option<Summary> {
    let mut values = values.collect::<Vec<_>>();
    if values.is_empty() || values.iter().any(|value| !value.is_finite()) {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    Some(Summary {
        median: if values.len().is_multiple_of(2) {
            values[mid - 1] / 2.0 + values[mid] / 2.0
        } else {
            values[mid]
        },
        max: *values.last()?,
    })
}

/// Whether the scenario ran the `due` times, every run valid and within `limit`.
pub(super) fn passed(runs: &[Run], due: usize, limit: u64) -> bool {
    runs.len() == due
        && runs.iter().all(|run| {
            run.status == "VALID"
                && run.cleanup_error.is_none()
                && run
                    .metrics
                    .as_ref()
                    .is_some_and(|metrics| metrics.footprint_bytes <= limit)
        })
}
