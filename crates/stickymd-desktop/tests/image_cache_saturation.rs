//! The saturated-image-cache cases of the Windows resource runs, replayed through the Preview
//! pipeline: the note they write, scrolled as far and as fast as they scroll it, fills the decoded
//! cache and evicts from it in every default window. The runs themselves cannot read the cache of
//! the process they measure; this is what stands behind the word "saturated" in their names.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#resource-image-saturation

use std::cell::RefCell;
use std::collections::HashSet;

use stickymd_app::config::ViewMode;
use stickymd_core::{DocumentState, LineEnding};
use stickymd_desktop::geometry::{PaneRect, geometry};
use stickymd_render::image::{
    IMAGE_CACHE_BUDGET_BYTES, IMAGE_CACHE_ENTRY_OVERHEAD_BYTES, ImageMetadata, PreviewImageSource,
    inspect_encoded_image,
};
use stickymd_render::preview::{PreviewPipeline, PreviewSelection, PreviewTheme};
use winit::dpi::PhysicalSize;

#[path = "../../../tests/fixtures/performance/image_cache_saturation.rs"]
#[allow(dead_code)]
mod fixture;

const PADDING: &str = include_str!("../../../tests/fixtures/performance/resource-note-seed.md");

/// Physical pixels one wheel notch scrolls (`shell/pointer.rs`), at every scale.
const NOTCH_PIXELS: f32 = 48.0;

/// The note's images, made when they are read, and which of them have been.
#[derive(Default)]
struct Images(RefCell<HashSet<usize>>);

impl Images {
    fn index(destination: &str) -> usize {
        destination
            .strip_prefix(fixture::IMAGE_DIRECTORY)
            .and_then(|name| name.strip_prefix('/')?.strip_suffix(".bmp")?.parse().ok())
            .expect("an image of the fixture")
    }

    fn read(&self) -> usize {
        self.0.borrow().len()
    }
}

impl PreviewImageSource for Images {
    fn inspect(&self, destination: &str) -> Result<Option<ImageMetadata>, String> {
        let image = fixture::image(Self::index(destination));
        inspect_encoded_image(&image)
            .map(Some)
            .map_err(|error| error.to_string())
    }

    fn load(&self, destination: &str) -> Result<Option<Vec<u8>>, String> {
        let index = Self::index(destination);
        self.0.borrow_mut().insert(index);
        Ok(Some(fixture::image(index)))
    }
}

/// Preview's pane in the window a resource case opens: 520 × 680 DIP.
fn pane(mode: ViewMode, scale: f32) -> PaneRect {
    let size = PhysicalSize::new((520.0 * scale) as u32, (680.0 * scale) as u32);
    geometry(mode, size, scale).preview.expect("a Preview pane")
}

/// Scrolls `pane` down by `step` pixels a frame until every image was read or `distance` is behind
/// it; also the offset at which the last image was.
fn replay(pane: PaneRect, scale: f32, step: f32, distance: f32) -> (PreviewPipeline, Option<f32>) {
    let document = DocumentState::loaded(&fixture::note(PADDING), LineEnding::Lf, None);
    let images = Images::default();
    let mut pipeline = PreviewPipeline::new();
    let theme = PreviewTheme::Light;
    let selection = PreviewSelection::default();
    pipeline
        .build_with_image_source(
            &document.snapshot(),
            pane.width,
            pane.height,
            scale,
            0.0,
            selection,
            theme,
            Some(&images),
        )
        .unwrap();
    let mut offset = 0.0;
    while offset < distance {
        offset = (offset + step).min(distance);
        pipeline
            .paint_with_image_source(
                document.snapshot().generation,
                pane.height,
                offset,
                selection,
                theme,
                Some(&images),
            )
            .unwrap();
        if images.read() == fixture::IMAGE_COUNT {
            return (pipeline, Some(offset));
        }
    }
    (pipeline, None)
}

/// Saturated: the cache has evicted, and another image of the same size would evict again. Leaving
/// Preview (`release_document_projection`) then empties it.
fn assert_saturated(mut pipeline: PreviewPipeline, name: &str) {
    let side = fixture::IMAGE_SIDE as usize;
    let one = side * side * 4 + IMAGE_CACHE_ENTRY_OVERHEAD_BYTES;
    let bytes = pipeline.image_cache_bytes();
    let evictions = pipeline.image_cache_counters().evictions;
    assert!(evictions > 0, "{name}: nothing was evicted");
    assert!(bytes <= IMAGE_CACHE_BUDGET_BYTES, "{name}: {bytes}");
    assert!(bytes + one > IMAGE_CACHE_BUDGET_BYTES, "{name}: {bytes}");
    pipeline.release_document_projection();
    assert_eq!(pipeline.image_cache_bytes(), 0, "{name}");
    assert_eq!(pipeline.image_cache_entries(), 0, "{name}");
}

/// The note fits every resource run's size, and no two images are the same.
#[test]
fn the_fixture_is_one_note_of_distinct_images() {
    let note = fixture::note(PADDING);
    assert!((fixture::NOTE_BYTES - 3..=fixture::NOTE_BYTES).contains(&note.len()));
    assert_eq!(note.matches("![](").count(), fixture::IMAGE_COUNT);
    let distinct: HashSet<_> = (0..fixture::IMAGE_COUNT).map(fixture::image).collect();
    assert_eq!(distinct.len(), fixture::IMAGE_COUNT);
    let first = inspect_encoded_image(&fixture::image(0)).unwrap();
    assert_eq!((first.width, first.height), (100, 100));
}

/// At the pace of the runs, the notches of a case pass every image with a quarter to spare, but not
/// with much more. One notch is as many pixels at every scale, so the smallest one, where the
/// images stand in the most rows, needs the most.
fn the_runs_pace_fills_the_cache(mode: ViewMode, notches: u32) {
    let step = fixture::NOTCHES_PER_STEP as f32 * NOTCH_PIXELS;
    let distance = notches as f32 * NOTCH_PIXELS;
    let (pipeline, complete) = replay(pane(mode, 1.0), 1.0, step, distance);
    let needed = complete.expect("every image was read") / NOTCH_PIXELS * 1.25;
    let notches = notches as f32;
    assert!(
        (needed..needed * 1.2).contains(&notches),
        "{mode:?} needs {needed} notches, the runs turn {notches}"
    );
    assert_saturated(pipeline, &format!("{mode:?}"));
}

#[test]
fn the_runs_pace_fills_the_cache_in_preview() {
    the_runs_pace_fills_the_cache(ViewMode::Preview, fixture::PREVIEW_NOTCHES);
}

#[test]
fn the_runs_pace_fills_the_cache_in_split() {
    the_runs_pace_fills_the_cache(ViewMode::Split, fixture::SPLIT_NOTCHES);
}

/// A slow machine draws fewer frames of the same scroll. Even when each jumps four screens, past
/// images it never reads, the cache fills in every default window.
#[test]
fn frames_that_jump_four_screens_still_fill_the_cache() {
    for (mode, notches) in [
        (ViewMode::Preview, fixture::PREVIEW_NOTCHES),
        (ViewMode::Split, fixture::SPLIT_NOTCHES),
    ] {
        for scale in [1.0, 1.5, 2.0] {
            let pane = pane(mode, scale);
            let distance = notches as f32 * NOTCH_PIXELS;
            let (pipeline, complete) = replay(pane, scale, 4.0 * pane.height as f32, distance);
            assert!(complete.is_none(), "some image was jumped over");
            assert_saturated(pipeline, &format!("{mode:?} at {scale}"));
        }
    }
}
