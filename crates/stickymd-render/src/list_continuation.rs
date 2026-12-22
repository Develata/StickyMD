//! What Enter does in a list item. The marker is read from the line; whether the line starts an
//! item at all is Comrak's answer, in the Preview's dialect.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#common-editing

use std::ops::Range;

use comrak::nodes::{AstNode, NodeValue};
use comrak::{Arena, parse_document};

/// CommonMark's longest ordered marker has nine digits.
const MAX_ORDINAL: u32 = 999_999_999;
/// A marker followed by more blanks than this starts indented code inside the item.
const MAX_MARKER_BLANKS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListEnter {
    /// Insert this instead of a bare line break: the break, the indent and the next marker.
    Continue(String),
    /// The item is empty: delete its indent and marker, and insert no line break.
    End(Range<usize>),
}

/// What Enter does with a caret at `caret`, or `None` for a plain line break. Only a caret after
/// the marker of an item's first line is special.
///
/// Parse only promising lines, with a lookahead when an apparently empty item may own text below.
pub fn list_enter(text: &str, caret: usize) -> Option<ListEnter> {
    let line_start = text[..caret].rfind('\n').map_or(0, |at| at + 1);
    let line_end = text[caret..].find('\n').map_or(text.len(), |at| caret + at);
    let line = &text[line_start..line_end];
    let marker = Marker::read(line)?;
    if caret < line_start + marker.len {
        return None;
    }
    // Comrak also ends a line at a lone carriage return, so its line numbers would not be ours.
    if text.contains('\r') {
        return None;
    }
    let empty_line = marker.len == line.len();
    let lookahead = if empty_line && line_end < text.len() {
        following_content(&text[line_end + 1..], marker.task)
    } else {
        None
    };
    let parse_end = lookahead.map_or(line_end, |(end, _)| line_end + 1 + end);
    let line_number = text[..line_start].matches('\n').count() + 1;
    let arena = Arena::new();
    let root = parse_document(
        &arena,
        &text[..parse_end],
        &crate::preview::markdown_options(),
    );
    let item = item_at(root, line_number)?;
    if item.first_child().is_some_and(|first| {
        matches!(
            first.data.borrow().value,
            NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_)
        )
    }) {
        return None;
    }
    if empty_line {
        if lookahead
            .is_some_and(|(_, lines)| item.data.borrow().sourcepos.end.line >= line_number + lines)
        {
            return None;
        }
        return Some(ListEnter::End(line_start..line_end));
    }
    Some(ListEnter::Continue(format!("\n{}", marker.next)))
}

/// The marker a line seems to start with.
struct Marker {
    /// Indent, bullet or number, blanks and task box: where the item's own text starts.
    len: usize,
    task: bool,
    /// The same for the next item.
    next: String,
}

