//! When a Windows resource reading counts: decisions that need no Windows API.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-module-qualification

use super::CPU_SECONDS;
use std::time::Duration;

const ZOOM_STEP_PERCENT: u16 = 10;
const ZOOM_MAX_PERCENT: u16 = 300;

/// The average over the fixed 60 s, not over the time that passed (plan 10
/// #initial-engineering-targets). The window is never shorter, so the result is at least the
/// average of any 60 s inside it, and a slow harness cannot dilute it.
pub(crate) fn idle_cpu_percent(cpu: Duration, logical_processors: usize) -> f64 {
    cpu.as_secs_f64() / CPU_SECONDS as f64 / logical_processors as f64 * 100.0
}

/// `GetGuiResources` returns 0 both for a failure and for a process without such objects; only
/// the error code, cleared before the call, tells them apart.
pub(crate) fn gui_object_count(kind: &str, count: u32, error: u32) -> Result<u32, String> {
    if count == 0 && error != 0 {
        Err(format!(
            "GetGuiResources({kind}) failed with Windows error {error}"
        ))
    } else {
        Ok(count)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ZoomKey {
    In,
    Out,
}

/// The key that must change a zoom of `percent`, and the zoom the product then writes.
pub(crate) fn zoom_step(percent: u16) -> (ZoomKey, u16) {
    if percent >= ZOOM_MAX_PERCENT {
        (ZoomKey::Out, percent - ZOOM_STEP_PERCENT)
    } else {
        (ZoomKey::In, percent + ZOOM_STEP_PERCENT)
    }
}

/// Whether the product has written its configuration after the zoom step, and with it the view
/// it runs in. The harness seeds this file, so nothing in it counts before the zoom has moved.
pub(crate) fn wrote_loaded_state(config: &str, view: &str, percent: u16) -> Result<bool, String> {
    let field = |key: &str| {
        config.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim())
        })
    };
    if field("content_zoom_percent") != Some(percent.to_string().as_str()) {
        return Ok(false);
    }
    let observed = field("view_mode");
    if observed == Some(format!("\"{view}\"").as_str()) {
        Ok(true)
    } else {
        Err(format!(
            "the product runs in view {} where the case measures {view}",
            observed.unwrap_or("<missing>")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_harness_cannot_dilute_idle_cpu_below_the_limit() {
        let limit = crate::resource_plan::IDLE_CPU_PERCENT_LIMIT;
        let cpu = Duration::from_millis(500);
        // Over the 63 s that passed, the same CPU would read 0.0992% and pass.
        assert!(cpu.as_secs_f64() / 63.0 / 8.0 * 100.0 < limit);
        assert!(idle_cpu_percent(cpu, 8) > limit);
        assert!(idle_cpu_percent(Duration::from_millis(480), 8) <= limit);
    }

    #[test]
    fn a_failed_gui_query_is_not_zero_objects() {
        assert!(gui_object_count("GDI", 0, 5).unwrap_err().contains("GDI"));
        assert_eq!(gui_object_count("GDI", 0, 0), Ok(0));
        // A stale code beside a real count is not a failure.
        assert_eq!(gui_object_count("USER", 29, 5), Ok(29));
    }

    #[test]
    fn every_measured_zoom_has_a_key_that_changes_it() {
        assert_eq!(zoom_step(50), (ZoomKey::In, 60));
        assert_eq!(zoom_step(100), (ZoomKey::In, 110));
        assert_eq!(zoom_step(300), (ZoomKey::Out, 290));
    }

    #[test]
    fn only_a_configuration_the_product_wrote_confirms_the_view() {
        let config = |view: &str, zoom: u16| {
            format!("view_mode = \"{view}\"\ncontent_zoom_percent = {zoom}\n")
        };
        // The seeded file of a product that ignored the key, or loaded another zoom.
        assert_eq!(
            wrote_loaded_state(&config("split", 50), "split", 60),
            Ok(false)
        );
        assert_eq!(
            wrote_loaded_state(&config("split", 110), "split", 60),
            Ok(false)
        );
        assert_eq!(
            wrote_loaded_state("view_mode = \"split\"\n", "split", 110),
            Ok(false)
        );
        assert_eq!(
            wrote_loaded_state(&config("split", 60), "split", 60),
            Ok(true)
        );
        for wrong in [config("source", 60), "content_zoom_percent = 60\n".into()] {
            assert!(wrote_loaded_state(&wrong, "split", 60).is_err());
        }
    }
}
