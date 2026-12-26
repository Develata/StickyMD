//! Contract checks of the projection operation used by the real shell.
//!
//! plan_ref: docs/plan/09_windows_shell.md#vertical-scrollbars

use super::*;
use stickymd_core::{DocumentState, LineEnding, Selection};
use stickymd_render::preview::{PreviewPipeline, PreviewSelection, PreviewTheme};
use stickymd_render::source::PreeditVisual;

fn fixture() -> (SourceProjection, PreviewFrame) {
    // Heading and paragraph layout heights differ from Source, so synchronization
    // cannot accidentally pass by copying a scroll fraction between the panes.
    let text: String = (0..120)
        .map(|n| format!("# Heading {n}\n\nparagraph {n} with content\n\n"))
        .collect();
    let document = DocumentState::loaded(&text, LineEnding::Lf, None);
    let source = SourceProjection::new(&document.snapshot(), 350, 220, 1.0);
    let frame = PreviewPipeline::new()
        .build(
            &document.snapshot(),
            350,
            220,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    assert!(frame.document_height() > 2_000.0);
    (source, frame)
}

#[test]
fn split_sync_uses_only_the_current_driver_and_requires_the_switch_and_current_frame() {
    let (mut source, frame) = fixture();
    for mode in [ViewMode::Source, ViewMode::Preview, ViewMode::Split] {
        for enabled in [false, true] {
            for current in [false, true] {
                source.scroll_to_fraction(0.0);
                let mut preview_y = 75.0;
                let repaint = ScrollApplication {
                    source: Some(&mut source),
                    frame: Some(&frame),
                    preview_y: &mut preview_y,
                }
                .apply(
                    ScrollPane::Source,
                    ScrollRequest::Fraction(0.7),
                    mode,
                    enabled,
                    current,
                );
                assert!(source.scroll().line > 50, "Source driver must move");
                let sync = mode == ViewMode::Split && enabled;
                assert_eq!(repaint, sync);
                if sync && current {
                    let expected = frame
                        .end()
                        .clamp(frame.y_for_scroll_anchor(source.scroll_anchor()).unwrap());
                    assert_eq!(preview_y, expected);
                    assert!(preview_y > 500.0);
                } else {
                    assert_eq!(preview_y, 75.0, "disabled/stale peer must keep its offset");
                }
                source.scroll_to_fraction(0.0);
                let before = source.scroll();
                let repaint = ScrollApplication {
                    source: Some(&mut source),
                    frame: Some(&frame),
                    preview_y: &mut preview_y,
                }
                .apply(
                    ScrollPane::Preview,
                    ScrollRequest::Pixels(800.0),
                    mode,
                    enabled,
                    current,
                );
                assert!(repaint);
                if sync && current {
                    assert!(
                        source.scroll().line > 0,
                        "Preview driver must move its Source peer"
                    );
                    let anchor = frame.scroll_anchor_at_y(preview_y).unwrap();
                    let byte = source.scroll_anchor().source_byte;
                    assert!(
                        byte.abs_diff(anchor.source_byte) < 100,
                        "semantic peer: {byte} vs {anchor:?}"
                    );
                } else {
                    assert_eq!(source.scroll(), before);
                }
            }
        }
    }
}

#[test]
fn pane_scroll_preserves_text_generation_selection_caret_and_preedit() {
    let (mut source, frame) = fixture();
    let original = source.projected_text().to_owned();
    let generation = source.projected_generation();
    source.set_preedit(Some(PreeditVisual {
        text: "组合中".to_owned(),
        cursor: Some(0..6),
        replacement: Selection::caret(7),
    }));
    let preedit = format!("{:?}", source.preedit());
    let mut preview_y = 0.0;
    for pane in [ScrollPane::Source, ScrollPane::Preview] {
        for request in [
            ScrollRequest::Pixels(120.0),
            ScrollRequest::Fraction(0.73),
            ScrollRequest::Pixels(-42.0),
            ScrollRequest::Fraction(0.0),
            ScrollRequest::Fraction(1.0),
        ] {
            ScrollApplication {
                source: Some(&mut source),
                frame: Some(&frame),
                preview_y: &mut preview_y,
            }
            .apply(pane, request, ViewMode::Split, true, true);
            assert_eq!(source.projected_text(), original);
            assert_eq!(source.projected_generation(), generation);
            assert_eq!(format!("{:?}", source.preedit()), preedit);
        }
    }
    // The caret, the selection, the composition and the canonical text have no route through this
    // helper: it borrows the two projections and Preview's offset only.
}

#[test]
fn a_preview_at_its_end_asks_for_no_paint_and_leaves_its_peer() {
    let (mut source, frame) = fixture();
    source.scroll_to_fraction(0.3);
    let before = source.scroll();
    let mut preview_y = frame.end().max_scroll;
    for request in [ScrollRequest::Pixels(120.0), ScrollRequest::Fraction(1.0)] {
        let repaint = ScrollApplication {
            source: Some(&mut source),
            frame: Some(&frame),
            preview_y: &mut preview_y,
        }
        .apply(ScrollPane::Preview, request, ViewMode::Split, true, true);
        assert!(!repaint);
        assert_eq!(source.scroll(), before);
    }
}

/// P17-E02: the wheel and the thumb end where the frame's end is, half a viewport past the last
/// line; frames that are missing keep the existing rules.
#[test]
fn preview_scroll_uses_the_frames_end_and_missing_frames_keep_existing_rules() {
    let (mut source, frame) = fixture();
    let mut preview_y = 0.0;
    let max = frame.end().max_scroll;
    assert_eq!(
        max,
        frame.document_height() + frame.height() as f32 / 2.0 - frame.height() as f32
    );
    for (request, expected) in [
        (ScrollRequest::Fraction(1.0), max),
        (ScrollRequest::Pixels(-100.0), max - 100.0),
        (ScrollRequest::Pixels(10_000_000.0), max),
        (ScrollRequest::Fraction(0.0), 0.0),
    ] {
        ScrollApplication {
            source: Some(&mut source),
            frame: Some(&frame),
            preview_y: &mut preview_y,
        }
        .apply(ScrollPane::Preview, request, ViewMode::Preview, false, true);
        assert_eq!(preview_y, expected);
    }
    preview_y = 42.0;
    ScrollApplication {
        source: None,
        frame: None,
        preview_y: &mut preview_y,
    }
    .apply(
        ScrollPane::Preview,
        ScrollRequest::Fraction(1.0),
        ViewMode::Preview,
        false,
        false,
    );
    assert_eq!(preview_y, 42.0);
    ScrollApplication {
        source: None,
        frame: None,
        preview_y: &mut preview_y,
    }
    .apply(
        ScrollPane::Preview,
        ScrollRequest::Pixels(10.0),
        ViewMode::Preview,
        false,
        false,
    );
    assert_eq!(preview_y, 42.0);
}

/// P17-E03: in a Split, the Preview driven into its end room stays there and brings the Source
/// to its own end, not past it; the Source scrolled further at its end does not move, so it pulls
/// the Preview out of the end room no more; scrolled back up, it leads the Preview again.
#[test]
fn split_sync_keeps_the_end_room_and_the_source_within_its_end() {
    let (mut source, frame) = fixture();
    let end = frame.end();
    assert!(end.max_scroll > frame.document_height() - frame.height() as f32);
    let mut preview_y = 0.0;
    let apply = |source: &mut SourceProjection,
                 preview_y: &mut f32,
                 driver: ScrollPane,
                 request: ScrollRequest| {
        ScrollApplication {
            source: Some(source),
            frame: Some(&frame),
            preview_y,
        }
        .apply(driver, request, ViewMode::Split, true, true)
    };
    for (step, request) in [ScrollRequest::Fraction(1.0), ScrollRequest::Pixels(50.0)]
        .into_iter()
        .enumerate()
    {
        apply(&mut source, &mut preview_y, ScrollPane::Preview, request);
        assert_eq!(preview_y, end.max_scroll, "step {step}");
        let fraction = source.scroll_metrics().fraction;
        assert!(
            fraction > 0.99 && fraction <= 1.0,
            "step {step}: {fraction}"
        );
    }
    let source_end = source.scroll();
    apply(
        &mut source,
        &mut preview_y,
        ScrollPane::Source,
        ScrollRequest::Pixels(50.0),
    );
    assert_eq!(source.scroll(), source_end, "the Source is at its end");
    assert_eq!(
        preview_y, end.max_scroll,
        "the Preview stays in its end room"
    );
    apply(
        &mut source,
        &mut preview_y,
        ScrollPane::Source,
        ScrollRequest::Pixels(-400.0),
    );
    assert!(preview_y < end.max_scroll, "the Source leads again");
    assert_eq!(
        preview_y,
        end.clamp(frame.y_for_scroll_anchor(source.scroll_anchor()).unwrap())
    );
}
