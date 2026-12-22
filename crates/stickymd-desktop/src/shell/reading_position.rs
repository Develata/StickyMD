//! Viewport positions saved across view changes.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#reading-position

use stickymd_app::config::ViewMode;
use stickymd_render::preview::PreviewScrollTarget;
use stickymd_render::scroll::ScrollAnchor;
use winit::dpi::PhysicalSize;

use super::DesktopShell;
use crate::host::Host;

#[derive(Default)]
pub(super) struct ReadingPositions {
    modes: [Position; 3],
    previous_mode: Option<ViewMode>,
    /// The window size and document scale the offsets were read under: they are pixels of it.
    layout: Option<(PhysicalSize<u32>, f32)>,
}

#[derive(Clone, Copy, Default)]
struct Position {
    source: Option<(usize, f32, f32)>,
    preview: Option<f32>,
}

fn index(mode: ViewMode) -> usize {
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
    pub(super) fn reading_placement(&mut self, from: ViewMode, to: ViewMode) -> ViewPlacement {
        let layout = self
            .shell_view()
            .map(|(size, _)| (size, self.document_scale_factor()));
        if self.reading_positions.layout != layout {
            self.reading_positions = ReadingPositions {
                layout,
                ..ReadingPositions::default()
            };
        }
        let generation = self.app.coordinator().view().generation;
        let source = self
            .projection
            .as_ref()
            .filter(|p| p.projected_generation() == generation);
        let frame = self
            .preview_frame
            .as_ref()
            .filter(|f| f.generation() == generation);
        let sync = self.app.config().current().split_scroll_sync;
        let mut saved = self.reading_positions.modes[index(to)];
        let returning = self.reading_positions.previous_mode == Some(to);
        if !returning {
            // A pane that stays visible keeps its live offset.
            if from != ViewMode::Preview {
                saved.source = None;
            }
            if from != ViewMode::Source {
                saved.preview = None;
            }
        }
        if to == ViewMode::Split && !sync && !returning {
            saved = Position::default();
        }
        self.reading_positions.previous_mode = Some(from);
        let leaving = &mut self.reading_positions.modes[index(from)];
        *leaving = Position {
            source: source.filter(|_| from != ViewMode::Preview).map(|p| {
                let scroll = p.scroll();
                (scroll.line, scroll.vertical, scroll.horizontal)
            }),
            // A visit that never showed its new frame has no new offset to remember.
            preview: if from != ViewMode::Source && frame.is_some() {
                Some(self.preview_scroll_y)
            } else {
                leaving.preview
            },
        };
        let align_new_pane = from != ViewMode::Split && (to != ViewMode::Split || sync);
        ViewPlacement {
            saved,
            source_top: if align_new_pane && from == ViewMode::Preview && saved.source.is_none() {
                frame.and_then(|frame| frame.scroll_anchor_at_y(frame.scroll_y()))
            } else {
                None
            },
            preview_top: if align_new_pane && from == ViewMode::Source && saved.preview.is_none() {
                source.map(|p| p.scroll_anchor())
            } else {
                None
            },
        }
    }

    pub(super) fn place_reading_view(&mut self, mode: ViewMode, placement: ViewPlacement) {
        if mode != ViewMode::Preview
            && let Some(source) = &mut self.projection
        {
            if let Some((line, vertical, horizontal)) = placement.saved.source {
                source.restore_scroll(line, vertical, horizontal);
            } else if let Some(anchor) = placement.source_top {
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
