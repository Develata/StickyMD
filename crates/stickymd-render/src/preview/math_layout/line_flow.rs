//! Vertical flow of a mixed paragraph: runs of text and inline objects, display formulas on their
//! own lines, and hard breaks.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#display-math-in-paragraph

use cosmic_text::{Align, FontSystem, Metrics};

use crate::preview::layout::{
    BODY_SIZE_DIP, ChunkBuild, DecorationRole, InlinePiece, LayoutChunk, LayoutContent,
    LayoutDecoration,
};
use crate::preview::text_layout::{
    InlineItem, InlineLayout, ObjectPlace, TextLayoutCache, layout_inline,
};
use crate::preview::{PreviewRect, RenderSpan};
use crate::source::FontSelection;

/// Stacks a paragraph's parts top to bottom. A run of text and inline objects is wrapped as one
/// (`layout_inline`); a display formula is centered alone on its line. `embedded` formulas also
/// get a background and a gap to their neighbouring lines; a standalone display block has its own
/// background and the block gap.
pub(super) struct LineFlow {
    x: f32,
    top: f32,
    width: f32,
    metrics: Metrics,
    embedded: bool,
    scale: f32,
    line_y: f32,
    /// The last part placed was a run whose last line a hard break next to it ends, so that break
    /// adds no blank line.
    run_ends_line: bool,
    /// The last placed piece was an own-line formula: the next one is separated by the gap.
    after_formula: bool,
    /// The formula's line is already over, so one hard break next to it is that line break and
    /// must not add a blank line. Spent by the first break, or by any further piece.
    break_free: bool,
    output: ChunkBuild,
}

impl LineFlow {
    pub(super) fn new(x: f32, y: f32, width: f32, metrics: Metrics, embedded: bool) -> Self {
        Self {
            x,
            top: y,
            width,
            metrics,
            embedded,
            scale: metrics.font_size / BODY_SIZE_DIP,
            line_y: y,
            run_ends_line: false,
            after_formula: false,
            break_free: false,
            output: ChunkBuild {
                chunks: Vec::new(),
                height: 0.0,
                boxes: Vec::new(),
                decorations: Vec::new(),
            },
        }
    }

    fn gap(&self) -> f32 {
        if self.embedded { 6.0 * self.scale } else { 0.0 }
    }

    /// A hard break: ends the run's last line, or leaves an empty line when there is none to end.
    pub(super) fn hard_break(&mut self) {
        if std::mem::take(&mut self.break_free) || std::mem::take(&mut self.run_ends_line) {
            return;
        }
        self.line_y += self.metrics.line_height;
    }

    /// Places a run laid out by `layout_inline`, with `objects` the pieces of its objects in
    /// item order. `objects_first` puts their chunks before the text's, as when the run opens with
    /// one: the first chunk tells a list marker what the item opens with.
    pub(super) fn place_run(
        &mut self,
        run: InlineLayout<'_>,
        objects: Vec<InlinePiece>,
        objects_first: bool,
    ) {
        self.start_piece();
        self.after_formula = false;
        let (x, y) = (self.x, self.line_y);
        let text = LayoutChunk {
            scroll_with_block: true,
            content: LayoutContent::Text(run.text),
            x,
            y,
        };
        let mut text = Some(text);
        if !objects_first {
            self.output.chunks.extend(text.take());
        }
        for (mut piece, place) in objects.into_iter().zip(run.objects.iter().copied()) {
            fit_to_row(&mut piece, place);
            self.push_piece(piece, x + place.x, y + place.top);
        }
        self.output.chunks.extend(text);
        self.line_y += run.height;
        self.run_ends_line = true;
    }

    pub(super) fn place_own_line(&mut self, piece: InlinePiece) {
        let after_formula = self.after_formula;
        self.start_piece();
        let gap = self.gap();
        if std::mem::take(&mut self.run_ends_line) || (self.line_y > self.top && !after_formula) {
            self.line_y += gap;
        }
        let top = self.line_y;
        let baseline = piece.baseline.max(self.metrics.font_size);
        let descent = (piece.height - piece.baseline)
            .max(self.metrics.line_height - self.metrics.font_size)
            .max(0.0);
        let height = (baseline + descent).max(self.metrics.line_height);
        let left = self.x + ((self.width - piece.width) * 0.5).max(0.0);
        let piece_top = top + baseline - piece.baseline;
        self.push_piece(piece, left, piece_top);
        self.line_y += height;
        if self.embedded {
            let scale = self.scale;
            self.output.decorations.push(LayoutDecoration {
                rect: PreviewRect {
                    x: self.x - 7.0 * scale,
                    y: top - 3.0 * scale,
                    width: self.width + 14.0 * scale,
                    height: height + 6.0 * scale,
                },
                role: DecorationRole::EmbeddedMathBackground,
            });
        }
        self.after_formula = true;
        self.break_free = true;
    }

