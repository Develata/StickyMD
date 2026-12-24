//! Preview selection, hit testing, and safe link activation projection.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#preview-link-safety

use std::ops::Range;
use std::sync::Arc;

use crate::scroll::ScrollAnchor;
use stickymd_core::Generation;

use super::copy::{CopyMap, CopySource, PreviewCopyError};
use super::scroll::{PreviewScrollAnchor, PreviewScrollIndex};
use super::{SourceRange, SpanAction};

/// Geometry in document pixel coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PreviewRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl PreviewRect {
    pub const fn right(self) -> f32 {
        self.x + self.width
    }

    pub const fn bottom(self) -> f32 {
        self.y + self.height
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.right() && y >= self.y && y <= self.bottom()
    }
}

/// A byte selection in the preview's immutable clipboard projection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PreviewSelection {
    pub anchor: usize,
    pub active: usize,
}

impl PreviewSelection {
    pub const fn caret(byte: usize) -> Self {
        Self {
            anchor: byte,
            active: byte,
        }
    }

    pub const fn normalized(self) -> Range<usize> {
        if self.anchor <= self.active {
            self.anchor..self.active
        } else {
            self.active..self.anchor
        }
    }

    pub const fn is_collapsed(self) -> bool {
        self.anchor == self.active
    }
}

/// One selectable visual span. The range addresses `PreviewTextIndex::text`.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewTextBox {
    pub selection_range: Range<usize>,
    pub source_range: Option<SourceRange>,
    pub rect: PreviewRect,
    pub action: Option<Arc<SpanAction>>,
    /// Short diagnostic exposed only while hovering a failed visual object.
    pub tooltip: Option<Arc<str>>,
    /// Atomic objects such as formulas select as one visual rectangle.
    pub atomic: bool,
    /// Document-space x coordinate of the logical range start boundary.
    /// It can be greater than `end_x` for an RTL shaping cluster.
    pub start_x: f32,
    /// Document-space x coordinate of the logical range end boundary.
    pub end_x: f32,
    /// The vertical band (top, bottom) the hit index files this box under when it differs from
    /// `rect`: an object in a row taller than it is routed with its row, while it still draws,
    /// highlights and takes actions in its own rectangle.
    pub hit_row: Option<(f32, f32)>,
}

impl PreviewTextBox {
    /// The band this box is routed under in the hit index.
    fn hit_band(&self) -> (f32, f32) {
        self.hit_row.unwrap_or((self.rect.y, self.rect.bottom()))
    }
}

/// Immutable full-document projection shared by successive viewport frames.
#[derive(Debug, Clone)]
pub(super) struct PreviewDocumentProjection {
    generation: Generation,
    text: Arc<str>,
    /// The frame's source snapshot and how the display text maps onto it.
    copy: CopyMap,
    scroll: PreviewScrollIndex,
}

impl PreviewDocumentProjection {
    pub(super) fn aligned_scroll(
        &self,
        layout: &super::layout::LaidOutDocument,
        target: super::PreviewScrollTarget,
        scroll: f32,
        visible_height: f32,
    ) -> f32 {
        match target {
            super::PreviewScrollTarget::Top(anchor) => {
                self.scroll.y_for_anchor(anchor).unwrap_or(scroll)
            }
            super::PreviewScrollTarget::Reveal { source_byte } => self
                .scroll
                .reveal_band(layout, &self.copy, &self.text, source_byte)
                .map_or(scroll, |(top, bottom)| {
                    let bottom = if bottom - top > visible_height {
                        top
                    } else {
                        bottom
                    };
                    scroll.clamp((bottom - visible_height).min(top), top)
                }),
        }
    }

    pub(super) fn new(
        generation: Generation,
        (text, copy): (String, CopyMap),
        scroll_anchors: Vec<PreviewScrollAnchor>,
    ) -> Self {
        Self {
            generation,
            text: Arc::from(text),
            copy,
            scroll: PreviewScrollIndex::new(scroll_anchors),
        }
    }

