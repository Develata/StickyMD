//! Text that shares a paragraph with formulas or images wraps like any other paragraph.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#inline-line-breaking

use super::*;
use crate::preview::layout::LayoutContent;
use crate::preview::text_layout::project_visible_text_boxes;
use std::sync::Arc;

/// Text runs of 15 to 30 characters between formulas, as AI answers write them: each run is wider
/// than a 250 px pane but shorter than 48 characters.
const CJK: &str = "甲乙丙丁戊己庚辛壬癸子丑寅卯 $K_k$；天地玄黄宇宙洪荒日月盈昃辰宿列张 $K_k$。寒来暑往秋收冬藏闰余成岁律吕调阳，云腾致雨露结为霜。$F$ 也不能依赖 $R(k,k)$ 本身、金生丽水玉出昆冈剑号巨阙。";
const LATIN: &str = "Before $x$ the quick brown fox jumps over it $y$ end, and the $n$th time.";
const WIDTH: u32 = 250;
const CLOSING: &str = "。，、；：）！？」』”.,;:)!?";

fn snapshot(text: &str) -> DocumentSnapshot {
    DocumentSnapshot {
        text: Arc::from(text),
        generation: Generation::initial(),
        line_ending: stickymd_core::LineEnding::Lf,
    }
}

fn frame(text: &str, width: u32) -> (PreviewPipeline, PreviewFrame) {
    let mut pipeline = PreviewPipeline::new();
    let frame = pipeline
        .build(
            &snapshot(text),
            width,
            2000,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    (pipeline, frame)
}

/// One laid-out box: its document rect, its display text and whether it is an atom.
#[derive(Debug, Clone)]
struct Item {
    rect: crate::preview::PreviewRect,
    range: std::ops::Range<usize>,
    text: String,
    atomic: bool,
}

/// The boxes of block `index`, grouped into visual rows (top to bottom, each left to right).
fn rows(pipeline: &PreviewPipeline, index: usize) -> Vec<Vec<Item>> {
    let layout = pipeline.layout.as_ref().unwrap();
    let text = layout.projection.text();
    let block = &layout.blocks[index];
    let mut boxes = block.boxes.clone();
    for chunk in &block.chunks {
        if let LayoutContent::Text(text_layout) = &chunk.content {
            boxes.extend(project_visible_text_boxes(
                text_layout,
                chunk.x,
                chunk.y,
                f32::NEG_INFINITY,
                f32::INFINITY,
            ));
        }
    }
    let mut items: Vec<Item> = boxes
        .into_iter()
        .map(|item| Item {
            text: text[item.selection_range.clone()].to_owned(),
            range: item.selection_range,
            rect: item.rect,
            atomic: item.atomic,
        })
        .collect();
    let center = |item: &Item| item.rect.y + item.rect.height * 0.5;
    items.sort_by(|left, right| center(left).total_cmp(&center(right)));
    let mut rows: Vec<Vec<Item>> = Vec::new();
    for item in items {
        match rows.last_mut() {
            Some(row) if (center(&row[0]) - center(&item)).abs() < 12.0 => row.push(item),
            _ => rows.push(vec![item]),
        }
    }
    for row in &mut rows {
        row.sort_by(|left, right| left.rect.x.total_cmp(&right.rect.x));
    }
    rows
}

fn row_text(row: &[Item]) -> String {
    row.iter().map(|item| item.text.as_str()).collect()
}

fn text_chunks(pipeline: &PreviewPipeline, index: usize) -> usize {
    pipeline.layout.as_ref().unwrap().blocks[index]
        .chunks
        .iter()
        .filter(|chunk| matches!(chunk.content, LayoutContent::Text(_)))
        .count()
}

/// The page padding on each side at scale 1 (`layout::PADDING_DIP`).
const PADDING: f32 = 24.0;

/// The symptoms of a mixed block that does not wrap: text past the content edge, a line opening
/// with a space or closing punctuation, a formula parted from the punctuation after it, a buffer
/// per character instead of per row, and text that is laid out nowhere.
fn assert_wraps(name: &str, pipeline: &PreviewPipeline, index: usize, width: u32) {
    let rows = rows(pipeline, index);
    let lines: Vec<String> = rows.iter().map(|row| row_text(row)).collect();
    let content_right = width as f32 - PADDING;
    for row in &rows {
        for item in row.iter().filter(|item| !item.text.trim().is_empty()) {
            assert!(
                item.rect.right() <= content_right + 0.5,
                "{name}: {:?} ends at {} past {content_right}: {lines:#?}",
                item.text,
                item.rect.right()
            );
        }
    }
    // Every character of the block's text that is not a break's whitespace has a box.
    let text = pipeline.layout.as_ref().unwrap().projection.text();
    let items: Vec<&Item> = rows.iter().flatten().collect();
    let first = items.iter().map(|item| item.range.start).min().unwrap();
    let last = items.iter().map(|item| item.range.end).max().unwrap();
    for (offset, character) in text[first..last].char_indices() {
        let offset = first + offset;
        assert!(
            character.is_whitespace() || items.iter().any(|item| item.range.contains(&offset)),
            "{name}: {character:?} at {offset} is laid out nowhere: {lines:#?}"
        );
    }
    for line in &lines[1..] {
        let first = line.chars().next().unwrap();
        assert!(
            !first.is_whitespace() && !CLOSING.contains(first),
            "{name}: a line opens with {first:?}: {lines:#?}"
        );
    }
    let row_of = |offset: usize| {
        rows.iter()
            .position(|row| row.iter().any(|item| item.range.contains(&offset)))
    };
    let atoms: Vec<&Item> = rows.iter().flatten().filter(|item| item.atomic).collect();
    for atom in &atoms {
        if text[atom.range.end..]
            .chars()
            .next()
            .is_some_and(|next| CLOSING.contains(next))
        {
            assert_eq!(
                row_of(atom.range.start),
                row_of(atom.range.end),
                "{name}: {:?} and the punctuation after it part: {lines:#?}",
                atom.text
            );
        }
    }
    let mut ranges: Vec<_> = rows
        .iter()
        .flatten()
        .map(|item| item.range.clone())
        .collect();
    ranges.sort_by_key(|range| range.start);
    assert!(
        ranges.windows(2).all(|pair| pair[0].end <= pair[1].start),
        "{name}: overlapping selection ranges"
    );
    assert!(
        text_chunks(pipeline, index) <= rows.len() + atoms.len(),
        "{name}: {} text buffers for {} rows and {} atoms",
        text_chunks(pipeline, index),
        rows.len(),
        atoms.len()
    );
}

#[test]
fn a_paragraph_with_formulas_wraps_inside_the_pane() {
    for (source, width) in [(CJK, WIDTH), (LATIN, 150)] {
        let (pipeline, _) = frame(source, width);
        assert_wraps(source, &pipeline, 0, width);
        // Copy text is the paragraph's, as before.
        assert_eq!(pipeline.layout.as_ref().unwrap().projection.text(), source);
    }
}

#[test]
fn list_items_quotes_and_headings_with_formulas_wrap_too() {
    for (name, source) in [
        ("list", format!("- {CJK}")),
        ("quote", format!("> {CJK}")),
        ("heading", format!("## {CJK}")),
    ] {
        let (pipeline, _) = frame(&source, WIDTH);
        assert_wraps(name, &pipeline, 0, WIDTH);
    }
}

#[test]
fn a_note_past_64_kib_wraps_its_mixed_paragraphs_the_same_way() {
    let mut source = "filler paragraph text for a large note\n\n".repeat(1_800);
    assert!(source.len() > 64 * 1024);
    source.push_str(CJK);
    let (pipeline, _) = frame(&source, WIDTH);
    let last = pipeline.layout.as_ref().unwrap().blocks.len() - 1;
    assert_wraps("large", &pipeline, last, WIDTH);
}

#[test]
fn a_table_cell_with_a_formula_stays_inside_its_column() {
    let source = "| a $x$ 天地玄黄宇宙洪荒日月盈昃辰宿列张寒来暑往秋收冬藏闰余成岁律吕调阳 | b |\n| - | - |\n| c | d |";
    let (pipeline, _) = frame(source, 300);
    let rows = rows(&pipeline, 0);
    let items: Vec<&Item> = rows.iter().flatten().collect();
    let b = items.iter().find(|item| item.text == "b").unwrap();
    // `b` starts at its cell's padding; the first cell's content ends a padding before its edge.
    let content_edge = b.rect.x - 2.0 * 8.0;
    for item in items.iter().filter(|item| item.range.end <= b.range.start) {
        if !item.text.trim().is_empty() {
            assert!(
                item.rect.right() <= content_edge + 0.5,
                "{:?} reaches past its cell's content edge",
                item.text
            );
        }
    }
}

#[test]
fn a_drag_across_a_wrapped_line_copies_the_text_between() {
    let (pipeline, frame) = frame(CJK, WIDTH);
    let rows = rows(&pipeline, 0);
    assert!(rows.len() > 3);
    let middle = |item: &Item| (item.rect.x + 1.0, item.rect.y + item.rect.height * 0.5);
    let from = rows[1].iter().find(|item| !item.atomic).unwrap();
    let to = rows[2].iter().rev().find(|item| !item.atomic).unwrap();
    let selection = PreviewSelection {
        anchor: frame.hit_test(middle(from).0, middle(from).1),
        active: frame.hit_test(middle(to).0, middle(to).1),
    };
    assert_eq!(
        frame.copy_text(selection).unwrap(),
        CJK[from.range.start..to.range.start],
    );
}

/// Where each row of `layout` starts in the display text: rows are told apart by their tops.
fn row_starts(layout: &crate::preview::text_layout::TextLayout) -> Vec<usize> {
    let mut starts: Vec<(i32, usize)> = Vec::new();
    for item in project_visible_text_boxes(layout, 0.0, 0.0, f32::NEG_INFINITY, f32::INFINITY) {
        let top = item.rect.y.round() as i32;
        match starts.iter_mut().find(|(row, _)| *row == top) {
            Some((_, start)) => *start = (*start).min(item.selection_range.start),
            None => starts.push((top, item.selection_range.start)),
        }
    }
    starts.sort();
    starts.into_iter().map(|(_, start)| start).collect()
}

/// Text alone through the path that lays out objects breaks into exactly the rows a plain
/// paragraph gets: both are cosmic-text's own wrapping of the same shaped text.
#[test]
fn text_alone_wraps_into_the_rows_of_a_plain_paragraph() {
    use crate::preview::copy::SelectionText;
    use crate::preview::text_layout::{
        InlineItem, TextLayoutCache, layout_inline, make_text_chunk,
    };
    use cosmic_text::{Align, Metrics, Wrap};

    let mut font_system = crate::system_fonts::new_font_system();
    let fonts = crate::source::FontSelection::resolve(&mut font_system);
    let metrics = Metrics::new(17.0, 26.35);
    for source in [
        "上界要证明任何染色都躲不过单色；下界要证明存在染色能同时避开红、蓝。两边必须匹配到相对误差趋于零。",
        "The quick brown fox jumps over the lazy dog, again and again, until it is tired of jumping.",
        "混排 text 与 **粗体 bold** 和 [链接 link](https://example.com)，以及 `code` 结尾。",
    ] {
        let owned = crate::preview::PreviewParser
            .parse(&snapshot(source))
            .unwrap();
        let spans = crate::preview::RenderTreeBuilder.build(&owned).blocks[0]
            .spans
            .clone();
        for width in [120.0, 250.0, 333.0] {
            let plain = make_text_chunk(
                &mut font_system,
                &fonts,
                &spans,
                0.0,
                0.0,
                width,
                metrics,
                Align::Left,
                Wrap::WordOrGlyph,
                &mut SelectionText::default(),
                &mut TextLayoutCache::default(),
            );
            let LayoutContent::Text(plain) = &plain.chunks[0].content else {
                unreachable!("a text chunk");
            };
            let mut selection = SelectionText::default();
            let items: Vec<InlineItem<'_>> = spans
                .iter()
                .map(|span| InlineItem::Text {
                    span,
                    selection: selection.push_span(span),
                })
                .collect();
            let inline = layout_inline(
                &mut font_system,
                &fonts,
                &items,
                width,
                metrics,
                Align::Left,
            );
            assert_eq!(
                row_starts(&inline.text),
                row_starts(plain),
                "{source:?} at {width}"
            );
        }
    }
}

/// A right-to-left paragraph reads its formula in place: the run before it is drawn to its right.
#[test]
fn a_right_to_left_paragraph_keeps_its_formula_between_its_words() {
    let source = "אבג $x$ דהו";
    let (pipeline, _) = frame(source, WIDTH);
    let items: Vec<Item> = rows(&pipeline, 0).into_iter().flatten().collect();
    let x_of = |text: &str| items.iter().find(|item| item.text == text).unwrap().rect.x;
    assert!(x_of("א") > x_of("$x$"), "{items:#?}");
    assert!(x_of("$x$") > x_of("ד"), "{items:#?}");
}

/// A line ending inside inline HTML still ends the line when a formula shares the paragraph.
#[test]
fn a_line_ending_in_inline_html_ends_the_line_beside_a_formula() {
    let source = "a <span\ntitle=\"t\"> $x$ b";
    let (pipeline, _) = frame(source, 600);
    let rows = rows(&pipeline, 0);
    let lines: Vec<String> = rows.iter().map(|row| row_text(row)).collect();
    assert!(
        lines.iter().any(|line| line.starts_with("title")),
        "{lines:#?}"
    );
    assert_eq!(pipeline.layout.as_ref().unwrap().projection.text(), source);
}

/// The first row of `source` at 900 px: its formula boxes and text boxes, from the frame's index.
fn first_line(frame: &PreviewFrame) -> Vec<crate::preview::PreviewTextBox> {
    let boxes = frame.index().boxes();
    let top = boxes
        .iter()
        .map(|item| item.rect.y)
        .fold(f32::INFINITY, f32::min);
    boxes
        .iter()
        .filter(|item| item.rect.y < top + 1.0)
        .cloned()
        .collect()
}

/// A tall formula and a short one share a line: every box of the line spans the same row, so the
/// hit index keeps one row, and a click low inside the tall formula lands on it.
#[test]
fn a_click_inside_a_tall_formula_lands_on_it_beside_a_short_one() {
    let source = "上界 $\\frac{x_1^2+1}{\\sqrt y}$ 与下界 must match, $K_k$。";
    let (pipeline, frame) = frame(source, 900);
    let line = first_line(&frame);
    let (top, bottom) = (line[0].rect.y, line[0].rect.bottom());
    assert!(
        line.iter()
            .all(|item| item.rect.y == top && item.rect.bottom() == bottom),
        "{line:#?}"
    );
    let fraction = line.iter().find(|item| item.atomic).unwrap();
    let math = pipeline.layout.as_ref().unwrap().blocks[0]
        .chunks
        .iter()
        .find_map(|chunk| match &chunk.content {
            LayoutContent::Math(math) if math.source.contains("frac") => Some((
                chunk.x,
                chunk.y,
                math.metrics.width as f32,
                math.metrics.height as f32,
            )),
            _ => None,
        })
        .unwrap();
    let hit = frame.hit_test(math.0 + math.2 * 0.5, math.1 + math.3 - 2.0);
    assert!(
        hit == fraction.selection_range.start || hit == fraction.selection_range.end,
        "{hit} is not an end of {:?}",
        fraction.selection_range
    );
}

/// In a right-to-left paragraph a formula's right edge is its logical start.
#[test]
fn a_formula_in_a_right_to_left_line_starts_at_its_right_edge() {
    let (_, frame) = frame("אבג $x$ דהו", 900);
    let formula = frame
        .index()
        .boxes()
        .iter()
        .find(|item| item.atomic)
        .unwrap()
        .clone();
    let y = formula.rect.y + formula.rect.height * 0.5;
    assert_eq!(
        frame.hit_test(formula.rect.right() - 1.0, y),
        formula.selection_range.start
    );
    assert_eq!(
        frame.hit_test(formula.rect.x + 1.0, y),
        formula.selection_range.end
    );
}

/// Opposite-direction paragraphs in one run (split by U+2029) are laid out, not refused.
#[test]
fn paragraphs_of_opposite_direction_in_one_run_each_get_their_rows() {
    let (pipeline, _) = frame("a $x$&#x2029;אב", 600);
    let lines: Vec<String> = rows(&pipeline, 0).iter().map(|row| row_text(row)).collect();
    assert!(lines.len() >= 2, "{lines:#?}");
    // Rows read left to right, so the Hebrew row shows its letters reversed.
    let last = lines.last().unwrap();
    assert!(last.contains('א') && last.contains('ב'), "{lines:#?}");
}

/// A combining mark right after a formula stays text: drawn and hit after the formula, which keeps
/// its place.
#[test]
fn a_combining_mark_after_a_formula_stays_text_beside_it() {
    let formula_x = |source: &str| {
        let (pipeline, _) = frame(source, 600);
        pipeline.layout.as_ref().unwrap().blocks[0]
            .chunks
            .iter()
            .find_map(|chunk| matches!(chunk.content, LayoutContent::Math(_)).then_some(chunk.x))
            .unwrap()
    };
    assert_eq!(formula_x("a $x$&#x301;b"), formula_x("a $x$b"));
    let (pipeline, _) = frame("a $x$&#x301;b", 600);
    let items: Vec<Item> = rows(&pipeline, 0).into_iter().flatten().collect();
    let mark = items
        .iter()
        .find(|item| item.text.contains('\u{301}'))
        .expect("the mark has a box");
    let formula = items.iter().find(|item| item.atomic).unwrap();
    assert!(!mark.atomic);
    assert!(mark.rect.x >= formula.rect.right() - 0.5, "{items:#?}");
}

/// A tab after a formula reaches a tab stop counted with the formula's own width.
#[test]
fn a_tab_after_a_formula_reaches_a_tab_stop() {
    for source in ["a $x$\tb", "a $x+y+z+w$\tb"] {
        let (pipeline, _) = frame(source, 900);
        let items: Vec<Item> = rows(&pipeline, 0).into_iter().flatten().collect();
        let space = items
            .iter()
            .find(|item| item.text == " ")
            .unwrap()
            .rect
            .width;
        let b = items.iter().find(|item| item.text == "b").unwrap();
        let stops = (b.rect.x - PADDING) / (8.0 * space);
        assert!(
            (stops - stops.round()).abs() < 0.01,
            "{source:?}: b at {} is {stops} tab widths in",
            b.rect.x
        );
    }
}

/// A formula and its closing punctuation wider together than the line: like a plain paragraph's
/// overlong word, cosmic-text breaks them by glyph rather than overflow.
#[test]
fn a_formula_and_punctuation_wider_than_the_line_break_by_glyph() {
    let source = "一 $x$。";
    let (pipeline, _) = frame(source, 70);
    let rows = rows(&pipeline, 0);
    for item in rows
        .iter()
        .flatten()
        .filter(|item| !item.text.trim().is_empty())
    {
        assert!(item.rect.right() <= 70.0 - PADDING + 0.5, "{rows:#?}");
    }
}
