//! Reuse must preserve per-occurrence behavior and stay within one bounded layout.
//! plan_ref: docs/plan/06_markdown_math_rendering.md#native-preview-layout

use super::*;
use crate::preview::{LinkKind, SourceRange};

#[derive(Clone, Copy)]
struct Settings {
    width: f32,
    metrics: Metrics,
    align: Align,
    wrap: Wrap,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            width: 120.0,
            metrics: Metrics::new(17.0, 26.35),
            align: Align::Left,
            wrap: Wrap::WordOrGlyph,
        }
    }
}

struct Fixture {
    font_system: FontSystem,
    fonts: FontSelection,
}

impl Fixture {
    fn new() -> Self {
        let mut font_system = crate::system_fonts::new_font_system();
        let fonts = FontSelection::resolve(&mut font_system);
        Self { font_system, fonts }
    }

    fn layout(
        &mut self,
        spans: &[RenderSpan],
        settings: Settings,
        cache: &mut TextLayoutCache,
        prefix: &str,
    ) -> (TextLayout, String) {
        let mut copied = crate::preview::copy::SelectionText::default();
        copied.push_generated(prefix);
        let built = make_text_chunk(
            &mut self.font_system,
            &self.fonts,
            spans,
            0.0,
            0.0,
            settings.width,
            settings.metrics,
            settings.align,
            settings.wrap,
            &mut copied,
            cache,
        );
        let LayoutContent::Text(layout) = built.chunks.into_iter().next().unwrap().content else {
            panic!("text expected")
        };
        (layout, copied.as_str().to_owned())
    }

    fn layout_mixed(
        &mut self,
        items: &[InlineItem<'_>],
        settings: Settings,
        cache: &mut TextLayoutCache,
    ) -> TextLayout {
        layout_inline(
            &mut self.font_system,
            &self.fonts,
            items,
            settings.width,
            settings.metrics,
            settings.align,
            cache,
        )
        .text
    }
}

fn span(text: &str, source_start: usize, destination: &str) -> RenderSpan {
    RenderSpan {
        text: Arc::from(text),
        copy_text: Arc::from(text),
        source_range: SourceRange::new(source_start, source_start + text.len()),
        style: RenderStyle {
            link: true,
            ..RenderStyle::default()
        },
        action: Some(SpanAction::OpenLink {
            destination: destination.to_owned(),
            kind: LinkKind::Https,
        }),
        math: None,
        image: None,
        hard_break: false,
        soft_break: false,
    }
}

fn boxes(layout: &TextLayout) -> Vec<PreviewTextBox> {
    project_visible_text_boxes(layout, 0.0, 0.0, 0.0, f32::MAX)
}

fn inline_text(span: &RenderSpan) -> InlineItem<'_> {
    InlineItem::Text {
        span,
        selection: 0..span.text.len(),
    }
}

#[test]
fn phase5_text_reuse_shares_geometry_without_sharing_source_actions_or_tooltips() {
    let mut fixture = Fixture::new();
    let mut cache = TextLayoutCache::default();
    let text = "中文 e\u{301} 👩‍💻 abc אבג\nwrapped second line";
    let first = span(text, 0, "https://first.example");
    fixture.layout(
        std::slice::from_ref(&first),
        Settings::default(),
        &mut cache,
        "",
    );
    assert!(
        cache.shapes.is_empty(),
        "first occurrence must only record the key"
    );
    let (second, _) = fixture.layout(&[first], Settings::default(), &mut cache, "");
    let third = span(text, 200, "https://third.example");
    let (mut cached, copied) = fixture.layout(
        std::slice::from_ref(&third),
        Settings::default(),
        &mut cache,
        "prefix ",
    );
    let (fresh, expected_copy) = fixture.layout(
        &[third],
        Settings::default(),
        &mut TextLayoutCache::default(),
        "prefix ",
    );
    assert!(Arc::ptr_eq(&second.shaped, &cached.shaped));
    assert_eq!(copied, expected_copy);
    assert_eq!(boxes(&cached), boxes(&fresh));
    assert!(
        boxes(&cached)
            .iter()
            .all(|item| item.source_range == SourceRange::new(200, 200 + text.len()))
    );

    cached.mark_atomic_with_tooltip(Arc::from("only this occurrence"));
    assert!(
        boxes(&cached)
            .iter()
            .all(|item| item.atomic && item.tooltip.as_deref() == Some("only this occurrence"))
    );
    assert!(
        boxes(&second)
            .iter()
            .all(|item| !item.atomic && item.tooltip.is_none())
    );

    let lifetime = Arc::downgrade(&cached.shaped);
    drop(cache);
    assert!(
        lifetime.upgrade().is_some(),
        "live chunks retain their geometry"
    );
    drop(second);
    drop(cached);
    assert!(
        lifetime.upgrade().is_none(),
        "no cache survives the layout's owners"
    );
}

