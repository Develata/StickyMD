use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use stickymd_core::{DocumentSnapshot, Generation, LineEnding};

use super::*;

struct MemoryImages {
    bytes: Vec<u8>,
    loads: Cell<usize>,
}

impl crate::image::PreviewImageSource for MemoryImages {
    fn inspect(&self, destination: &str) -> Result<Option<crate::image::ImageMetadata>, String> {
        (destination == "image.png")
            .then(|| crate::image::inspect_encoded_image(&self.bytes).map_err(|e| e.to_string()))
            .transpose()
    }

    fn load(&self, destination: &str) -> Result<Option<Vec<u8>>, String> {
        self.loads.set(self.loads.get() + 1);
        Ok((destination == "image.png").then(|| self.bytes.clone()))
    }
}

fn snapshot(source: &str, generation: Generation) -> DocumentSnapshot {
    DocumentSnapshot {
        text: Arc::from(source),
        generation,
        line_ending: LineEnding::Lf,
    }
}

#[test]
fn resize_relayouts_without_reparsing_and_scroll_only_repaints() {
    let generation = Generation::initial();
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build(
            &snapshot(&"paragraph words ".repeat(100), generation),
            800,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();

    for resize in 0..100 {
        pipeline
            .relayout(
                generation,
                400 + resize,
                300,
                1.0,
                0.0,
                PreviewSelection::default(),
                PreviewTheme::Light,
            )
            .unwrap();
    }

    for scroll in 0..1_000 {
        pipeline
            .paint(
                generation,
                300,
                scroll as f32,
                PreviewSelection::default(),
                PreviewTheme::Light,
            )
            .unwrap();
    }
    assert_eq!(
        pipeline.counters(),
        PreviewPipelineCounters {
            parses: 1,
            render_tree_builds: 1,
            layouts: 101,
            paints: 1_101,
        }
    );
}

#[test]
fn phase11_identical_relayout_only_repaints_but_image_source_change_rebuilds() {
    let generation = Generation::initial();
    let prepared = crate::image::prepare_rgba_image(8, 4, vec![200; 8 * 4 * 4]).unwrap();
    let images = MemoryImages {
        bytes: prepared.bytes().to_vec(),
        loads: Cell::new(0),
    };
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build(
            &snapshot("![local](image.png)", generation),
            600,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    let initial = pipeline.counters();

    pipeline
        .relayout(
            generation,
            600,
            300,
            1.0,
            0.0,
            // Another selection is no other layout (plan 06, "Preview 文本选择").
            PreviewSelection::caret(1),
            PreviewTheme::Light,
        )
        .unwrap();
    assert_eq!(pipeline.counters().layouts, initial.layouts);
    assert_eq!(pipeline.counters().parses, initial.parses);
    assert_eq!(pipeline.counters().paints, initial.paints + 1);

    pipeline
        .relayout_with_image_source(
            generation,
            600,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();
    assert_eq!(pipeline.counters().layouts, initial.layouts + 1);
    assert!(images.loads.get() > 0);
}

#[test]
fn a_new_theme_repaints_the_same_layout_as_a_fresh_one() {
    let text = "# 标题\n\ntext with $x^2$ and `code`\n\n$$\\frac{a}{b}$$\n\n| a | $y$ |\n|---|---|\n| 1 | 2 |\n";
    let snapshot = snapshot(text, Generation::initial());
    let build = |pipeline: &mut PreviewPipeline, theme| {
        let selection = PreviewSelection::default();
        pipeline
            .build(&snapshot, 600, 300, 1.0, 0.0, selection, theme)
            .unwrap()
    };
    let mut pipeline = PreviewPipeline::new();
    let light = build(&mut pipeline, PreviewTheme::Light);
    let dark = pipeline
        .relayout(
            snapshot.generation,
            600,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Dark,
        )
        .unwrap();
    assert_eq!(pipeline.counters().layouts, 1);
    assert_ne!(light.rgba(), dark.rgba());
    let fresh = build(&mut PreviewPipeline::new(), PreviewTheme::Dark);
    assert!(dark.rgba() == fresh.rgba(), "as if built in the new theme");
}

#[test]
fn stale_relayout_and_paint_preserve_the_current_projection() {
    let current = Generation::initial();
    let stale = current.checked_next().unwrap();
    let prepared = crate::image::prepare_rgba_image(8, 4, vec![200; 8 * 4 * 4]).unwrap();
    let images = MemoryImages {
        bytes: prepared.bytes().to_vec(),
        loads: Cell::new(0),
    };
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build(
            &snapshot("![local](image.png)", current),
            600,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    let before = pipeline.counters();

    assert!(matches!(
        pipeline.relayout(
            stale,
            500,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Dark,
        ),
        Err(PreviewPipelineError::GenerationMismatch { .. })
    ));
    assert!(matches!(
        pipeline.paint_with_image_source(
            stale,
            300,
            1_000.0,
            PreviewSelection::default(),
            PreviewTheme::Dark,
            Some(&images),
        ),
        Err(PreviewPipelineError::GenerationMismatch { .. })
    ));
    assert_eq!(pipeline.counters(), before);
    assert_eq!(pipeline.current_generation(), Some(current));
    pipeline
        .paint(
            current,
            300,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
}

#[test]
fn hard_break_places_following_formula_on_the_next_visual_line() {
    let mut pipeline = PreviewPipeline::new();
    let frame = pipeline
        .build(
            &snapshot("before  \n$x^2$", Generation::initial()),
            600,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    assert_eq!(frame.index().text(), "before\n$x^2$");
    let text_box = frame
        .index()
        .boxes()
        .iter()
        .find(|item| !item.atomic)
        .unwrap();
    let formula_box = frame
        .index()
        .boxes()
        .iter()
        .find(|item| item.atomic)
        .unwrap();
    assert!(
        formula_box.rect.y >= text_box.rect.bottom() - 0.5,
        "formula {:?} overlapped preceding line {:?}",
        formula_box.rect,
        text_box.rect
    );
}

#[test]
fn viewport_sized_image_margin_avoids_relayout_on_nearby_scroll() {
    let prepared = crate::image::prepare_rgba_image(8, 4, vec![200; 8 * 4 * 4]).unwrap();
    let images = MemoryImages {
        bytes: prepared.bytes().to_vec(),
        loads: Cell::new(0),
    };
    let mut source = String::from("![local](image.png)\n\n");
    for _ in 0..120 {
        source.push_str("A paragraph tall enough to keep scrolling.\n\n");
    }
    let generation = Generation::initial();
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build_with_image_source(
            &snapshot(&source, generation),
            600,
            680,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();
    let layouts = pipeline.counters().layouts;
    pipeline
        .paint_with_image_source(
            generation,
            680,
            400.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();
    assert_eq!(pipeline.counters().layouts, layouts);
}

#[test]
fn phase10_one_hundred_zoom_relayouts_reuse_markdown_and_math_semantics() {
    let generation = Generation::initial();
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build(
            &snapshot("# Zoom\n\nRepeated $x^2$ and $x^2$.", generation),
            600,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    for index in 0..100 {
        let scale = 0.5 + (index % 51) as f32 * 0.05;
        pipeline
            .relayout(
                generation,
                600,
                300,
                scale,
                0.0,
                PreviewSelection::default(),
                PreviewTheme::Light,
            )
            .unwrap();
    }
    assert_eq!(pipeline.counters().parses, 1);
    assert_eq!(pipeline.counters().render_tree_builds, 1);
    assert_eq!(pipeline.counters().layouts, 101);
    assert_eq!(pipeline.math_counters().parse_layout_calls, 1);
    assert!(pipeline.math_counters().rasterizations > 1);
}

#[test]
fn phase10_zoom_reuses_sufficient_image_rasters_and_never_exceeds_pane_width() {
    let prepared = crate::image::prepare_rgba_image(8, 4, vec![200; 8 * 4 * 4]).unwrap();
    let images = MemoryImages {
        bytes: prepared.bytes().to_vec(),
        loads: Cell::new(0),
    };
    let generation = Generation::initial();
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build_with_image_source(
            &snapshot("![alt](image.png)", generation),
            220,
            120,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();
    for index in 0..100 {
        pipeline
            .relayout_with_image_source(
                generation,
                220,
                120,
                0.5 + (index % 51) as f32 * 0.05,
                0.0,
                PreviewSelection::default(),
                PreviewTheme::Light,
                Some(&images),
            )
            .unwrap();
    }
    assert_eq!(pipeline.image_cache_counters().misses, 1);
    assert!(pipeline.image_cache_counters().hits >= 100);
    let layout = pipeline.layout.as_ref().unwrap();
    assert!(
        layout
            .blocks
            .iter()
            .flat_map(|block| &block.chunks)
            .all(|chunk| {
                match &chunk.content {
                    crate::preview::layout::LayoutContent::Image(raster) => {
                        chunk.x + raster.width as f32 <= layout.width_px as f32 + 0.5
                    }
                    _ => true,
                }
            })
    );
}

#[test]
#[ignore = "Release-only Phase 10 zoom relayout performance receipt"]
fn phase10_zoom_release_baseline() {
    const REPEATS_PER_SCALE: usize = 100;
    const HARD_P95: Duration = Duration::from_millis(50);
    let prepared = crate::image::prepare_rgba_image(64, 32, vec![160; 64 * 32 * 4]).unwrap();
    let images = MemoryImages {
        bytes: prepared.bytes().to_vec(),
        loads: Cell::new(0),
    };
    let generation = Generation::initial();
    let mut source = fixture(20 * 1024);
    source.push_str("\n\nRepeated math $x^2+y^2=1$.\n\n![local](image.png)\n");
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build_with_image_source(
            &snapshot(&source, generation),
            900,
            680,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();
    let semantic_counters = pipeline.counters();
    let math_parse_layout_calls = pipeline.math_counters().parse_layout_calls;
    for scale in [0.5_f32, 1.0, 3.0] {
        for _ in 0..10 {
            pipeline
                .relayout_with_image_source(
                    generation,
                    900,
                    680,
                    scale,
                    0.0,
                    PreviewSelection::default(),
                    PreviewTheme::Light,
                    Some(&images),
                )
                .unwrap();
        }
        let mut samples = Vec::with_capacity(REPEATS_PER_SCALE);
        for _ in 0..REPEATS_PER_SCALE {
            let started = Instant::now();
            pipeline
                .relayout_with_image_source(
                    generation,
                    900,
                    680,
                    scale,
                    0.0,
                    PreviewSelection::default(),
                    PreviewTheme::Light,
                    Some(&images),
                )
                .unwrap();
            samples.push(started.elapsed());
        }
        let p95 = percentile(&samples, 95);
        println!(
            "phase10 zoom_percent={} repeats={REPEATS_PER_SCALE} relayout_ms={:.3}/{:.3}/{:.3}",
            (scale * 100.0).round() as u16,
            percentile(&samples, 50).as_secs_f64() * 1_000.0,
            p95.as_secs_f64() * 1_000.0,
            max(&samples).as_secs_f64() * 1_000.0,
        );
        assert!(p95 <= HARD_P95, "zoom {scale} relayout p95={p95:?}");
    }
    assert_eq!(pipeline.counters().parses, semantic_counters.parses);
    assert_eq!(
        pipeline.counters().render_tree_builds,
        semantic_counters.render_tree_builds
    );
    assert_eq!(
        pipeline.math_counters().parse_layout_calls,
        math_parse_layout_calls
    );
    assert!(pipeline.image_cache_bytes() <= crate::image::IMAGE_CACHE_BUDGET_BYTES);
}

#[test]
fn local_image_is_decoded_on_worker_projection_and_remote_never_loads() {
    let prepared = crate::image::prepare_rgba_image(8, 4, vec![200; 8 * 4 * 4]).unwrap();
    let images = MemoryImages {
        bytes: prepared.bytes().to_vec(),
        loads: Cell::new(0),
    };
    let generation = Generation::initial();
    let mut pipeline = PreviewPipeline::new();
    let frame = pipeline
        .build_with_image_source(
            &snapshot("![alt](image.png)", generation),
            400,
            200,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();
    assert_eq!(images.loads.get(), 1);
    assert!(pipeline.image_cache_bytes() > 0);
    assert_eq!(frame.index().text(), "alt");
    assert_eq!(pipeline.image_cache_counters().misses, 1);

    pipeline
        .build_with_image_source(
            &snapshot("![alt](image.png)", generation),
            400,
            200,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();
    assert_eq!(pipeline.image_cache_counters().hits, 1);

    pipeline.release_raster_caches();
    assert_eq!(pipeline.image_cache_bytes(), 0);

    images.loads.set(0);
    pipeline
        .build_with_image_source(
            &snapshot("![remote](https://example.com/a.png)", generation),
            400,
            200,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();
    assert_eq!(images.loads.get(), 0);
}

#[test]
fn document_projection_release_requires_a_fresh_build() {
    let generation = Generation::initial();
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build(
            &snapshot("# heading\n\nbody", generation),
            400,
            200,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    pipeline.release_document_projection();
    let result = pipeline.relayout(
        generation,
        500,
        200,
        1.0,
        0.0,
        PreviewSelection::default(),
        PreviewTheme::Light,
    );
    assert!(matches!(result, Err(PreviewPipelineError::NoDocument)));
}

#[test]
fn phase7_local_images_remain_native_when_mixed_with_text_and_table_cells() {
    let prepared = crate::image::prepare_rgba_image(8, 4, vec![180; 8 * 4 * 4]).unwrap();
    let images = MemoryImages {
        bytes: prepared.bytes().to_vec(),
        loads: Cell::new(0),
    };
    let source = "before ![alt](image.png) after\n\n| cell |\n| --- |\n| x ![table](image.png) y |";
    let mut pipeline = PreviewPipeline::new();
    let frame = pipeline
        .build_with_image_source(
            &snapshot(source, Generation::initial()),
            500,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();

    let image_chunks = pipeline
        .layout
        .as_ref()
        .unwrap()
        .blocks
        .iter()
        .flat_map(|block| &block.chunks)
        .filter(|chunk| {
            matches!(
                &chunk.content,
                crate::preview::layout::LayoutContent::Image(image) if image.raster.is_some()
            )
        })
        .count();
    assert_eq!(image_chunks, 2);
    assert_eq!(images.loads.get(), 1);
    assert!(frame.index().text().contains("before alt after"));
    assert!(frame.index().text().contains("x table y"));
}

#[test]
fn phase7_corrupt_or_missing_image_isolated_and_lazy_band_keeps_decode_cache_small() {
    struct VaryingImages {
        loads: Cell<usize>,
    }
    impl crate::image::PreviewImageSource for VaryingImages {
        fn inspect(
            &self,
            destination: &str,
        ) -> Result<Option<crate::image::ImageMetadata>, String> {
            if destination == "corrupt.png" {
                return Err("corrupt".into());
            }
            if destination == "missing.png" {
                return Ok(None);
            }
            Ok(Some(crate::image::ImageMetadata {
                format: crate::image::EncodedImageFormat::Png,
                width: 64,
                height: 64,
            }))
        }

        fn load(&self, destination: &str) -> Result<Option<Vec<u8>>, String> {
            self.loads.set(self.loads.get() + 1);
            if destination == "corrupt.png" {
                return Ok(Some(b"corrupt".to_vec()));
            }
            if destination == "missing.png" {
                return Ok(None);
            }
            let index = destination
                .strip_prefix("image-")
                .and_then(|value| value.strip_suffix(".png"))
                .and_then(|value| value.parse::<u8>().ok())
                .unwrap_or(0);
            Ok(Some(
                crate::image::prepare_rgba_image(64, 64, vec![index; 64 * 64 * 4])
                    .unwrap()
                    .bytes()
                    .to_vec(),
            ))
        }
    }

    let mut source = String::from("![bad](corrupt.png)\n\n![gone](missing.png)\n\n");
    for index in 0..100 {
        source.push_str(&format!("![image-{index}](image-{index}.png)\n\n"));
    }
    let images = VaryingImages {
        loads: Cell::new(0),
    };
    let mut pipeline = PreviewPipeline::new();
    let frame = pipeline
        .build_with_image_source(
            &snapshot(&source, Generation::initial()),
            300,
            120,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();
    assert!(frame.index().text().contains("bad"));
    assert!(frame.index().text().contains("gone"));
    assert!(pipeline.image_cache_entries() > 0);
    assert!(pipeline.image_cache_entries() < 100);
    assert!(images.loads.get() < 100);
    assert!(pipeline.image_cache_bytes() <= crate::image::IMAGE_CACHE_BUDGET_BYTES);
    assert_eq!(pipeline.counters().parses, 1);
}

#[test]
fn phase11_overscroll_decodes_images_at_the_clamped_bottom_viewport() {
    let prepared = crate::image::prepare_rgba_image(64, 64, vec![160; 64 * 64 * 4]).unwrap();
    let images = MemoryImages {
        bytes: prepared.bytes().to_vec(),
        loads: Cell::new(0),
    };
    let mut source = String::new();
    for index in 0..40 {
        source.push_str(&format!("![image-{index}](image.png)\n\n"));
    }
    let generation = Generation::initial();
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build_with_image_source(
            &snapshot(&source, generation),
            300,
            120,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();
    let initial_loads = images.loads.get();
    assert!(initial_loads < 40);

    let frame = pipeline
        .paint_with_image_source(
            generation,
            120,
            f32::MAX,
            PreviewSelection::default(),
            PreviewTheme::Light,
            Some(&images),
        )
        .unwrap();

    assert!(frame.scroll_y().is_finite());
    assert!(images.loads.get() > initial_loads);
    assert!(
        pipeline
            .layout
            .as_ref()
            .and_then(|layout| layout.blocks.last())
            .is_some_and(|block| block.chunks.iter().any(|chunk| matches!(
                &chunk.content,
                crate::preview::layout::LayoutContent::Image(image) if image.raster.is_some()
            ))),
        "the final visible image must be decoded after scroll clamps to the document bottom"
    );
}

#[test]
fn formula_resize_scroll_release_scale_and_theme_obey_cache_boundaries() {
    let generation = Generation::initial();
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build(
            &snapshot("Repeated $x^2$ and $x^2$.", generation),
            800,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    let built = pipeline.math_counters();
    assert_eq!(built.parse_layout_calls, 1);
    assert_eq!(built.rasterizations, 1);

    for resize in 0..100 {
        pipeline
            .relayout(
                generation,
                500 + resize,
                300,
                1.0,
                0.0,
                PreviewSelection::default(),
                PreviewTheme::Light,
            )
            .unwrap();
    }
    for scroll in 0..1_000 {
        pipeline
            .paint(
                generation,
                300,
                scroll as f32,
                PreviewSelection::default(),
                PreviewTheme::Light,
            )
            .unwrap();
    }
    let stable = pipeline.math_counters();
    assert_eq!(stable.parse_layout_calls, 1);
    assert_eq!(stable.rasterizations, 1);

    pipeline.release_raster_caches();
    assert_eq!(pipeline.current_generation(), None);
    pipeline
        .relayout(
            generation,
            600,
            300,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    let restored = pipeline.math_counters();
    assert_eq!(restored.parse_layout_calls, 1);
    assert_eq!(restored.rasterizations, 2);

    pipeline
        .relayout(
            generation,
            1_200,
            600,
            2.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    let scaled = pipeline.math_counters();
    assert_eq!(scaled.parse_layout_calls, 1);
    assert_eq!(scaled.rasterizations, 3);

    pipeline
        .paint(
            generation,
            600,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Dark,
        )
        .unwrap();
    let themed = pipeline.math_counters();
    assert_eq!(themed.parse_layout_calls, 1);
    assert_eq!(themed.rasterizations, 4);
}

#[test]
fn generation_mismatch_fails_without_replacing_current_projection() {
    let mut pipeline = PreviewPipeline::new();
    pipeline
        .build(
            &snapshot("old", Generation::initial()),
            400,
            200,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    let newer = Generation::initial().checked_next().unwrap();
    assert!(matches!(
        pipeline.paint(
            newer,
            200,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light
        ),
        Err(PreviewPipelineError::GenerationMismatch { .. })
    ));
    assert_eq!(pipeline.current_generation(), Some(Generation::initial()));
}

#[test]
fn selection_copy_covers_math_image_table_code_and_html_literals() {
    let source = concat!(
        "# Heading\n\n",
        "> quote\n\n- item\n\n",
        "```rust\nfn main() {}\n```\n\n",
        "| a | b |\n| - | - |\n| 1 | 2 |\n\n",
        "$x^2$ ![diagram](images/diagram.png) <b>literal</b>\n",
    );
    let mut pipeline = PreviewPipeline::new();
    let frame = pipeline
        .build(
            &snapshot(source, Generation::initial()),
            900,
            500,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    let copied = frame
        .index()
        .selected_text(frame.index().select_all())
        .unwrap();
    for expected in [
        "Heading",
        "quote",
        "item",
        "fn main() {}",
        "a\tb",
        "$x^2$",
        "diagram",
        "<b>",
        "literal",
        "</b>",
    ] {
        assert!(
            copied.contains(expected),
            "missing {expected:?} in {copied:?}"
        );
    }
    assert!(!copied.contains("images/diagram.png"));
}

#[test]
fn painting_culls_blocks_outside_the_viewport() {
    let source = (0..300)
        .map(|index| format!("paragraph {index}\n\n"))
        .collect::<String>();
    let mut pipeline = PreviewPipeline::new();
    let frame = pipeline
        .build(
            &snapshot(&source, Generation::initial()),
            600,
            120,
            1.0,
            3_000.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    assert!(frame.visible_blocks() > 0);
    assert!(frame.visible_blocks() < 20);
}

#[test]
fn logical_geometry_scales_at_100_125_150_and_200_percent() {
    let mut left_edges = Vec::new();
    for (scale, width) in [(1.0, 800), (1.25, 1_000), (1.5, 1_200), (2.0, 1_600)] {
        let mut pipeline = PreviewPipeline::new();
        let frame = pipeline
            .build(
                &snapshot("中文 English", Generation::initial()),
                width,
                300,
                scale,
                0.0,
                PreviewSelection::default(),
                PreviewTheme::Light,
            )
            .unwrap();
        let first = frame.index().boxes().first().unwrap();
        left_edges.push(first.rect.x);
        assert!((first.rect.x - 24.0 * scale).abs() <= 2.0);
        assert!(first.rect.height >= 20.0 * scale);
    }
    assert!(left_edges.windows(2).all(|pair| pair[1] > pair[0]));
}

#[test]
fn phase11_large_fixture_retains_absolute_source_offsets() {
    let source = fixture(1024 * 1024);
    let owned = PreviewParser
        .parse(&snapshot(&source, Generation::initial()))
        .unwrap();
    let tree = RenderTreeBuilder.build(&owned);
    let mixed_blocks = tree
        .blocks
        .iter()
        .filter(|block| block.spans.iter().any(|span| span.math.is_some()))
        .count();
    let late_mixed_blocks = tree
        .blocks
        .iter()
        .filter(|block| block.spans.iter().any(|span| span.math.is_some()))
        .filter(|block| {
            block
                .spans
                .iter()
                .any(|span| span.source_range.is_some_and(|range| range.end > 64 * 1024))
        })
        .count();

    assert!(mixed_blocks > 1_000);
    assert!(late_mixed_blocks * 10 > mixed_blocks * 9);
}

#[test]
#[ignore = "Release-only Phase 5 performance receipt"]
fn phase5_preview_release_baseline() {
    for (bytes, hard_p95) in [
        (20 * 1024, Duration::from_millis(100)),
        (100 * 1024, Duration::from_millis(400)),
        (1024 * 1024, Duration::from_secs(2)),
    ] {
        let cold = measure_cold_fixture(bytes);
        let samples = measure_fixture(bytes, 20);
        let total_p95 = percentile(&samples.total, 95);
        println!(
            "phase5 bytes={bytes} cold={cold:?} warm_repeats=20 comrak={:?}/{:?}/{:?} owned={:?}/{:?}/{:?} render={:?}/{:?}/{:?} layout={:?}/{:?}/{:?} paint={:?}/{:?}/{:?} total={:?}/{:?}/{:?}",
            percentile(&samples.comrak, 50),
            percentile(&samples.comrak, 95),
            max(&samples.comrak),
            percentile(&samples.owned, 50),
            percentile(&samples.owned, 95),
            max(&samples.owned),
            percentile(&samples.render, 50),
            percentile(&samples.render, 95),
            max(&samples.render),
            percentile(&samples.layout, 50),
            percentile(&samples.layout, 95),
            max(&samples.layout),
            percentile(&samples.paint, 50),
            percentile(&samples.paint, 95),
            max(&samples.paint),
            percentile(&samples.total, 50),
            total_p95,
            max(&samples.total),
        );
        assert!(
            total_p95 <= hard_p95,
            "{bytes}-byte preview p95 {total_p95:?} exceeds {hard_p95:?}"
        );
    }
}

#[test]
#[ignore = "Release-only Phase 6 math-document performance receipt"]
fn phase6_math_document_release_baseline() {
    for (bytes, formulas, hard_p95) in [
        (20 * 1024, 20, Duration::from_millis(100)),
        (100 * 1024, 100, Duration::from_millis(400)),
        (1024 * 1024, 500, Duration::from_secs(2)),
    ] {
        let source = math_fixture(bytes, formulas);
        let cold = measure_cold_source(&source);
        let samples = measure_math_source(&source, 20);
        let p95 = percentile(&samples.total, 95);
        println!(
            "phase6 math_document bytes={bytes} formulas={formulas} cold={cold:?} warm_repeats=20 comrak={:?}/{:?}/{:?} owned={:?}/{:?}/{:?} render={:?}/{:?}/{:?} layout={:?}/{:?}/{:?} paint={:?}/{:?}/{:?} total={:?}/{p95:?}/{:?}",
            percentile(&samples.comrak, 50),
            percentile(&samples.comrak, 95),
            max(&samples.comrak),
            percentile(&samples.owned, 50),
            percentile(&samples.owned, 95),
            max(&samples.owned),
            percentile(&samples.render, 50),
            percentile(&samples.render, 95),
            max(&samples.render),
            percentile(&samples.layout, 50),
            percentile(&samples.layout, 95),
            max(&samples.layout),
            percentile(&samples.paint, 50),
            percentile(&samples.paint, 95),
            max(&samples.paint),
            percentile(&samples.total, 50),
            max(&samples.total),
        );
        assert!(
            p95 <= hard_p95,
            "{bytes}-byte/{formulas}-formula preview p95 {p95:?} exceeds {hard_p95:?}"
        );
    }
}

fn math_fixture(target_bytes: usize, formulas: usize) -> String {
    let mut source = String::with_capacity(target_bytes + formulas * 32);
    for index in 0..formulas {
        source.push_str(&format!(
            "Paragraph {index}: $\\frac{{x_{{{index}}}^2+1}}{{{}}}$ text.\n\n",
            index + 1
        ));
    }
    const FILLER: &str =
        "中文 Preview paragraph with **strong** text and a [link](https://example.com).\n\n";
    while source.len() + FILLER.len() <= target_bytes {
        source.push_str(FILLER);
    }
    source
}

fn measure_cold_source(source: &str) -> Duration {
    let snapshot = snapshot(source, Generation::initial());
    let started = Instant::now();
    PreviewPipeline::new()
        .build(
            &snapshot,
            900,
            600,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    started.elapsed()
}

fn measure_math_source(source: &str, repeats: usize) -> StageSamples {
    let snapshot = snapshot(source, Generation::initial());
    let parser = PreviewParser;
    let builder = RenderTreeBuilder;
    let mut font_system = crate::system_fonts::new_font_system();
    let fonts = FontSelection::resolve(&mut font_system);
    let mut math_engine = MathEngine::new();
    let mut swash_cache = SwashCache::new();

    // Whole-document refresh normally reuses the worker-owned formula
    // caches. Cold first-load cost is reported separately above.
    let (owned, _) = parser.parse_with_metrics(&snapshot).unwrap();
    let tree = builder.build(&owned);
    let _ = layout_document(
        LayoutResources {
            horizontal_offsets: &crate::preview::PreviewHorizontalOffsets::default(),
            font_system: &mut font_system,
            fonts: &fonts,
            math_engine: &mut math_engine,
            image_source: None,
            image_cache: &mut crate::image::DecodedImageCache::default(),
            image_band: (0.0, f32::MAX),
        },
        &tree,
        900,
        1.0,
    );

    let mut samples = StageSamples::default();
    for _ in 0..repeats {
        let total_started = Instant::now();
        let (owned, parse) = parser.parse_with_metrics(&snapshot).unwrap();
        let render_started = Instant::now();
        let tree = builder.build(&owned);
        let render = render_started.elapsed();
        let layout_started = Instant::now();
        let mut layout = layout_document(
            LayoutResources {
                horizontal_offsets: &crate::preview::PreviewHorizontalOffsets::default(),
                font_system: &mut font_system,
                fonts: &fonts,
                math_engine: &mut math_engine,
                image_source: None,
                image_cache: &mut crate::image::DecodedImageCache::default(),
                image_band: (0.0, f32::MAX),
            },
            &tree,
            900,
            1.0,
        );
        let layout_duration = layout_started.elapsed();
        let paint_started = Instant::now();
        paint_document(
            PaintResources {
                font_system: &mut font_system,
                swash_cache: &mut swash_cache,
                math_engine: &mut math_engine,
            },
            &mut layout,
            600,
            0.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            &crate::preview::PreviewHorizontalOffsets::default(),
        )
        .unwrap();
        samples.comrak.push(parse.comrak_parse);
        samples.owned.push(parse.owned_conversion);
        samples.render.push(render);
        samples.layout.push(layout_duration);
        samples.paint.push(paint_started.elapsed());
        samples.total.push(total_started.elapsed());
    }
    samples
}

fn measure_cold_fixture(bytes: usize) -> Duration {
    let source = fixture(bytes);
    let snapshot = snapshot(&source, Generation::initial());
    let started = Instant::now();
    PreviewPipeline::new()
        .build(
            &snapshot,
            900,
            700,
            1.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
        )
        .unwrap();
    started.elapsed()
}

#[derive(Default)]
struct StageSamples {
    comrak: Vec<Duration>,
    owned: Vec<Duration>,
    render: Vec<Duration>,
    layout: Vec<Duration>,
    paint: Vec<Duration>,
    total: Vec<Duration>,
}

fn measure_fixture(bytes: usize, repeats: usize) -> StageSamples {
    let source = fixture(bytes);
    let snapshot = snapshot(&source, Generation::initial());
    let parser = PreviewParser;
    let builder = RenderTreeBuilder;
    let mut font_system = crate::system_fonts::new_font_system();
    let fonts = FontSelection::resolve(&mut font_system);
    let mut math_engine = MathEngine::new();
    let mut swash_cache = SwashCache::new();
    let mut samples = StageSamples::default();

    for _ in 0..repeats {
        let total_started = Instant::now();
        let (owned, parse) = parser.parse_with_metrics(&snapshot).unwrap();
        let render_started = Instant::now();
        let tree = builder.build(&owned);
        let render = render_started.elapsed();
        let layout_started = Instant::now();
        let mut layout = layout_document(
            LayoutResources {
                horizontal_offsets: &crate::preview::PreviewHorizontalOffsets::default(),
                font_system: &mut font_system,
                fonts: &fonts,
                math_engine: &mut math_engine,
                image_source: None,
                image_cache: &mut crate::image::DecodedImageCache::default(),
                image_band: (0.0, f32::MAX),
            },
            &tree,
            900,
            1.0,
        );
        let layout_duration = layout_started.elapsed();
        let paint_started = Instant::now();
        paint_document(
            PaintResources {
                font_system: &mut font_system,
                swash_cache: &mut swash_cache,
                math_engine: &mut math_engine,
            },
            &mut layout,
            700,
            0.0,
            0.0,
            PreviewSelection::default(),
            PreviewTheme::Light,
            &crate::preview::PreviewHorizontalOffsets::default(),
        )
        .unwrap();
        samples.comrak.push(parse.comrak_parse);
        samples.owned.push(parse.owned_conversion);
        samples.render.push(render);
        samples.layout.push(layout_duration);
        samples.paint.push(paint_started.elapsed());
        samples.total.push(total_started.elapsed());
    }
    samples
}

fn fixture(bytes: usize) -> String {
    let seed = include_str!("../../../../../tests/fixtures/performance/typical-note-seed.md");
    let mut source = String::with_capacity(bytes + seed.len());
    while source.len() < bytes {
        source.push_str(seed);
    }
    let mut boundary = bytes;
    while !source.is_char_boundary(boundary) {
        boundary -= 1;
    }
    source.truncate(boundary);
    source
}

fn percentile(samples: &[Duration], percentile: usize) -> Duration {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let index = (sorted.len().saturating_sub(1) * percentile) / 100;
    sorted[index]
}

fn max(samples: &[Duration]) -> Duration {
    samples.iter().copied().max().unwrap_or_default()
}
