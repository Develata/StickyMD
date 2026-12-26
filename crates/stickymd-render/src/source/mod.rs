//! Native source-editor projection and painting.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor

mod fonts;
mod geometry;
mod layout_window;
mod lines;
mod paint;
mod projection;
mod rendering;
mod scrollbar;

pub use fonts::{
    CJK_CANDIDATES, FontSelection, ScriptClass, ScriptRun, is_cjk, segment_script_runs,
};
pub use projection::{
    EditorRect, PreeditVisual, SourceInitializationMilestone, SourceProjection,
    SourceProjectionError,
};
pub use rendering::{SourceTheme, UiTextBlock, UiTextSpec};
pub use scrollbar::SourceScrollMetrics;
