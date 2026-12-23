//! When a Windows resource reading counts: decisions that need no Windows API.
//! plan_ref: docs/plan/11_testing_and_release.md#resource-module-qualification

use super::{CPU_SECONDS, IDLE_CPU_BUDGET_DIVISOR};
use crate::dock_strip::{Area, PrimaryDockEdge, primary_edge_collapsed};
use std::time::Duration;

const ZOOM_STEP_PERCENT: u16 = 10;
const ZOOM_MAX_PERCENT: u16 = 300;

/// A shown window is visible, restored and fully contained in a single display's work area,
/// with no collapsed strip on any work-area edge.
pub(crate) fn window_is_shown(
    visible: bool,
    iconic: bool,
    rect: Area,
    work_areas: &[Area],
) -> bool {
    let area = u64::from(rect.width) * u64::from(rect.height);
    visible
        && !iconic
        && area > 0
        && work_areas
            .iter()
            .any(|&work| rect.intersection_area(work) == area)
        && !work_areas.iter().any(|&work| {
            PrimaryDockEdge::ALL
                .iter()
                .any(|&edge| primary_edge_collapsed(rect, work, edge))
        })
}

/// CPU time charged against the fixed 60 s window (plan 10 #initial-engineering-targets).
pub(crate) struct IdleCpu {
    nanos: u128,
    capacity_nanos: u128,
}

impl IdleCpu {
    pub(crate) fn new(cpu: Duration, logical_processors: usize) -> Self {
        Self {
            nanos: cpu.as_nanos(),
            capacity_nanos: Duration::from_secs(CPU_SECONDS).as_nanos()
                * logical_processors as u128,
        }
    }

    pub(crate) fn exceeds_limit(&self) -> bool {
        self.nanos * IDLE_CPU_BUDGET_DIVISOR > self.capacity_nanos
    }

    pub(crate) fn percent(&self) -> f64 {
        // One percent of the fixed window's CPU capacity is a whole number of nanoseconds.
        // Convert after the integer division so equality at the gate is preserved.
        self.nanos as f64 / (self.capacity_nanos / 100) as f64
    }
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
    use crate::resource_plan::IDLE_CPU_PERCENT_LIMIT;

    const PRIMARY: Area = Area {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };

    #[test]
    fn a_ten_pixel_primary_strip_is_not_shown() {
        let rect = Area {
            x: -510,
            y: 100,
            width: 520,
            height: 680,
        };
        assert!(primary_edge_collapsed(rect, PRIMARY, PrimaryDockEdge::Left));
        assert!(!window_is_shown(true, false, rect, &[PRIMARY]));

        // The same strip still counts as collapsed when the neighbour covers the rest.
        let secondary = Area {
            x: -1920,
            ..PRIMARY
        };
        assert!(!window_is_shown(true, false, rect, &[PRIMARY, secondary]));
    }

    #[test]
    fn a_window_stuck_halfway_through_collapse_is_not_shown() {
        let rect = Area {
            x: -250,
            y: 100,
            width: 520,
            height: 680,
        };
        assert!(!window_is_shown(true, false, rect, &[PRIMARY]));
        let secondary = Area {
            x: -1920,
            ..PRIMARY
        };
        assert!(!window_is_shown(true, false, rect, &[PRIMARY, secondary]));
    }

    #[test]
    fn a_window_on_a_disconnected_monitor_is_not_shown() {
        let rect = Area {
            x: 2000,
            y: 100,
            width: 520,
            height: 680,
        };
        assert!(!window_is_shown(true, false, rect, &[PRIMARY]));
    }

    #[test]
    fn a_window_straddling_adjacent_monitors_is_not_shown() {
        let secondary = Area { x: 1920, ..PRIMARY };
        let rect = Area {
            x: 1660,
            y: 100,
            width: 520,
            height: 680,
        };
        assert!(!window_is_shown(true, false, rect, &[PRIMARY, secondary]));

        // Staggering the secondary leaves the top-right part of the window uncovered.
        let secondary = Area {
            y: 125,
            ..secondary
        };
        assert!(!window_is_shown(true, false, rect, &[PRIMARY, secondary]));
    }

    #[test]
    fn a_default_window_at_common_dpis_can_reach_a_work_area_edge() {
        for dpi in [96, 120, 144, 192, 240] {
            let width = (520 * dpi / 96).min(PRIMARY.width);
            let height = (680 * dpi / 96).min(PRIMARY.height);
            let rect = Area {
                x: PRIMARY.width as i32 - width as i32,
                y: PRIMARY.height as i32 - height as i32,
                width,
                height,
            };
            assert!(window_is_shown(true, false, rect, &[PRIMARY]), "DPI {dpi}");
        }
    }