    /// Adds `piece` with its left edge at `x` and its top at `y`.
    fn push_piece(&mut self, mut piece: InlinePiece, x: f32, y: f32) {
        piece.chunk.x = x;
        piece.chunk.y = y;
        for text_box in &mut piece.boxes {
            text_box.rect.x += x;
            text_box.rect.y += y;
            text_box.start_x += x;
            text_box.end_x += x;
            if let Some((top, bottom)) = &mut text_box.hit_row {
                *top += y;
                *bottom += y;
            }
        }
        for decoration in &mut piece.decorations {
            decoration.rect.x += x;
            decoration.rect.y += y;
        }
        self.output.chunks.push(piece.chunk);
        self.output.boxes.extend(piece.boxes);
        self.output.decorations.extend(piece.decorations);
    }

    fn start_piece(&mut self) {
        if self.after_formula {
            self.line_y += self.gap();
        }
        self.break_free = false;
    }

    pub(super) fn width(&self) -> f32 {
        self.width
    }

    pub(super) fn finish(mut self) -> ChunkBuild {
        self.output.height = (self.line_y - self.top).max(self.metrics.line_height);
        self.output
    }
}

/// Routes an object placed in a run under its row in the hit index, so the index keeps one row
/// per line however tall the object is; in a right-to-left row its logical start is its right
/// edge. It still draws, highlights and takes actions in its own rectangle.
fn fit_to_row(piece: &mut InlinePiece, place: ObjectPlace) {
    let top = place.row_top - place.top;
    for item in &mut piece.boxes {
        item.hit_row = Some((top, top + place.row_height));
        if place.rtl {
            std::mem::swap(&mut item.start_x, &mut item.end_x);
        }
    }
    if let LayoutContent::Text(text) = &mut piece.chunk.content {
        text.set_hit_band(top, place.row_height, place.rtl);
    }
}

/// The parts of a run gathered until something ends it: a hard break, an own-line formula, or the
/// paragraph's end.
#[derive(Default)]
pub(super) struct Run {
    items: Vec<RunItem>,
}

enum RunItem {
    /// The span at this index, and the display range its copy text was given.
    Text {
        span: usize,
        selection: std::ops::Range<usize>,
    },
    Object(InlinePiece),
}

impl Run {
    pub(super) fn push_text(&mut self, span: usize, selection: std::ops::Range<usize>) {
        self.items.push(RunItem::Text { span, selection });
    }

    pub(super) fn push_object(&mut self, piece: InlinePiece) {
        self.items.push(RunItem::Object(piece));
    }

    /// Takes span `span` out of the run when it is the run's last part. Its copy text stays.
    pub(super) fn drop_last_text(&mut self, span: usize) {
        if matches!(self.items.last(), Some(RunItem::Text { span: last, .. }) if *last == span) {
            self.items.pop();
        }
    }

    /// Lays the run out in `flow` and empties it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn place(
        &mut self,
        flow: &mut LineFlow,
        font_system: &mut FontSystem,
        fonts: &FontSelection,
        spans: &[RenderSpan],
        metrics: Metrics,
        align: Align,
        cache: &mut TextLayoutCache,
    ) {
        if self.items.is_empty() {
            return;
        }
        let items = std::mem::take(&mut self.items);
        let objects_first = matches!(items.first(), Some(RunItem::Object(_)));
        let inline: Vec<InlineItem<'_>> = items
            .iter()
            .map(|item| match item {
                RunItem::Text { span, selection } => InlineItem::Text {
                    span: &spans[*span],
                    selection: selection.clone(),
                },
                RunItem::Object(piece) => InlineItem::Object {
                    width: piece.width,
                    height: piece.height,
                    baseline: piece.baseline,
                },
            })
            .collect();
        let laid_out = layout_inline(
            font_system,
            fonts,
            &inline,
            flow.width(),
            metrics,
            align,
            cache,
        );
        let objects = items
            .into_iter()
            .filter_map(|item| match item {
                RunItem::Object(piece) => Some(piece),
                RunItem::Text { .. } => None,
            })
            .collect();
        flow.place_run(laid_out, objects, objects_first);
    }
}
