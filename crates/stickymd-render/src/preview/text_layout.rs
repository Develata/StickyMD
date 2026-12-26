//! Attributed paragraph shaping and selection-box projection.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#native-preview-layout

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::ops::Range;
use std::sync::Arc;

use cosmic_text::{
    Align, Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, UnderlineStyle, Weight, Wrap,
};

use crate::source::{FontSelection, ScriptClass, segment_script_runs};

use super::copy::SelectionText;
use super::layout::{ChunkBuild, LayoutChunk, LayoutContent};
use super::{PreviewRect, PreviewTextBox, RenderSpan, RenderStyle, SpanAction};

mod inline_objects;
pub(super) use inline_objects::{InlineItem, InlineLayout, ObjectPlace, layout_inline};
mod painting;
mod shape;

#[cfg(test)]
mod reuse_tests;

use shape::TextShape;

const MAX_TEXT_LAYOUT_CACHE_ENTRIES: usize = 1_024;
const MAX_TEXT_LAYOUT_CACHE_TEXT_BYTES: usize = 1_024;

#[derive(Debug, Clone)]
pub(super) struct TextSegment {
    visual_range: Range<usize>,
    selection_range: Range<usize>,
    source_range: Option<super::SourceRange>,
    action: Option<std::sync::Arc<SpanAction>>,
    atomic: bool,
    tooltip: Option<std::sync::Arc<str>>,
    /// The stand-in for an atomic object laid out with the text (`inline_objects`): it holds the
    /// object's place in a line and is neither painted nor hit as text.
    object: bool,
}

pub(super) struct TextLayout {
    // Equivalent chunks in one layout share immutable shaping, never their
    // source/selection/action projection. The lookup index dies when the layout
    // pass finishes; only the resulting chunks retain the geometry.
    shaped: Arc<TextShape>,
    segments: Vec<TextSegment>,
    /// For one-row text placed as an object in a taller row (a formula's error text): that row's
    /// band from the chunk's top, which its boxes are routed and culled under, and whether the
    /// row reads right to left there.
    hit_band: Option<HitBand>,
}

#[derive(Debug, Clone, Copy)]
struct HitBand {
    top: f32,
    height: f32,
    rtl: bool,
}

impl TextLayout {
    pub(super) fn logical_row(&self, line: usize) -> Option<(f32, f32)> {
        let index = self
            .shaped
            .rows
            .partition_point(|row| row.logical_line < line);
        let row = self
            .shaped
            .rows
            .get(index)
            .filter(|row| row.logical_line == line)?;
        Some((row.top, row.bottom()))
    }

    /// The shaped row of the nearest mapped text at or before the caret.
    pub(super) fn source_row(
        &self,
        source: &str,
        display: &str,
        byte: usize,
    ) -> Option<(usize, (f32, f32))> {
        let (at, visual) = self
            .segments
            .iter()
            .filter_map(|segment| {
                let range = segment.source_range?;
                if segment.object || byte < range.start {
                    return None;
                }
                let original = range.text(source)?;
                let rendered = display.get(segment.selection_range.clone())?;
                if segment.visual_range.len() != rendered.len() {
                    return None;
                }
                // An escape can follow literal text within the same parser span.
                let rendered = rendered.trim_end();
                let mapped = if original.starts_with(rendered) {
                    rendered.len()
                } else {
                    let prefix = original
                        .bytes()
                        .zip(rendered.bytes())
                        .take_while(|(source, display)| source == display)
                        .count();
                    rendered.floor_char_boundary(prefix)
                };
                if mapped == 0 {
                    return None;
                }
                let relative = (byte - range.start).min(mapped);
                Some((
                    range.start + relative,
                    segment.visual_range.start + relative.saturating_sub(1),
                ))
            })
            .rev()
            .max_by_key(|(at, _)| *at)?;
        let index = self.shaped.rows.partition_point(|row| {
            self.shaped.run(row).is_some_and(|run| {
                let end = run.glyphs.iter().map(|glyph| glyph.end).max().unwrap_or(0);
                row.logical_byte_start + end <= visual
            })
        });
        let row = self
            .shaped
            .rows
            .get(index)
            .or_else(|| self.shaped.rows.last())?;
        let band = self.hit_band.map(|band| (band.top, band.top + band.height));
        Some((at, band.unwrap_or((row.top, row.bottom()))))
    }