    #[test]
    fn a_default_window_can_touch_both_edges_of_an_offset_work_area() {
        for work in [
            Area {
                x: 48,
                y: 0,
                width: 1872,
                height: 1080,
            },
            Area {
                x: 0,
                y: 48,
                width: 1920,
                height: 1032,
            },
        ] {
            let rect = Area {
                x: work.x,
                y: work.y,
                width: 520,
                height: 680,
            };
            assert!(window_is_shown(true, false, rect, &[work]), "{work:?}");
        }
    }

    #[test]
    fn a_shown_window_can_be_in_overlapping_or_duplicate_work_areas() {
        let rect = Area {
            x: 100,
            y: 100,
            width: 520,
            height: 680,
        };
        let overlapping = Area { x: 440, ..PRIMARY };
        assert!(window_is_shown(true, false, rect, &[overlapping, PRIMARY]));
        assert!(window_is_shown(true, false, rect, &[PRIMARY, PRIMARY]));
    }

    #[test]
    fn a_slow_harness_cannot_dilute_idle_cpu_below_the_limit() {
        let limit = crate::resource_plan::IDLE_CPU_PERCENT_LIMIT;
        let cpu = Duration::from_millis(500);
        // Over the 63 s that passed, the same CPU would read 0.0992% and pass.
        assert!(cpu.as_secs_f64() / 63.0 / 8.0 * 100.0 < limit);
        assert!(IdleCpu::new(cpu, 8).exceeds_limit());
        assert!(!IdleCpu::new(Duration::from_millis(480), 8).exceeds_limit());
    }

    #[test]
    fn idle_cpu_accepts_exact_budget_on_28_and_37_processors() {
        for processors in [28, 37] {
            let at = Duration::from_millis(60 * processors as u64);
            for (time, over) in [
                (at - Duration::from_nanos(100), false),
                (at, false),
                (at + Duration::from_nanos(100), true),
            ] {
                let cpu = IdleCpu::new(time, processors);
                assert_eq!(cpu.exceeds_limit(), over);
                assert_eq!(cpu.percent() > IDLE_CPU_PERCENT_LIMIT, over);
            }
            assert_eq!(
                IdleCpu::new(at, processors).percent(),
                IDLE_CPU_PERCENT_LIMIT
            );
        }
    }

    #[test]
    fn a_collapsed_strip_on_a_secondary_monitor_is_not_shown() {
        let primary = PRIMARY;
        let secondary = Area {
            x: 1920,
            y: 0,
            ..primary
        };
        let rect = Area {
            x: 3836,
            y: 100,
            width: 520,
            height: 680,
        };
        assert!(!window_is_shown(true, false, rect, &[primary, secondary]));
        // A strip on the shared edge still matches when both work areas cover the window.
        let rect = Area { x: 1404, ..rect };
        assert!(!window_is_shown(true, false, rect, &[primary, secondary]));
    }

    #[test]
    fn a_secondary_strip_on_a_mixed_dpi_shared_edge_is_not_shown() {
        let secondary = Area { x: 1920, ..PRIMARY };
        // Docking on the 120 DPI secondary leaves 3 px even if the window reports 96 DPI.
        let rect = Area {
            x: 1273,
            y: 100,
            width: 650,
            height: 850,
        };
        assert!(!window_is_shown(true, false, rect, &[PRIMARY, secondary]));
    }

    #[test]
    fn a_shown_secondary_window_can_cross_the_primary_top_coordinate() {
        let primary = PRIMARY;
        let secondary = Area {
            x: 1920,
            y: -800,
            ..primary
        };
        // Its bottom is at y=2, but it is fully inside the secondary work area.
        let rect = Area {
            x: 2000,
            y: -678,
            width: 520,
            height: 680,
        };
        let work_areas = [primary, secondary];
        assert!(!primary_edge_collapsed(rect, primary, PrimaryDockEdge::Top));
        assert!(window_is_shown(true, false, rect, &work_areas));
        assert!(!window_is_shown(false, false, rect, &work_areas));
    }

    #[test]
    fn minimize_is_defined_by_the_native_flag_at_any_coordinate() {
        let work = Area {
            x: -34_000,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let rect = Area {
            x: -33_800,
            y: 100,
            width: 520,
            height: 680,
        };
        assert!(window_is_shown(true, false, rect, &[work]));
        let rect = Area { x: 100, ..rect };
        let primary = Area { x: 0, ..work };
        assert!(!window_is_shown(true, true, rect, &[primary]));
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