    /// What Ctrl+C copies for `selection` (plan 06 #preview-copy-semantics).
    pub(super) fn copy_text(
        &self,
        selection: PreviewSelection,
    ) -> Result<String, PreviewCopyError> {
        Ok(
            match self.copy.resolve(&self.text, selection.normalized())? {
                CopySource::Object(text) => text.to_owned(),
                CopySource::Slices(ranges) => {
                    let source = self.copy.source();
                    let mut text =
                        String::with_capacity(ranges.iter().map(ExactSizeIterator::len).sum());
                    for range in ranges {
                        text.push_str(&source[range]);
                    }
                    text
                }
            },
        )
    }

    /// What the copy rail of render block `block` copies (plan 06 #preview-copy-rail).
    pub(super) fn copy_object(&self, block: usize) -> Result<&str, PreviewCopyError> {
        self.copy.object(&self.text, block)
    }

    #[cfg(test)]
    pub(super) const fn generation(&self) -> Generation {
        self.generation
    }

    #[cfg(test)]
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    #[cfg(test)]
    pub(super) const fn copy_map(&self) -> &CopyMap {
        &self.copy
    }
}

/// Immutable viewport mapping used for selection and safe actions.
#[derive(Debug, Clone)]
pub struct PreviewTextIndex {
    document: Arc<PreviewDocumentProjection>,
    boxes: Arc<[PreviewTextBox]>,
    rows: Arc<[HitRow]>,
}

#[derive(Debug, Clone, Copy)]
struct HitRow {
    top: f32,
    bottom: f32,
    /// The lowest bottom of this row and every row before it. Rows are in top order, but a tall
    /// row reaches past later ones, so only this can be binary searched by a y from above.
    reach: f32,
    start: usize,
    end: usize,
}

impl PreviewTextIndex {
    #[cfg(test)]
    pub(super) fn new(
        generation: Generation,
        text: String,
        boxes: Vec<PreviewTextBox>,
        scroll_anchors: Vec<PreviewScrollAnchor>,
    ) -> Self {
        Self::from_document(
            Arc::new(PreviewDocumentProjection::new(
                generation,
                (text, CopyMap::unmapped()),
                scroll_anchors,
            )),
            boxes,
        )
    }

    pub(super) fn from_document(
        document: Arc<PreviewDocumentProjection>,
        mut boxes: Vec<PreviewTextBox>,
    ) -> Self {
        boxes.sort_by(|left, right| {
            left.hit_band()
                .0
                .total_cmp(&right.hit_band().0)
                .then_with(|| left.rect.x.total_cmp(&right.rect.x))
        });
        let rows = build_hit_rows(&boxes);
        order_rows_by_x(&mut boxes, &rows);
        Self {
            document,
            boxes: boxes.into(),
            rows: rows.into(),
        }
    }

    /// Gives each atomic box whose selection range has an entry in `tooltips` that tooltip.
    /// Tooltips change no geometry, so the box order and hit rows stay valid and nothing is
    /// re-sorted or rebuilt; a freshly built index is uniquely owned, so nothing is copied
    /// either. O(boxes · log tooltips).
    pub(super) fn set_atomic_tooltips(&mut self, tooltips: &mut [(Range<usize>, Arc<str>)]) {
        if tooltips.is_empty() {
            return;
        }
        tooltips.sort_unstable_by_key(|(range, _)| (range.start, range.end));
        for item in Arc::make_mut(&mut self.boxes)
            .iter_mut()
            .filter(|item| item.atomic)
        {
            let key = (item.selection_range.start, item.selection_range.end);
            if let Ok(found) =
                tooltips.binary_search_by_key(&key, |(range, _)| (range.start, range.end))
            {
                item.tooltip = Some(Arc::clone(&tooltips[found].1));
            }
        }
    }

    pub fn generation(&self) -> Generation {
        self.document.generation
    }

    pub fn text(&self) -> &str {
        &self.document.text
    }

    pub fn boxes(&self) -> &[PreviewTextBox] {
        &self.boxes
    }

