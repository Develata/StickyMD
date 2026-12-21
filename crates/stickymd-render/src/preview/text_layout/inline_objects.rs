//! Text laid out by cosmic-text with atomic objects (formulas, images) taking places in its lines.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#inline-line-breaking

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use cosmic_text::{
    Align, Attrs, AttrsList, BidiParagraphs, Ellipsize, Family, FontSystem, Hinting, Metrics,
    ShapeBuffer, ShapeLine, Shaping, Stretch, Wrap,
};
use unicode_segmentation::UnicodeSegmentation;

use super::shape::{OwnedLine, TextLayoutRow, TextShape};
use super::{
    LayoutReuse, MAX_TEXT_LAYOUT_CACHE_TEXT_BYTES, TextLayout, TextLayoutCache, TextSegment,
    align_key, append_attributed_runs, reuse_layout, style_key,
};
use crate::preview::RenderSpan;
use crate::source::FontSelection;

/// What an object is in the text that cosmic-text shapes and breaks: U+00A7, one character of
/// UAX #14 class AL (resolved from AI) with a neutral bidi class and no emoji property. Closing
/// punctuation, a letter or digit and another object next to it stay on its line; a space or an
/// ideograph next to it may end the line.
const OBJECT_STAND_IN: char = '\u{a7}';

/// Put beside a stand-in where the text next to it would otherwise share its grapheme (a
/// combining mark after it, a joiner sequence before it): U+2060 WORD JOINER ends the grapheme and
/// allows no line break, so the stand-in stays a grapheme of its own and the text stays text.
const OBJECT_SEPARATOR: char = '\u{2060}';

/// The stretch of the stand-ins: one no text uses. cosmic-text shapes text with different
/// stretches apart, so each stand-in is shaped apart from the text beside it and no text glyph
/// kerns against it or shares its cluster, while it stays in the Latin family the text already
/// loaded (font matching takes that family's nearest stretch).
const OBJECT_STRETCH: Stretch = Stretch::UltraExpanded;

/// The tab width of a cosmic-text `Buffer`, which lays out the text of other paragraphs.
const TAB_WIDTH: u16 = 8;

pub(in crate::preview) enum InlineItem<'a> {
    /// A text span, and the display range its copy text was given.
    Text {
        span: &'a RenderSpan,
        selection: Range<usize>,
    },
    /// An atomic object: its size, and its baseline measured from its top.
    Object {
        width: f32,
        height: f32,
        baseline: f32,
    },
}

/// Where an object landed, from the layout's origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::preview) struct ObjectPlace {
    /// The object's left edge and top.
    pub(in crate::preview) x: f32,
    pub(in crate::preview) top: f32,
    /// The visual row it sits in: its hit boxes span this band, as the row's text boxes do.
    pub(in crate::preview) row_top: f32,
    pub(in crate::preview) row_height: f32,
    /// It reads right to left, so its logical start is its right edge.
    pub(in crate::preview) rtl: bool,
}

pub(in crate::preview) struct InlineLayout<'a> {
    pub(in crate::preview) text: TextLayout,
    pub(in crate::preview) height: f32,
    /// Each object's place, in item order.
    pub(in crate::preview) objects: Cow<'a, [ObjectPlace]>,
}

/// Everything `layout_inline` reads to place a run, besides the pass's fonts and the copy ranges:
/// equal keys lay out alike, so a pass lays out a repeated run once.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct InlineKey {
    visual: String,
    /// Visual byte ends and styles in metadata order, including empty items. Together with
    /// the text (including any separators), these determine the attribute runs.
    item_shapes: Vec<(u16, ItemStyle)>,
    /// Each object's width, height and baseline, as bits.
    objects: Vec<[u32; 3]>,
    width: u32,
    font_size: u32,
    line_height: u32,
    align: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ItemStyle {
    Text(u8),
    Object,
}

/// A run's laid-out lines and object places, shared by equal runs of one pass.
pub(super) struct InlineShape {
    shape: Arc<TextShape>,
    height: f32,
    objects: Vec<ObjectPlace>,
}

