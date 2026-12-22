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
/// Whether a line starts an item depends only on it and what precedes it, so the parse stops at its
/// end: O(line end), and only when the line already looks like an item.
pub fn list_enter(text: &str, caret: usize) -> Option<ListEnter> {
    let line_start = text[..caret].rfind('\n').map_or(0, |at| at + 1);
    let line_end = text[caret..].find('\n').map_or(text.len(), |at| caret + at);
    let line = &text[line_start..line_end];
    let marker = Marker::read(line)?;
    if caret < line_start + marker.len {
        return None;
    }
    // Comrak also ends a line at a lone carriage return, so its line numbers would not be ours.
    let head = &text[..line_end];
    if head.contains('\r') {
        return None;
    }
    let line_number = text[..line_start].matches('\n').count() + 1;
    if !starts_text_item(head, line_number) {
        return None;
    }
    if blanks(&line[marker.len..]) == line.len() - marker.len {
        return Some(ListEnter::End(line_start..line_end));
    }
    Some(ListEnter::Continue(format!("\n{}", marker.next)))
}

/// The marker a line seems to start with.
struct Marker {
    /// Indent, bullet or number, blanks and task box: where the item's own text starts.
    len: usize,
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
        if ["[ ]", "[x]", "[X]"].iter().any(|it| task.starts_with(it)) {
            let task_gap = blanks(&task[3..]);
            if task_gap > 0 || task.len() == 3 {
                len += 3 + task_gap;
                next.push_str("[ ] ");
            }
        }
        Some(Self { len, next })
    }
}

/// The length of the spaces and tabs `text` starts with.
fn blanks(text: &str) -> usize {
    text.len() - text.trim_start_matches([' ', '\t']).len()
}

/// Whether an item starts on `line`, the text's last, and opens with neither code nor HTML: what
/// follows such a marker is literal, a task box included.
fn starts_text_item(text: &str, line: usize) -> bool {
    let arena = Arena::new();
    let root = parse_document(&arena, text, &crate::preview::markdown_options());
    item_at(root, line).is_some_and(|item| {
        item.first_child().is_none_or(|first| {
            !matches!(
                first.data.borrow().value,
                NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_)
            )
        })
    })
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
    fn what_only_looks_like_an_item_gets_a_plain_break() {
        for marked in [
            "text|",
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
