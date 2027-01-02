//! Text that shares a paragraph with formulas or images wraps like any other paragraph.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#inline-line-breaking

use super::*;
use crate::preview::layout::LayoutContent;
use crate::preview::text_layout::project_visible_text_boxes;
use crate::preview::{LinkKind, PreviewRect, PreviewTextBox, SpanAction};
use std::sync::Arc;

/// Text runs of 15 to 30 characters between formulas, as AI answers write them: each run is wider
/// than a 250 px pane but shorter than 48 characters.
const CJK: &str = "甲乙丙丁戊己庚辛壬癸子丑寅卯 $K_k$；天地玄黄宇宙洪荒日月盈昃辰宿列张 $K_k$。寒来暑往秋收冬藏闰余成岁律吕调阳，云腾致雨露结为霜。$F$ 也不能依赖 $R(k,k)$ 本身、金生丽水玉出昆冈剑号巨阙。";
const LATIN: &str = "Before $x$ the quick brown fox jumps over it $y$ end, and the $n$th time.";
const TALL: &str = "$\\frac{x_1^2+1}{\\sqrt y}$";
const WIDTH: u32 = 250;
const CLOSING: &str = "。，、；：）！？」』”.,;:)!?";
/// The page padding on each side at scale 1 (`layout::PADDING_DIP`).
const PADDING: f32 = 24.0;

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

/// One laid-out box: what it draws in, the band the hit index files it under, its display text.
#[derive(Debug, Clone)]
struct Item {
    rect: PreviewRect,
    band: (f32, f32),
    range: std::ops::Range<usize>,
    text: String,
    atomic: bool,
}

/// Every box of block `index`: the block's own (objects) and its text chunks' projections.
fn boxes(pipeline: &PreviewPipeline, index: usize) -> Vec<PreviewTextBox> {
    let block = &pipeline.layout.as_ref().unwrap().blocks[index];
    let mut boxes = block.boxes.clone();
    for chunk in &block.chunks {
        if let LayoutContent::Text(text) = &chunk.content {
            boxes.extend(project_visible_text_boxes(
                text,
                chunk.x,
                chunk.y,
                f32::NEG_INFINITY,
                f32::INFINITY,
            ));
        }
    }
    boxes
}

