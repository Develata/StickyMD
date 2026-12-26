//! Which lines of the note keep their layout: those shown, and two screens on either side.
//!
//! A laid-out line takes a few hundred bytes for each character, so a long note scrolled from end
//! to end once held hundreds of MiB.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor

use std::ops::Range;

use cosmic_text::{BufferLine, Shaping};

use super::SourceProjection;

/// Screens kept above and below the one shown, so turning back within them lays nothing out.
const KEPT_SCREENS: usize = 2;

impl SourceProjection {
    /// Gives back the layouts far from the view, once it has moved past the kept screens since the
    /// last time: one pass over the lines for every two screens scrolled, and none for an edit in
    /// place. Changes nothing that shows. A line that comes back into view is laid out again.
    ///
    /// Each scroll calls it, not only the paint: the view may be back where it was by then, with
    /// all that it passed laid out.
    pub(super) fn release_far_layouts(&mut self) {
        self.keep_layouts_around_view(0..self.buffer.lines.len());
    }

    /// The same after a jump, which lays out nothing on its way: only the lines kept so far are
    /// looked at, since a drag of the thumb jumps on every pointer event (plan 09
    /// #vertical-scrollbars).
    pub(super) fn release_layouts_left_by_jump(&mut self) {
        let left = if self.kept_layouts.is_empty() {
            0..self.buffer.lines.len()
        } else {
            self.kept_layouts.clone()
        };
        self.keep_layouts_around_view(left);
    }

    /// Gives back the layouts among the lines `from` that are far from the view.
    fn keep_layouts_around_view(&mut self, from: Range<usize>) {
        let top = self.buffer.scroll().line;
        if top == self.layouts_kept_around {
            return;
        }
        let end = self
            .buffer
            .layout_runs()
            .last()
            .map_or(top, |run| run.line_i)
            + 1;
        let margin = KEPT_SCREENS * (end - top);
        if top.abs_diff(self.layouts_kept_around) <= margin {
            return;
        }
        self.layouts_kept_around = top;
        let kept = top.saturating_sub(margin)..end + margin;
        let count = self.buffer.lines.len();
        let from = from.start.min(count)..from.end.min(count);
        #[cfg(test)]
        {
            self.release_visits += from.len();
        }
        for index in from {
            let line = &mut self.buffer.lines[index];
            if !kept.contains(&index) && holds_layout(line) {
                *line = without_layout(line);
                #[cfg(test)]
                {
                    self.released_layouts += 1;
                }
            }
        }
        self.kept_layouts = kept;
    }
}

/// Whether the line holds memory for its layout, a current one or one it would only overwrite.
fn holds_layout(line: &BufferLine) -> bool {
    line.shape_opt().is_some() || line.layout_opt().is_some() || line.needs_reshaping()
}

