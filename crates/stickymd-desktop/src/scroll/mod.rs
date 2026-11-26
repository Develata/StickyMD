//! Pane scrolling: the scrollbars' geometry, paint and gesture state, and how far a selection
//! drag past a pane's edge scrolls it.
//!
//! plan_ref: docs/plan/09_windows_shell.md#vertical-scrollbars
//! plan_ref: docs/plan/09_windows_shell.md#drag-selection-autoscroll

mod drag_autoscroll;
mod scrollbar;

pub use drag_autoscroll::{
    AUTOSCROLL_MAX_ELAPSED_MS, AUTOSCROLL_TICK_MS, AutoscrollClock, autoscroll_pixels, overshoot,
};
pub use scrollbar::{
    DragUpdate, PAGE_SHARE, PaneScroll, PointerOutcome, PressOutcome, PreviewFacts, ScrollPane,
    Scrollbar, ScrollbarDrag, ScrollbarInteraction, ScrollbarPress, gutter_at, page_pixels,
    pane_bars, preview_offset_at, preview_offset_by, preview_scroll, view_bars,
};
