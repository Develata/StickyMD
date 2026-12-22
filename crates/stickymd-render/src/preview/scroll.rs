//! Preview-side semantic scroll index for Split synchronization.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#split-scroll-sync

use std::sync::Arc;

use crate::scroll::ScrollAnchor;

use super::SourceRange;
use super::copy::CopyMap;
use super::layout::{LaidOutDocument, LayoutContent};

/// Vertical placement to resolve against the layout before painting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PreviewScrollTarget {
    Top(ScrollAnchor),
    Reveal { source_byte: usize },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PreviewScrollAnchor {
    pub block: usize,
    pub source_range: SourceRange,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone, Default)]
pub(super) struct PreviewScrollIndex {
    anchors: Arc<[PreviewScrollAnchor]>,
}

impl PreviewScrollIndex {
    pub fn new(mut anchors: Vec<PreviewScrollAnchor>) -> Self {
        anchors.sort_by(|left, right| {
            left.source_range
                .start
                .cmp(&right.source_range.start)
                .then_with(|| left.top.total_cmp(&right.top))
        });
        Self {
            anchors: anchors.into(),
        }
    }

    pub fn anchor_at_y(&self, y: f32) -> Option<ScrollAnchor> {
        let index = self.anchors.partition_point(|anchor| anchor.bottom <= y);
        let anchor = self.anchors.get(index).or_else(|| self.anchors.last())?;
        if y <= 0.0 {
            return Some(ScrollAnchor::point(0));
        }
        let height = (anchor.bottom - anchor.top).max(1.0);
        Some(ScrollAnchor::new(
            anchor.source_range.start,
            anchor.source_range.end,
            ((y - anchor.top) / height).clamp(0.0, 1.0),
        ))
    }

    pub fn y_for_anchor(&self, anchor: ScrollAnchor) -> Option<f32> {
        let item = self.for_byte(anchor.source_byte)?;
        if anchor == ScrollAnchor::point(0) {
            return Some(0.0);
        }
        let fraction = if anchor.source_end > anchor.source_byte {
            anchor.block_fraction
        } else {
            let source_span = item
                .source_range
                .end
                .saturating_sub(item.source_range.start);
            if source_span == 0 {
                0.0
            } else {
                anchor
                    .source_byte
                    .saturating_sub(item.source_range.start)
                    .min(source_span) as f32
                    / source_span as f32
            }
        };
        Some(item.top + (item.bottom - item.top).max(0.0) * fraction)
    }

    fn for_byte(&self, byte: usize) -> Option<&PreviewScrollAnchor> {
        let index = self
            .anchors
            .partition_point(|item| item.source_range.end <= byte);
        self.anchors.get(index).or_else(|| self.anchors.last())
    }

    pub fn reveal_band(
        &self,
        layout: &LaidOutDocument,
        copy: &CopyMap,
        display: &str,
        byte: usize,
    ) -> Option<(f32, f32)> {
        // A caret at a block's end still belongs to that block.
        let index = self
            .anchors
            .partition_point(|anchor| anchor.source_range.end < byte);
        let mut index = index.min(self.anchors.len().checked_sub(1)?);
        if index > 0 && self.anchors[index].source_range.start > byte {
            index -= 1;
        }
        self.anchors[..=index]
            .iter()
            .rev()
            .find_map(|anchor| block_band(layout, anchor.block, copy, display, byte))
            .or_else(|| {
                let anchor = self.anchors[index];
                Some((anchor.top, anchor.bottom))
            })
    }
}

fn block_band(
    layout: &LaidOutDocument,
    block_index: usize,
    copy: &CopyMap,
    display: &str,
    byte: usize,
) -> Option<(f32, f32)> {
    let block = layout.blocks.get(block_index)?;
    let literal_line = copy.literal_line(display, block_index, byte);
    let text = block.chunks.iter().filter_map(|chunk| {
        let LayoutContent::Text(text) = &chunk.content else {
            return None;
        };
        let (at, (top, bottom)) = if let Some(line) = literal_line {
            (byte, text.logical_row(line)?)
        } else {
            text.source_row(copy.source(), display, byte)?
        };
        Some((at, (chunk.y + top, chunk.y + bottom)))
    });
    let objects = block.boxes.iter().filter_map(|item| {
        let range = item.source_range?;
        (range.start <= byte).then(|| {
            (
                byte.min(range.end),
                item.hit_row.unwrap_or((item.rect.y, item.rect.bottom())),
            )
        })
    });
    objects
        .chain(text)
        .max_by_key(|(at, _)| *at)
        .map(|(_, band)| band)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semantic_scroll_mapping_uses_source_ranges_instead_of_height_ratio() {
        let index = PreviewScrollIndex::new(vec![
            PreviewScrollAnchor {
                block: 0,
                source_range: SourceRange::new(0, 10).unwrap(),
                top: 20.0,
                bottom: 120.0,
            },
            PreviewScrollAnchor {
                block: 1,
                source_range: SourceRange::new(100, 120).unwrap(),
                top: 200.0,
                bottom: 240.0,
            },
        ]);
        let anchor = index.anchor_at_y(220.0).unwrap();
        assert_eq!(anchor.source_byte, 100);
        assert_eq!(anchor.source_end, 120);
        assert_eq!(anchor.block_fraction, 0.5);
        assert_eq!(index.y_for_anchor(anchor), Some(220.0));
        assert_eq!(index.y_for_anchor(ScrollAnchor::point(105)), Some(210.0));
    }
}