    /// Maps a document-space y position to a canonical semantic anchor.
    pub fn scroll_anchor_at_y(&self, y: f32) -> Option<ScrollAnchor> {
        self.document.scroll.anchor_at_y(y)
    }

    /// Maps a canonical semantic anchor into Preview document-space y.
    pub fn y_for_scroll_anchor(&self, anchor: ScrollAnchor) -> Option<f32> {
        self.document.scroll.y_for_anchor(anchor)
    }

    pub fn select_all(&self) -> PreviewSelection {
        PreviewSelection {
            anchor: 0,
            active: self.document.text.len(),
        }
    }

    /// The display text the selection covers, as painted; Ctrl+C copies `copy_text` instead.
    pub fn selected_text(&self, selection: PreviewSelection) -> Option<&str> {
        self.document.text.get(selection.normalized())
    }

    /// What Ctrl+C copies for `selection`, read from this frame's own source snapshot (plan 06
    /// #preview-copy-semantics). A selection that does not map fails closed.
    pub fn copy_text(&self, selection: PreviewSelection) -> Result<String, PreviewCopyError> {
        self.document.copy_text(selection)
    }

    /// What the copy rail of render block `block` copies, from the same snapshot.
    pub(super) fn copy_object(&self, block: usize) -> Result<&str, PreviewCopyError> {
        self.document.copy_object(block)
    }

    /// Hit test in document coordinates, returning a valid UTF-8 boundary in
    /// the preview clipboard projection; 0 where `try_hit_test` finds nothing.
    pub fn hit_test(&self, x: f32, y: f32) -> usize {
        self.try_hit_test(x, y).unwrap_or(0)
    }

    /// `hit_test`, or `None` when no selectable box is near `y` (a frame showing only thematic
    /// breaks), so a drag can keep its end instead of jumping to the document start.
    pub fn try_hit_test(&self, x: f32, y: f32) -> Option<usize> {
        let item = self
            .nearest_band(y)
            .and_then(|band| self.nearest_box_at(band, x, y))?;
        Some(if (x - item.start_x).abs() <= (x - item.end_x).abs() {
            item.selection_range.start
        } else {
            item.selection_range.end
        })
    }

    pub fn action_at(&self, x: f32, y: f32) -> Option<&SpanAction> {
        self.box_under(x, y).and_then(|item| item.action.as_deref())
    }

    /// The diagnostic of the object at this point and the object's rectangle.
    pub fn tooltip_at(&self, x: f32, y: f32) -> Option<(&str, PreviewRect)> {
        self.box_under(x, y)
            .and_then(|item| Some((item.tooltip.as_deref()?, item.rect)))
    }

    pub fn selection_rects(&self, selection: PreviewSelection) -> Vec<PreviewRect> {
        self.selection_rects_in_y_range(selection, f32::NEG_INFINITY, f32::INFINITY)
    }

    /// Selection geometry restricted to the visible vertical document band.
    ///
    /// Painting uses the row index to avoid scanning and allocating geometry
    /// for the entire document on every selection frame.
    pub(crate) fn selection_rects_in_y_range(
        &self,
        selection: PreviewSelection,
        top: f32,
        bottom: f32,
    ) -> Vec<PreviewRect> {
        let selected = selection.normalized();
        if selected.is_empty() || bottom < top {
            return Vec::new();
        }
        let first_row = self.rows.partition_point(|row| row.reach < top);
        let last_row = self.rows.partition_point(|row| row.top <= bottom);
        let rectangles = self
            .rows
            .get(first_row..last_row)
            .unwrap_or_default()
            .iter()
            // A short row after a tall one can lie wholly above the band.
            .filter(|row| row.bottom >= top)
            .flat_map(|row| &self.boxes[row.start..row.end])
            .filter(|item| ranges_intersect(&item.selection_range, &selected))
            .map(|item| item.rect)
            .collect::<Vec<_>>();
        merge_adjacent_rects(rectangles)
    }

    /// The box the point lies on.
    fn box_under(&self, x: f32, y: f32) -> Option<&PreviewTextBox> {
        self.nearest_box_at(y, x, y)
            .filter(|item| item.rect.contains(x, y))
    }

