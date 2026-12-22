//! Brings every image of a saturated-image-cache case through Preview before its sample.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-image-saturation

use super::{super::*, Observer, Output};
use crate::resource_plan::{ResourceCase, saturation};
use crate::window_control::{self, WindowHandle};

/// Turns the wheel over Preview at the fixture's pace and records run `run` (from 1) of `case`. The
/// caller moves the pointer out of the window and warms up afterwards, so no reading that is
/// judged holds the scroll itself.
pub(super) fn through_the_images(
    child: &mut Child,
    window: WindowHandle,
    case: ResourceCase,
    run: usize,
    output: &mut Output,
    observer: &mut dyn Observer,
) -> Result<(), String> {
    observer.stage(case.label, run, "scroll", case.scroll_wait_seconds())?;
    thread::sleep(Duration::from_secs(saturation::FIRST_FRAME_SECONDS));
    let before = process_metrics::memory(child)?.private_working_set_bytes;
    window_control::scroll_preview_at_pace(
        window,
        saturation::notches(case.view_mode),
        saturation::fixture::NOTCHES_PER_STEP,
        Duration::from_millis(saturation::fixture::STEP_PAUSE_MS),
    )?;
    thread::sleep(Duration::from_secs(saturation::LAST_FRAME_SECONDS));
    ensure_alive(child, "scrolled image resource instance")?;
    let after = process_metrics::memory(child)?.private_working_set_bytes;
    observer.waited(case.scroll_wait_seconds());
    output
        .measurements
        .extend(saturation::measurements(case, run, [before, after]));
    Ok(())
}
