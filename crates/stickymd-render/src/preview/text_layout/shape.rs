//! Immutable shaping and row locators shared only within one document layout.
//! plan_ref: docs/plan/06_markdown_math_rendering.md#native-preview-layout

use cosmic_text::{Buffer, LayoutLine, LayoutRun};

pub(super) struct TextShape {
    /// One entry for each logical line. Only this module reads them, through [`TextShape::run`].
    lines: Vec<OwnedLine>,
    pub(super) rows: Vec<TextLayoutRow>,
    pub(super) max_glyph_y_offset: f32,
    /// How far below the first row's top a row of its text alone would start: zero unless an
    /// object taller than the text lowers the first row's baseline.
    pub(super) first_line_box_top: f32,
}

pub(super) struct OwnedLine {
    pub(super) text: String,
    pub(super) rtl: bool,
    pub(super) layout: Vec<LayoutLine>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TextLayoutRow {
    pub(super) logical_line: usize,
    pub(super) layout_row: usize,
    pub(super) logical_byte_start: usize,
    pub(super) top: f32,
    pub(super) height: f32,
    pub(super) baseline: f32,
    /// The row's laid-out width, as cosmic-text measures it.
    pub(super) width: f32,
}

impl TextLayoutRow {
    pub(super) fn bottom(self) -> f32 {
        self.top + self.height
    }
}

impl TextShape {
    /// What `buffer` laid out. The buffer itself also holds the shaping it wrapped the rows from
    /// and the attributes of the text, about as much again, which nothing asks for later.
    pub(super) fn new(buffer: &Buffer) -> Self {
        // Cosmic Text owns all glyph geometry. Derive the paint margin once in
        // O(glyphs), then build fixed-width row locators in O(visual rows).
        let max_glyph_y_offset =
            max_glyph_y_offset(buffer.layout_runs().flat_map(|run| run.glyphs));
        let mut logical_byte_starts = Vec::with_capacity(buffer.lines.len());
        let mut logical_byte_start = 0usize;
        for line in &buffer.lines {
            logical_byte_starts.push(logical_byte_start);
            logical_byte_start = logical_byte_start
                .saturating_add(line.text().len())
                .saturating_add(line.ending().as_str().len());
        }
        let mut next_layout_row = vec![0usize; buffer.lines.len()];
        let rows = buffer
            .layout_runs()
            .filter_map(|run| {
                let layout_row = next_layout_row.get_mut(run.line_i)?;
                let row = TextLayoutRow {
                    logical_line: run.line_i,
                    layout_row: *layout_row,
                    logical_byte_start: *logical_byte_starts.get(run.line_i)?,
                    top: run.line_top,
                    height: run.line_height,
                    baseline: run.line_y,
                    width: run.line_w,
                };
                *layout_row = layout_row.saturating_add(1);
                Some(row)
            })
            .collect();
        let lines = buffer
            .lines
            .iter()
            .map(|line| OwnedLine {
                text: line.text().to_owned(),
                rtl: line.shape_opt().is_some_and(|shape| shape.rtl),
                layout: line.layout_opt().cloned().unwrap_or_default(),
            })
            .collect();
        Self {
            lines,
            rows,
            max_glyph_y_offset,
            first_line_box_top: 0.0,
        }
    }

    /// Rows the caller placed itself: each names a layout line of `lines` by index.
    pub(super) fn owned(
        lines: Vec<OwnedLine>,
        rows: Vec<TextLayoutRow>,
        first_line_box_top: f32,
    ) -> Self {
        let max_glyph_y_offset = max_glyph_y_offset(
            lines
                .iter()
                .flat_map(|line| &line.layout)
                .flat_map(|layout| &layout.glyphs),
        );
        Self {
            lines,
            rows,
            max_glyph_y_offset,
            first_line_box_top,
        }
    }

    /// `row` as cosmic-text draws it, or `None` when it names no laid-out line.
    pub(super) fn run(&self, row: &TextLayoutRow) -> Option<LayoutRun<'_>> {
        let line = self.lines.get(row.logical_line)?;
        let layout = line.layout.get(row.layout_row)?;
        Some(LayoutRun {
            line_i: row.logical_line,
            text: &line.text,
            rtl: line.rtl,
            glyphs: &layout.glyphs,
            decorations: &layout.decorations,
            line_y: row.baseline,
            line_top: row.top,
            line_height: row.height,
            line_w: layout.w,
        })
    }
}

fn max_glyph_y_offset<'a>(glyphs: impl Iterator<Item = &'a cosmic_text::LayoutGlyph>) -> f32 {
    glyphs.fold(0.0f32, |offset, glyph| {
        offset.max((glyph.y - glyph.font_size * glyph.y_offset).abs())
    })
}