    /// The box nearest the point among the rows whose band holds `band`. Lines have one such row.
    /// Beside a taller neighbor, as in a table cell, rows overlap: the nearest box of each is
    /// compared, and at equal distance the row with the higher top wins. A row that only touches
    /// the first one (to the grouping tolerance) is not compared, so where one line meets the
    /// next, the upper line keeps the shared edge.
    fn nearest_box_at(&self, band: f32, x: f32, y: f32) -> Option<&PreviewTextBox> {
        let from = self.rows.partition_point(|row| row.reach < band);
        let (first, later) = self.rows.get(from..)?.split_first()?;
        if first.top > band {
            return None;
        }
        let overlapping = later
            .iter()
            .take_while(|row| row.top <= band && row.top < first.bottom - 0.5)
            .filter(|row| row.bottom >= band);
        std::iter::once(first)
            .chain(overlapping)
            .filter_map(|row| self.nearest_box_in_row(row, x, y))
            .reduce(|best, next| {
                if squared_distance(next.rect, x, y) < squared_distance(best.rect, x, y) {
                    next
                } else {
                    best
                }
            })
    }

    fn nearest_box_in_row(&self, row: &HitRow, x: f32, y: f32) -> Option<&PreviewTextBox> {
        let boxes = &self.boxes[row.start..row.end];
        let split = boxes.partition_point(|item| item.rect.x <= x);
        match (split.checked_sub(1), boxes.get(split)) {
            (Some(previous), Some(next)) => {
                let previous = &boxes[previous];
                if squared_distance(previous.rect, x, y) < squared_distance(next.rect, x, y) {
                    Some(previous)
                } else {
                    Some(next)
                }
            }
            (Some(previous), None) => boxes.get(previous),
            (None, Some(next)) => Some(next),
            (None, None) => None,
        }
    }

    #[cfg(test)]
    fn boxes_at_y(&self, y: f32) -> &[PreviewTextBox] {
        let from = self.rows.partition_point(|row| row.reach < y);
        self.rows
            .get(from)
            .filter(|row| row.top <= y)
            .map_or(&[][..], |row| &self.boxes[row.start..row.end])
    }

    /// `y` when some row's band holds it, else the nearest band edge, the one above on a tie.
    fn nearest_band(&self, y: f32) -> Option<f32> {
        let started = self.rows.partition_point(|row| row.top <= y);
        let above = started.checked_sub(1).map(|last| self.rows[last].reach);
        let below = self.rows.get(started).map(|row| row.top);
        match (above, below) {
            (Some(above), _) if above >= y => Some(y),
            (Some(above), Some(below)) => Some(if y - above <= below - y { above } else { below }),
            (above, below) => above.or(below),
        }
    }
}

fn build_hit_rows(boxes: &[PreviewTextBox]) -> Vec<HitRow> {
    let mut rows: Vec<HitRow> = Vec::new();
    for (index, item) in boxes.iter().enumerate() {
        let (top, bottom) = item.hit_band();
        if let Some(row) = rows.last_mut()
            && (top - row.top).abs() <= 0.5
        {
            row.bottom = row.bottom.max(bottom);
            row.end = index + 1;
            continue;
        }
        rows.push(HitRow {
            top,
            bottom,
            reach: bottom,
            start: index,
            end: index + 1,
        });
    }
    let mut reach = f32::NEG_INFINITY;
    for row in &mut rows {
        reach = reach.max(row.bottom);
        row.reach = reach;
    }
    rows
}

/// Puts the boxes of each row left to right, which the search within a row and the merging of its
/// selection rectangles both rely on. Sorting by top and then x does not give that: two ways of
/// summing one band can differ by a rounding unit, so a row is grouped with a tolerance first.
/// Most rows are already in order and cost one scan.
fn order_rows_by_x(boxes: &mut [PreviewTextBox], rows: &[HitRow]) {
    for row in rows {
        let row = &mut boxes[row.start..row.end];
        if !row.is_sorted_by(|left, right| left.rect.x <= right.rect.x) {
            // Unstable, so nothing is allocated; the range settles equal x.
            row.sort_unstable_by(|left, right| {
                left.rect
                    .x
                    .total_cmp(&right.rect.x)
                    .then_with(|| left.selection_range.start.cmp(&right.selection_range.start))
            });
        }
    }
}

