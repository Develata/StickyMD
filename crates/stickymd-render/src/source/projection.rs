//! Generation-tagged `cosmic-text` source projection.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor
//!
//! The internal `Buffer` is a disposable layout copy. It never becomes a save,
//! clipboard, or edit source and cannot write back into `DocumentState`.

use cosmic_text::{
    Align, Attrs, AttrsList, Buffer, BufferLine, Family, FontSystem,
    LineEnding as BufferLineEnding, Metrics, Scroll, Shaping, SwashCache, Wrap,
};
use std::borrow::Cow;
use std::ops::Range;
use stickymd_core::{DocumentSnapshot, Generation, Selection, TextDelta};
use thiserror::Error;

use super::fonts::{FontSelection, segment_script_runs};
use super::lines;

const FONT_SIZE_DIP: f32 = 16.0;
const LINE_HEIGHT_DIP: f32 = 24.8;
pub(super) const PADDING_DIP: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EditorRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreeditVisual {
    pub text: String,
    pub cursor: Option<Range<usize>>,
    pub replacement: Selection,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SourceProjectionError {
    #[error("projection generation {projected} is newer than canonical generation {canonical}")]
    FutureGeneration {
        projected: Generation,
        canonical: Generation,
    },
    #[error("selection or cursor is not a valid canonical UTF-8 position")]
    InvalidPosition,
    #[error("incremental projection delta did not match the projected source")]
    DeltaMismatch,
    #[error("projection requires an explicit canonical snapshot resynchronization")]
    ResyncRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceInitializationMilestone {
    FontSystemReady,
    SourceBufferReady,
    SourceShaped,
}

pub struct SourceProjection {
    pub(super) font_system: FontSystem,
    pub(super) swash_cache: SwashCache,
    pub(super) glyph_budget: crate::glyph_cache::GlyphCacheBudget,
    pub(super) buffer: Buffer,
    pub(super) ui_buffer: Buffer,
    pub(super) fonts: FontSelection,
    pub(super) canonical: String,
    pub(super) generation: Generation,
    pub(super) line_starts: Vec<usize>,
    /// How many characters of `canonical` the layout shows a stand-in for (`lines`); with none,
    /// offsets in a layout line are offsets in the note's line.
    pub(super) separators: usize,
    pub(super) width_px: u32,
    pub(super) height_px: u32,
    pub(super) scale_factor: f32,
    pub(super) preedit: Option<PreeditVisual>,
    pub(super) scroll_extent: Option<super::scrollbar::SourceScrollExtent>,
    /// The top line when layouts far from the view were last given back (`layout_window`).
    pub(super) layouts_kept_around: usize,
    /// The lines that kept their layouts then; empty before the first time.
    pub(super) kept_layouts: std::ops::Range<usize>,
    /// How many times the end boundary was measured rather than reused.
    #[cfg(test)]
    pub(super) extent_measures: usize,
    /// How many layouts were given back, to count what one scroll laid out.
    #[cfg(test)]
    pub(super) released_layouts: usize,
    /// How many lines were looked at to give layouts back.
    #[cfg(test)]
    pub(super) release_visits: usize,
}

impl SourceProjection {
    pub fn new(snapshot: &DocumentSnapshot, width_px: u32, height_px: u32, scale: f32) -> Self {
        Self::new_observed(snapshot, width_px, height_px, scale, |_| {})
    }

    pub fn new_observed(
        snapshot: &DocumentSnapshot,
        width_px: u32,
        height_px: u32,
        scale: f32,
        mut observe: impl FnMut(SourceInitializationMilestone),
    ) -> Self {
        let mut font_system = crate::system_fonts::new_font_system();
        let fonts = FontSelection::resolve(&mut font_system);
        observe(SourceInitializationMilestone::FontSystemReady);
        let metrics = scaled_metrics(scale);
        // Each buffer receives its real text before use. Buffer::new would first
        // shape an empty default-font line that is immediately discarded.
        let mut buffer = Buffer::new_empty(metrics);
        let mut ui_buffer =
            Buffer::new_empty(Metrics::new(13.0 * scale.max(0.5), 20.0 * scale.max(0.5)));
        ui_buffer.set_wrap(Wrap::None);
        buffer.set_wrap(Wrap::WordOrGlyph);
        let mut projection = Self {
            font_system,
            swash_cache: SwashCache::new(),
            glyph_budget: Default::default(),
            buffer,
            ui_buffer,
            fonts,
            canonical: String::new(),
            generation: Generation::initial(),
            line_starts: vec![0],
            separators: 0,
            width_px,
            height_px,
            scale_factor: scale.max(0.5),
            preedit: None,
            scroll_extent: None,
            layouts_kept_around: 0,
            kept_layouts: 0..0,
            #[cfg(test)]
            extent_measures: 0,
            #[cfg(test)]
            released_layouts: 0,
            #[cfg(test)]
            release_visits: 0,
        };
        projection.rebuild_buffer(snapshot);
        observe(SourceInitializationMilestone::SourceBufferReady);
        projection
            .buffer
            .shape_until_scroll(&mut projection.font_system, false);
        observe(SourceInitializationMilestone::SourceShaped);
        projection
    }

    pub const fn projected_generation(&self) -> Generation {
        self.generation
    }

    pub fn projected_text(&self) -> &str {
        &self.canonical
    }

    pub const fn fonts(&self) -> &FontSelection {
        &self.fonts
    }

    pub fn resync(&mut self, snapshot: &DocumentSnapshot) -> Result<(), SourceProjectionError> {
        if self.generation > snapshot.generation {
            return Err(SourceProjectionError::FutureGeneration {
                projected: self.generation,
                canonical: snapshot.generation,
            });
        }
        let scroll = self.buffer.scroll();
        self.rebuild_buffer(snapshot);
        self.buffer.set_scroll(scroll);
        self.buffer.shape_until_scroll(&mut self.font_system, false);
        self.clamp_scroll_to_end();
        Ok(())
    }

    /// Apply a canonical delta by rebuilding only the affected logical lines.
    ///
    /// Missed generations or inconsistent deltas require an explicit canonical
    /// snapshot resync. A mismatch never writes back to canonical state.
    ///
    /// The viewport stays inside the document when the edit shortens it. Finding the end lays out
    /// only the last screen, once per generation, and the next scrollbar frame reuses it.
    pub fn apply_delta(
        &mut self,
        generation: Generation,
        delta: &TextDelta,
    ) -> Result<(), SourceProjectionError> {
        self.apply_delta_to_lines(generation, delta)?;
        self.separators = self.separators + lines::separators(delta.inserted())
            - lines::separators(delta.deleted());
        self.clamp_scroll_to_end();
        Ok(())
    }

    fn apply_delta_to_lines(
        &mut self,
        generation: Generation,
        delta: &TextDelta,
    ) -> Result<(), SourceProjectionError> {
        if self.generation.checked_next() != Some(generation) {
            return Err(SourceProjectionError::ResyncRequired);
        }

        let range = delta.range();
        if range.end > self.canonical.len()
            || !self.canonical.is_char_boundary(range.start)
            || !self.canonical.is_char_boundary(range.end)
            || &self.canonical[range.clone()] != delta.deleted()
        {
            return Err(SourceProjectionError::DeltaMismatch);
        }
        if delta.inserted().contains('\n') || delta.deleted().contains('\n') {
            return self.apply_line_structure_delta(generation, delta);
        }

        let Some(_expected_len) = self
            .canonical
            .len()
            .checked_sub(range.len())
            .and_then(|length| length.checked_add(delta.inserted().len()))
        else {
            return Err(SourceProjectionError::DeltaMismatch);
        };

        let line = self
            .line_starts
            .partition_point(|start| *start <= range.start)
            - 1;
        if line >= self.buffer.lines.len() {
            return self.apply_line_structure_delta(generation, delta);
        }
        let line_start = self.line_starts[line];
        let line_end = self
            .line_starts
            .get(line + 1)
            .map_or(self.canonical.len(), |next| next.saturating_sub(1));
        if range.end > line_end {
            return Err(SourceProjectionError::ResyncRequired);
        }

        let Some(buffer_line) = self.buffer.lines.get(line) else {
            return Err(SourceProjectionError::ResyncRequired);
        };
        let updated_line = [
            &self.canonical[line_start..range.start],
            delta.inserted(),
            &self.canonical[range.end..line_end],
        ]
        .concat();
        let attrs = attrs_for_line(&updated_line, &self.fonts);
        let ending = buffer_line.ending();

        // Validate every fallible offset calculation before mutating either
        // the shaped projection or its canonical mirror.
        if delta.inserted().len() >= delta.deleted().len() {
            let added = delta.inserted().len() - delta.deleted().len();
            if self
                .line_starts
                .last()
                .and_then(|start| start.checked_add(added))
                .is_none()
            {
                return Err(SourceProjectionError::DeltaMismatch);
            }
        } else {
            let removed = delta.deleted().len() - delta.inserted().len();
            if self.line_starts[line + 1..]
                .first()
                .is_some_and(|start| *start < removed)
            {
                return Err(SourceProjectionError::DeltaMismatch);
            }
        }

        let Some(buffer_line) = self.buffer.lines.get_mut(line) else {
            return Err(SourceProjectionError::DeltaMismatch);
        };
        buffer_line.set_text(lines::shown(&updated_line), ending, attrs);
        buffer_line.set_align(Some(Align::Left));
        self.buffer.line_layout(&mut self.font_system, line);
        self.show_from(self.buffer.scroll());

        if delta.inserted().len() >= delta.deleted().len() {
            let added = delta.inserted().len() - delta.deleted().len();
            for start in &mut self.line_starts[line + 1..] {
                *start += added;
            }
        } else {
            let removed = delta.deleted().len() - delta.inserted().len();
            for start in &mut self.line_starts[line + 1..] {
                *start -= removed;
            }
        }
        self.canonical.replace_range(range, delta.inserted());
        self.generation = generation;
        Ok(())
    }

    /// Scrolls to `scroll` and lays out what the viewport shows from there, O(shown lines): a long
    /// edit leaves the rest of its lines for when they come into view.
    ///
    /// An edit can also bring lines into view that were never laid out, and the layout iterator
    /// ends at the first of those. cosmic-text looks for them only once the scroll or a line it
    /// had laid out changes, so a scroll that stays the same is set through another one.
    ///
    /// `scroll.vertical` counts from the top of its line. When the edit left that line fewer rows,
    /// its last row is shown rather than the lines below it.
    fn show_from(&mut self, mut scroll: Scroll) {
        let height = self.scroll_line_height(scroll.line);
        if scroll.vertical >= height {
            scroll.vertical = height - self.buffer.metrics().line_height;
        }
        self.buffer.set_scroll(Scroll::new(
            scroll.line.wrapping_add(1),
            scroll.vertical,
            scroll.horizontal,
        ));
        self.buffer.set_scroll(scroll);
        self.buffer.shape_until_scroll(&mut self.font_system, false);
    }

    fn apply_line_structure_delta(
        &mut self,
        generation: Generation,
        delta: &TextDelta,
    ) -> Result<(), SourceProjectionError> {
        let range = delta.range();
        let start_line = self
            .line_starts
            .partition_point(|start| *start <= range.start)
            - 1;
        // The endpoint line participates when deleting a newline because its
        // suffix must merge into the first affected line.
        let end_line = self
            .line_starts
            .partition_point(|start| *start <= range.end)
            - 1;
        let affected_start = self.line_starts[start_line];
        let affected_end = self
            .line_starts
            .get(end_line + 1)
            .map_or(self.canonical.len(), |next| next.saturating_sub(1));
        if range.start < affected_start || range.end > affected_end {
            return Err(SourceProjectionError::DeltaMismatch);
        }

        let Some(updated_canonical_len) = self
            .canonical
            .len()
            .checked_sub(range.len())
            .and_then(|length| length.checked_add(delta.inserted().len()))
        else {
            return Err(SourceProjectionError::DeltaMismatch);
        };
        let Some(capacity) = range
            .start
            .checked_sub(affected_start)
            .and_then(|prefix| prefix.checked_add(delta.inserted().len()))
            .and_then(|length| length.checked_add(affected_end - range.end))
        else {
            return Err(SourceProjectionError::DeltaMismatch);
        };
        let mut updated_block = String::with_capacity(capacity);
        updated_block.push_str(&self.canonical[affected_start..range.start]);
        updated_block.push_str(delta.inserted());
        updated_block.push_str(&self.canonical[range.end..affected_end]);

        let parts = lines::source_lines(&updated_block).collect::<Vec<_>>();
        let new_line_count = parts.len();
        let old_logical_count = end_line - start_line + 1;
        let mut replacement_starts = Vec::with_capacity(new_line_count);
        replacement_starts.push(affected_start);
        for (offset, byte) in updated_block.bytes().enumerate() {
            if byte == b'\n' {
                let start = affected_start
                    .checked_add(offset + 1)
                    .filter(|start| *start <= updated_canonical_len)
                    .ok_or(SourceProjectionError::DeltaMismatch)?;
                replacement_starts.push(start);
            }
        }
        if replacement_starts.len() != new_line_count {
            return Err(SourceProjectionError::DeltaMismatch);
        }

        let suffix_start = end_line + 1;
        if delta.inserted().len() >= delta.deleted().len() {
            let added = delta.inserted().len() - delta.deleted().len();
            if self.line_starts[suffix_start..]
                .last()
                .and_then(|start| start.checked_add(added))
                .is_none()
                && !self.line_starts[suffix_start..].is_empty()
            {
                return Err(SourceProjectionError::DeltaMismatch);
            }
        } else {
            let removed = delta.deleted().len() - delta.inserted().len();
            if self.line_starts[suffix_start..]
                .first()
                .is_some_and(|start| *start < removed)
            {
                return Err(SourceProjectionError::DeltaMismatch);
            }
        }

        let remove_end = (end_line + 1).min(self.buffer.lines.len());
        if start_line > remove_end {
            return Err(SourceProjectionError::ResyncRequired);
        }
        let resulting_line_count = self
            .buffer
            .lines
            .len()
            .checked_sub(remove_end - start_line)
            .and_then(|count| count.checked_add(new_line_count))
            .ok_or(SourceProjectionError::DeltaMismatch)?;
        if resulting_line_count == 0 {
            return Err(SourceProjectionError::DeltaMismatch);
        }

        let mut scroll = self.buffer.scroll();
        let scroll_line = if scroll.line > end_line {
            if new_line_count >= old_logical_count {
                scroll
                    .line
                    .checked_add(new_line_count - old_logical_count)
                    .ok_or(SourceProjectionError::DeltaMismatch)?
            } else {
                scroll
                    .line
                    .checked_sub(old_logical_count - new_line_count)
                    .ok_or(SourceProjectionError::DeltaMismatch)?
            }
        } else if scroll.line >= start_line {
            // The line at the top stays there; a line that is gone gives way to the last new one,
            // shown from its start.
            let last_new = start_line + new_line_count - 1;
            if scroll.line > last_new {
                scroll.vertical = 0.0;
            }
            scroll.line.min(last_new)
        } else {
            scroll.line
        }
        .min(resulting_line_count - 1);

        let final_ending = if self.line_starts.get(end_line + 1).is_some() {
            BufferLineEnding::Lf
        } else {
            BufferLineEnding::None
        };
        let last = new_line_count - 1;
        let replacement_lines = parts.into_iter().enumerate().map(|(index, text)| {
            let ending = if index == last {
                final_ending
            } else {
                BufferLineEnding::Lf
            };
            buffer_line(text, ending, &self.fonts)
        });

        self.buffer
            .lines
            .splice(start_line..remove_end, replacement_lines);
        self.show_from(Scroll::new(scroll_line, scroll.vertical, scroll.horizontal));
        self.canonical.replace_range(range, delta.inserted());
        self.line_starts
            .splice(start_line..=end_line, replacement_starts);
        let adjusted_suffix = start_line + new_line_count;
        if delta.inserted().len() >= delta.deleted().len() {
            let added = delta.inserted().len() - delta.deleted().len();
            for start in &mut self.line_starts[adjusted_suffix..] {
                *start += added;
            }
        } else {
            let removed = delta.deleted().len() - delta.inserted().len();
            for start in &mut self.line_starts[adjusted_suffix..] {
                *start -= removed;
            }
        }
        self.generation = generation;
        Ok(())
    }

    /// Lets go of the drawn glyphs; the next paint draws those it needs again.
    pub fn release_glyphs(&mut self) {
        self.swash_cache = SwashCache::new();
        self.glyph_budget = Default::default();
    }

    pub fn set_viewport(&mut self, width_px: u32, height_px: u32, scale: f32) -> bool {
        let scale = scale.max(0.5);
        if self.width_px == width_px
            && self.height_px == height_px
            && self.scale_factor.to_bits() == scale.to_bits()
        {
            return false;
        }
        if self.scale_factor.to_bits() != scale.to_bits() {
            self.release_glyphs();
        }
        self.width_px = width_px;
        self.height_px = height_px;
        self.scale_factor = scale;
        self.buffer.set_metrics_and_size(
            scaled_metrics(self.scale_factor),
            Some(self.content_width()),
            Some(self.content_height()),
        );
        self.buffer.shape_until_scroll(&mut self.font_system, false);
        self.clamp_scroll_to_end();
        true
    }

    pub fn set_preedit(&mut self, preedit: Option<PreeditVisual>) {
        self.preedit = preedit;
    }

    pub fn preedit(&self) -> Option<&PreeditVisual> {
        self.preedit.as_ref()
    }

    fn rebuild_buffer(&mut self, snapshot: &DocumentSnapshot) {
        self.canonical.clear();
        self.canonical.push_str(&snapshot.text);
        self.generation = snapshot.generation;
        self.line_starts = line_starts(&self.canonical);
        self.separators = lines::separators(&self.canonical);
        self.configure_buffer();

        // As `set_rich_text` did, a rebuild reuses the lines it replaces: cosmic-text looks for a
        // line to reshape before every layout, and finds a reused one at the top at once, but
        // walks the whole note when all of them are new.
        let mut built = std::mem::take(&mut self.buffer.lines);
        // Marks the buffer's text as replaced and scrolls to its start.
        self.buffer
            .set_text("", &Attrs::new(), Shaping::Advanced, None);
        let count = self.line_starts.len();
        built.truncate(count);
        built.reserve(count - built.len());
        for (index, text) in lines::source_lines(&self.canonical).enumerate() {
            let ending = if index + 1 == count {
                BufferLineEnding::None
            } else {
                BufferLineEnding::Lf
            };
            match built.get_mut(index) {
                Some(line) => {
                    let attrs = attrs_for_line(text, &self.fonts);
                    line.reset_new(
                        lines::shown(text).into_owned(),
                        ending,
                        attrs,
                        Shaping::Advanced,
                    );
                    line.set_align(Some(Align::Left));
                }
                None => built.push(buffer_line(text, ending, &self.fonts)),
            }
        }
        self.buffer.lines = built;
    }

    fn configure_buffer(&mut self) {
        self.buffer.set_metrics_and_size(
            scaled_metrics(self.scale_factor),
            Some(self.content_width()),
            Some(self.content_height()),
        );
        self.buffer.set_wrap(Wrap::WordOrGlyph);
    }
}

pub(super) fn scaled_metrics(scale: f32) -> Metrics {
    Metrics::new(
        FONT_SIZE_DIP * scale.max(0.5),
        LINE_HEIGHT_DIP * scale.max(0.5),
    )
}

fn line_starts(text: &str) -> Vec<usize> {
    lines::source_lines(text)
        .scan(0, |next, line| {
            let start = *next;
            *next += line.len() + 1;
            Some(start)
        })
        .collect()
}

pub(super) fn selection_valid(text: &str, selection: Selection) -> bool {
    selection.anchor.byte <= text.len()
        && selection.active.byte <= text.len()
        && text.is_char_boundary(selection.anchor.byte)
        && text.is_char_boundary(selection.active.byte)
}

fn source_default_attrs(fonts: &FontSelection) -> Attrs<'static> {
    // Nonempty script runs already select these fonts. Use the resolved Latin
    // family for blank lines too: cosmic-text shapes an internal ellipsis even
    // for them, so generic Serif would load an otherwise unused fallback font.
    // Preserve the generic fallback when no preferred Latin family is present.
    Attrs::new().family(if fonts.latin_found {
        Family::Name(fonts.latin_family)
    } else {
        Family::Serif
    })
}

/// The layout line of one line of the note, `text`, without its LF.
fn buffer_line(text: &str, ending: BufferLineEnding, fonts: &FontSelection) -> BufferLine {
    let mut line = BufferLine::new(
        lines::shown(text),
        ending,
        attrs_for_line(text, fonts),
        Shaping::Advanced,
    );
    line.set_align(Some(Align::Left));
    line
}

/// The attributes of `lines::shown(text)`.
fn attrs_for_line(text: &str, fonts: &FontSelection) -> AttrsList {
    let default = source_default_attrs(fonts);
    let mut attrs = AttrsList::new(&default);
    let shown = lines::shown(text);
    for run in segment_script_runs(&shown) {
        let run_attrs = Attrs::new().family(Family::Name(fonts.family_for(run.class)));
        // Most lines are all of the default family, and a span costs every such line an allocation.
        if run_attrs != default {
            attrs.add_span(run.range, &run_attrs);
        }
    }
    if let Cow::Owned(_) = shown {
        lines::space_stand_ins(text, &mut attrs, &default);
    }
    attrs
}

#[cfg(test)]
mod initialization_tests;

#[cfg(test)]
mod separator_tests;

#[cfg(test)]
mod startup_tests;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::source::SourceTheme;
    use stickymd_core::{
        CursorSnapshot, DocumentState, EditKind, EditMeta, EditRequest, LineEnding,
    };
    use tiny_skia::Pixmap;
    use unicode_segmentation::UnicodeSegmentation;

    fn snapshot(text: &str) -> DocumentSnapshot {
        DocumentSnapshot {
            text: Arc::from(text),
            generation: Generation::initial(),
            line_ending: LineEnding::Lf,
        }
    }

    #[test]
    fn phase10_source_glyph_pressure_rebuilds_identical_pixels() {
        let snapshot = stickymd_core::DocumentSnapshot {
            text: std::sync::Arc::from("中文 👩‍💻 e\u{301} source"),
            generation: Generation::initial(),
            line_ending: stickymd_core::LineEnding::Lf,
        };
        let mut projection = SourceProjection::new(&snapshot, 500, 200, 1.0);
        let mut pixels = tiny_skia::Pixmap::new(500, 200).unwrap();
        projection
            .paint(
                &mut pixels,
                Selection::caret(0),
                false,
                false,
                crate::source::SourceTheme::Light,
            )
            .unwrap();
        let expected = pixels.data().to_vec();
        projection.glyph_budget = crate::glyph_cache::GlyphCacheBudget::for_test(1);
        for _ in 0..2 {
            projection
                .paint(
                    &mut pixels,
                    Selection::caret(0),
                    false,
                    false,
                    crate::source::SourceTheme::Light,
                )
                .unwrap();
            assert_eq!(pixels.data(), expected);
            assert!(projection.swash_cache.image_cache.is_empty());
        }
    }

    #[test]
    fn projection_is_generation_tagged_and_resyncs_from_snapshot() {
        let first = snapshot("这是 Rust 测试");
        let mut projection = SourceProjection::new(&first, 600, 400, 1.0);
        assert_eq!(projection.projected_text(), &*first.text);
        assert_eq!(projection.projected_generation(), first.generation);

        let second = DocumentSnapshot {
            text: Arc::from("new"),
            generation: first.generation.checked_next().unwrap(),
            line_ending: LineEnding::Lf,
        };
        projection.resync(&second).unwrap();
        assert_eq!(projection.projected_text(), "new");
        assert_eq!(projection.projected_generation(), second.generation);
    }

    #[test]
    fn hit_test_returns_grapheme_boundary_for_mixed_text() {
        let text = "中e\u{301}👨‍👩‍👧‍👦 Latin";
        let projection = SourceProjection::new(&snapshot(text), 800, 400, 1.0);
        for x in (0..800).step_by(7) {
            let byte = projection.hit_test(x as f32, 30.0);
            assert!(text.is_char_boundary(byte));
            assert!(
                byte == text.len()
                    || text
                        .grapheme_indices(true)
                        .any(|(boundary, _)| boundary == byte)
            );
        }
    }

    #[test]
    fn hit_test_roundtrips_line_edges_mixed_fonts_and_wrapped_lines() {
        let text = "中文 Rust mixed boundary end\nwrap 中文 Latin ".repeat(8);
        let mut projection = SourceProjection::new(&snapshot(&text), 260, 600, 1.0);
        let probes = [
            0,
            "中文 ".len(),
            text.find("Rust").unwrap() + 2,
            text.find('\n').unwrap(),
            text.len() / 2,
        ];
        for mut byte in probes {
            while !text.is_char_boundary(byte) {
                byte -= 1;
            }
            projection.ensure_caret_visible(byte).unwrap();
            let caret = projection.caret_rect(byte).unwrap();
            assert_eq!(
                projection.hit_test(caret.x, caret.y + caret.height * 0.5),
                byte
            );
        }
    }

    #[test]
    fn semantic_range_anchor_maps_inside_a_tall_source_block() {
        let text = (0..100)
            .map(|index| format!("line {index:03}\n"))
            .collect::<String>();
        let mut projection = SourceProjection::new(&snapshot(&text), 500, 200, 1.0);
        let scroll = projection
            .scroll_to_anchor(crate::scroll::ScrollAnchor::new(0, text.len(), 0.5))
            .unwrap();
        assert!((45..=55).contains(&scroll.line));

        let invalid = crate::scroll::ScrollAnchor::new(0, text.len() + 1, 0.5);
        assert!(matches!(
            projection.scroll_to_anchor(invalid),
            Err(SourceProjectionError::InvalidPosition)
        ));
    }

    #[test]
    fn resize_does_not_change_projected_generation_or_text() {
        let source = snapshot("wrapped line wrapped line wrapped line");
        let mut projection = SourceProjection::new(&source, 200, 200, 1.0);
        projection.set_viewport(800, 600, 2.0);
        assert_eq!(projection.projected_generation(), source.generation);
        assert_eq!(projection.projected_text(), &*source.text);
    }

    #[test]
    fn phase10_content_zoom_relayouts_without_claiming_document_authority() {
        let source = snapshot("中文 Rust 🙂\nsecond line");
        let mut projection = SourceProjection::new(&source, 440, 240, 1.0);
        let generation = projection.projected_generation();
        let text = projection.projected_text().to_owned();
        for scale in [0.5, 1.0, 3.0, 1.25] {
            projection.set_viewport(440, 240, scale);
            assert_eq!(projection.projected_generation(), generation);
            assert_eq!(projection.projected_text(), text);
            assert!(projection.caret_rect(0).is_some());
        }
    }

    #[test]
    fn source_zoom_releases_obsolete_glyph_rasters_but_resize_reuses_them() {
        let source = snapshot("中文 Rust mixed preview");
        let mut projection = SourceProjection::new(&source, 440, 240, 1.0);
        let mut pixmap = Pixmap::new(440, 240).unwrap();
        projection
            .paint(
                &mut pixmap,
                Selection::caret(0),
                false,
                false,
                SourceTheme::Light,
            )
            .unwrap();
        let cached = projection.swash_cache.image_cache.len();
        assert!(cached > 0);
        projection.set_viewport(450, 240, 1.0);
        assert_eq!(projection.swash_cache.image_cache.len(), cached);
        projection.set_viewport(450, 240, 2.0);
        assert!(projection.swash_cache.image_cache.is_empty());
        assert_eq!(projection.projected_text(), &*source.text);
        assert_eq!(projection.projected_generation(), source.generation);
    }

    #[test]
    fn paint_rejects_invalid_selection_without_panicking() {
        let source = snapshot("中");
        let mut projection = SourceProjection::new(&source, 400, 300, 1.0);
        let mut pixmap = Pixmap::new(400, 300).unwrap();
        assert_eq!(
            projection.paint(
                &mut pixmap,
                Selection::new(0, 1),
                true,
                true,
                SourceTheme::Light,
            ),
            Err(SourceProjectionError::InvalidPosition)
        );
    }

    #[test]
    fn caret_overlay_changes_only_the_cached_frame_projection() {
        let source = snapshot("caret");
        let mut projection = SourceProjection::new(&source, 400, 300, 1.0);
        let mut pixmap = Pixmap::new(400, 300).unwrap();
        projection
            .paint(
                &mut pixmap,
                Selection::caret(0),
                true,
                false,
                SourceTheme::Light,
            )
            .unwrap();
        let without_caret = pixmap.data().to_vec();

        projection
            .paint_caret_overlay(&mut pixmap, 0, 0.0, 0.0, SourceTheme::Light)
            .unwrap();

        assert_ne!(pixmap.data(), without_caret);
        assert_eq!(projection.projected_text(), "caret");
        assert_eq!(projection.projected_generation(), source.generation);
    }

    #[test]
    fn caret_overlay_rejects_non_utf8_boundary() {
        let source = snapshot("中");
        let projection = SourceProjection::new(&source, 400, 300, 1.0);
        let mut pixmap = Pixmap::new(400, 300).unwrap();

        assert_eq!(
            projection.paint_caret_overlay(&mut pixmap, 1, 0.0, 0.0, SourceTheme::Dark),
            Err(SourceProjectionError::InvalidPosition)
        );
    }

    #[test]
    fn older_snapshot_cannot_overwrite_newer_projection() {
        let first = DocumentSnapshot {
            text: Arc::from("newer"),
            generation: Generation::initial().checked_next().unwrap(),
            line_ending: LineEnding::Lf,
        };
        let older = snapshot("older");
        let mut projection = SourceProjection::new(&first, 400, 300, 1.0);
        assert!(matches!(
            projection.resync(&older),
            Err(SourceProjectionError::FutureGeneration { .. })
        ));
        assert_eq!(projection.projected_text(), "newer");
    }

    #[test]
    fn preedit_paints_without_changing_projected_text_or_generation() {
        let source = snapshot("ABC 中文");
        let mut projection = SourceProjection::new(&source, 500, 300, 1.0);
        projection.set_preedit(Some(PreeditVisual {
            text: "你好".to_owned(),
            cursor: Some(6..6),
            replacement: Selection::new(0, 3),
        }));
        let mut pixmap = Pixmap::new(500, 300).unwrap();
        projection
            .paint(
                &mut pixmap,
                Selection::new(0, 3),
                true,
                true,
                SourceTheme::Dark,
            )
            .unwrap();
        assert_eq!(projection.projected_text(), "ABC 中文");
        assert_eq!(projection.projected_generation(), source.generation);
    }

    #[test]
    fn ime_candidate_rect_follows_cursor_inside_preedit() {
        let source = snapshot("");
        let mut projection = SourceProjection::new(&source, 500, 300, 1.0);
        projection.set_preedit(Some(PreeditVisual {
            text: "abc".to_owned(),
            cursor: Some(0..0),
            replacement: Selection::caret(0),
        }));
        let at_start = projection.ime_caret_rect(0).unwrap();
        projection.set_preedit(Some(PreeditVisual {
            text: "abc".to_owned(),
            cursor: Some(3..3),
            replacement: Selection::caret(0),
        }));
        let at_end = projection.ime_caret_rect(0).unwrap();
        assert!(at_end.x > at_start.x);
    }

    #[test]
    fn document_resync_preserves_source_scroll() {
        let text = (0..200)
            .map(|line| format!("line {line} 中文\n"))
            .collect::<String>();
        let source = snapshot(&text);
        let mut projection = SourceProjection::new(&source, 500, 200, 1.0);
        let before = projection.scroll_by(2_000.0);
        assert!(before.line > 0 || before.vertical > 0.0);

        let next = DocumentSnapshot {
            text: Arc::from(format!("{text}tail")),
            generation: source.generation.checked_next().unwrap(),
            line_ending: LineEnding::Lf,
        };
        projection.resync(&next).unwrap();
        assert_eq!(projection.scroll(), before);
    }

    #[test]
    fn single_line_delta_updates_only_the_affected_projection_line() {
        let mut document = DocumentState::loaded("first\nsecond line\nthird", LineEnding::Lf, None);
        let initial = document.snapshot();
        let mut projection = SourceProjection::new(&initial, 600, 400, 1.0);
        let start = document.text().find("line").unwrap();
        let request = EditRequest::new(
            document.generation(),
            start..start + "line".len(),
            "行",
            CursorSnapshot::caret(start),
            CursorSnapshot::caret(start + "行".len()),
            EditMeta::new(EditKind::ImeCommit, 10),
        );
        let outcome = document.edit(request).unwrap();
        projection
            .apply_delta(document.generation(), outcome.delta.as_ref().unwrap())
            .unwrap();

        assert_eq!(projection.projected_text(), "first\nsecond 行\nthird");
        assert_eq!(projection.projected_generation(), document.generation());
        assert_eq!(projection.buffer.lines[1].text(), "second 行");
        let third_start = document.text().find("third").unwrap();
        let cursor = projection.cursor_for_global(third_start).unwrap();
        assert_eq!((cursor.line, cursor.index), (2, 0));
    }

    #[test]
    fn newline_delta_splits_only_the_affected_projection_line() {
        let mut document = DocumentState::loaded("first\nthird", LineEnding::Lf, None);
        let initial = document.snapshot();
        let mut projection = SourceProjection::new(&initial, 600, 400, 1.0);
        let start = "first\n".len();
        let request = EditRequest::new(
            document.generation(),
            start..start,
            "second\n",
            CursorSnapshot::caret(start),
            CursorSnapshot::caret(start + "second\n".len()),
            EditMeta::new(EditKind::Paste, 10),
        );
        let outcome = document.edit(request).unwrap();
        projection
            .apply_delta(document.generation(), outcome.delta.as_ref().unwrap())
            .unwrap();

        assert_eq!(projection.projected_text(), "first\nsecond\nthird");
        assert_eq!(projection.buffer.lines.len(), 3);
        assert_eq!(projection.buffer.lines[1].text(), "second");
        let cursor = projection.cursor_for_global(document.text().len()).unwrap();
        assert_eq!((cursor.line, cursor.index), (2, "third".len()));
    }

    #[test]
    fn whole_document_math_conversion_updates_the_source_projection_before_repaint() {
        let source = "first\n\\[x^2\\]\nthird\n";
        let converted = "first\n$$x^2$$\nthird\n";
        let mut document = DocumentState::loaded(source, LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 600, 400, 1.0);
        let mut before = Pixmap::new(600, 400).unwrap();
        projection
            .paint(
                &mut before,
                Selection::caret(source.len()),
                true,
                false,
                SourceTheme::Light,
            )
            .unwrap();
        let request = EditRequest::new(
            document.generation(),
            0..source.len(),
            converted,
            CursorSnapshot::caret(source.len()),
            CursorSnapshot::caret(converted.len()),
            EditMeta::new(EditKind::Other, 10),
        );
        let outcome = document.edit(request).unwrap();

        projection
            .apply_delta(document.generation(), outcome.delta.as_ref().unwrap())
            .unwrap();

        assert_eq!(projection.projected_text(), converted);
        assert_eq!(projection.projected_generation(), document.generation());
        assert_eq!(
            projection
                .buffer
                .lines
                .iter()
                .map(|line| line.text())
                .collect::<Vec<_>>(),
            ["first", "$$x^2$$", "third", ""]
        );
        assert_eq!(
            projection.line_starts,
            [
                0,
                "first\n".len(),
                "first\n$$x^2$$\n".len(),
                converted.len()
            ]
        );
        assert!(
            projection
                .buffer
                .lines
                .iter()
                .all(|line| line.shape_opt().is_some() && line.layout_opt().is_some()),
            "replacement lines were not shaped and laid out"
        );
        assert_eq!(
            projection
                .buffer
                .layout_runs()
                .map(|run| run.line_i)
                .collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
        let mut pixmap = Pixmap::new(600, 400).unwrap();
        projection
            .paint(
                &mut pixmap,
                Selection::caret(converted.len()),
                true,
                false,
                SourceTheme::Light,
            )
            .unwrap();
        assert_ne!(pixmap.data(), before.data());
        let first = projection.caret_rect(0).unwrap();
        let formula = projection
            .caret_rect(converted.find("x^2").unwrap() + 1)
            .unwrap();
        let third = projection
            .caret_rect(converted.find("third").unwrap() + 1)
            .unwrap();
        assert!(formula.y > first.y, "formula line did not enter layout");
        assert!(third.y > formula.y, "third line did not enter layout");
    }

    #[test]
    fn deleting_newline_merges_adjacent_projection_lines() {
        let mut document = DocumentState::loaded("first\nsecond\nthird", LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 600, 400, 1.0);
        let newline = document.text().find('\n').unwrap();
        let request = EditRequest::new(
            document.generation(),
            newline..newline + 1,
            "",
            CursorSnapshot::caret(newline + 1),
            CursorSnapshot::caret(newline),
            EditMeta::new(EditKind::Backspace, 10),
        );
        let outcome = document.edit(request).unwrap();

        projection
            .apply_delta(document.generation(), outcome.delta.as_ref().unwrap())
            .unwrap();

        assert_eq!(projection.projected_text(), "firstsecond\nthird");
        assert_eq!(projection.buffer.lines.len(), 2);
        assert_eq!(projection.buffer.lines[0].text(), "firstsecond");
    }

    #[test]
    fn line_structure_delta_keeps_the_same_scrolled_content_visible() {
        let text = (0..200)
            .map(|line| format!("line {line} 中文\n"))
            .collect::<String>();
        let mut document = DocumentState::loaded(&text, LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 500, 200, 1.0);
        let before = projection.scroll_by(2_000.0);
        assert!(before.line > 0);
        let request = EditRequest::new(
            document.generation(),
            0..0,
            "\n",
            CursorSnapshot::caret(0),
            CursorSnapshot::caret(1),
            EditMeta::new(EditKind::Newline, 10),
        );
        let outcome = document.edit(request).unwrap();

        projection
            .apply_delta(document.generation(), outcome.delta.as_ref().unwrap())
            .unwrap();

        let after = projection.scroll();
        assert_eq!(after.line, before.line + 1);
        assert_eq!(after.vertical, before.vertical);
        assert_eq!(after.horizontal, before.horizontal);
    }

    fn numbered(lines: usize) -> String {
        (0..lines).map(|line| format!("line {line}\n")).collect()
    }

    /// Replaces `range` as an edit does and brings the projection along.
    fn replace(
        document: &mut DocumentState,
        projection: &mut SourceProjection,
        range: std::ops::Range<usize>,
        text: &str,
    ) {
        let request = EditRequest::new(
            document.generation(),
            range.clone(),
            text,
            CursorSnapshot::caret(range.end),
            CursorSnapshot::caret(range.start + text.len()),
            EditMeta::new(EditKind::Other, 10),
        );
        let outcome = document.edit(request).unwrap();
        projection
            .apply_delta(document.generation(), outcome.delta.as_ref().unwrap())
            .unwrap();
    }

    impl SourceProjection {
        fn scroll_to_line_for_test(&mut self, line: usize, vertical: f32) {
            self.buffer.set_scroll(Scroll::new(line, vertical, 0.0));
            self.buffer.shape_until_scroll(&mut self.font_system, false);
        }
    }

    /// The lines the viewport shows, as `paint` finds them.
    fn shown_lines(projection: &mut SourceProjection) -> Vec<usize> {
        projection
            .buffer
            .shape_until_scroll(&mut projection.font_system, false);
        projection
            .buffer
            .layout_runs()
            .map(|run| run.line_i)
            .collect()
    }

    /// Lines that move into view when the ones above them go are drawn at once.
    #[test]
    fn a_deletion_leaves_no_blank_screen_below_it() {
        let text = numbered(500);
        let mut document = DocumentState::loaded(&text, LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 500, 400, 1.0);
        let before = shown_lines(&mut projection).len();
        let end = text.find("line 15\n").unwrap();
        replace(&mut document, &mut projection, 0..end, "");
        let shown = shown_lines(&mut projection);
        assert!(
            shown.len() >= before,
            "{} of {before}: {shown:?}",
            shown.len()
        );
        // One long wrapped line that becomes short takes the same path without a line break.
        let text = format!("{}\n{}", "word ".repeat(400), numbered(500));
        let mut document = DocumentState::loaded(&text, LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 500, 400, 1.0);
        replace(&mut document, &mut projection, 4..1_999, "");
        let shown = shown_lines(&mut projection);
        assert!(
            shown.len() >= before,
            "{} of {before}: {shown:?}",
            shown.len()
        );
    }

    /// An edit of many lines around the viewport (indent, Replace All) keeps the line at its top
    /// there; only a line that is gone gives way to the last one the edit left.
    #[test]
    fn an_edit_around_the_viewport_keeps_its_top_line() {
        let text = numbered(200);
        let mut document = DocumentState::loaded(&text, LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 500, 200, 1.0);
        projection.scroll_by(1_000.0);
        let before = projection.scroll();
        assert!(before.line > 10 && before.line < 150);
        let from = text.find("line 5\n").unwrap();
        let to = text.find("line 150\n").unwrap();
        let indented = text[from..to].replace("line", "    line");
        replace(&mut document, &mut projection, from..to, &indented);
        assert_eq!(projection.scroll(), before);
        // The same lines joined into three.
        let to = from + indented.len();
        replace(&mut document, &mut projection, from..to, "a\nb\nc\n");
        assert_eq!(projection.scroll().line, 8);
    }

    /// Scrolled into a long wrapped line, the pixels past its top mean nothing once the edit takes
    /// its rows or the line itself away: the line shown is still the one the edit left there.
    #[test]
    fn an_edit_of_a_wrapped_top_line_does_not_run_past_it() {
        let long = "word ".repeat(120);
        let text = format!("{}{long}\n{}", numbered(50), numbered(100));
        let start = text.find(&long).unwrap();
        let end = start + long.len();
        let before = text.find("line 45\n").unwrap();
        let joined = format!("a\nb\n{long}");
        for (range, new, line) in [
            // One key's worth of change, in the line alone.
            (start..end, "short", 50),
            // The line keeps its place among as many lines, and has one row.
            (before..end, "a\nb\nc\nd\ne\nf", 50),
            // It is gone: the last line of the edit is shown whole.
            (before..end, "a\nb\nc", 47),
            // Also when that last line has rows enough for the old pixels.
            (before..end, joined.as_str(), 47),
        ] {
            let mut document = DocumentState::loaded(&text, LineEnding::Lf, None);
            let mut projection = SourceProjection::new(&document.snapshot(), 500, 200, 1.0);
            projection.scroll_to_line_for_test(50, 100.0);
            assert_eq!(projection.scroll().line, 50);
            assert!(projection.scroll().vertical > 50.0);
            replace(&mut document, &mut projection, range, new);
            let scroll = projection.scroll();
            assert_eq!((scroll.line, scroll.vertical), (line, 0.0), "{new:?}");
        }
        // Left with fewer rows, though more than one: its last row is at the top.
        let mut document = DocumentState::loaded(&text, LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 500, 200, 1.0);
        projection.scroll_to_line_for_test(50, 100.0);
        replace(&mut document, &mut projection, start + 150..end, "");
        let height = projection.scroll_line_height(50);
        let row = projection.buffer.metrics().line_height;
        assert!(height > row * 1.5 && height <= 100.0, "{height}");
        let scroll = projection.scroll();
        assert_eq!((scroll.line, scroll.vertical), (50, height - row));
    }

    /// Laying out is what an edit costs (all of a 1 MiB note took 465 ms, one screen 25 ms): one
    /// key or an edit of every line lays out one screen, wherever the caret is, and the rest when
    /// it shows.
    #[test]
    fn an_edit_of_the_whole_note_lays_out_only_what_shows() {
        let text = numbered(5_000);
        let indented = text.replace("line", "    line");
        for (range, new) in [(0..0, "x"), (0..text.len(), indented.as_str())] {
            for caret_at_end in [false, true] {
                let mut document = DocumentState::loaded(&text, LineEnding::Lf, None);
                let mut projection = SourceProjection::new(&document.snapshot(), 500, 400, 1.0);
                replace(&mut document, &mut projection, range.clone(), new);
                let caret = if caret_at_end {
                    document.text().len()
                } else {
                    0
                };
                projection.ensure_caret_visible(caret).unwrap();
                assert!(shown_lines(&mut projection).len() >= 15);
                assert!(projection.caret_rect(caret).is_some());
                let lines = projection.buffer.lines.iter();
                let laid_out = lines.filter(|line| line.layout_opt().is_some()).count();
                assert!(
                    laid_out < 80,
                    "{laid_out} lines, caret at end {caret_at_end}"
                );
            }
        }
    }

    /// A reload that shortens the paragraph in view shows it from where it still fills the window.
    #[test]
    fn a_reload_of_one_paragraph_leaves_no_space_below_it() {
        let text = "word ".repeat(3_000);
        let mut document = DocumentState::loaded(&text, LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 500, 400, 1.0);
        projection.scroll_by(100.0);
        assert!(projection.scroll().vertical > 50.0);
        document
            .edit(EditRequest::new(
                document.generation(),
                300..text.len(),
                "",
                CursorSnapshot::caret(0),
                CursorSnapshot::caret(0),
                EditMeta::new(EditKind::Other, 10),
            ))
            .unwrap();
        projection.resync(&document.snapshot()).unwrap();
        assert_eq!(projection.scroll().vertical, 0.0);
    }

    #[test]
    fn insertion_after_trailing_newline_materializes_empty_projection_line() {
        let mut document = DocumentState::loaded("first\n", LineEnding::Lf, None);
        let mut projection = SourceProjection::new(&document.snapshot(), 600, 400, 1.0);
        let end = document.text().len();
        let request = EditRequest::new(
            document.generation(),
            end..end,
            "tail",
            CursorSnapshot::caret(end),
            CursorSnapshot::caret(end + "tail".len()),
            EditMeta::new(EditKind::Typing, 10),
        );
        let outcome = document.edit(request).unwrap();

        projection
            .apply_delta(document.generation(), outcome.delta.as_ref().unwrap())
            .unwrap();

        assert_eq!(projection.projected_text(), "first\ntail");
        assert_eq!(projection.buffer.lines.len(), 2);
        assert_eq!(projection.buffer.lines[1].text(), "tail");
    }

    #[test]
    fn phase9_source_initialization_preserves_logical_line_endings() {
        let source = snapshot("first\n中文\n");
        let projection = SourceProjection::new(&source, 600, 400, 1.0);

        assert_eq!(projection.buffer.lines.len(), 3);
        assert_eq!(projection.buffer.lines[0].text(), "first");
        assert_eq!(projection.buffer.lines[0].ending(), BufferLineEnding::Lf);
        assert_eq!(projection.buffer.lines[1].text(), "中文");
        assert_eq!(projection.buffer.lines[1].ending(), BufferLineEnding::Lf);
        assert_eq!(projection.buffer.lines[2].text(), "");
        assert_eq!(projection.buffer.lines[2].ending(), BufferLineEnding::None);
        assert_eq!(projection.projected_text(), source.text.as_ref());
    }

    #[test]
    fn phase9_source_initialization_reports_ordered_milestones() {
        let source = snapshot("English 中文");
        let mut milestones = Vec::new();

        let projection = SourceProjection::new_observed(&source, 600, 400, 1.0, |milestone| {
            milestones.push(milestone);
        });

        assert_eq!(
            milestones,
            [
                SourceInitializationMilestone::FontSystemReady,
                SourceInitializationMilestone::SourceBufferReady,
                SourceInitializationMilestone::SourceShaped,
            ]
        );
        assert_eq!(projection.projected_text(), source.text.as_ref());
    }

    #[test]
    fn phase11_equal_viewport_does_not_repeat_source_layout() {
        let source = snapshot("English 中文");
        let mut projection = SourceProjection::new(&source, 600, 400, 1.0);

        assert!(!projection.set_viewport(600, 400, 1.0));
        assert!(projection.set_viewport(600, 366, 1.0));
        assert!(!projection.set_viewport(600, 366, 1.0));
    }

    #[test]
    fn mismatched_incremental_delta_is_rejected_without_projection_mutation() {
        let initial = snapshot("abc");
        let mut projection = SourceProjection::new(&initial, 600, 400, 1.0);
        let mut document = DocumentState::loaded("adc", LineEnding::Lf, None);
        let request = EditRequest::new(
            document.generation(),
            1..2,
            "x",
            CursorSnapshot::caret(1),
            CursorSnapshot::caret(2),
            EditMeta::new(EditKind::Typing, 10),
        );
        let outcome = document.edit(request).unwrap();

        assert_eq!(
            projection.apply_delta(document.generation(), outcome.delta.as_ref().unwrap()),
            Err(SourceProjectionError::DeltaMismatch)
        );
        assert_eq!(projection.projected_text(), "abc");
        assert_eq!(projection.projected_generation(), initial.generation);
    }
}
