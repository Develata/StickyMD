//! Text laid out by cosmic-text with atomic objects (formulas, images) taking places in its lines.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#inline-line-breaking

use std::ops::Range;
use std::sync::Arc;

use cosmic_text::{
    Align, Attrs, AttrsList, BidiParagraphs, Ellipsize, Family, FontSystem, Hinting, Metrics,
    ShapeBuffer, ShapeLine, Shaping, Wrap,
};
use unicode_segmentation::UnicodeSegmentation;

use super::shape::{OwnedLine, TextLayoutRow, TextShape};
use super::{TextLayout, TextSegment, append_attributed_runs};
use crate::preview::RenderSpan;
use crate::source::FontSelection;

/// What an object is in the text that cosmic-text shapes and breaks: U+00A9, one character of
/// UAX #14 class AL with a neutral bidi class. Closing punctuation, a letter or digit and another
/// object next to it stay on its line; a space or an ideograph next to it may end the line.
const OBJECT_STAND_IN: char = '\u{a9}';

/// Put after a stand-in when the text after it would otherwise join its grapheme (a combining
/// mark): U+2060 WORD JOINER ends the grapheme and allows no line break, so the mark stays text.
const OBJECT_SEPARATOR: char = '\u{2060}';

/// The family of the stand-ins: one no text uses, so cosmic-text shapes each stand-in apart from
/// the text beside it, and no text glyph kerns against it or shares its cluster.
const OBJECT_FAMILY: Family<'static> = Family::Fantasy;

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

pub(in crate::preview) struct InlineLayout {
    pub(in crate::preview) text: TextLayout,
    pub(in crate::preview) height: f32,
    /// Each object's place, in item order.
    pub(in crate::preview) objects: Vec<ObjectPlace>,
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
/// Postconditions: rows are contiguous from 0 to `height`, and no glyph starts left of 0; every
/// object gets the place of its stand-in's first glyph.
/// Cost: one shaping and one wrap of the text; O(glyphs + spans + objects) besides.
pub(in crate::preview) fn layout_inline(
    font_system: &mut FontSystem,
    fonts: &FontSelection,
    items: &[InlineItem<'_>],
    width: f32,
    metrics: Metrics,
    align: Align,
) -> InlineLayout {
    let mut visual = String::new();
    let mut segments: Vec<TextSegment> = Vec::with_capacity(items.len());
    // Attribute runs in visual order: ascending and disjoint.
    let mut attributed: Vec<(Range<usize>, Attrs<'static>)> = Vec::new();
    // (width, height, baseline) of each object, and the object each segment holds, if any.
    let mut objects = Vec::new();
    let mut object_of_segment = vec![None; items.len()];
    for (index, item) in items.iter().enumerate() {
        match item {
            InlineItem::Text { span, selection } => {
                if index > 0 && object_of_segment[index - 1].is_some() && joins_stand_in(&span.text)
                {
                    visual.push(OBJECT_SEPARATOR);
                    segments[index - 1].visual_range.end = visual.len();
                    if let Some((range, _)) = attributed.last_mut() {
                        range.end = visual.len();
                    }
                }
                let start = visual.len();
                visual.push_str(&span.text);
                append_attributed_runs(
                    &visual,
                    start..visual.len(),
                    index + 1,
                    span.style,
                    metrics,
                    fonts,
                    &mut attributed,
                );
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
                visual.push(OBJECT_STAND_IN);
                attributed.push((
                    start..visual.len(),
                    Attrs::new()
                        .family(OBJECT_FAMILY)
                        .metadata(index + 1)
                        .metrics(metrics),
                ));
                object_of_segment[index] = Some(objects.len());
                objects.push((width, height, baseline));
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
    let paragraphs: Vec<Range<usize>> = BidiParagraphs::new(&visual)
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
        let original = &visual[range.clone()];
        // With objects present, tab stops are taken after the objects have their widths, so
        // cosmic-text shapes tabs as the spaces it would measure them by.
        let retab = has_objects && original.contains('\t');
        let shaped_text = if retab {
            original.replace('\t', " ")
        } else {
            original.to_owned()
        };
        let mut shape = ShapeLine::new(
            font_system,
            &shaped_text,
            &attrs,
            Shaping::Advanced,
            TAB_WIDTH,
        );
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
                objects[object].0
            };
            glyph.x_advance = advance / metrics.font_size;
            glyph.y_advance = 0.0;
            glyph.ascent = 0.0;
            glyph.descent = 0.0;
        }
        if retab {
            set_tab_stops(&mut shape, original);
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
            if left < 0.0 {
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
                    let (_, height, object_baseline) = objects[object];
                    baseline = baseline.max(object_baseline);
                    descent = descent.max(height - object_baseline);
                }
            }
            let height = (baseline + descent).max(metrics.line_height);
            for glyph in &line.glyphs {
                if let Some(object) = object_of(glyph.metadata)
                    && places[object].is_none()
                {
                    places[object] = Some(ObjectPlace {
                        x: glyph.x,
                        top: top + baseline - objects[object].2,
                        row_top: top,
                        row_height: height,
                        rtl: glyph.level.is_rtl(),
                    });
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
            text: shaped_text,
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
    InlineLayout {
        text: TextLayout {
            shaped: Arc::new(TextShape::owned(lines, rows, first_line_box_top)),
            segments,
            hit_band: None,
        },
        height: if top > 0.0 { top } else { metrics.line_height },
        objects,
    }
}

/// Whether `text` opens with a character that would join a stand-in's grapheme.
fn joins_stand_in(text: &str) -> bool {
    text.chars().next().is_some_and(|first| {
        let mut pair = String::with_capacity(8);
        pair.push(OBJECT_STAND_IN);
        pair.push(first);
        pair.graphemes(true).nth(1).is_none()
    })
}

/// cosmic-text's tab rule, applied after the objects have their widths: each tab, shaped as a
/// space, advances to the next multiple of `TAB_WIDTH` spaces from the line's start, counted in
/// shaping order. `original` is the line's text before its tabs became spaces.
fn set_tab_stops(shape: &mut ShapeLine, original: &str) {
    let mut x = 0.0;
    for glyph in shape
        .spans
        .iter_mut()
        .flat_map(|span| span.words.iter_mut())
        .flat_map(|word| word.glyphs.iter_mut())
    {
        if original.get(glyph.start..glyph.end) == Some("\t") {
            let tab_x_advance = f32::from(TAB_WIDTH) * glyph.x_advance;
            let tab_stop = ((x / tab_x_advance).floor() + 1.0) * tab_x_advance;
            glyph.x_advance = tab_stop - x;
        }
        x += glyph.x_advance;
    }
}

#[cfg(test)]
mod tests {
    use super::joins_stand_in;

    #[test]
    fn only_a_joining_mark_after_an_object_needs_a_separator() {
        assert!(joins_stand_in("\u{301}b"));
        assert!(joins_stand_in("\u{200d}"));
        assert!(!joins_stand_in("b"));
        assert!(!joins_stand_in("。"));
        assert!(!joins_stand_in(""));
    }
}