/// The boxes of block `index` in rows as the hit index files them (by band), each left to right.
fn rows(pipeline: &PreviewPipeline, index: usize) -> Vec<Vec<Item>> {
    let text = pipeline.layout.as_ref().unwrap().projection.text();
    let mut items: Vec<Item> = boxes(pipeline, index)
        .into_iter()
        .map(|item| Item {
            band: item.hit_row.unwrap_or((item.rect.y, item.rect.bottom())),
            text: text[item.selection_range.clone()].to_owned(),
            range: item.selection_range,
            rect: item.rect,
            atomic: item.atomic,
        })
        .collect();
    items.sort_by(|left, right| left.band.0.total_cmp(&right.band.0));
    let mut rows: Vec<Vec<Item>> = Vec::new();
    for item in items {
        match rows.last_mut() {
            Some(row) if (row[0].band.0 - item.band.0).abs() <= 0.5 => row.push(item),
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

/// The symptoms of a mixed block that does not wrap, for block `index` whose display text holds
/// `expected`: text past the content edge, a character laid out nowhere, a line opening with a
/// space or closing punctuation, a formula parted from the punctuation after it, an object drawn
/// outside its row, and a buffer per character instead of per row.
fn assert_wraps(name: &str, pipeline: &PreviewPipeline, index: usize, width: u32, expected: &str) {
    let rows = rows(pipeline, index);
    let lines: Vec<String> = rows.iter().map(|row| row_text(row)).collect();
    let items: Vec<&Item> = rows.iter().flatten().collect();
    let content_right = width as f32 - PADDING;
    for item in items.iter().filter(|item| !item.text.trim().is_empty()) {
        assert!(
            item.rect.right() <= content_right + 0.5,
            "{name}: {:?} ends at {} past {content_right}: {lines:#?}",
            item.text,
            item.rect.right()
        );
    }
    let text = pipeline.layout.as_ref().unwrap().projection.text();
    let first = text.rfind(expected).expect("the block's text");
    for (offset, character) in expected.char_indices() {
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
    let atoms: Vec<&&Item> = items.iter().filter(|item| item.atomic).collect();
    for atom in &atoms {
        assert!(
            atom.rect.y >= atom.band.0 - 0.5 && atom.rect.bottom() <= atom.band.1 + 0.5,
            "{name}: {:?} is drawn outside its row: {atom:?}",
            atom.text
        );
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
    let mut ranges: Vec<_> = items.iter().map(|item| item.range.clone()).collect();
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

/// The `(x, y, width, height)` of the formula chunk whose TeX contains `tex`.
fn formula(pipeline: &PreviewPipeline, tex: &str) -> (f32, f32, f32, f32) {
    pipeline.layout.as_ref().unwrap().blocks[0]
        .chunks
        .iter()
        .find_map(|chunk| match &chunk.content {
            LayoutContent::Math(math) if math.source.contains(tex) => Some((
                chunk.x,
                chunk.y,
                math.metrics.width as f32,
                math.metrics.height as f32,
            )),
            _ => None,
        })
        .unwrap_or_else(|| panic!("a formula {tex:?}"))
}

#[test]
fn a_paragraph_with_formulas_wraps_inside_the_pane() {
    for (source, width) in [(CJK, WIDTH), (LATIN, 150)] {
        let (pipeline, _) = frame(source, width);
        assert_wraps(source, &pipeline, 0, width, source);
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
        assert_wraps(name, &pipeline, 0, WIDTH, CJK);
    }
}

#[test]
fn a_note_past_64_kib_wraps_its_mixed_paragraphs_the_same_way() {
    let mut source = "filler paragraph text for a large note\n\n".repeat(1_800);
    assert!(source.len() > 64 * 1024);
    source.push_str(CJK);
    let (pipeline, _) = frame(&source, WIDTH);
    let last = pipeline.layout.as_ref().unwrap().blocks.len() - 1;
    assert_wraps("large", &pipeline, last, WIDTH, CJK);
}

#[test]
fn a_table_cell_with_a_formula_stays_inside_its_column() {
    let source = "| a $x$ 天地玄黄宇宙洪荒日月盈昃辰宿列张寒来暑往秋收冬藏闰余成岁律吕调阳 | b |\n| - | - |\n| c | d |";
    let (pipeline, _) = frame(source, 300);
    let items: Vec<Item> = rows(&pipeline, 0).into_iter().flatten().collect();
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

/// A drag from a wrapped line's start to the end of a formula further down copies the text
/// between, through the public hit tests.
#[test]
fn a_drag_across_a_wrapped_line_to_a_formula_copies_the_text_between() {
    let (pipeline, frame) = frame(CJK, WIDTH);
    let rows = rows(&pipeline, 0);
    assert!(rows.len() > 3);
    let from = rows[1].iter().find(|item| !item.atomic).unwrap();
    let to = rows[2..].iter().flatten().find(|item| item.atomic).unwrap();
    let selection = PreviewSelection {
        anchor: frame.hit_test(from.rect.x + 1.0, from.rect.y + from.rect.height * 0.5),
        active: frame.hit_test(to.rect.right() - 1.0, to.rect.y + to.rect.height * 0.5),
    };
    assert_eq!(selection.active, to.range.end);
    assert_eq!(
        frame.copy_text(selection).unwrap(),
        CJK[from.range.start..to.range.end],
    );
}

/// Text alone through the path that lays out objects breaks and places glyphs exactly as a plain
/// paragraph does, row for row and glyph for glyph, right-to-left text included: both are
/// cosmic-text's own shaping and wrapping of the same text.
#[test]
fn text_alone_lays_out_exactly_as_a_plain_paragraph() {
    use crate::preview::copy::SelectionText;
    use crate::preview::text_layout::{
        InlineItem, TextLayoutCache, layout_inline, make_text_chunk,
    };
    use cosmic_text::{Align, Metrics, Wrap};

    // Each box as (range, x, row): rows by rank of their tops. Row heights follow the mixed rule
    // (plan 06 #inline-line-breaking), so tops are compared by order only.
    let key = |layout: &crate::preview::text_layout::TextLayout| {
        let boxes = project_visible_text_boxes(layout, 0.0, 0.0, f32::NEG_INFINITY, f32::INFINITY);
        let mut tops: Vec<i32> = boxes
            .iter()
            .map(|item| (item.rect.y * 100.0).round() as i32)
            .collect();
        tops.sort_unstable();
        tops.dedup();
        boxes
            .into_iter()
            .map(|item| {
                let top = (item.rect.y * 100.0).round() as i32;
                (
                    item.selection_range,
                    (item.rect.x * 100.0).round() as i32,
                    tops.binary_search(&top).unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    let mut font_system = crate::system_fonts::new_font_system();
    let fonts = crate::source::FontSelection::resolve(&mut font_system);
    let metrics = Metrics::new(17.0, 26.35);
    for source in [
        "上界要证明任何染色都躲不过单色；下界要证明存在染色能同时避开红、蓝。两边必须匹配到相对误差趋于零。",
        "The quick brown fox jumps over the lazy dog, again and again, until it is tired of jumping.",
        "混排 text 与 **粗体 bold** 和 [链接 link](https://example.com)，以及 `code` 结尾。",
        "שלום עולם, זהו משפט ארוך בעברית שצריך לשבור לכמה שורות כאשר החלון צר.",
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
            let mut cache = TextLayoutCache::default();
            let inline = layout_inline(
                &mut font_system,
                &fonts,
                &items,
                width,
                metrics,
                Align::Left,
                &mut cache,
            );
            assert_eq!(key(&inline.text), key(plain), "{source:?} at {width}");
        }
    }
}

/// A right-to-left paragraph reads its formula in place, and the formula's right edge is its
/// logical start.
#[test]
fn a_right_to_left_paragraph_keeps_its_formula_between_its_words() {
    let (pipeline, frame) = frame("אבג $x$ דהו", 900);
    let items: Vec<Item> = rows(&pipeline, 0).into_iter().flatten().collect();
    let x_of = |text: &str| items.iter().find(|item| item.text == text).unwrap().rect.x;
    assert!(x_of("א") > x_of("$x$"), "{items:#?}");
    assert!(x_of("$x$") > x_of("ד"), "{items:#?}");
    let formula = items.iter().find(|item| item.atomic).unwrap();
    let y = formula.rect.y + formula.rect.height * 0.5;
    assert_eq!(
        frame.hit_test(formula.rect.right() - 1.0, y),
        formula.range.start
    );
    assert_eq!(frame.hit_test(formula.rect.x + 1.0, y), formula.range.end);
}

/// A tab keeps separating bidi runs when a formula shares the paragraph: the Hebrew runs on both
/// sides of it stay apart, in left-to-right order, as in a plain paragraph.
#[test]
fn a_tab_still_separates_right_to_left_runs_beside_a_formula() {
    let (pipeline, _) = frame("a $x$ אב\tגד z", 900);
    let items: Vec<Item> = rows(&pipeline, 0).into_iter().flatten().collect();
    let x_of = |text: &str| items.iter().find(|item| item.text == text).unwrap().rect.x;
    assert!(x_of("א") < x_of("ג"), "{items:#?}");
}

/// A line ending inside inline HTML still ends the line when a formula shares the paragraph.
#[test]
fn a_line_ending_in_inline_html_ends_the_line_beside_a_formula() {
    let source = "a <span\ntitle=\"t\"> $x$ b";
    let (pipeline, _) = frame(source, 600);
    let lines: Vec<String> = rows(&pipeline, 0).iter().map(|row| row_text(row)).collect();
    assert!(
        lines.iter().any(|line| line.starts_with("title")),
        "{lines:#?}"
    );
    assert_eq!(pipeline.layout.as_ref().unwrap().projection.text(), source);
}

/// A tall formula and a short one share a line: the index files every box of the line under one
/// row, so a click low inside the tall formula lands on it and one inside the short one on that;
/// each object still draws in its own rectangle.
#[test]
fn clicks_inside_a_tall_and_a_short_formula_on_one_line_land_on_each() {
    let source = format!("上界 {TALL} 与下界 must match, $K_k$。");
    let (pipeline, frame) = frame(&source, 900);
    let rows = rows(&pipeline, 0);
    assert_eq!(rows.len(), 1, "{rows:#?}");
    let (fraction_x, fraction_y, fraction_width, fraction_height) = formula(&pipeline, "frac");
    let fraction = rows[0]
        .iter()
        .find(|item| item.text.contains("frac"))
        .unwrap();
    let short = rows[0].iter().find(|item| item.text == "$K_k$").unwrap();
    assert_eq!(fraction.rect.height, fraction_height);
    assert!(short.rect.height < short.band.1 - short.band.0 - 1.0);
    let hit = frame.hit_test(
        fraction_x + fraction_width * 0.5,
        fraction_y + fraction_height - 2.0,
    );
    assert!(
        hit == fraction.range.start || hit == fraction.range.end,
        "{hit} is not an end of {:?}",
        fraction.range
    );
    let hit = frame.hit_test(
        short.rect.x + short.rect.width * 0.25,
        short.rect.y + short.rect.height * 0.5,
    );
    assert_eq!(hit, short.range.start);
}

/// A linked formula in a row a taller formula sets takes its link in its own rectangle only.
#[test]
fn a_linked_formula_takes_its_link_in_its_own_rectangle() {
    let source = format!("[$x$](https://example.com) 与 {TALL}");
    let (pipeline, frame) = frame(&source, 900);
    let items: Vec<Item> = rows(&pipeline, 0).into_iter().flatten().collect();
    let link = items.iter().find(|item| item.text == "$x$").unwrap();
    let x = link.rect.x + link.rect.width * 0.5;
    assert!(
        frame
            .action_at(x, link.rect.y + link.rect.height * 0.5)
            .is_some()
    );
    assert!(link.rect.y - link.band.0 > 2.0, "{link:?}");
    assert!(frame.action_at(x, link.band.0 + 1.0).is_none());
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
    let (plain, _) = frame("a $x$b", 600);
    let (marked, _) = frame("a $x$&#x301;b", 600);
    assert_eq!(formula(&marked, "x").0, formula(&plain, "x").0);
    let items: Vec<Item> = rows(&marked, 0).into_iter().flatten().collect();
    let mark = items
        .iter()
        .find(|item| item.text.contains('\u{301}'))
        .expect("the mark has a box");
    let formula = items.iter().find(|item| item.atomic).unwrap();
    assert!(!mark.atomic);
    assert!(mark.rect.x >= formula.rect.right() - 0.5, "{items:#?}");
}

/// A pictograph and a zero-width joiner right before a formula stay text, and the formula keeps
/// its own place after them.
#[test]
fn a_joiner_before_a_formula_leaves_the_formula_its_place() {
    let source = "a ©&#x200D;$x$b";
    let (pipeline, _) = frame(source, 600);
    let items: Vec<Item> = rows(&pipeline, 0).into_iter().flatten().collect();
    let copyright = items
        .iter()
        .find(|item| item.text.starts_with('©'))
        .unwrap();
    let formula_box = items.iter().find(|item| item.atomic).unwrap();
    assert!(!copyright.atomic);
    assert_eq!(formula_box.text, "$x$");
    assert!(
        formula(&pipeline, "x").0 >= copyright.rect.right() - 0.5,
        "{items:#?}"
    );
    assert_eq!(
        pipeline.layout.as_ref().unwrap().projection.text(),
        "a ©\u{200d}$x$b"
    );
}

/// A tab after a formula advances to the next tab stop counted with the formula's own width.
#[test]
fn a_tab_after_a_formula_reaches_the_next_tab_stop() {
    for source in ["a $x$\tb", "a $x+y+z+w$\tb"] {
        let (pipeline, _) = frame(source, 900);
        let items: Vec<Item> = rows(&pipeline, 0).into_iter().flatten().collect();
        let tab = 8.0
            * items
                .iter()
                .find(|item| item.text == " ")
                .unwrap()
                .rect
                .width;
        let formula = items.iter().find(|item| item.atomic).unwrap();
        let b = items.iter().find(|item| item.text == "b").unwrap();
        let expected = PADDING + ((formula.rect.right() - PADDING) / tab).floor() * tab + tab;
        assert!(
            (b.rect.x - expected).abs() < 0.05,
            "{source:?}: b at {}, the next stop at {expected}",
            b.rect.x
        );
    }
}

/// A formula and its closing punctuation wider together than the line: like a plain paragraph's
/// overlong word, cosmic-text breaks them by glyph rather than overflow. The space that ends the
/// first line may hang past the edge, as in plain text: at the narrower width it does with any
/// font, at the wider one only with a font whose space is wide.
#[test]
fn a_formula_and_punctuation_wider_than_the_line_break_by_glyph() {
    for width in [66, 70] {
        let (pipeline, _) = frame("一 $x$。", width);
        let rows = rows(&pipeline, 0);
        let row_of = |text: &str| {
            rows.iter()
                .position(|row| row.iter().any(|item| item.text == text))
                .unwrap_or_else(|| panic!("{text:?} is laid out at {width}: {rows:#?}"))
        };
        assert_ne!(row_of("$x$"), row_of("。"), "{width}: {rows:#?}");
        let items = rows.iter().flatten();
        for item in items.filter(|item| !item.text.trim().is_empty()) {
            assert!(
                item.rect.right() <= width as f32 - PADDING + 0.5,
                "{width}: {rows:#?}"
            );
        }
    }
}

/// A formula wider than the line in a right-to-left paragraph starts at the content's left edge,
/// as an overwide formula does in any paragraph.
#[test]
fn an_overwide_formula_in_a_right_to_left_line_starts_at_the_left_edge() {
    let source = "אבג $\\frac{aaaaaaaaaaaaaaaaaaaa}{bbbbbbbbbbbbbbbbbbbbbbb}$ דהו";
    let (pipeline, _) = frame(source, 150);
    let (x, _, width, _) = formula(&pipeline, "frac");
    assert!(
        width > 150.0 - 2.0 * PADDING,
        "the formula is wider than the line"
    );
    assert!((x - PADDING).abs() < 0.5, "the formula starts at {x}");
}

/// A formula that fails to lay out shows its TeX as an object: in a right-to-left row its right
/// edge is its start, and a viewport that meets only the lower part of its taller row still sees
/// it.
#[test]
fn a_failed_formula_in_a_tall_right_to_left_row_behaves_as_an_object() {
    let source = format!("אבג $\\frac{{$ דהו {TALL}");
    let (pipeline, frame) = frame(&source, 900);
    let failed = frame
        .index()
        .boxes()
        .iter()
        .find(|item| item.atomic && item.tooltip.is_some())
        .expect("the failed formula's box")
        .clone();
    let y = failed.rect.y + failed.rect.height * 0.5;
    assert_eq!(
        frame.hit_test(failed.rect.right() - 1.0, y),
        failed.selection_range.start
    );
    assert_eq!(
        frame.hit_test(failed.rect.x + 1.0, y),
        failed.selection_range.end
    );
    let (_, band_bottom) = failed.hit_row.expect("routed under its row");
    assert!(failed.rect.bottom() < band_bottom - 1.0, "{failed:?}");
    let block = &pipeline.layout.as_ref().unwrap().blocks[0];
    let seen = block.chunks.iter().any(|chunk| {
        let LayoutContent::Text(text) = &chunk.content else {
            return false;
        };
        crate::preview::text_layout::project_text_boxes_in_rect(
            text,
            chunk.x,
            chunk.y,
            PreviewRect {
                x: -1.0e6,
                y: failed.rect.bottom() + 0.5,
                width: 2.0e6,
                height: band_bottom - failed.rect.bottom() - 0.5,
            },
        )
        .iter()
        .any(|item| item.selection_range == failed.selection_range)
    });
    assert!(seen, "the failed formula is culled below its own row");
}

/// Equal mixed paragraphs in one pass share one laid-out shape from the second on, as equal plain
/// text does, while each keeps its own copy ranges and hits.
#[test]
fn equal_mixed_paragraphs_share_their_layout_and_keep_their_own_ranges() {
    let destinations = [
        "https://one.example",
        "https://two.example",
        "https://three.example",
    ];
    let paragraphs = destinations.map(|destination| {
        format!("链接：[example]({destination})。行内公式：$x^2+y^2=1$。代码：`DocumentState`。")
    });
    let source = paragraphs.join("\n\n");
    let (pipeline, frame) = frame(&source, 600);
    let layout = pipeline.layout.as_ref().unwrap();
    let texts: Vec<&crate::preview::text_layout::TextLayout> = layout
        .blocks
        .iter()
        .map(|block| {
            block
                .chunks
                .iter()
                .find_map(|chunk| match &chunk.content {
                    LayoutContent::Text(text) => Some(text),
                    _ => None,
                })
                .unwrap()
        })
        .collect();
    assert!(
        !texts[0].shares_shape_with(texts[1]),
        "second sighting shapes the run"
    );
    assert!(
        texts[2].shares_shape_with(texts[1]),
        "third sighting reuses the shape"
    );
    for (index, destination) in destinations.into_iter().enumerate() {
        let items: Vec<Item> = rows(&pipeline, index).into_iter().flatten().collect();
        let start = items.iter().map(|item| item.range.start).min().unwrap();
        let end = items.iter().map(|item| item.range.end).max().unwrap();
        let selection = PreviewSelection {
            anchor: start,
            active: end,
        };
        assert_eq!(frame.copy_text(selection).unwrap(), paragraphs[index]);
        let label_start = start + "链接：".len();
        let link = items
            .iter()
            .find(|item| item.range.contains(&label_start))
            .unwrap();
        assert_eq!(
            frame.action_at(
                link.rect.x + link.rect.width * 0.5,
                link.rect.y + link.rect.height * 0.5,
            ),
            Some(&SpanAction::OpenLink {
                destination: destination.to_owned(),
                kind: LinkKind::Https
            }),
            "paragraph {index}",
        );
        let formula = items.iter().find(|item| item.atomic).unwrap();
        let y = formula.rect.y + formula.rect.height * 0.5;
        assert_eq!(
            frame.hit_test(formula.rect.x + 1.0, y),
            formula.range.start,
            "paragraph {index}"
        );
    }
}

/// Cosmic Text forms words within each resolved BiDi level run. A formula and an adjacent letter
/// at a different level may land on different rows; both must stay inside the content edge.
#[test]
fn a_formula_beside_a_letter_of_the_other_direction_stays_inside_the_pane() {
    for width in [90, 110, 130, 600] {
        let (pipeline, _) = frame("ab $x$אב cd", width);
        let rows = rows(&pipeline, 0);
        let items: Vec<&Item> = rows.iter().flatten().collect();
        for text in ["$x$", "א", "ב"] {
            assert!(
                items.iter().any(|item| item.text == text),
                "{text:?} at {width}: {rows:#?}"
            );
        }
        for item in items.iter().filter(|item| !item.text.trim().is_empty()) {
            assert!(
                item.rect.right() <= width as f32 - PADDING + 0.5,
                "{width}: {rows:#?}"
            );
        }
    }
}

/// The formula resolves to level 1 in RTL text and the following digits to level 2.
#[test]
fn a_formula_can_wrap_before_digits_at_a_different_bidi_level() {
    let row_of = |rows: &[Vec<Item>], text| {
        rows.iter()
            .position(|row| row.iter().any(|item| item.text == text))
            .unwrap()
    };
    let width = 96;
    let (rtl, _) = frame(r"אב \(x\)123", width);
    let rtl = rows(&rtl, 0);
    let formula_row = row_of(&rtl, r"\(x\)");
    for digit in ["1", "2", "3"] {
        assert_eq!(row_of(&rtl, digit), formula_row + 1, "{rtl:#?}");
    }

    let (ltr, _) = frame(r"ab \(x\)123", width);
    let ltr = rows(&ltr, 0);
    let formula_row = row_of(&ltr, r"\(x\)");
    for digit in ["1", "2", "3"] {
        assert_eq!(row_of(&ltr, digit), formula_row, "{ltr:#?}");
    }
}

/// A caret in a failed formula's TeX reveals the formula's whole row, not its text alone.
#[test]
fn a_caret_in_a_failed_formula_reveals_the_whole_row() {
    let source = format!("start $\\frac{{$ {TALL}");
    let (mut pipeline, frame) = frame(&source, 900);
    let failed = frame
        .index()
        .boxes()
        .iter()
        .find(|item| item.atomic && item.tooltip.is_some())
        .expect("the failed formula's box");
    let (_, bottom) = failed.hit_row.expect("routed under its row");
    assert!(failed.rect.bottom() < bottom - 1.0, "{failed:?}");
    let source_byte = source.find("rac{").unwrap();
    pipeline.set_scroll_target(
        Some(crate::preview::PreviewScrollTarget::Reveal { source_byte }),
        false,
    );
    let height = (failed.rect.bottom().ceil() as u32).max(1);
    let shown = pipeline
        .paint(
            Generation::initial(),
            height,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    assert!(
        shown.scroll_y() + height as f32 >= bottom - 0.5,
        "{} {bottom}",
        shown.scroll_y()
    );
}

/// The band two ways of summing place one rounding unit apart is still one row: it reads left to
/// right, and a click inside a formula lands on that formula. The widths and scales are ones
/// where ordering by the exact top missed.
#[test]
fn a_click_on_a_formula_in_a_wrapped_paragraph_stays_on_it() {
    let paragraph = "这是一个用来检查点击的段落其中 $x$ 与后面的文字交替出现并且会折行，".repeat(8);
    let note =
        format!("# 标题\n\n{paragraph}\n\n短段 $y$ 文字\n\n{paragraph}\n\n- 列表 {paragraph}\n");
    for (width, scale) in [(383_u16, 1.25_f32), (466, 1.25), (383, 1.5)] {
        let frame = PreviewPipeline::new()
            .build(
                &snapshot(&note),
                (f32::from(width) * scale) as u32,
                8000,
                scale,
                0.0,
                PreviewSelection::default(),
                PreviewTheme::Light,
            )
            .unwrap();
        let band =
            |item: &PreviewTextBox| item.hit_row.unwrap_or((item.rect.y, item.rect.bottom()));
        let boxes = frame.index().boxes();
        for row in boxes.chunk_by(|left, right| (band(right).0 - band(left).0).abs() <= 0.5) {
            assert!(
                row.is_sorted_by(|left, right| left.rect.x <= right.rect.x),
                "width {width} scale {scale}: row out of order at y {}",
                band(&row[0]).0
            );
        }
        let formulas: Vec<_> = boxes.iter().filter(|item| item.atomic).collect();
        assert!(!formulas.is_empty());
        for item in formulas {
            let y = (band(item).0 + band(item).1) * 0.5;
            let hits = [1.0, item.rect.width - 1.0].map(|dx| frame.hit_test(item.rect.x + dx, y));
            assert_eq!(
                hits,
                [item.selection_range.start, item.selection_range.end],
                "width {width} scale {scale}: {:?}",
                item.rect
            );
        }
    }
}

/// A tall formula in one cell makes its hit row reach past the later lines of the cell beside it.
/// A point on any box still hits that box.
#[test]
fn a_tall_formula_in_a_table_cell_leaves_the_text_beside_it_clickable() {
    let tall =
        "$\\dfrac{\\dfrac{\\dfrac{a}{b}}{\\dfrac{c}{d}}}{\\dfrac{\\dfrac{e}{f}}{\\dfrac{g}{h}}}$";
    let text = "一二三四五六七八九十甲乙丙丁戊己庚辛壬癸子丑寅卯辰巳午未申酉戌亥";
    for (left, right) in [(tall, text), (text, tall)] {
        let source = format!("| a | b |\n|---|---|\n| {left} | {right} |\n");
        for width in [250, 300, 400] {
            let (_, frame) = frame(&source, width);
            let missed: Vec<_> = frame
                .index()
                .boxes()
                .iter()
                .filter(|item| {
                    let x = item.rect.x + item.rect.width * 0.25;
                    let got = frame.hit_test(x, item.rect.y + item.rect.height * 0.5);
                    got != item.selection_range.start && got != item.selection_range.end
                })
                .map(|item| item.selection_range.start)
                .collect();
            assert!(
                missed.is_empty(),
                "width {width}, formula first {}: {} of {} boxes missed: {missed:?}",
                left == tall,
                missed.len(),
                frame.index().boxes().len()
            );
        }
    }
}

/// A list marker is laid out on its own, a little lower than a first line made taller by a
/// formula, so their rows overlap. The line stays clickable down to its bottom edge.
#[test]
fn a_list_item_with_a_tall_formula_is_clickable_over_its_whole_first_line() {
    let (_, frame) = frame("- 嵌套 $\\dfrac{a}{b}$ 项\n\n下一段", 320);
    for item in frame.index().boxes() {
        let x = item.rect.x + item.rect.width * 0.25;
        let got = frame.hit_test(x, item.rect.bottom() - 1.0);
        assert!(
            got == item.selection_range.start || got == item.selection_range.end,
            "{got} for {:?} at {:?}",
            item.selection_range,
            item.rect
        );
    }
}