/// Lays `items` out in rows `width` wide, wrapped by cosmic-text exactly as it wraps text alone,
/// with each object one stand-in character as wide as the object (plan 06 #inline-line-breaking).
///
/// The text is split into bidi paragraphs as a cosmic-text `Buffer` splits it; each is shaped
/// once, its stand-ins get their objects' widths (and tab stops are taken again after them), and
/// cosmic-text wraps it. Rows keep the rule inline pieces always had, with the text of a row as
/// one piece: baseline = max(font size, text baseline, object baselines), and
/// height = max(baseline + max(line height − font size, text and object descents), line height),
/// where the text baseline is the one cosmic-text gives the row's text alone in a line-height row.
///
/// Once a run is admitted on its second sighting, equal runs in the same pass reuse its lines
/// and object places. Each occurrence builds its own segments, which carry its copy ranges.
///
/// Postconditions: rows are contiguous from 0 to `height`, and no glyph starts left of 0; every
/// object gets the place of its stand-in's first glyph.
/// A cache hit skips shaping and wrapping.
pub(in crate::preview) fn layout_inline<'a>(
    font_system: &mut FontSystem,
    fonts: &FontSelection,
    items: &[InlineItem<'_>],
    width: f32,
    metrics: Metrics,
    align: Align,
    cache: &'a mut TextLayoutCache,
) -> InlineLayout<'a> {
    let mut visual = String::new();
    let mut segments: Vec<TextSegment> = Vec::with_capacity(items.len());
    let mut objects = Vec::new();
    for (index, item) in items.iter().enumerate() {
        match item {
            InlineItem::Text { span, selection } => {
                if index > 0
                    && segments[index - 1].object
                    && span
                        .text
                        .chars()
                        .next()
                        .is_some_and(|first| joins(&visual, first))
                {
                    visual.push(OBJECT_SEPARATOR);
                    segments[index - 1].visual_range.end = visual.len();
                }
                let start = visual.len();
                visual.push_str(&span.text);
                segments.push(TextSegment {
                    visual_range: start..visual.len(),
                    selection_range: selection.clone(),
                    source_range: span.source_range,
                    action: span.action.clone().map(Arc::new),
                    atomic: false,
                    tooltip: None,
                    object: false,
                });
            }
            &InlineItem::Object {
                width,
                height,
                baseline,
            } => {
                let start = visual.len();
                if joins(&visual, OBJECT_STAND_IN) {
                    visual.push(OBJECT_SEPARATOR);
                }
                visual.push(OBJECT_STAND_IN);
                objects.push([width.to_bits(), height.to_bits(), baseline.to_bits()]);
                segments.push(TextSegment {
                    visual_range: start..visual.len(),
                    selection_range: 0..0,
                    source_range: None,
                    action: None,
                    atomic: true,
                    tooltip: None,
                    object: true,
                });
            }
        }
    }
    let cacheable = visual.len() <= MAX_TEXT_LAYOUT_CACHE_TEXT_BYTES;
    let item_shapes = if cacheable {
        items
            .iter()
            .zip(&segments)
            .map(|(item, segment)| {
                let style = match item {
                    InlineItem::Text { span, .. } => ItemStyle::Text(style_key(span.style)),
                    InlineItem::Object { .. } => ItemStyle::Object,
                };
                // Cacheable byte ends are at most MAX_TEXT_LAYOUT_CACHE_TEXT_BYTES.
                (segment.visual_range.end as u16, style)
            })
            .collect()
    } else {
        Vec::new()
    };
    let key = InlineKey {
        visual,
        item_shapes,
        objects,
        width: width.to_bits(),
        font_size: metrics.font_size.to_bits(),
        line_height: metrics.line_height.to_bits(),
        align: align_key(align),
    };
    let has_room = cache.has_room();
    let reuse = reuse_layout(
        &mut cache.inline,
        &mut cache.inline_seen_once,
        key,
        cacheable,
        has_room,
        |key| shape_inline(font_system, fonts, items, &segments, key, metrics, align),
    );
    let (shaped, height, objects) = match reuse {
        LayoutReuse::Fresh(shape) => (shape.shape, shape.height, Cow::Owned(shape.objects)),
        LayoutReuse::Shared(shape) => (
            Arc::clone(&shape.shape),
            shape.height,
            Cow::Borrowed(shape.objects.as_slice()),
        ),
    };
    InlineLayout {
        text: TextLayout {
            shaped,
            segments,
            hit_band: None,
        },
        height,
        objects,
    }
}

