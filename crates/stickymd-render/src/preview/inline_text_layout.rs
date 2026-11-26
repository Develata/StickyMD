//! A text piece laid out on its own line, for a formula that shows as error text.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#native-preview-layout

use cosmic_text::{Align, FontSystem, Metrics, Wrap};

use crate::source::FontSelection;

use super::RenderSpan;
use super::copy::SelectionText;
use super::layout::{InlinePiece, LayoutContent};
use super::text_layout::{TextLayoutCache, make_text_chunk};

pub(super) fn text_piece(
    font_system: &mut FontSystem,
    fonts: &FontSelection,
    span: &RenderSpan,
    metrics: Metrics,
    selection_text: &mut SelectionText,
    text_layout_cache: &mut TextLayoutCache,
) -> InlinePiece {
    text_spans_piece(
        font_system,
        fonts,
        std::slice::from_ref(span),
        metrics,
        selection_text,
        text_layout_cache,
    )
}

fn text_spans_piece(
    font_system: &mut FontSystem,
    fonts: &FontSelection,
    spans: &[RenderSpan],
    metrics: Metrics,
    selection_text: &mut SelectionText,
    text_layout_cache: &mut TextLayoutCache,
) -> InlinePiece {
    let mut built = make_text_chunk(
        font_system,
        fonts,
        spans,
        0.0,
        0.0,
        1_000_000.0,
        metrics,
        Align::Left,
        Wrap::None,
        selection_text,
        text_layout_cache,
    );
    let mut chunk = built.chunks.remove(0);
    let (width, baseline) = match &chunk.content {
        LayoutContent::Text(layout) => layout.first_line_metrics(metrics.font_size),
        LayoutContent::Math(_) => (1.0, metrics.font_size),
        LayoutContent::Image(raster) => (raster.width as f32, raster.height as f32),
    };
    chunk.x = 0.0;
    chunk.y = 0.0;
    InlinePiece {
        chunk,
        boxes: built.boxes,
        decorations: built.decorations,
        width,
        height: built.height,
        baseline,
    }
}