#[test]
fn phase5_text_reuse_keeps_layout_keys_and_attribution_boundaries_distinct() {
    let mut fixture = Fixture::new();
    let mut cache = TextLayoutCache::default();
    let base = Settings::default();
    let original = span("same words 中文", 0, "https://example.com");
    let spans = [original.clone()];
    fixture.layout(&spans, base, &mut cache, "");
    let (shared, _) = fixture.layout(&spans, base, &mut cache, "");
    for settings in [
        Settings {
            width: 70.0,
            ..base
        },
        Settings {
            metrics: Metrics::new(20.0, 26.35),
            ..base
        },
        Settings {
            metrics: Metrics::new(17.0, 40.0),
            ..base
        },
        Settings {
            align: Align::Right,
            ..base
        },
        Settings {
            wrap: Wrap::None,
            ..base
        },
    ] {
        fixture.layout(&spans, settings, &mut cache, "");
        let (changed, _) = fixture.layout(&spans, settings, &mut cache, "");
        let (fresh, _) = fixture.layout(&spans, settings, &mut TextLayoutCache::default(), "");
        assert!(!Arc::ptr_eq(&shared.shaped, &changed.shaped));
        assert_eq!(boxes(&changed), boxes(&fresh));
    }
    let mut bold = original.clone();
    bold.style.strong = true;
    let split = [
        span("same words ", 100, "https://one.example"),
        span("中文", 120, "https://two.example"),
    ];
    for changed in [vec![bold], split.to_vec()] {
        fixture.layout(&changed, base, &mut cache, "");
        let (changed_layout, _) = fixture.layout(&changed, base, &mut cache, "");
        let (fresh, _) = fixture.layout(&changed, base, &mut TextLayoutCache::default(), "");
        assert!(!Arc::ptr_eq(&shared.shaped, &changed_layout.shaped));
        assert_eq!(boxes(&changed_layout), boxes(&fresh));
    }
}

#[test]
fn phase5_text_reuse_keeps_mixed_run_keys_distinct() {
    let mut fixture = Fixture::new();
    let mut cache = TextLayoutCache::default();
    let settings = Settings::default();
    let text = |value| span(value, 0, "https://example.com");
    let (left, right) = (text("ab"), text("cd"));
    let (shorter, longer) = (text("a"), text("bcd"));
    let mut bold = left.clone();
    bold.style.strong = true;
    let literal = RenderSpan {
        style: RenderStyle::default(),
        action: None,
        ..text("§")
    };
    let items = |first, second, [width, height, baseline]: [f32; 3]| {
        [
            inline_text(first),
            inline_text(second),
            InlineItem::Object {
                width,
                height,
                baseline,
            },
            inline_text(&literal),
        ]
    };
    let object_size = [12.0, 17.0, 13.0];
    let original = items(&left, &right, object_size);
    fixture.layout_mixed(&original, settings, &mut cache);
    let admitted = fixture.layout_mixed(&original, settings, &mut cache);
    let equal = fixture.layout_mixed(&original, settings, &mut cache);
    assert!(
        admitted.shares_shape_with(&equal),
        "equal mixed run must share its shape"
    );

    // Swapping the object and the literal keeps the visual text, item ends and object size.
    let mut swapped = items(&left, &right, object_size);
    swapped.swap(2, 3);
    let [width, height, baseline] = object_size;
    let narrower = Settings {
        width: 70.0,
        ..settings
    };
    for (difference, variant, settings) in [
        ("text style", items(&bold, &right, object_size), settings),
        (
            "item boundary",
            items(&shorter, &longer, object_size),
            settings,
        ),
        ("object versus literal §", swapped, settings),
        (
            "object width",
            items(&left, &right, [24.0, height, baseline]),
            settings,
        ),
        (
            "object height",
            items(&left, &right, [width, 34.0, baseline]),
            settings,
        ),
        (
            "object baseline",
            items(&left, &right, [width, height, 16.0]),
            settings,
        ),
        ("layout width", original, narrower),
    ] {
        let changed = fixture.layout_mixed(&variant, settings, &mut cache);
        assert!(
            !admitted.shares_shape_with(&changed),
            "changing {difference} must not reuse the admitted mixed shape"
        );
    }
}