/// The same line, never laid out. `BufferLine::reset_shaping`, and with it the `prune` of
/// cosmic-text, would keep the memory for the next layout and have every later query look at the
/// line again.
fn without_layout(line: &BufferLine) -> BufferLine {
    let mut fresh = BufferLine::new(
        line.text(),
        line.ending(),
        line.attrs_list().clone(),
        Shaping::Advanced,
    );
    fresh.set_align(line.align());
    fresh
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use stickymd_core::{DocumentSnapshot, Generation, LineEnding, Selection};
    use tiny_skia::Pixmap;

    use super::*;
    use crate::scroll::ScrollAnchor;
    use crate::source::SourceTheme;

    const VIEW: (u32, u32) = (420, 300);

    fn projection(text: &str) -> SourceProjection {
        let snapshot = DocumentSnapshot {
            text: Arc::from(text),
            generation: Generation::initial(),
            line_ending: LineEnding::Lf,
        };
        SourceProjection::new(&snapshot, VIEW.0, VIEW.1, 1.0)
    }

    fn painted(source: &mut SourceProjection) -> Vec<u8> {
        let mut pixmap = Pixmap::new(VIEW.0, VIEW.1).unwrap();
        let caret = Selection::caret(0);
        source
            .paint(&mut pixmap, caret, true, true, SourceTheme::Light)
            .unwrap();
        pixmap.take()
    }

    fn holding(source: &SourceProjection) -> usize {
        let lines = source.buffer.lines.iter();
        lines.filter(|line| holds_layout(line)).count()
    }

    /// Lines of every script and of very different lengths.
    fn mixed_note() -> String {
        (0..3_000)
            .map(|index| match index % 5 {
                0 => format!("line {index}\n"),
                1 => format!("第 {index} 行，中文 mixed with Latin\n"),
                2 => "\n".to_owned(),
                3 => format!("{}\n", "a line that wraps more than once ".repeat(6)),
                _ => format!("a\u{2029}b {index}\u{85}中\n"),
            })
            .collect()
    }

    /// Scrolled through from end to end and back, by the wheel and by the thumb, the note never
    /// holds more than some screens of layouts.
    #[test]
    fn scrolling_through_a_long_note_keeps_only_the_screens_around_the_view() {
        let mut source = projection(&mixed_note());
        let mut most = 0;
        let mut paint = |source: &mut SourceProjection| {
            painted(source);
            most = most.max(holding(source));
        };
        while source.scroll_metrics().fraction < 0.9999 {
            source.scroll_by(280.0);
            paint(&mut source);
        }
        for _ in 0..40 {
            source.scroll_by(-280.0);
            paint(&mut source);
        }
        for step in 0..60_u32 {
            source.scroll_to_fraction(f64::from((step * 37) % 60) / 59.0);
            paint(&mut source);
        }
        assert!(most < 200, "{most} lines held a layout");
    }

    #[test]
    fn scrolling_far_and_back_between_two_paints_keeps_nothing_on_the_way() {
        let mut source = projection(&mixed_note());
        painted(&mut source);
        let end = source.canonical.len();
        let ways: [fn(&mut SourceProjection, usize); 3] = [
            |source, _| {
                source.scroll_by(20_000.0);
                source.scroll_by(-20_000.0);
            },
            |source, _| {
                for step in (0..60).rev() {
                    source.scroll_to_fraction(f64::from(step) / 59.0);
                }
            },
            |source, end| {
                for step in (0..60).rev() {
                    let byte = source.nearest_grapheme_boundary(end / 60 * step);
                    source.scroll_to_anchor(ScrollAnchor::point(byte)).unwrap();
                }
            },
        ];
        for (index, way) in ways.iter().enumerate() {
            way(&mut source, end);
            assert_eq!(source.scroll().line, 0, "{index}");
            painted(&mut source);
            assert!(holding(&source) < 200, "{index}: {}", holding(&source));
        }
    }

    /// What was given back is laid out again exactly as in a view that never left it.
    #[test]
    fn a_line_that_comes_back_looks_the_same() {
        let text = mixed_note();
        let mut source = projection(&text);
        let positions = [0.0, 0.31, 0.72, 1.0];
        let fresh = positions.map(|fraction| {
            let mut fresh = projection(&text);
            fresh.scroll_to_fraction(fraction);
            painted(&mut fresh)
        });
        for round in 0..2 {
            for (fraction, fresh) in positions.iter().zip(&fresh) {
                source.scroll_to_fraction(*fraction);
                assert!(painted(&mut source) == *fresh, "round {round}, {fraction}");
            }
        }
    }

    /// Turning back within the kept screens finds every line laid out.
    #[test]
    fn the_screens_next_to_the_view_stay_laid_out() {
        let mut source = projection(&"line\n".repeat(2_000));
        for _ in 0..30 {
            source.scroll_by(280.0);
            painted(&mut source);
        }
        let before = holding(&source);
        source.scroll_by(-280.0);
        painted(&mut source);
        assert_eq!(holding(&source), before);
    }
}
