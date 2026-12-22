//! Preview interaction that needs no window.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#native-preview-layout

mod formula_hint;
mod input;

pub use formula_hint::{HintBounds, hint_origin, paint_formula_hint};
pub use input::{meaningful_preview_drag, pane_local, view_cursor};
