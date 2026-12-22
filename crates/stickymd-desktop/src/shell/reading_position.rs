//! Viewport positions saved across view changes.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#reading-position

use stickymd_app::config::{ContentZoomPercent, ViewMode};
use stickymd_render::preview::PreviewScrollTarget;
use stickymd_render::scroll::ScrollAnchor;
use winit::dpi::PhysicalSize;

use super::DesktopShell;
use crate::geometry::{PaneRect, geometry};
use crate::host::Host;

#[derive(Default)]
pub(super) struct ReadingPositions {
    modes: [Position; 3],
    previous: Option<ViewMode>,
    layout: Option<(PhysicalSize<u32>, f64, ContentZoomPercent)>,
}

#[derive(Clone, Copy, Default)]
struct Position {
    source: Option<(usize, f32, f32)>,
    preview: Option<f32>,
}

fn mode_index(mode: ViewMode) -> usize {
    match mode {
        ViewMode::Source => 0,
        ViewMode::Preview => 1,
        ViewMode::Split => 2,
    }
}

pub(super) struct ViewPlacement {
    saved: Position,
    source_top: Option<ScrollAnchor>,
    preview_top: Option<ScrollAnchor>,
}

impl<H: Host> DesktopShell<H> {
    pub(super) fn update_reading_layout(&mut self) {
        let zoom = self.app.config().current().content_zoom_percent;
        let layout = self.shell_view().map(|(size, dpi)| (size, dpi, zoom));
        if self.reading_positions.layout != layout {
            self.reading_positions = ReadingPositions {
                layout,
                ..ReadingPositions::default()
            };
        }
    }

    pub(super) fn reading_placement(&mut self, from: ViewMode, to: ViewMode) -> ViewPlacement {
        self.update_reading_layout();
        let generation = self.app.coordinator().view().generation;
        let source = self
            .projection
            .as_ref()
            .filter(|p| from != ViewMode::Preview && p.projected_generation() == generation);
        let frame = self
            .preview_frame
            .as_ref()
            .filter(|frame| from != ViewMode::Source && frame.generation() == generation);
        let sync = self.app.config().current().split_scroll_sync;
        let arriving = &mut self.reading_positions.modes[mode_index(to)];
        if self.reading_positions.previous != Some(to) {
            *arriving = Position::default();
        }
        let saved = *arriving;
        let (source_rewraps, preview_rewraps, preview_fills_old) = self
            .reading_positions
            .layout
            .map_or((false, false, false), |(size, dpi, _)| {
                let old = geometry(from, size, dpi as f32);
                let new = geometry(to, size, dpi as f32);
                let rewraps = |old: Option<PaneRect>, new: Option<PaneRect>| {
                    old.zip(new)
                        .is_some_and(|(old, new)| old.width != new.width)
                };
                (
                    rewraps(old.source, new.source),
                    rewraps(old.preview, new.preview),
                    old.preview
                        .zip(frame)
                        .is_some_and(|(pane, frame)| super::render::fills_pane(frame, pane)),
                )
            });
        self.reading_positions.previous = Some(from);
        let leaving = &mut self.reading_positions.modes[mode_index(from)];
        leaving.source = source.map(|p| {
            let scroll = p.scroll();
            (scroll.line, scroll.vertical, scroll.horizontal)
        });
        // A visit cut short before its restored frame arrived still has its exact offset.
        if preview_fills_old {
            leaving.preview = Some(self.preview_scroll_y);
        }

        let source_anchor = || source.map(|p| p.scroll_anchor());
        let preview_anchor =
            || frame.and_then(|frame| frame.scroll_anchor_at_y(self.preview_scroll_y));
        let align_new_pane = to != ViewMode::Split || sync;
        ViewPlacement {
            saved,
            source_top: if saved.source.is_some() || to == ViewMode::Preview {
                None
            } else if source_rewraps {
                source_anchor()
            } else if from == ViewMode::Preview && align_new_pane {
                preview_anchor()
            } else {
                None
            },
            preview_top: if saved.preview.is_some() || to == ViewMode::Source {
                None
            } else if preview_rewraps {
                preview_anchor()
            } else if from == ViewMode::Source && align_new_pane {
                source_anchor()
            } else {
                None
            },
        }
    }

    pub(super) fn place_reading_view(
        &mut self,
        from: ViewMode,
        mode: ViewMode,
        placement: ViewPlacement,
    ) {
        if mode != ViewMode::Preview
            && let Some(source) = &mut self.projection
        {
            if let Some((line, vertical, horizontal)) = placement.saved.source {
                source.restore_scroll(line, vertical, horizontal);
            } else if let Some(anchor) = placement.source_top
                && (from == ViewMode::Preview || source.scroll_anchor() != anchor)
            {
                let _ = source.scroll_to_anchor(anchor);
            }
            let scroll = source.scroll();
            self.app.editor.scroll.line = scroll.line;
            self.app.editor.scroll.vertical_px = scroll.vertical;
            self.app.editor.scroll.horizontal_px = scroll.horizontal;
        }
        if mode != ViewMode::Source {
            if let Some(offset) = placement.saved.preview {
                if offset != self.preview_scroll_y {
                    self.preview_frame = None;
                    self.preview_frame_viewport = None;
                }
                self.preview_scroll_y = offset;
            } else if let Some(anchor) = placement.preview_top {
                self.app.align_preview(PreviewScrollTarget::Top(anchor));
            }
        }
    }
}

#[cfg(test)]
mod tests;
