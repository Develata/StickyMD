//! Source-projection geometry, hit testing, scrolling, and caret mapping.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor

use std::borrow::Cow;

use cosmic_text::{
    Affinity, Align, Attrs, Buffer, BufferLine, Cursor, Family, LayoutRun, Scroll, Shaping, Wrap,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::scroll::ScrollAnchor;

use super::lines;
use super::projection::{
    EditorRect, PADDING_DIP, PreeditVisual, SourceProjection, SourceProjectionError,
    scaled_metrics, selection_valid,
};

#[cfg(test)]
mod hit_visible_tests;
#[cfg(test)]
mod preedit_tests;

fn cluster_character(cluster: &str, fraction: f32, rtl: bool) -> usize {
    let mut graphemes = cluster.grapheme_indices(true);
    let count = graphemes.clone().count();
    let visual = ((fraction * count as f32) as usize).min(count.saturating_sub(1));
    let character = if rtl {
        graphemes.nth_back(visual)
    } else {
        graphemes.nth(visual)
    };
    character.map_or(0, |(index, _)| index)
}

/// `set_text` for a composition or a shell field, a single-line display: its paragraph
/// separators, LF among them, are shown as the note's are (plan 07 #source-separators); offsets
/// go through `lines`.
pub(super) fn set_shown_text(buffer: &mut Buffer, text: &str, attrs: &Attrs) {
    let shown = lines::shown(text);
    buffer.set_text(&shown, attrs, Shaping::Advanced, Some(Align::Left));
    if matches!(shown, Cow::Owned(_))
        && let [line] = &mut buffer.lines[..]
    {
        space_stand_ins(line, text, attrs);
    }
}

/// `set_text` for a wrapped shell box, whose LFs break lines as the note's do.
pub(super) fn set_shown_block(buffer: &mut Buffer, text: &str, attrs: &Attrs) {
    let shown = lines::source_lines(text)
        .map(lines::shown)
        .collect::<Vec<_>>()
        .join("\n");
    buffer.set_text(&shown, attrs, Shaping::Advanced, Some(Align::Left));
    for (line, text) in buffer.lines.iter_mut().zip(lines::source_lines(text)) {
        space_stand_ins(line, text, attrs);
    }
}

fn space_stand_ins(line: &mut BufferLine, text: &str, attrs: &Attrs) {
    let mut spaced = line.attrs_list().clone();
    lines::space_stand_ins(text, &mut spaced, attrs);
    line.set_attrs_list(spaced);
}

pub(super) struct PreeditViewport {
    pub left: f32,
    pub right: f32,
    pub offset: f32,
    pub caret: EditorRect,
}

impl SourceProjection {
    pub fn scroll_by(&mut self, vertical_px: f32) -> Scroll {
        let current = self.buffer.scroll();
        self.buffer.set_scroll(Scroll::new(
            current.line,
            current.vertical + vertical_px,
            0.0,
        ));
        self.buffer.shape_until_scroll(&mut self.font_system, false);
        self.clamp_scroll_to_end();
        self.release_far_layouts();
        self.buffer.scroll()
    }

    pub fn scroll(&self) -> Scroll {
        self.buffer.scroll()
    }

    /// Restores a saved viewport position, clamped to the current layout.
    pub fn restore_scroll(&mut self, line: usize, vertical: f32, horizontal: f32) {
        self.buffer
            .set_scroll(Scroll::new(line, vertical, horizontal));
        self.buffer.shape_until_scroll(&mut self.font_system, false);
        self.clamp_scroll_to_end();
        self.release_far_layouts();
    }

    /// Maps the viewport top to a generation-local canonical source byte.
    pub fn scroll_anchor(&self) -> ScrollAnchor {
        let scroll = self.scroll();
        if scroll.line == 0 && scroll.vertical == 0.0 {
            return ScrollAnchor::point(0);
        }
        let byte = self.hit_test(self.padding(), self.padding());
        ScrollAnchor::point(byte)
    }

    /// Aligns the viewport top with a semantic source anchor.
    ///
    /// The source byte is converted to a cosmic-text cursor first. A second
    /// layout-relative adjustment handles wrapped logical lines without using
    /// document-wide scroll percentages.
    pub fn scroll_to_anchor(
        &mut self,
        anchor: ScrollAnchor,
    ) -> Result<Scroll, SourceProjectionError> {
        if anchor.source_end > self.canonical.len() {
            return Err(SourceProjectionError::InvalidPosition);
        }
        let source_byte = if anchor.source_end > anchor.source_byte {
            let span = anchor.source_end - anchor.source_byte;
            let interpolated = anchor.source_byte.saturating_add(
                ((span as f64 * f64::from(anchor.block_fraction)).round() as usize).min(span),
            );
            self.nearest_grapheme_boundary(interpolated)
        } else {
            anchor.source_byte
        };
        let cursor = self
            .cursor_for_global(source_byte)
            .ok_or(SourceProjectionError::InvalidPosition)?;
        self.buffer.set_scroll(Scroll::new(cursor.line, 0.0, 0.0));
        self.ensure_caret_visible(source_byte)?;
        let visual_offset = self
            .caret_rect(source_byte)
            .map_or(0.0, |rect| (rect.y - self.padding()).max(0.0));
        let revealed = self.buffer.scroll();
        self.buffer.set_scroll(Scroll::new(
            revealed.line,
            revealed.vertical + visual_offset,
            0.0,
        ));
        self.buffer.shape_until_scroll(&mut self.font_system, false);
        // An anchor on the last screen cannot reach the top (plan 07 #source-editor).
        self.clamp_scroll_to_end();
        Ok(self.buffer.scroll())
    }

    pub fn hit_test(&self, x_px: f32, y_px: f32) -> usize {
        let local_x = (x_px - self.padding()).max(0.0);
        let local_y = (y_px - self.padding()).max(0.0);
        let byte = self
            .buffer
            .hit(local_x, local_y)
            .map_or(self.canonical.len(), |cursor| self.global_byte(cursor));
        self.nearest_grapheme_boundary(byte)
    }

    /// Where the character under the point starts. `hit_test` answers the nearest boundary, which
    /// on a character's trailing half is its end; a word or line pick needs the character itself.
    /// The glyph under the point determines the character. Off the glyphs, use the hit boundary.
    pub fn character_under(&self, boundary: usize, x_px: f32, y_px: f32) -> usize {
        let (x, y) = (x_px - self.padding(), y_px - self.padding());
        let row = |run: &LayoutRun<'_>| run.line_top..run.line_top + run.line_height;
        // Above the first row and below the last one there is no character.
        let Some(run) = self.buffer.layout_runs().find(|run| row(run).contains(&y)) else {
            return boundary;
        };
        if let Some(glyph) = run
            .glyphs
            .iter()
            .find(|glyph| (glyph.x..glyph.x + glyph.w).contains(&x))
        {
            let cluster = &run.text[glyph.start..glyph.end];
            let fraction = (x - glyph.x) / glyph.w;
            let index = glyph.start + cluster_character(cluster, fraction, glyph.level.is_rtl());
            return self.global_byte(Cursor::new(run.line_i, index));
        }
        // Past a wrapped row, its end boundary is laid out at the start of the row below.
        let before = &self.canonical[..boundary];
        if !before.ends_with('\n')
            && self
                .caret_rect(boundary)
                .is_some_and(|caret| caret.y > y_px)
        {
            return before
                .grapheme_indices(true)
                .next_back()
                .map_or(boundary, |(start, _)| start);
        }
        boundary
    }

    /// `hit_test` for a point that may lie above or below the visible rows, as a pointer dragged
    /// past the pane does (plan 09 #drag-selection-autoscroll). Past its runs cosmic-text answers
    /// the end of the last run's whole logical line, or byte 0 of the first run's line, which for
    /// a wrapped paragraph can be screens away (the first visible row can start below the pane's
    /// top: a row whose glyphs are scrolled out is skipped even when its line box is not). When
    /// the last visible row does not end its line, or the first does not start its line, `y_px` is
    /// held half a pixel inside that row; a row that ends or starts its line keeps the plain
    /// answer, its own end or start. O(visible rows).
    pub fn hit_test_visible(&self, x_px: f32, y_px: f32) -> usize {
        let mut wrapped_top = None;
        let mut wrapped_bottom = None;
        for (index, run) in self.buffer.layout_runs().enumerate() {
            let row_start = run
                .glyphs
                .iter()
                .map(|glyph| glyph.start)
                .min()
                .unwrap_or(0);
            let row_end = run.glyphs.iter().map(|glyph| glyph.end).max().unwrap_or(0);
            if index == 0 && row_start > 0 {
                wrapped_top = Some(run.line_top);
            }
            wrapped_bottom = (row_end < run.text.len()).then_some(run.line_top + run.line_height);
        }
        let mut y_px = y_px;
        if let Some(top) = wrapped_top {
            y_px = y_px.max(self.padding() + top + 0.5);
        }
        if let Some(bottom) = wrapped_bottom {
            y_px = y_px.min(self.padding() + bottom - 0.5);
        }
        self.hit_test(x_px, y_px)
    }

    pub fn caret_rect(&self, byte: usize) -> Option<EditorRect> {
        let cursor = self.cursor_for_global(byte)?;
        for run in self.buffer.layout_runs() {
            if run.line_i == cursor.line
                && let Some(x) = run.cursor_position(&cursor)
            {
                return Some(EditorRect {
                    x: x + self.padding(),
                    y: run.line_top + self.padding(),
                    width: self.scale_factor.max(1.0),
                    height: run.line_height,
                });
            }
        }
        None
    }

    /// Position used by the operating system's IME candidate window.
    pub fn ime_caret_rect(&mut self, source_byte: usize) -> Option<EditorRect> {
        let Some(preedit) = self.preedit.clone() else {
            return self.caret_rect(source_byte);
        };
        if !selection_valid(&self.canonical, preedit.replacement) {
            return None;
        }
        let origin = self.caret_rect(preedit.replacement.start())?;
        let overlay = self.preedit_buffer(&preedit, origin);
        self.preedit_viewport(&overlay, &preedit, origin)
            .map(|viewport| viewport.caret)
    }

    /// The box the composition is painted in, over the text it does not move; `None` without one
    /// or with it out of view.
    pub fn preedit_rect(&mut self) -> Option<EditorRect> {
        let preedit = self.preedit.clone()?;
        if !selection_valid(&self.canonical, preedit.replacement) {
            return None;
        }
        let origin = self.caret_rect(preedit.replacement.start())?;
        let overlay = self.preedit_buffer(&preedit, origin);
        let viewport = self.preedit_viewport(&overlay, &preedit, origin)?;
        Some(EditorRect {
            x: viewport.left,
            width: self.preedit_width(&overlay, &viewport),
            ..origin
        })
    }

    /// The right edge of the text on the row at `y_px`; past it the row is blank.
    pub fn row_end(&self, y_px: f32) -> Option<f32> {
        let y = y_px - self.padding();
        self.buffer
            .layout_runs()
            .find(|run| (run.line_top..run.line_top + run.line_height).contains(&y))
            .map(|run| {
                let glyphs = run.glyphs.iter().map(|glyph| glyph.x + glyph.w);
                self.padding() + glyphs.fold(0.0, f32::max)
            })
    }

    pub(super) fn preedit_width(&self, overlay: &Buffer, viewport: &PreeditViewport) -> f32 {
        overlay
            .layout_runs()
            .map(|run| run.line_w - viewport.offset)
            .fold(0.0f32, f32::max)
            .max(self.scale_factor * 2.0)
            .min(viewport.right - viewport.left)
    }

    pub fn ensure_caret_visible(&mut self, byte: usize) -> Result<(), SourceProjectionError> {
        let cursor = self
            .cursor_for_global(byte)
            .ok_or(SourceProjectionError::InvalidPosition)?;
        self.buffer
            .shape_until_cursor(&mut self.font_system, cursor, false);
        if self.caret_rect(byte).is_none() {
            // Wrapping can omit the space before this byte. cosmic-text then
            // resolves Before to the start of the logical line, leaving the
            // actual caret off screen. Retry the following glyph boundary only
            // when the preferred position could not be revealed.
            let after = Cursor::new_with_affinity(cursor.line, cursor.index, Affinity::After);
            self.buffer
                .shape_until_cursor(&mut self.font_system, after, false);
        }
        Ok(())
    }

    pub fn vertical_neighbor(&self, byte: usize, direction: i32, preferred_x: f32) -> usize {
        let Some(rectangle) = self.caret_rect(byte) else {
            return byte;
        };
        let y = if direction < 0 {
            rectangle.y - rectangle.height * 0.5
        } else {
            rectangle.y + rectangle.height * 1.5
        };
        self.hit_test(preferred_x, y)
    }

    pub(super) fn preedit_buffer(&mut self, preedit: &PreeditVisual, origin: EditorRect) -> Buffer {
        // The actual composition is set and shaped below. Avoid first shaping
        // an empty default-font line that will immediately be discarded.
        let mut overlay = Buffer::new_empty(scaled_metrics(self.scale_factor));
        overlay.set_size(
            Some((self.width_px as f32 - origin.x).max(1.0)),
            Some(origin.height.max(1.0)),
        );
        overlay.set_wrap(Wrap::None);
        let attrs = Attrs::new().family(Family::Name(self.fonts.cjk_family));
        set_shown_text(&mut overlay, &preedit.text, &attrs);
        overlay.shape_until_scroll(&mut self.font_system, false);
        overlay
    }

    /// Both painting and IME placement consume this horizontal reveal. Cosmic
    /// layout runs expose unscrolled glyph coordinates, even after scrolling a
    /// buffer to its cursor, so that scroll alone cannot position an overlay.
    pub(super) fn preedit_viewport(
        &self,
        overlay: &Buffer,
        preedit: &PreeditVisual,
        origin: EditorRect,
    ) -> Option<PreeditViewport> {
        let byte = preedit
            .cursor
            .as_ref()
            .map_or(preedit.text.len(), |cursor| cursor.end);
        let cursor = Cursor::new(0, lines::to_shown(&preedit.text, byte));
        let right = self.width_px as f32;
        let width = self.scale_factor.max(1.0).min(right);
        if width <= 0.0 {
            return None;
        }
        let left = origin.x.clamp(0.0, right - width);
        overlay.layout_runs().find_map(|run| {
            let logical_x = run.cursor_position(&cursor)?;
            let visible_x = logical_x.clamp(0.0, (right - left - width).max(0.0));
            Some(PreeditViewport {
                left,
                right,
                offset: logical_x - visible_x,
                caret: EditorRect {
                    x: left + visible_x,
                    y: origin.y,
                    width,
                    height: run.line_height,
                },
            })
        })
    }

    pub(super) fn cursor_for_global(&self, byte: usize) -> Option<Cursor> {
        if byte > self.canonical.len() || !self.canonical.is_char_boundary(byte) {
            return None;
        }
        let line = self.line_starts.partition_point(|start| *start <= byte) - 1;
        let local = byte - self.line_starts[line];
        let local = if self.separators == 0 {
            local
        } else {
            lines::to_shown(self.line_text(line), local)
        };
        Some(Cursor::new(line, local))
    }

    pub(super) fn global_byte(&self, cursor: Cursor) -> usize {
        let Some(&start) = self.line_starts.get(cursor.line) else {
            return self.canonical.len();
        };
        let local = if self.separators == 0 {
            cursor.index
        } else {
            lines::from_shown(self.line_text(cursor.line), cursor.index)
        };
        start.saturating_add(local).min(self.canonical.len())
    }

    /// The note's text of line `line`, without its LF.
    fn line_text(&self, line: usize) -> &str {
        let end = self
            .line_starts
            .get(line + 1)
            .map_or(self.canonical.len(), |next| next - 1);
        &self.canonical[self.line_starts[line]..end]
    }

    pub(super) fn nearest_grapheme_boundary(&self, byte: usize) -> usize {
        if byte >= self.canonical.len() {
            return self.canonical.len();
        }
        let line = self.line_starts.partition_point(|start| *start <= byte) - 1;
        let line_start = self.line_starts[line];
        let text = self.line_text(line);
        let local = byte.saturating_sub(line_start).min(text.len());
        if local == text.len() {
            return line_start + local;
        }
        text.grapheme_indices(true)
            .map(|(index, _)| index)
            .take_while(|index| *index <= local)
            .last()
            .map_or(line_start, |index| line_start + index)
    }

    pub(super) fn padding(&self) -> f32 {
        PADDING_DIP * self.scale_factor
    }

    pub(super) fn content_width(&self) -> f32 {
        (self.width_px as f32 - self.padding() * 2.0).max(1.0)
    }

    pub(super) fn content_height(&self) -> f32 {
        (self.height_px as f32 - self.padding() * 2.0).max(1.0)
    }
}
