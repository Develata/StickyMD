//! Indenting and outdenting the lines a selection touches (Tab and Shift+Tab in Source).
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor

use std::ops::Range;

use stickymd_core::Selection;

/// What Tab inserts, and what one indent adds to a line.
pub const INDENT: &str = "    ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineShift {
    Indent,
    Outdent,
}

/// The edit that shifts the touched lines: `text` replaces `range`, and `selection` is where the
/// same characters are selected afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShiftedLines {
    pub range: Range<usize>,
    pub text: String,
    pub selection: Selection,
}

/// Shifts every line `selection` touches; `None` when nothing would change.
///
/// Pre: `selection` lies in `text` on character boundaries. A selection that ends at a line's
/// start does not touch that line. Indent skips empty lines; Outdent removes one Tab or up to
/// four leading spaces. An end at a line's start stays there; any other end moves with its text,
/// and never before its line's start. One pass over the touched lines.
pub fn shift_lines(text: &str, selection: Selection, shift: LineShift) -> Option<ShiftedLines> {
    let selected = selection.normalized_range();
    let start = line_start(text, selected.start);
    let last = if selected.end > selected.start && text[..selected.end].ends_with('\n') {
        selected.end - 1
    } else {
        selected.end
    };
    let end = text[last..].find('\n').map_or(text.len(), |at| last + at);

    let mut output = String::with_capacity(end - start + INDENT.len());
    let (mut anchor, mut active) = (selection.anchor.byte, selection.active.byte);
    let mut changed = false;
    let mut at = start;
    for (index, line) in text[start..end].split('\n').enumerate() {
        if index > 0 {
            output.push('\n');
        }
        // Where this line starts in the text after the edit.
        let new_start = start + output.len();
        let (added, removed) = match shift {
            LineShift::Indent if line.is_empty() => ("", 0),
            LineShift::Indent => (INDENT, 0),
            LineShift::Outdent => ("", outdent_len(line)),
        };
        changed |= !added.is_empty() || removed > 0;
        output.push_str(added);
        output.push_str(&line[removed..]);
        for (original, moved) in [
            (selection.anchor.byte, &mut anchor),
            (selection.active.byte, &mut active),
        ] {
            if original == at {
                *moved = new_start;
            } else if original > at && original <= at + line.len() {
                *moved = new_start + (original - at + added.len()).saturating_sub(removed);
            }
        }
        at += line.len() + 1;
    }
    if !changed {
        return None;
    }
    // An end past the touched lines is the start of the next one: it moves by the whole change.
    let new_end = start + output.len();
    for (original, moved) in [
        (selection.anchor.byte, &mut anchor),
        (selection.active.byte, &mut active),
    ] {
        if original > end {
            *moved = new_end + (original - end);
        }
    }
    Some(ShiftedLines {
        range: start..end,
        text: output,
        selection: Selection::new(anchor, active),
    })
}

fn line_start(text: &str, byte: usize) -> usize {
    text[..byte].rfind('\n').map_or(0, |newline| newline + 1)
}

/// How many leading bytes one outdent removes: a Tab, or up to four spaces.
fn outdent_len(line: &str) -> usize {
    if line.starts_with('\t') {
        1
    } else {
        line.bytes()
            .take(INDENT.len())
            .take_while(|byte| *byte == b' ')
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text and the selection after `shift`.
    fn shifted(text: &str, selection: Selection, shift: LineShift) -> Option<(String, Selection)> {
        shift_lines(text, selection, shift).map(|edit| {
            let mut out = text.to_owned();
            out.replace_range(edit.range, &edit.text);
            (out, edit.selection)
        })
    }

    #[test]
    fn indent_shifts_every_touched_line_and_keeps_the_same_characters_selected() {
        let text = "中文 one\n\ntwo\nthree";
        // From inside the first line to inside `two`, active end first.
        let two = text.find("two").unwrap();
        let (out, selection) =
            shifted(text, Selection::new(two + 2, 3), LineShift::Indent).unwrap();
        assert_eq!(out, "    中文 one\n\n    two\nthree");
        let range = selection.normalized_range();
        assert_eq!(&out[range], "文 one\n\n    tw");
        assert_eq!(
            selection.active.byte, 7,
            "the active end stays the first one"
        );
    }

    #[test]
    fn a_selection_that_ends_at_a_line_start_leaves_that_line_alone() {
        let (out, selection) = shifted("a\nb\nc", Selection::new(0, 4), LineShift::Indent).unwrap();
        assert_eq!(out, "    a\n    b\nc");
        assert_eq!(
            selection,
            Selection::new(0, 12),
            "whole lines stay selected"
        );
        let (back, selection) = shifted(&out, selection, LineShift::Outdent).unwrap();
        assert_eq!(
            (back.as_str(), selection),
            ("a\nb\nc", Selection::new(0, 4))
        );
    }

    #[test]
    fn outdent_removes_a_tab_or_up_to_four_spaces_and_keeps_ends_on_their_line() {
        let text = "      a\n  b\n\tc\nd";
        let (out, selection) =
            shifted(text, Selection::new(2, text.len()), LineShift::Outdent).unwrap();
        assert_eq!(out, "  a\nb\nc\nd");
        assert_eq!(selection, Selection::new(0, out.len()));
        // Without a selection the caret's line is outdented.
        assert_eq!(
            shifted("x\n  y", Selection::caret(5), LineShift::Outdent),
            Some(("x\ny".to_owned(), Selection::caret(3)))
        );
    }

    #[test]
    fn nothing_to_shift_is_no_edit() {
        assert_eq!(shifted("a", Selection::caret(1), LineShift::Outdent), None);
        assert_eq!(
            shifted("\n\n", Selection::new(0, 2), LineShift::Indent),
            None
        );
        assert_eq!(shifted("", Selection::caret(0), LineShift::Outdent), None);
    }
}