    #[cfg(test)]
    fn new(buffer: &Buffer, segments: Vec<TextSegment>) -> Self {
        Self {
            shaped: Arc::new(TextShape::new(buffer)),
            segments,
            hit_band: None,
        }
    }

    fn height(&self, fallback: f32) -> f32 {
        self.shaped.rows.last().map_or(fallback, |row| row.bottom())
    }

    pub(super) fn width(&self) -> f32 {
        self.shaped
            .rows
            .iter()
            .map(|row| row.width)
            .fold(0.0, f32::max)
    }

    pub(super) fn first_line_metrics(&self, fallback_baseline: f32) -> (f32, f32) {
        self.shaped
            .rows
            .first()
            .map_or((1.0, fallback_baseline), |row| {
                (row.width.max(1.0), row.baseline)
            })
    }

    /// Where a line of this text alone would start, from the chunk's top: a list marker lines up
    /// with it.
    pub(super) fn line_box_top(&self) -> f32 {
        self.shaped.first_line_box_top
    }

    /// Routes this text's boxes under `top..top + height` from the chunk's top, the row it sits
    /// in as an object, so the hit index groups it with that row; `rtl` places its logical start
    /// at its right edge. Its boxes keep their own rectangles.
    pub(super) fn set_hit_band(&mut self, top: f32, height: f32, rtl: bool) {
        self.hit_band = Some(HitBand { top, height, rtl });
    }