fn ranges_intersect(left: &Range<usize>, right: &Range<usize>) -> bool {
    left.start < right.end && right.start < left.end
}

fn merge_adjacent_rects(rectangles: Vec<PreviewRect>) -> Vec<PreviewRect> {
    let mut merged: Vec<PreviewRect> = Vec::with_capacity(rectangles.len());
    for rectangle in rectangles {
        if let Some(previous) = merged.last_mut()
            && (previous.y - rectangle.y).abs() <= 0.5
            && (previous.height - rectangle.height).abs() <= 0.5
            && rectangle.x <= previous.right() + 0.5
        {
            let right = previous.right().max(rectangle.right());
            previous.x = previous.x.min(rectangle.x);
            previous.width = right - previous.x;
            continue;
        }
        merged.push(rectangle);
    }
    merged
}

fn squared_distance(rect: PreviewRect, x: f32, y: f32) -> f32 {
    let horizontal = if x < rect.x {
        rect.x - x
    } else if x > rect.right() {
        x - rect.right()
    } else {
        0.0
    };
    let vertical = if y < rect.y {
        rect.y - y
    } else if y > rect.bottom() {
        y - rect.bottom()
    } else {
        0.0
    };
    horizontal.mul_add(horizontal, vertical * vertical)
}

#[cfg(test)]
mod tests {
    use stickymd_core::Generation;
    use unicode_segmentation::UnicodeSegmentation;

    use super::*;
    use crate::preview::LinkKind;

    fn index() -> PreviewTextIndex {
        let text = "中文🙂abc";
        let widths = [24.0, 24.0, 30.0, 10.0, 10.0, 10.0];
        let mut x = 10.0;
        let boxes = text
            .grapheme_indices(true)
            .zip(widths)
            .map(|((start, grapheme), width)| {
                let end = start + grapheme.len();
                let item = PreviewTextBox {
                    selection_range: start..end,
                    source_range: None,
                    rect: PreviewRect {
                        x,
                        y: 10.0,
                        width,
                        height: 20.0,
                    },
                    action: None,
                    tooltip: None,
                    atomic: false,
                    start_x: x,
                    end_x: x + width,
                    hit_row: None,
                };
                x += width;
                item
            })
            .collect();
        PreviewTextIndex::new(Generation::initial(), text.into(), boxes, Vec::new())
    }

    /// Only atomic boxes whose exact selection range has a tooltip get it, and the boxes keep
    /// their order and hit rows.
    #[test]
    fn atomic_tooltips_go_to_their_own_box_in_place() {
        let mut index = index();
        let boxes = Arc::make_mut(&mut index.boxes);
        // "🙂" (bytes 6..10) and "b" (11..12) are atomic; "a" (10..11) is not.
        for item in boxes.iter_mut() {
            item.atomic = matches!(item.selection_range.start, 6 | 11);
        }
        let before: Vec<_> = index
            .boxes()
            .iter()
            .map(|item| item.selection_range.clone())
            .collect();
        let mut tooltips = vec![
            (11..12, Arc::<str>::from("b failed")),
            (10..11, Arc::<str>::from("a is not atomic")),
            (6..10, Arc::<str>::from("emoji failed")),
            (6..11, Arc::<str>::from("no box has this range")),
        ];
        index.set_atomic_tooltips(&mut tooltips);
        let tooltip = |start| {
            index
                .boxes()
                .iter()
                .find(|item| item.selection_range.start == start)
                .and_then(|item| item.tooltip.as_deref().map(str::to_owned))
        };
        assert_eq!(tooltip(6).as_deref(), Some("emoji failed"));
        assert_eq!(tooltip(11).as_deref(), Some("b failed"));
        assert_eq!(tooltip(10), None);
        assert_eq!(tooltip(0), None);
        let after: Vec<_> = index
            .boxes()
            .iter()
            .map(|item| item.selection_range.clone())
            .collect();
        assert_eq!(after, before);
        assert_eq!(index.hit_test(10.0 + 24.0 + 24.0 + 1.0, 20.0), 6);
    }