impl Marker {
    fn read(line: &str) -> Option<Self> {
        let indent = blanks(line);
        let rest = &line[indent..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let (bullet, next_bullet) = if digits == 0 {
            let bullet = rest.get(..1).filter(|it| matches!(*it, "-" | "+" | "*"))?;
            (1, bullet.to_owned())
        } else {
            let ordinal: u32 = rest[..digits].parse().ok()?;
            let delimiter = rest
                .get(digits..=digits)
                .filter(|it| matches!(*it, "." | ")"))?;
            (
                digits + 1,
                format!("{}{delimiter}", ordinal.saturating_add(1).min(MAX_ORDINAL)),
            )
        };
        let after = &rest[bullet..];
        let gap = blanks(after);
        if gap == 0 && !after.is_empty() {
            return None;
        }
        let next_gap = if (1..=MAX_MARKER_BLANKS).contains(&gap) {
            &after[..gap]
        } else {
            " "
        };
        let mut next = format!("{}{next_bullet}{next_gap}", &line[..indent]);
        let mut len = indent + bullet + gap;
        let task = &after[gap..];
        let mut has_task = false;
        if ["[ ]", "[x]", "[X]"].iter().any(|it| task.starts_with(it)) {
            let task_gap = blanks(&task[3..]);
            if task_gap > 0 || task.len() == 3 {
                len += 3 + task_gap;
                next.push_str("[ ] ");
                has_task = true;
            }
        }
        Some(Self {
            len,
            task: has_task,
            next,
        })
    }
}

/// The length of the spaces and tabs `text` starts with.
fn blanks(text: &str) -> usize {
    text.len() - text.trim_start_matches([' ', '\t']).len()
}

/// End and line offset of the first possible content line. A task box starts a paragraph, so
/// Comrak may keep a lazy continuation or a block after a blank.
fn following_content(tail: &str, task: bool) -> Option<(usize, usize)> {
    let mut start = 0;
    let mut lines = 1;
    loop {
        let rest = &tail[start..];
        let indent = blanks(rest);
        match *rest.as_bytes().get(indent)? {
            b'\n' if indent > 0 || task => {
                start += indent + 1;
                lines += 1;
            }
            b'\n' => return None,
            _ if indent > 0 || (task && lines == 1) => {
                return Some((
                    tail[start + indent..]
                        .find('\n')
                        .map_or(tail.len(), |end| start + indent + end),
                    lines,
                ));
            }
            _ => return None,
        }
    }
}

/// The outermost item below `node` that starts on `line`: the one of the line's first marker. Only
/// containers that cover the line are entered. The depth is bounded by the line's own markers and
/// indent.
fn item_at<'a>(node: &'a AstNode<'a>, line: usize) -> Option<&'a AstNode<'a>> {
    node.children().find_map(|child| {
        let (lines, is_item) = {
            let data = child.data.borrow();
            (
                data.sourcepos.start.line..=data.sourcepos.end.line,
                matches!(data.value, NodeValue::Item(_) | NodeValue::TaskItem(_)),
            )
        };
        if is_item && *lines.start() == line {
            Some(child)
        } else if lines.contains(&line) {
            item_at(child, line)
        } else {
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Presses Enter at `|`.
    fn enter(marked: &str) -> Option<ListEnter> {
        let caret = marked.find('|').unwrap();
        list_enter(&marked.replacen('|', "", 1), caret)
    }

    fn next(text: &str) -> Option<ListEnter> {
        Some(ListEnter::Continue(text.to_owned()))
    }

    #[test]
    fn enter_in_an_item_starts_the_next_one() {
        for (marked, expected) in [
            ("- one|", "\n- "),
            ("* one|", "\n* "),
            ("+ o|ne", "\n+ "),
            ("1. one|", "\n2. "),
            ("9) 第九|", "\n10) "),
            ("999999999. last|", "\n999999999. "),
            ("- [x] done|", "\n- [ ] "),
            ("- [ ] todo|\n- [ ] more", "\n- [ ] "),
            ("- a\n  - nested|", "\n  - "),
            ("- a\n\t- nested|", "\n\t- "),
            ("1.  wide|", "\n2.  "),
            ("- - two markers|", "\n- "),
            // The text that follows the caret moves to the new item.
            ("- |one", "\n- "),
        ] {
            assert_eq!(enter(marked), next(expected), "{marked:?}");
        }
    }

    #[test]
    fn enter_in_an_empty_item_ends_the_list() {
        assert_eq!(enter("- a\n- |"), Some(ListEnter::End(4..6)));
        assert_eq!(enter("1. a\n2. |\n"), Some(ListEnter::End(5..8)));
        assert_eq!(enter("- a\n  - b\n  - |"), Some(ListEnter::End(10..14)));
        assert_eq!(enter("- [ ] a\n- [ ] |"), Some(ListEnter::End(8..14)));
        assert_eq!(enter("- a\n-  \t|"), Some(ListEnter::End(4..8)));
        // Only spaces and tabs are nothing: other blanks are the user's text.
        for text in ["- \u{a0}|", "- \u{3000}|", "- [ ] \u{a0}|"] {
            assert!(
                matches!(enter(text), Some(ListEnter::Continue(_))),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_marker_with_content_below_gets_a_plain_break() {
        for marked in [
            "- |\n      [x]",
            "- |\n  text",
            "1. |\n \t\n   text",
            "- |\n  \n  \n   text",
            "- [x] |\n  text",
            "- [x] |\ncontinued",
            "- [x] |\n\n\n  more",
            "- |\n  [ref]: /url",
            "- a\n  - |\n    nested text",
        ] {
            assert_eq!(enter(marked), None, "{marked:?}");
        }
        for marked in ["- |\n- sibling", "- |\nunindented", "- |\n\n\n    detached"] {
            assert_eq!(enter(marked), Some(ListEnter::End(0..2)), "{marked:?}");
        }
    }

    /// The short parse agrees with Comrak's reading of the whole note on which items are empty.
    #[test]
    fn an_item_ends_only_when_the_whole_note_leaves_it_empty() {
        let lines = [
            "", " ", "  ", "\t", "x", " x", "  x", "      x", "- x", "  - x", "```", "# x",
        ];
        let count = lines.len();
        let mut wrong = Vec::new();
        for head in ["- ", "1. ", "- [ ] ", "- a\n  - "] {
            for n in 0..count.pow(4) {
                let tail: Vec<&str> = (0..4).map(|at| lines[n / count.pow(at) % count]).collect();
                let text = format!("{head}\n{}", tail.join("\n"));
                let arena = Arena::new();
                let root = parse_document(&arena, &text, &crate::preview::markdown_options());
                let line = head.matches('\n').count() + 1;
                let Some(item) = item_at(root, line) else {
                    continue;
                };
                let end = item.data.borrow().sourcepos.end.line;
                let owns = text
                    .lines()
                    .take(end)
                    .skip(line)
                    .any(|line| !line.trim().is_empty());
                let ended = matches!(list_enter(&text, head.len()), Some(ListEnter::End(_)));
                if ended == owns {
                    wrong.push((text, end, ended));
                }
            }
        }
        wrong.sort_by_key(|(text, ..)| text.len());
        assert!(
            wrong.is_empty(),
            "{} {:?}",
            wrong.len(),
            &wrong[..wrong.len().min(12)]
        );
    }

    /// Enter in an item asks Comrak about the note up to that line, and that parse is all it may
    /// cost: twice a parse of the same note in the same run is a second parse or a search that
    /// grows faster than the note, whatever the host's speed. Near the top of the note it costs
    /// next to nothing, and on a line that starts no item it asks nobody. 100 ms is only a bound
    /// on fluency for a slow host; on the machine it was written on the ordinary note takes 10 to 13 ms of the 50 plan 10 allows.
    #[test]
    #[ignore = "Release-only one MiB list Enter against a parse of the same note"]
    fn phase19_list_enter_costs_one_parse() {
        const SIZE: usize = 1 << 20;
        const RUNS: usize = 15;
        let parse = |text: &str| {
            let start = std::time::Instant::now();
            let arena = Arena::new();
            std::hint::black_box(parse_document(
                &arena,
                text,
                &crate::preview::markdown_options(),
            ));
            start.elapsed()
        };
        let body = "- item with some text, `code` and $x^2$\n\npara **bold** graph\n\n";
        let ordinary = body.repeat(SIZE / body.len()) + "- last";
        let one_list = "- a\n".repeat(SIZE / 4) + "- a";
        let blanks = format!("- \n{}  x", "  \n".repeat(SIZE / 3));
        let task = format!("- [ ] \n{}  x", "\n".repeat(SIZE));
        let first_item = body.find('\n').unwrap();
        let plain = ordinary.len() - "\n\n- last".len();
        for (name, text, caret, share) in [
            ("ordinary", &ordinary, ordinary.len(), 2.0),
            ("one list", &one_list, one_list.len(), 2.0),
            ("blanks below", &blanks, 2, 2.0),
            ("blanks below a task", &task, 6, 2.0),
            ("at the top", &ordinary, first_item, 0.1),
            ("plain line", &ordinary, plain, 0.1),
        ] {
            let (mut parses, mut enters) = (Vec::new(), Vec::new());
            for run in 0..=RUNS {
                let parsed = parse(text);
                let start = std::time::Instant::now();
                let special = std::hint::black_box(list_enter(text, caret));
                let entered = start.elapsed();
                assert_eq!(
                    special.is_none(),
                    name == "plain line" || name.starts_with("blanks")
                );
                // The first run warms the allocator and the caches up.
                if run > 0 {
                    parses.push(parsed);
                    enters.push(entered);
                }
            }
            parses.sort_unstable();
            enters.sort_unstable();
            let (parsed, entered) = (parses[RUNS / 2], enters[RUNS / 2]);
            eprintln!("phase19 list_enter {name}: median {entered:?}, parse {parsed:?}");
            assert!(
                entered <= parsed.mul_f64(share),
                "{name}: {entered:?} over {share} of {parsed:?}"
            );
            if name == "ordinary" {
                assert!(entered.as_millis() < 100, "{entered:?}");
            }
        }
    }

    #[test]
    fn the_lookahead_stops_before_the_rest_of_the_note() {
        assert_eq!(following_content("  \n  text\nmore", false), Some((9, 2)));
        assert_eq!(following_content("\n    detached", false), None);
        assert_eq!(
            following_content(&"unrelated ".repeat(100_000), false),
            None
        );
    }

    #[test]
    fn what_only_looks_like_an_item_gets_a_plain_break() {
        for marked in [
            "text|",
            "```math\n- a|\n```",
            "-no blank|",
            "3.14|",
            // Before or inside the marker the line is pushed down.
            "|- one",
            "-| one",
            // Continuation lines are not first lines.
            "- one\n  two|",
            "```\n- code|\n```",
            "text\n\n    - indented code|",
            "<div>\n- html|\n</div>",
            // A number other than 1 does not interrupt a paragraph.
            "text\n2. not a list|",
            "- - -|",
            "> - quoted|",
            "1234567890. ten digits|",
            "a\rb\n- one|",
            "- one|\na\rb",
            // What the marker is followed by is code or HTML, not a task box or text.
            "-     [x]|",
            "-     code|",
            "- a\n-\t\t[ ]|",
            "- ```rust|",
            "- <div>|",
            // Under a paragraph a lone dash underlines a heading.
            "- a\n  - |",
        ] {
            assert_eq!(enter(marked), None, "{marked:?}");
        }
    }
}