    /// Whether this text and `other` share one laid-out shape.
    #[cfg(test)]
    pub(super) fn shares_shape_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shaped, &other.shaped)
    }

    /// Whether `glyph` only holds the place of an atomic object (`inline_objects`).
    fn is_object_glyph(&self, glyph: &cosmic_text::LayoutGlyph) -> bool {
        glyph
            .metadata
            .checked_sub(1)
            .and_then(|index| self.segments.get(index))
            .is_some_and(|segment| segment.object)
    }

    pub(super) fn mark_atomic_with_tooltip(&mut self, tooltip: std::sync::Arc<str>) {
        for segment in &mut self.segments {
            segment.atomic = true;
            segment.tooltip = Some(std::sync::Arc::clone(&tooltip));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct TextLayoutKey {
    visual: String,
    span_shapes: Vec<(usize, u8)>,
    width_bits: u32,
    font_size_bits: u32,
    line_height_bits: u32,
    align: u8,
    wrap: u8,
}

/// Ephemeral, document-scoped shaping reuse. It is dropped after one layout
/// and therefore cannot become another document or preview authority.
#[derive(Default)]
pub(super) struct TextLayoutCache {
    shapes: HashMap<TextLayoutKey, Arc<TextShape>>,
    seen_once: HashSet<TextLayoutKey>,
    /// Runs laid out around objects (`inline_objects`), under the same bounds.
    inline: HashMap<inline_objects::InlineKey, inline_objects::InlineShape>,
    inline_seen_once: HashSet<inline_objects::InlineKey>,
}

impl TextLayoutCache {
    fn has_room(&self) -> bool {
        self.shapes.len() + self.seen_once.len() + self.inline.len() + self.inline_seen_once.len()
            < MAX_TEXT_LAYOUT_CACHE_ENTRIES
    }
}

enum LayoutReuse<'a, V> {
    Fresh(V),
    Shared(&'a V),
}

/// A first sighting reserves a slot; the second stores the shape in that same slot.
fn reuse_layout<'a, K: Eq + Hash, V>(
    shapes: &'a mut HashMap<K, V>,
    seen_once: &mut HashSet<K>,
    key: K,
    cacheable: bool,
    has_room: bool,
    build: impl FnOnce(&K) -> V,
) -> LayoutReuse<'a, V> {
    if !cacheable {
        return LayoutReuse::Fresh(build(&key));
    }
    match shapes.entry(key) {
        Entry::Occupied(entry) => LayoutReuse::Shared(entry.into_mut()),
        Entry::Vacant(entry) => {
            let shape = build(entry.key());
            if seen_once.remove(entry.key()) {
                LayoutReuse::Shared(entry.insert(shape))
            } else {
                if has_room {
                    seen_once.insert(entry.into_key());
                }
                LayoutReuse::Fresh(shape)
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn make_text_chunk(
    font_system: &mut FontSystem,
    fonts: &FontSelection,
    spans: &[RenderSpan],
    x: f32,
    y: f32,
    width: f32,
    metrics: Metrics,
    align: Align,
    wrap: Wrap,
    selection_text: &mut SelectionText,
    cache: &mut TextLayoutCache,
) -> ChunkBuild {
    let mut visual = String::new();
    let mut segments = Vec::with_capacity(spans.len());
    let mut span_shapes = Vec::with_capacity(spans.len());
    for span in spans {
        let visual_start = visual.len();
        visual.push_str(&span.text);
        let visual_end = visual.len();
        let selection = selection_text.push_span(span);
        segments.push(TextSegment {
            visual_range: visual_start..visual_end,
            selection_range: selection.clone(),
            source_range: span.source_range,
            action: span.action.clone().map(std::sync::Arc::new),
            atomic: false,
            tooltip: None,
            object: false,
        });
        span_shapes.push((visual_end, style_key(span.style)));
    }
    if visual.is_empty() {
        visual.push(' ');
        span_shapes.push((1, 0));
    }
    let key = TextLayoutKey {
        visual,
        span_shapes,
        width_bits: width.to_bits(),
        font_size_bits: metrics.font_size.to_bits(),
        line_height_bits: metrics.line_height.to_bits(),
        align: align_key(align),
        wrap: wrap_key(wrap),
    };
    let cacheable = key.visual.len() <= MAX_TEXT_LAYOUT_CACHE_TEXT_BYTES;
    let has_room = cache.has_room();
    let reuse = reuse_layout(
        &mut cache.shapes,
        &mut cache.seen_once,
        key,
        cacheable,
        has_room,
        |key| {
            let mut attributed = Vec::new();
            let mut start = 0;
            for (index, span) in spans.iter().enumerate() {
                let end = key.span_shapes[index].0;
                append_attributed_runs(
                    &key.visual,
                    start..end,
                    index + 1,
                    span.style,
                    metrics,
                    fonts,
                    &mut attributed,
                );
                start = end;
            }
            if spans.is_empty() {
                attributed.push((0..1, Attrs::new().metrics(metrics)));
            }
            let mut buffer = Buffer::new_empty(metrics);
            buffer.set_size(Some(width), None);
            buffer.set_wrap(wrap);
            let default = Attrs::new().family(Family::Serif).metrics(metrics);
            buffer.set_rich_text(
                attributed
                    .iter()
                    .map(|(range, attrs)| (&key.visual[range.clone()], attrs.clone())),
                &default,
                Shaping::Advanced,
                Some(align),
            );
            buffer.shape_until_scroll(font_system, false);
            Arc::new(TextShape::new(&buffer))
        },
    );
    let shaped = match reuse {
        LayoutReuse::Fresh(shaped) => shaped,
        LayoutReuse::Shared(shaped) => Arc::clone(shaped),
    };
    let layout = TextLayout {
        shaped,
        segments,
        hit_band: None,
    };
    let height = layout.height(metrics.line_height);
    ChunkBuild {
        chunks: vec![LayoutChunk {
            scroll_with_block: true,
            content: LayoutContent::Text(layout),
            x,
            y,
        }],
        height,
        boxes: Vec::new(),
        decorations: Vec::new(),
    }
}

fn style_key(style: RenderStyle) -> u8 {
    u8::from(style.strong)
        | (u8::from(style.emphasis) << 1)
        | (u8::from(style.strikethrough) << 2)
        | (u8::from(style.code) << 3)
        | (u8::from(style.link) << 4)
        | (u8::from(style.html_literal) << 5)
        | (u8::from(style.math_placeholder) << 6)
        | (u8::from(style.image_placeholder) << 7)
}

const fn align_key(align: Align) -> u8 {
    match align {
        Align::Left => 0,
        Align::Right => 1,
        Align::Center => 2,
        Align::Justified => 3,
        Align::End => 4,
    }
}

const fn wrap_key(wrap: Wrap) -> u8 {
    match wrap {
        Wrap::None => 0,
        Wrap::Glyph => 1,
        Wrap::Word => 2,
        Wrap::WordOrGlyph => 3,
    }
}

#[allow(clippy::too_many_arguments)]
fn append_attributed_runs(
    visual: &str,
    range: Range<usize>,
    metadata: usize,
    style: RenderStyle,
    metrics: Metrics,
    fonts: &FontSelection,
    output: &mut Vec<(Range<usize>, Attrs<'static>)>,
) {
    let text = &visual[range.clone()];
    if text.is_empty() {
        return;
    }
    if style.code || style.math_placeholder || style.html_literal {
        output.push((
            range,
            styled_attrs(Family::Monospace, metadata, style, metrics),
        ));
        return;
    }
    for run in segment_script_runs(text) {
        let family = match run.class {
            ScriptClass::Cjk => Family::Name(fonts.cjk_family),
            ScriptClass::Latin => Family::Name(fonts.latin_family),
        };
        output.push((
            (range.start + run.range.start)..(range.start + run.range.end),
            styled_attrs(family, metadata, style, metrics),
        ));
    }
}

fn styled_attrs(
    family: Family<'static>,
    metadata: usize,
    style: RenderStyle,
    metrics: Metrics,
) -> Attrs<'static> {
    let mut attrs = Attrs::new()
        .family(family)
        .metadata(metadata)
        .metrics(metrics);
    if style.strong {
        attrs = attrs.weight(Weight::BOLD);
    }
    if style.emphasis {
        attrs = attrs.style(Style::Italic);
    }
    if style.strikethrough {
        attrs = attrs.strikethrough();
    }
    if style.link {
        attrs = attrs.underline(UnderlineStyle::Single);
    }
    attrs
}

#[cfg(test)]
pub(super) fn project_visible_text_boxes(
    layout: &TextLayout,
    x: f32,
    y: f32,
    viewport_top: f32,
    viewport_bottom: f32,
) -> Vec<PreviewTextBox> {
    project_text_boxes_in_rect(
        layout,
        x,
        y,
        super::PreviewRect {
            x: -f32::MAX / 2.0,
            y: viewport_top.max(-f32::MAX / 2.0),
            width: f32::MAX,
            height: viewport_bottom.min(f32::MAX / 2.0) - viewport_top.max(-f32::MAX / 2.0),
        },
    )
}

pub(super) fn project_text_boxes_in_rect(
    layout: &TextLayout,
    x: f32,
    y: f32,
    viewport: super::PreviewRect,
) -> Vec<PreviewTextBox> {
    let viewport_top = viewport.y;
    let viewport_bottom = viewport.bottom();
    let segments = &layout.segments;
    let mut boxes: Vec<PreviewTextBox> = Vec::new();
    let local_top = viewport_top - y;
    let local_bottom = viewport_bottom - y;
    let (first_row, last_row) = match layout.hit_band {
        // Text routed under its row's band is visible while the band is.
        Some(band) if band.top <= local_bottom && band.top + band.height >= local_top => {
            (0, layout.shaped.rows.len())
        }
        Some(_) => return boxes,
        None => (
            layout
                .shaped
                .rows
                .partition_point(|row| row.bottom() < local_top),
            layout
                .shaped
                .rows
                .partition_point(|row| row.top <= local_bottom),
        ),
    };
    if last_row <= first_row {
        return boxes;
    }
    let hit_row = layout
        .hit_band
        .map(|band| (y + band.top, y + band.top + band.height));
    // The atomic segments a row touches, with their extents: few per row, so a scan beats an
    // array as long as all of a long paragraph's segments.
    let mut atomic_extents: Vec<(usize, f32, f32)> = Vec::new();
    for row in &layout.shaped.rows[first_row..last_row] {
        let Some(layout_line) = layout.shaped.run(row) else {
            continue;
        };
        let (row_top, row_height) = (y + row.top, row.height);
        for glyph in layout_line.glyphs {
            let Some(index) = glyph.metadata.checked_sub(1) else {
                continue;
            };
            // An object's stand-in is hit through the object's own box.
            let Some(segment) = segments.get(index).filter(|segment| !segment.object) else {
                continue;
            };
            let left = glyph.x.min(glyph.x + glyph.w);
            let right = glyph.x.max(glyph.x + glyph.w);
            // cosmic-text exposes glyph byte offsets relative to each logical
            // BufferLine. Preview selection ranges address the complete
            // immutable clipboard projection, so first restore the paragraph
            // byte offset. Wrapped visual runs on the same logical line reuse
            // this base; a following logical line advances it exactly once.
            let visual_start = row
                .logical_byte_start
                .saturating_add(glyph.start)
                .max(segments[index].visual_range.start);
            let visual_end = row
                .logical_byte_start
                .saturating_add(glyph.end)
                .min(segments[index].visual_range.end);
            if visual_start >= visual_end {
                continue;
            }
            let selection_range =
                selection_range_for_visual_cluster(segment, visual_start..visual_end);
            if selection_range.is_empty() {
                continue;
            }
            let atomic =
                segment.atomic || segment.visual_range.len() != segment.selection_range.len();
            if atomic {
                match atomic_extents
                    .iter_mut()
                    .find(|(touched, ..)| *touched == index)
                {
                    Some((_, extent_left, extent_right)) => {
                        *extent_left = extent_left.min(left);
                        *extent_right = extent_right.max(right);
                    }
                    None => atomic_extents.push((index, left, right)),
                }
                continue;
            }
            if x + right < viewport.x || x + left > viewport.right() {
                continue;
            }
            let rtl = glyph.level.is_rtl();
            let start_x = x + if rtl { right } else { left };
            let end_x = x + if rtl { left } else { right };
            if let Some(previous) = boxes.last_mut()
                && previous.selection_range == selection_range
                && (previous.rect.y - row_top).abs() <= 0.5
            {
                let merged_left = previous.rect.x.min(x + left);
                let merged_right = previous.rect.right().max(x + right);
                previous.rect.x = merged_left;
                previous.rect.width = (merged_right - merged_left).max(1.0);
                if rtl {
                    previous.start_x = previous.start_x.max(start_x);
                    previous.end_x = previous.end_x.min(end_x);
                } else {
                    previous.start_x = previous.start_x.min(start_x);
                    previous.end_x = previous.end_x.max(end_x);
                }
                continue;
            }
            boxes.push(PreviewTextBox {
                selection_range,
                source_range: segment.source_range,
                rect: PreviewRect {
                    x: x + left,
                    y: row_top,
                    width: (right - left).max(1.0),
                    height: row_height,
                },
                action: segment.action.clone(),
                tooltip: segment.tooltip.clone(),
                atomic: false,
                start_x,
                end_x,
                hit_row,
            });
        }
        let rtl = layout.hit_band.is_some_and(|band| band.rtl);
        for (index, left, right) in atomic_extents.drain(..) {
            let segment = &segments[index];
            let (start_x, end_x) = if rtl {
                (x + right, x + left)
            } else {
                (x + left, x + right)
            };
            boxes.push(PreviewTextBox {
                selection_range: segment.selection_range.clone(),
                source_range: segment.source_range,
                rect: PreviewRect {
                    x: x + left,
                    y: row_top,
                    width: (right - left).max(1.0),
                    height: row_height,
                },
                action: segment.action.clone(),
                tooltip: segment.tooltip.clone(),
                atomic: true,
                start_x,
                end_x,
                hit_row,
            });
        }
    }
    boxes
}

fn selection_range_for_visual_cluster(segment: &TextSegment, visual: Range<usize>) -> Range<usize> {
    if segment.visual_range.len() != segment.selection_range.len() {
        return segment.selection_range.clone();
    }
    let start = visual.start.saturating_sub(segment.visual_range.start);
    let end = visual.end.saturating_sub(segment.visual_range.start);
    (segment.selection_range.start + start)..(segment.selection_range.start + end)
}

#[cfg(test)]
mod tests {
    use crate::preview::copy::SelectionText;
    use std::mem::size_of;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use cosmic_text::{Align, Metrics, Wrap};
    use stickymd_core::Generation;

    use super::{TextLayoutCache, make_text_chunk, project_visible_text_boxes};
    use crate::preview::layout::LayoutContent;
    use crate::preview::{
        LinkKind, PreviewSelection, PreviewTextIndex, RenderSpan, RenderStyle, SourceRange,
        SpanAction,
    };
    use crate::source::FontSelection;

    fn linked_span(destination: &str, source_start: usize) -> RenderSpan {
        let text: std::sync::Arc<str> = std::sync::Arc::from("link");
        RenderSpan {
            text: std::sync::Arc::clone(&text),
            copy_text: text,
            source_range: SourceRange::new(source_start, source_start + 4),
            style: RenderStyle {
                link: true,
                ..RenderStyle::default()
            },
            action: Some(SpanAction::OpenLink {
                destination: destination.to_owned(),
                kind: LinkKind::Https,
            }),
            math: None,
            image: None,
            hard_break: false,
            soft_break: false,
        }
    }

    #[test]
    fn shaping_cache_reuses_geometry_but_reprojects_source_and_actions() {
        let mut font_system = crate::system_fonts::new_font_system();
        let fonts = FontSelection::resolve(&mut font_system);
        let mut cache = TextLayoutCache::default();
        let mut selection_text = SelectionText::default();
        let first = linked_span("https://first.example", 0);
        let second = linked_span("https://second.example", 100);

        make_text_chunk(
            &mut font_system,
            &fonts,
            &[first],
            0.0,
            0.0,
            300.0,
            Metrics::new(17.0, 26.35),
            Align::Left,
            Wrap::WordOrGlyph,
            &mut selection_text,
            &mut cache,
        );
        let built = make_text_chunk(
            &mut font_system,
            &fonts,
            &[second],
            0.0,
            30.0,
            300.0,
            Metrics::new(17.0, 26.35),
            Align::Left,
            Wrap::WordOrGlyph,
            &mut selection_text,
            &mut cache,
        );

        assert_eq!(cache.shapes.len(), 1);
        assert_eq!(selection_text.as_str(), "linklink");
        let LayoutContent::Text(layout) = &built.chunks[0].content else {
            panic!("text chunk expected");
        };
        let boxes = project_visible_text_boxes(layout, 0.0, 30.0, 0.0, 300.0);
        assert!(!boxes.is_empty());
        assert!(boxes.iter().all(|item| {
            item.source_range == SourceRange::new(100, 104)
                && matches!(
                    item.action.as_deref(),
                    Some(SpanAction::OpenLink { destination, .. })
                        if destination == "https://second.example"
                )
        }));
    }

    #[test]
    fn multiline_text_boxes_keep_disjoint_selection_ranges() {
        let mut font_system = crate::system_fonts::new_font_system();
        let fonts = FontSelection::resolve(&mut font_system);
        let mut cache = TextLayoutCache::default();
        let mut selection_text = SelectionText::default();
        let text: Arc<str> = Arc::from("alpha\nbeta\ngamma");
        let span = RenderSpan {
            text: Arc::clone(&text),
            copy_text: text,
            source_range: SourceRange::new(0, 16),
            style: RenderStyle {
                code: true,
                ..RenderStyle::default()
            },
            action: None,
            math: None,
            image: None,
            hard_break: false,
            soft_break: false,
        };

        let built = make_text_chunk(
            &mut font_system,
            &fonts,
            &[span],
            0.0,
            0.0,
            300.0,
            Metrics::new(17.0, 26.35),
            Align::Left,
            Wrap::WordOrGlyph,
            &mut selection_text,
            &mut cache,
        );

        assert_eq!(selection_text.as_str(), "alpha\nbeta\ngamma");
        let LayoutContent::Text(layout) = &built.chunks[0].content else {
            panic!("text chunk expected");
        };
        let boxes = project_visible_text_boxes(layout, 0.0, 0.0, 0.0, 300.0);
        assert_eq!(
            boxes
                .iter()
                .map(|item| item.selection_range.clone())
                .collect::<Vec<_>>(),
            [
                0..1,
                1..2,
                2..3,
                3..4,
                4..5,
                6..7,
                7..8,
                8..9,
                9..10,
                11..12,
                12..13,
                13..14,
                14..15,
                15..16,
            ]
        );
        let index = PreviewTextIndex::new(
            Generation::initial(),
            selection_text.as_str().to_owned(),
            boxes,
            Vec::new(),
        );
        assert_eq!(
            index
                .selection_rects(PreviewSelection {
                    anchor: 6,
                    active: 10,
                })
                .len(),
            1,
            "a single logical-line selection painted unrelated visual rows"
        );
    }

    #[test]
    fn variable_width_clusters_roundtrip_hit_highlight_and_copy() {
        let mut font_system = crate::system_fonts::new_font_system();
        let fonts = FontSelection::resolve(&mut font_system);
        let mut selection_text = SelectionText::default();
        let text: Arc<str> = Arc::from("iiii WWWW 中文 🙂 e\u{301}");
        let span = RenderSpan {
            text: Arc::clone(&text),
            copy_text: text,
            source_range: SourceRange::new(0, "iiii WWWW 中文 🙂 e\u{301}".len()),
            style: RenderStyle::default(),
            action: None,
            math: None,
            image: None,
            hard_break: false,
            soft_break: false,
        };
        let built = make_text_chunk(
            &mut font_system,
            &fonts,
            &[span],
            10.0,
            20.0,
            600.0,
            Metrics::new(17.0, 26.35),
            Align::Left,
            Wrap::None,
            &mut selection_text,
            &mut TextLayoutCache::default(),
        );
        let LayoutContent::Text(layout) = &built.chunks[0].content else {
            panic!("text chunk expected");
        };
        let boxes = project_visible_text_boxes(layout, 10.0, 20.0, 0.0, 200.0);
        assert!(boxes.len() > 8);
        assert!(
            boxes
                .windows(2)
                .all(|pair| pair[0].selection_range != pair[1].selection_range),
            "multiple glyphs from one shaping cluster must be merged"
        );
        let widths = boxes.iter().map(|item| item.rect.width).collect::<Vec<_>>();
        assert!(
            widths.iter().any(|width| (*width - widths[0]).abs() > 1.0),
            "fixture must retain variable shaping widths"
        );
        let index = PreviewTextIndex::new(
            Generation::initial(),
            selection_text.as_str().to_owned(),
            boxes.clone(),
            Vec::new(),
        );
        for item in &boxes {
            assert_eq!(
                index.hit_test(item.start_x, item.rect.y + 1.0),
                item.selection_range.start
            );
            assert_eq!(
                index.hit_test(item.end_x, item.rect.y + 1.0),
                item.selection_range.end
            );
            let selection = PreviewSelection {
                anchor: item.selection_range.start,
                active: item.selection_range.end,
            };
            assert_eq!(
                index.selected_text(selection),
                index.text().get(item.selection_range.clone())
            );
            assert_eq!(index.selection_rects(selection), vec![item.rect]);
        }
        let combining_start = index.text().find("e\u{301}").unwrap();
        assert_eq!(
            boxes
                .iter()
                .filter(|item| item.selection_range.start == combining_start)
                .count(),
            1,
            "combining sequence must not duplicate one shaping cluster"
        );
    }

    #[test]
    fn bidi_clusters_preserve_logical_boundary_direction() {
        let mut font_system = crate::system_fonts::new_font_system();
        let fonts = FontSelection::resolve(&mut font_system);
        let mut selection_text = SelectionText::default();
        let text: Arc<str> = Arc::from("abc אבג");
        let span = RenderSpan {
            text: Arc::clone(&text),
            copy_text: text,
            source_range: SourceRange::new(0, "abc אבג".len()),
            style: RenderStyle::default(),
            action: None,
            math: None,
            image: None,
            hard_break: false,
            soft_break: false,
        };
        let built = make_text_chunk(
            &mut font_system,
            &fonts,
            &[span],
            0.0,
            0.0,
            400.0,
            Metrics::new(17.0, 26.35),
            Align::Left,
            Wrap::None,
            &mut selection_text,
            &mut TextLayoutCache::default(),
        );
        let LayoutContent::Text(layout) = &built.chunks[0].content else {
            panic!("text chunk expected");
        };
        let boxes = project_visible_text_boxes(layout, 0.0, 0.0, 0.0, 100.0);
        let rtl = boxes
            .iter()
            .find(|item| item.start_x > item.end_x)
            .expect("Hebrew fixture must expose an RTL cluster")
            .clone();
        let index = PreviewTextIndex::new(
            Generation::initial(),
            selection_text.as_str().to_owned(),
            boxes,
            Vec::new(),
        );
        let toward_end = (rtl.end_x - rtl.start_x).signum() * 0.1;
        assert_eq!(
            index.hit_test(rtl.start_x + toward_end, rtl.rect.y + 1.0),
            rtl.selection_range.start
        );
        assert_eq!(
            index.hit_test(rtl.end_x - toward_end, rtl.rect.y + 1.0),
            rtl.selection_range.end
        );
    }

    #[test]
    fn viewport_projection_does_not_retain_offscreen_clusters() {
        let mut font_system = crate::system_fonts::new_font_system();
        let fonts = FontSelection::resolve(&mut font_system);
        let mut selection_text = SelectionText::default();
        let text: Arc<str> = Arc::from(
            (0..500)
                .map(|row| format!("row-{row}\n"))
                .collect::<String>(),
        );
        let span = RenderSpan {
            text: Arc::clone(&text),
            copy_text: text,
            source_range: None,
            style: RenderStyle::default(),
            action: None,
            math: None,
            image: None,
            hard_break: false,
            soft_break: false,
        };
        let built = make_text_chunk(
            &mut font_system,
            &fonts,
            &[span],
            0.0,
            0.0,
            400.0,
            Metrics::new(17.0, 26.35),
            Align::Left,
            Wrap::WordOrGlyph,
            &mut selection_text,
            &mut TextLayoutCache::default(),
        );
        let LayoutContent::Text(layout) = &built.chunks[0].content else {
            panic!("text chunk expected");
        };
        let all = project_visible_text_boxes(layout, 0.0, 0.0, 0.0, f32::MAX);
        let viewport = project_visible_text_boxes(layout, 0.0, 0.0, 200.0, 500.0);
        assert!(!viewport.is_empty());
        assert!(viewport.len() * 10 < all.len());
        assert!(
            viewport
                .iter()
                .all(|item| item.rect.bottom() >= 200.0 && item.rect.y <= 500.0)
        );
    }

    #[test]
    #[ignore = "Release-only Phase 14 viewport selection performance receipt"]
    fn phase14_preview_selection_geometry_release_baseline() {
        let mut font_system = crate::system_fonts::new_font_system();
        let fonts = FontSelection::resolve(&mut font_system);
        let mut selection_text = SelectionText::default();
        let text: Arc<str> = Arc::from(
            (0..5_000)
                .map(|row| format!("row-{row:04} iiii WWWW 中文 🙂 e\u{301}\n"))
                .collect::<String>(),
        );
        let span = RenderSpan {
            text: Arc::clone(&text),
            copy_text: text,
            source_range: None,
            style: RenderStyle::default(),
            action: None,
            math: None,
            image: None,
            hard_break: false,
            soft_break: false,
        };
        let built = make_text_chunk(
            &mut font_system,
            &fonts,
            &[span],
            0.0,
            0.0,
            600.0,
            Metrics::new(17.0, 26.35),
            Align::Left,
            Wrap::WordOrGlyph,
            &mut selection_text,
            &mut TextLayoutCache::default(),
        );
        let LayoutContent::Text(layout) = &built.chunks[0].content else {
            panic!("text chunk expected");
        };
        let viewport_top = layout.shaped.rows[layout.shaped.rows.len() / 2].top;
        let viewport_bottom = viewport_top + 720.0;
        let project =
            || project_visible_text_boxes(layout, 0.0, 0.0, viewport_top, viewport_bottom);
        let boxes = project();
        assert!(!boxes.is_empty());

        let row_locator_bytes = layout.shaped.rows.len() * size_of::<super::shape::TextLayoutRow>();
        let viewport_geometry_bytes = boxes.len() * size_of::<crate::preview::PreviewTextBox>();
        assert!(
            viewport_geometry_bytes < 512 * 1024,
            "viewport geometry retained {viewport_geometry_bytes} bytes"
        );

        let mut projection_samples = Vec::with_capacity(100);
        for _ in 0..100 {
            let started = Instant::now();
            std::hint::black_box(project());
            projection_samples.push(started.elapsed());
        }
        projection_samples.sort_unstable();
        let projection_p95 = projection_samples[projection_samples.len() * 95 / 100];

        let index = PreviewTextIndex::new(
            Generation::initial(),
            selection_text.as_str().to_owned(),
            boxes,
            Vec::new(),
        );
        let hit_started = Instant::now();
        for sample in 0..10_000 {
            let x = (sample % 600) as f32;
            let y = viewport_top + (sample % 700) as f32;
            std::hint::black_box(index.hit_test(x, y));
        }
        let hit_batch = hit_started.elapsed();

        println!(
            "phase14 preview_selection rows={} row_locator_bytes={} visible_clusters={} viewport_geometry_bytes={} project_median={:?} project_p95={projection_p95:?} project_max={:?} hit_10000={hit_batch:?}",
            layout.shaped.rows.len(),
            row_locator_bytes,
            index.boxes().len(),
            viewport_geometry_bytes,
            projection_samples[projection_samples.len() / 2],
            projection_samples.last().copied().unwrap_or_default(),
        );
        if !cfg!(debug_assertions) {
            assert!(
                projection_p95 <= Duration::from_millis(10),
                "viewport cluster projection p95 {projection_p95:?} exceeds 10ms"
            );
            assert!(
                hit_batch <= Duration::from_millis(20),
                "10,000 viewport hits took {hit_batch:?}"
            );
        }
    }
}