    #[test]
    fn hit_test_always_returns_a_utf8_grapheme_boundary() {
        let index = index();
        for x in 0..130 {
            let byte = index.hit_test(x as f32, 20.0);
            assert!(index.text().is_char_boundary(byte));
            assert!(
                byte == index.text().len()
                    || index
                        .text()
                        .grapheme_indices(true)
                        .any(|(boundary, _)| boundary == byte)
            );
        }
    }

    #[test]
    fn reverse_selection_copies_and_clips_without_touching_source() {
        let index = index();
        let selection = PreviewSelection {
            anchor: index.text().len(),
            active: "中文".len(),
        };
        assert_eq!(index.selected_text(selection), Some("🙂abc"));
        let rects = index.selection_rects(selection);
        assert_eq!(rects.len(), 1);
        assert!(rects[0].width > 0.0 && rects[0].width < 100.0);
    }

    #[test]
    fn selection_geometry_uses_exact_cluster_widths() {
        let index = PreviewTextIndex::new(
            Generation::initial(),
            "中a🙂".into(),
            vec![
                PreviewTextBox {
                    selection_range: 0.."中".len(),
                    source_range: None,
                    rect: PreviewRect {
                        x: 10.0,
                        y: 10.0,
                        width: 48.0,
                        height: 20.0,
                    },
                    action: None,
                    tooltip: None,
                    atomic: false,
                    start_x: 10.0,
                    end_x: 58.0,
                    hit_row: None,
                },
                PreviewTextBox {
                    selection_range: "中".len().."中a".len(),
                    source_range: None,
                    rect: PreviewRect {
                        x: 58.0,
                        y: 10.0,
                        width: 12.0,
                        height: 20.0,
                    },
                    action: None,
                    tooltip: None,
                    atomic: false,
                    start_x: 58.0,
                    end_x: 70.0,
                    hit_row: None,
                },
                PreviewTextBox {
                    selection_range: "中a".len().."中a🙂".len(),
                    source_range: None,
                    rect: PreviewRect {
                        x: 70.0,
                        y: 10.0,
                        width: 30.0,
                        height: 20.0,
                    },
                    action: None,
                    tooltip: None,
                    atomic: false,
                    start_x: 70.0,
                    end_x: 100.0,
                    hit_row: None,
                },
            ],
            Vec::new(),
        );

        let rects = index.selection_rects(PreviewSelection {
            anchor: 0,
            active: "中".len(),
        });

        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].x, 10.0);
        assert_eq!(rects[0].width, 48.0);
    }

    /// Two boxes of one row whose tops differ by one rounding unit, the right one the higher.
    /// Every reader of the row still sees them left to right.
    #[test]
    fn a_row_reads_left_to_right_despite_a_rounding_unit_between_tops() {
        let item = |range: Range<usize>, x: f32, y: f32| PreviewTextBox {
            selection_range: range,
            source_range: None,
            rect: PreviewRect {
                x,
                y,
                width: 20.0,
                height: 20.0,
            },
            action: Some(Arc::new(SpanAction::OpenLink {
                kind: LinkKind::Relative,
                destination: "a.md".into(),
            })),
            tooltip: Some(Arc::from("tip")),
            atomic: false,
            start_x: x,
            end_x: x + 20.0,
            hit_row: None,
        };
        let top = 368.0_f32;
        let index = PreviewTextIndex::new(
            Generation::initial(),
            "abc".into(),
            vec![
                item(0..1, 10.0, top),
                item(1..2, 30.0, top),
                item(2..3, 50.0, top.next_down()),
            ],
            Vec::new(),
        );
        assert_eq!(index.hit_test(11.0, 378.0), 0);
        assert_eq!(index.hit_test(31.0, 378.0), 1);
        assert_eq!(index.hit_test(69.0, 378.0), 3);
        let left = index.boxes()[0].rect;
        assert_eq!(left.x, 10.0);
        assert!(index.action_at(11.0, 378.0).is_some());
        assert_eq!(index.tooltip_at(11.0, 378.0), Some(("tip", left)));
        // Selecting the two ends leaves the middle unhighlighted.
        let ends = [0..1, 2..3].map(|range| {
            index.selection_rects(PreviewSelection {
                anchor: range.start,
                active: range.end,
            })
        });
        assert_eq!(ends.map(|rects| rects[0].x), [10.0, 50.0]);
        let all = index.selection_rects(index.select_all());
        assert_eq!(all.len(), 1);
        assert_eq!((all[0].x, all[0].width), (10.0, 60.0));
    }

    /// Columns of lines whose heights differ, so rows overlap and their bottoms are out of
    /// order, as beside a tall formula in a table. Every lookup agrees with a scan of all boxes.
    #[test]
    fn overlapping_rows_answer_as_a_scan_of_every_box_does() {
        // A fixed-seed linear congruential generator.
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        let mut below = move |bound: u64| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) % bound
        };
        for case in 0..40 {
            let mut boxes = Vec::new();
            for column in 0..3_u64 {
                // Tops are `column` modulo 4, so a hit row holds one column's line only and
                // its boxes are equally tall: the nearest box of a row is then unambiguous.
                let mut top = 8 + column;
                for _ in 0..1 + below(6) {
                    let height = if below(5) == 0 { 80 } else { 12 } + 4 * below(3);
                    let mut x = 100 * column + below(8);
                    for _ in 0..1 + below(4) {
                        let width = 6 + below(14);
                        let start = boxes.len();
                        let (left, width_px) = (x as f32, width as f32);
                        boxes.push(PreviewTextBox {
                            selection_range: start..start + 1,
                            source_range: None,
                            rect: PreviewRect {
                                x: left,
                                y: top as f32,
                                width: width_px,
                                height: height as f32,
                            },
                            action: None,
                            tooltip: Some(Arc::from("tip")),
                            atomic: false,
                            start_x: left,
                            end_x: left + width_px,
                            hit_row: None,
                        });
                        x += width + below(3);
                    }
                    top += height + 4 * below(3);
                }
            }
            let mut ordered = boxes.clone();
            ordered.sort_by(|a, b| {
                (a.rect.y.total_cmp(&b.rect.y)).then_with(|| a.rect.x.total_cmp(&b.rect.x))
            });
            let text = "x".repeat(boxes.len());
            let index = PreviewTextIndex::new(Generation::initial(), text, boxes, Vec::new());
            let nearest = |x: f32, y: f32, probe: f32| {
                ordered
                    .iter()
                    .filter(|item| item.rect.y <= probe && probe <= item.rect.bottom())
                    .min_by(|a, b| {
                        squared_distance(a.rect, x, y).total_cmp(&squared_distance(b.rect, x, y))
                    })
            };
            // Every edge is a whole number, so a half is never on one.
            for y in (0..400).map(|step| step as f32 + 0.5) {
                let edge_above = ordered
                    .iter()
                    .filter(|item| item.rect.y <= y)
                    .map(|item| item.rect.bottom())
                    .reduce(f32::max);
                let edge_below = ordered.iter().map(|item| item.rect.y).find(|top| *top > y);
                let probe = match (edge_above, edge_below) {
                    (Some(above), _) if above >= y => y,
                    (Some(above), Some(below)) if y - above <= below - y => above,
                    (_, Some(below)) => below,
                    (above, None) => above.expect("every case has a box"),
                };
                for x in (0..330).step_by(7).map(|x| x as f32 + 0.25) {
                    let expected = nearest(x, y, probe).map(|item| {
                        if (x - item.start_x).abs() <= (x - item.end_x).abs() {
                            item.selection_range.start
                        } else {
                            item.selection_range.end
                        }
                    });
                    assert_eq!(index.try_hit_test(x, y), expected, "case {case} at {x},{y}");
                    let under = nearest(x, y, y)
                        .filter(|item| item.rect.contains(x, y))
                        .map(|item| ("tip", item.rect));
                    assert_eq!(index.tooltip_at(x, y), under, "case {case} at {x},{y}");
                }
            }
            for top in (0..400).step_by(3).map(|top| top as f32 + 0.5) {
                for height in [1.0, 30.0, 120.0] {
                    let bottom = top + height;
                    let selection = PreviewSelection {
                        anchor: below(4) as usize,
                        active: index.text().len(),
                    };
                    let visible = ordered
                        .iter()
                        .filter(|item| item.rect.y <= bottom && item.rect.bottom() >= top)
                        .filter(|item| {
                            ranges_intersect(&item.selection_range, &selection.normalized())
                        })
                        .map(|item| item.rect)
                        .collect();
                    assert_eq!(
                        index.selection_rects_in_y_range(selection, top, bottom),
                        merge_adjacent_rects(visible),
                        "case {case} band {top}..{bottom}"
                    );
                }
            }
        }
    }

    #[test]
    fn hit_testing_uses_only_the_binary_selected_visual_row() {
        let boxes = (0..10_000)
            .map(|row| PreviewTextBox {
                selection_range: 0..1,
                source_range: None,
                rect: PreviewRect {
                    x: 0.0,
                    y: row as f32 * 20.0,
                    width: 100.0,
                    height: 18.0,
                },
                action: None,
                tooltip: None,
                atomic: false,
                start_x: 0.0,
                end_x: 100.0,
                hit_row: None,
            })
            .collect();
        let index = PreviewTextIndex::new(Generation::initial(), "x".into(), boxes, Vec::new());
        assert_eq!(index.boxes_at_y(1234.0 * 20.0 + 4.0).len(), 1);
        assert_eq!(index.hit_test(60.0, 1234.0 * 20.0 + 4.0), 1);
    }

    #[test]
    fn viewport_selection_geometry_only_visits_visible_rows() {
        let boxes = (0..10_000)
            .map(|row| PreviewTextBox {
                selection_range: 0..1,
                source_range: None,
                rect: PreviewRect {
                    x: 0.0,
                    y: row as f32 * 20.0,
                    width: 100.0,
                    height: 18.0,
                },
                action: None,
                tooltip: None,
                atomic: false,
                start_x: 0.0,
                end_x: 100.0,
                hit_row: None,
            })
            .collect();
        let index = PreviewTextIndex::new(Generation::initial(), "x".into(), boxes, Vec::new());
        let rects = index.selection_rects_in_y_range(
            PreviewSelection {
                anchor: 0,
                active: 1,
            },
            1_234.0 * 20.0,
            1_234.0 * 20.0 + 18.0,
        );
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].y, 1_234.0 * 20.0);
    }

    #[test]
    fn atomic_formula_hit_selection_and_tooltip_use_the_whole_object() {
        let index = PreviewTextIndex::new(
            Generation::initial(),
            "$x^2$".into(),
            vec![PreviewTextBox {
                selection_range: 0..5,
                source_range: None,
                rect: PreviewRect {
                    x: 10.0,
                    y: 10.0,
                    width: 80.0,
                    height: 24.0,
                },
                action: None,
                tooltip: Some(Arc::from("formula parse failed")),
                atomic: true,
                start_x: 10.0,
                end_x: 90.0,
                hit_row: None,
            }],
            Vec::new(),
        );
        assert_eq!(index.hit_test(20.0, 20.0), 0);
        assert_eq!(index.hit_test(80.0, 20.0), 5);
        assert_eq!(
            index.selection_rects(PreviewSelection {
                anchor: 1,
                active: 2,
            }),
            vec![index.boxes()[0].rect]
        );
        assert_eq!(
            index.tooltip_at(20.0, 20.0),
            Some(("formula parse failed", index.boxes()[0].rect))
        );
    }
}