fn shape_inline(
    font_system: &mut FontSystem,
    fonts: &FontSelection,
    items: &[InlineItem<'_>],
    segments: &[TextSegment],
    key: &InlineKey,
    metrics: Metrics,
    align: Align,
) -> InlineShape {
    let visual = key.visual.as_str();
    let width = f32::from_bits(key.width);
    let objects = &key.objects;
    let mut attributed = Vec::new();
    let mut object_of_segment = vec![None; items.len()];
    let mut next_object = 0;
    for (index, (item, segment)) in items.iter().zip(segments).enumerate() {
        let range = segment.visual_range.clone();
        match item {
            InlineItem::Text { span, .. } => append_attributed_runs(
                visual,
                range,
                index + 1,
                span.style,
                metrics,
                fonts,
                &mut attributed,
            ),
            InlineItem::Object { .. } => {
                attributed.push((
                    range,
                    Attrs::new()
                        .family(Family::Name(fonts.latin_family))
                        .stretch(OBJECT_STRETCH)
                        .metadata(index + 1)
                        .metrics(metrics),
                ));
                object_of_segment[index] = Some(next_object);
                next_object += 1;
            }
        }
    }
    let object_of = |metadata: usize| {
        metadata
            .checked_sub(1)
            .and_then(|segment| object_of_segment.get(segment).copied().flatten())
    };

    let default = Attrs::new().family(Family::Serif).metrics(metrics);
    let mut scratch = ShapeBuffer::default();
    let mut sized = vec![false; objects.len()];
    let mut places: Vec<Option<ObjectPlace>> = vec![None; objects.len()];
    let mut lines = Vec::new();
    let mut rows = Vec::new();
    let mut first_line_box_top = 0.0;
    let mut top = 0.0;
    let mut next_attributes = 0;
    // The paragraphs a cosmic-text buffer would make of this text, with their byte offsets.
    let base = visual.as_ptr() as usize;
    let paragraphs: Vec<Range<usize>> = BidiParagraphs::new(visual)
        .map(|paragraph| {
            let start = paragraph.as_ptr() as usize - base;
            start..start + paragraph.len()
        })
        .collect();
    for (line_index, range) in paragraphs.into_iter().enumerate() {
        let mut attrs = AttrsList::new(&default);
        while attributed
            .get(next_attributes)
            .is_some_and(|(span, _)| span.end <= range.start)
        {
            next_attributes += 1;
        }
        let mut has_objects = false;
        for (span, span_attrs) in &attributed[next_attributes..] {
            if span.start >= range.end {
                break;
            }
            let (start, end) = (span.start.max(range.start), span.end.min(range.end));
            if start < end {
                attrs.add_span((start - range.start)..(end - range.start), span_attrs);
                has_objects |= object_of(span_attrs.metadata).is_some();
            }
        }
        let text = &visual[range.clone()];
        let mut shape = ShapeLine::new(font_system, text, &attrs, Shaping::Advanced, TAB_WIDTH);
        // cosmic-text took the tab stops with the stand-ins' own widths: take them again once the
        // objects have theirs.
        let tab_spaces = if has_objects && text.contains('\t') {
            tab_space_advances(font_system, &shape, text, &attrs)
        } else {
            Vec::new()
        };
        for glyph in shape
            .spans
            .iter_mut()
            .flat_map(|span| span.words.iter_mut())
            .flat_map(|word| word.glyphs.iter_mut())
        {
            let Some(object) = object_of(glyph.metadata) else {
                continue;
            };
            // The object's width goes to the stand-in's first glyph, none to any other glyph of
            // it. The text alone sets cosmic-text's row ascent and descent: objects join below.
            let advance = if std::mem::replace(&mut sized[object], true) {
                0.0
            } else {
                f32::from_bits(objects[object][0])
            };
            glyph.x_advance = advance / metrics.font_size;
            glyph.y_advance = 0.0;
            glyph.ascent = 0.0;
            glyph.descent = 0.0;
        }
        if !tab_spaces.is_empty() {
            set_tab_stops(&mut shape, &tab_spaces);
        }
        let mut layout = Vec::new();
        shape.layout_to_buffer(
            &mut scratch,
            metrics.font_size,
            Some(width),
            Wrap::WordOrGlyph,
            Ellipsize::None,
            Some(align),
            &mut layout,
            None,
            Hinting::Disabled,
        );
        for (layout_row, line) in layout.iter_mut().enumerate() {
            // A right-to-left row wider than the line (an object wider than it) starts left of
            // 0; like every overwide row it starts at the left edge instead.
            let left = line.glyphs.iter().map(|glyph| glyph.x).fold(0.0, f32::min);
            if left < 0.0 && line.w > width {
                for glyph in &mut line.glyphs {
                    glyph.x -= left;
                }
            }
            let mut baseline = metrics.font_size;
            let mut descent = (metrics.line_height - metrics.font_size).max(0.0);
            let mut text_baseline = None;
            if line
                .glyphs
                .iter()
                .any(|glyph| object_of(glyph.metadata).is_none())
            {
                let centered = (metrics.line_height - (line.max_ascent + line.max_descent)) / 2.0
                    + line.max_ascent;
                baseline = baseline.max(centered);
                descent = descent.max(metrics.line_height - centered);
                text_baseline = Some(centered);
            }
            for glyph in &line.glyphs {
                if let Some(object) = object_of(glyph.metadata) {
                    let [_, height, object_baseline] = objects[object].map(f32::from_bits);
                    baseline = baseline.max(object_baseline);
                    descent = descent.max(height - object_baseline);
                }
            }
            let height = (baseline + descent).max(metrics.line_height);
            // An object's slot starts at the leftmost of its glyphs: the one with its width, and
            // any separator beside it, which has none.
            for glyph in &line.glyphs {
                if let Some(object) = object_of(glyph.metadata) {
                    let place = places[object].get_or_insert(ObjectPlace {
                        x: glyph.x,
                        top: top + baseline - f32::from_bits(objects[object][2]),
                        row_top: top,
                        row_height: height,
                        rtl: glyph.level.is_rtl(),
                    });
                    place.x = place.x.min(glyph.x);
                }
            }
            if rows.is_empty() {
                // Where a line of this text alone would start: a list marker lines up with it.
                first_line_box_top = text_baseline.map_or(0.0, |text| baseline - text);
            }
            rows.push(TextLayoutRow {
                logical_line: line_index,
                layout_row,
                logical_byte_start: range.start,
                top,
                height,
                baseline: top + baseline,
                width: line.w,
            });
            top += height;
        }
        lines.push(OwnedLine {
            text: text.to_owned(),
            rtl: shape.rtl,
            layout,
        });
    }
    let objects = places
        .into_iter()
        .map(|place| {
            // Every stand-in is shaped into at least one glyph that wrapping keeps.
            debug_assert!(place.is_some(), "an object lost its stand-in");
            place.unwrap_or(ObjectPlace {
                x: 0.0,
                top: 0.0,
                row_top: 0.0,
                row_height: metrics.line_height,
                rtl: false,
            })
        })
        .collect();
    InlineShape {
        shape: Arc::new(TextShape::owned(lines, rows, first_line_box_top)),
        height: if top > 0.0 { top } else { metrics.line_height },
        objects,
    }
}

/// Whether `next` would extend the last grapheme of `text` instead of starting its own.
fn joins(text: &str, next: char) -> bool {
    text.graphemes(true).next_back().is_some_and(|last| {
        let mut pair = String::with_capacity(last.len() + 4);
        pair.push_str(last);
        pair.push(next);
        pair.graphemes(true).nth(1).is_none()
    })
}

/// The space advance, in ems, that cosmic-text measured each tab of `text` by (it shapes a tab as
/// a space of the tab's attributes), keyed by the tab's byte offset.
fn tab_space_advances(
    font_system: &mut FontSystem,
    shape: &ShapeLine,
    text: &str,
    attrs: &AttrsList,
) -> Vec<(usize, f32)> {
    let tabs: Vec<usize> = shape
        .spans
        .iter()
        .flat_map(|span| &span.words)
        .flat_map(|word| &word.glyphs)
        .filter(|glyph| text.get(glyph.start..glyph.end) == Some("\t"))
        .map(|glyph| glyph.start)
        .collect();
    tabs.into_iter()
        .map(|start| {
            let space = ShapeLine::new(
                font_system,
                " ",
                &AttrsList::new(&attrs.get_span(start)),
                Shaping::Advanced,
                TAB_WIDTH,
            );
            let advance = space
                .spans
                .iter()
                .flat_map(|span| &span.words)
                .flat_map(|word| &word.glyphs)
                .map(|glyph| glyph.x_advance)
                .sum();
            (start, advance)
        })
        .collect()
}

/// cosmic-text's tab rule, applied after the objects have their widths: each tab advances to the
/// next multiple of `TAB_WIDTH` of its spaces from the line's start, counted in shaping order.
fn set_tab_stops(shape: &mut ShapeLine, tab_spaces: &[(usize, f32)]) {
    let mut x = 0.0;
    for glyph in shape
        .spans
        .iter_mut()
        .flat_map(|span| span.words.iter_mut())
        .flat_map(|word| word.glyphs.iter_mut())
    {
        if let Some(&(_, space)) = tab_spaces.iter().find(|(start, _)| *start == glyph.start) {
            let tab_x_advance = f32::from(TAB_WIDTH) * space;
            let tab_stop = ((x / tab_x_advance).floor() + 1.0) * tab_x_advance;
            glyph.x_advance = tab_stop - x;
        }
        x += glyph.x_advance;
    }
}

#[cfg(test)]
mod tests {
    use super::{OBJECT_STAND_IN, joins};

    #[test]
    fn only_text_that_would_share_a_stand_in_grapheme_needs_a_separator() {
        let stand_in = OBJECT_STAND_IN.to_string();
        assert!(joins(&stand_in, '\u{301}'));
        assert!(joins(&stand_in, '\u{200d}'));
        assert!(!joins(&stand_in, 'b'));
        assert!(!joins(&stand_in, '。'));
        // A pictograph and a joiner before an object would take the object into an emoji
        // sequence if the stand-in were a pictograph itself; U+00A7 is not.
        assert!(!joins("a \u{a9}\u{200d}", OBJECT_STAND_IN));
        assert!(joins("a \u{a9}\u{200d}", '\u{a9}'));
        assert!(!joins("", OBJECT_STAND_IN));
    }
}