#[test]
fn phase5_text_reuse_keeps_admission_bounded_and_does_not_reuse_another_layout() {
    let mut fixture = Fixture::new();
    let settings = Settings::default();
    let mut cache = TextLayoutCache::default();
    for index in 0..=MAX_TEXT_LAYOUT_CACHE_ENTRIES {
        fixture.layout(
            &[span(&format!("{index}"), 0, "https://example.com")],
            settings,
            &mut cache,
            "",
        );
    }
    assert_eq!(cache.seen_once.len(), MAX_TEXT_LAYOUT_CACHE_ENTRIES);
    assert!(cache.shapes.is_empty());
    let repeated = [span("0", 0, "https://example.com")];
    let (promoted, _) = fixture.layout(&repeated, settings, &mut cache, "");
    let (hit, _) = fixture.layout(&repeated, settings, &mut cache, "");
    assert!(Arc::ptr_eq(&promoted.shaped, &hit.shaped));
    assert_eq!(
        cache.shapes.len() + cache.seen_once.len(),
        MAX_TEXT_LAYOUT_CACHE_ENTRIES
    );
    let (next_layout, _) = fixture.layout(&repeated, settings, &mut TextLayoutCache::default(), "");
    assert!(!Arc::ptr_eq(&hit.shaped, &next_layout.shaped));

    let mut empty_cache = TextLayoutCache::default();
    let oversized = [span(&"界".repeat(342), 0, "https://example.com")];
    for _ in 0..3 {
        fixture.layout(&oversized, settings, &mut empty_cache, "");
    }
    assert!(empty_cache.shapes.is_empty() && empty_cache.seen_once.is_empty());
}

#[test]
fn phase5_text_reuse_limits_mixed_run_visual_text_to_1024_bytes() {
    let mut fixture = Fixture::new();
    let settings = Settings::default();
    let mut cache = TextLayoutCache::default();
    // Each é and the object's § stand-in take two UTF-8 bytes.
    let text = "é".repeat(511);
    let at_limit = span(&text, 0, "https://example.com");
    let over_limit = span(&format!("{text}a"), 0, "https://example.com");
    let items = |span| {
        [
            inline_text(span),
            InlineItem::Object {
                width: 12.0,
                height: 17.0,
                baseline: 13.0,
            },
        ]
    };
    let at_limit = items(&at_limit);
    fixture.layout_mixed(&at_limit, settings, &mut cache);
    assert_eq!(
        cache.inline_seen_once.len(),
        1,
        "1024 bytes must reserve a slot"
    );
    assert!(
        cache.inline.is_empty(),
        "first sighting must only reserve a slot"
    );
    let admitted = fixture.layout_mixed(&at_limit, settings, &mut cache);
    assert!(cache.inline_seen_once.is_empty());
    assert_eq!(
        cache.inline.len(),
        1,
        "1024 bytes must be admitted on the second sighting"
    );
    let equal = fixture.layout_mixed(&at_limit, settings, &mut cache);
    assert!(admitted.shares_shape_with(&equal));

    let over_limit = items(&over_limit);
    let mut empty_cache = TextLayoutCache::default();
    for _ in 0..3 {
        fixture.layout_mixed(&over_limit, settings, &mut empty_cache);
        assert!(
            empty_cache.inline_seen_once.is_empty(),
            "1025 bytes must not reserve a slot"
        );
        assert!(
            empty_cache.inline.is_empty(),
            "1025 bytes must not be admitted"
        );
    }
}

#[test]
fn phase5_text_reuse_plain_and_mixed_runs_share_the_entry_budget() {
    let mut fixture = Fixture::new();
    let settings = Settings::default();
    let mut cache = TextLayoutCache::default();
    let half = MAX_TEXT_LAYOUT_CACHE_ENTRIES / 2;
    // Admit run 0 in both paths before filling the remaining slots with first sightings.
    for index in std::iter::once(0).chain(0..=half) {
        let span = span(&index.to_string(), 0, "https://example.com");
        fixture.layout(std::slice::from_ref(&span), settings, &mut cache, "");
        fixture.layout_mixed(
            &[
                inline_text(&span),
                InlineItem::Object {
                    width: 12.0,
                    height: 17.0,
                    baseline: 13.0,
                },
            ],
            settings,
            &mut cache,
        );
    }
    assert_eq!(cache.shapes.len(), 1);
    assert_eq!(cache.inline.len(), 1);

    assert_eq!(
        cache.shapes.len()
            + cache.seen_once.len()
            + cache.inline.len()
            + cache.inline_seen_once.len(),
        MAX_TEXT_LAYOUT_CACHE_ENTRIES,
    );
}
