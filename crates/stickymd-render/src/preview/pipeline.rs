//! Stateful native preview pipeline owned by the single preview worker.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#preview-scheduling

use cosmic_text::{FontSystem, SwashCache};
use stickymd_core::{DocumentSnapshot, Generation};

use crate::image::{DecodedImageCache, PreviewImageSource};
use crate::math::{MathEngine, MathEngineCounters};
use crate::source::FontSelection;

use super::layout::{LaidOutDocument, LayoutResources, layout_document};
use super::paint::{PaintResources, PreviewPaintError, paint_document};
use super::{
    PreviewFrame, PreviewParser, PreviewSelection, PreviewTheme, RenderTree, RenderTreeBuilder,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PreviewPipelineCounters {
    pub parses: u64,
    pub render_tree_builds: u64,
    pub layouts: u64,
    pub paints: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PreviewMathCounters {
    pub parse_layout_calls: u64,
    pub rasterizations: u64,
    pub layout_hits: u64,
    pub layout_misses: u64,
    pub layout_evictions: u64,
    pub raster_hits: u64,
    pub raster_misses: u64,
    pub raster_evictions: u64,
}

impl From<MathEngineCounters> for PreviewMathCounters {
    fn from(value: MathEngineCounters) -> Self {
        Self {
            parse_layout_calls: value.parse_layout_calls,
            rasterizations: value.rasterizations,
            layout_hits: value.layout_hits,
            layout_misses: value.layout_misses,
            layout_evictions: value.layout_evictions,
            raster_hits: value.raster_hits,
            raster_misses: value.raster_misses,
            raster_evictions: value.raster_evictions,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PreviewPipelineError {
    #[error(transparent)]
    Parse(#[from] super::PreviewParseError),
    #[error(transparent)]
    Paint(#[from] PreviewPaintError),
    #[error("preview has no current document")]
    NoDocument,
    #[error("preview generation {requested} does not match current {current}")]
    GenerationMismatch {
        requested: Generation,
        current: Generation,
    },
    #[error("preview layout width must be non-zero")]
    InvalidWidth,
}

/// Non-authoritative state kept exclusively on the preview worker thread.
pub struct PreviewPipeline {
    parser: PreviewParser,
    builder: RenderTreeBuilder,
    font_system: FontSystem,
    swash_cache: SwashCache,
    glyph_budget: crate::glyph_cache::GlyphCacheBudget,
    fonts: FontSelection,
    math_engine: MathEngine,
    image_cache: DecodedImageCache,
    image_band: (f32, f32),
    layout_has_image_source: bool,
    tree_has_local_images: bool,
    tree: Option<RenderTree>,
    layout: Option<LaidOutDocument>,
    counters: PreviewPipelineCounters,
    horizontal_offsets: super::PreviewHorizontalOffsets,
    /// The notice bar's height over the viewport's bottom: a document that fits above it does
    /// not scroll (plan 09 #vertical-scrollbars).
    notice_bar_px: f32,
    scroll_target: Option<(super::PreviewScrollTarget, bool)>,
    image_horizontal: super::PreviewHorizontalOffsets,
}

impl Default for PreviewPipeline {
    fn default() -> Self {
        Self::new()
    }
}

impl PreviewPipeline {
    pub fn set_horizontal_offsets(&mut self, offsets: super::PreviewHorizontalOffsets) {
        self.horizontal_offsets = offsets;
    }

    /// The notice bar's height in pixels for the frames painted from now on.
    pub fn set_notice_bar_height(&mut self, notice_bar_px: f32) {
        self.notice_bar_px = notice_bar_px;
    }

    /// Set the placement for the next worker request.
    pub fn set_scroll_target(
        &mut self,
        target: Option<super::PreviewScrollTarget>,
        notice_visible: bool,
    ) {
        self.scroll_target = target.map(|target| (target, notice_visible));
    }

    pub fn new() -> Self {
        let mut font_system = crate::system_fonts::new_font_system();
        super::fonts::configure_code_font(&mut font_system);
        let fonts = FontSelection::resolve(&mut font_system);
        Self {
            parser: PreviewParser,
            builder: RenderTreeBuilder,
            font_system,
            swash_cache: SwashCache::new(),
            glyph_budget: Default::default(),
            fonts,
            math_engine: MathEngine::new(),
            image_cache: DecodedImageCache::default(),
            image_band: (0.0, 0.0),
            layout_has_image_source: false,
            tree_has_local_images: false,
            tree: None,
            layout: None,
            counters: PreviewPipelineCounters::default(),
            horizontal_offsets: super::PreviewHorizontalOffsets::default(),
            notice_bar_px: 0.0,
            image_horizontal: super::PreviewHorizontalOffsets::default(),
            scroll_target: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build(
        &mut self,
        snapshot: &DocumentSnapshot,
        width_px: u32,
        height_px: u32,
        scale: f32,
        scroll_y: f32,
        selection: PreviewSelection,
        theme: PreviewTheme,
    ) -> Result<PreviewFrame, PreviewPipelineError> {
        self.build_with_image_source(
            snapshot, width_px, height_px, scale, scroll_y, selection, theme, None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_with_image_source(
        &mut self,
        snapshot: &DocumentSnapshot,
        width_px: u32,
        height_px: u32,
        scale: f32,
        scroll_y: f32,
        selection: PreviewSelection,
        theme: PreviewTheme,
        image_source: Option<&dyn PreviewImageSource>,
    ) -> Result<PreviewFrame, PreviewPipelineError> {
        if width_px == 0 {
            return Err(PreviewPipelineError::InvalidWidth);
        }
        let owned = self.parser.parse(snapshot)?;
        self.counters.parses = self.counters.parses.saturating_add(1);
        let tree = self.builder.build(&owned);
        self.counters.render_tree_builds = self.counters.render_tree_builds.saturating_add(1);
        self.tree_has_local_images = tree.has_local_images();
        self.tree = Some(tree);
        self.prepare_text_scale(scale);
        let band = self.initial_image_band(scroll_y, height_px, scale);
        self.lay_out(width_px, scale, theme, image_source, band)?;
        self.paint_with_image_source(
            snapshot.generation,
            height_px,
            scroll_y,
            selection,
            theme,
            image_source,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn relayout(
        &mut self,
        generation: Generation,
        width_px: u32,
        height_px: u32,
        scale: f32,
        scroll_y: f32,
        selection: PreviewSelection,
        theme: PreviewTheme,
    ) -> Result<PreviewFrame, PreviewPipelineError> {
        self.relayout_with_image_source(
            generation, width_px, height_px, scale, scroll_y, selection, theme, None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn relayout_with_image_source(
        &mut self,
        generation: Generation,
        width_px: u32,
        height_px: u32,
        scale: f32,
        scroll_y: f32,
        selection: PreviewSelection,
        theme: PreviewTheme,
        image_source: Option<&dyn PreviewImageSource>,
    ) -> Result<PreviewFrame, PreviewPipelineError> {
        if width_px == 0 {
            return Err(PreviewPipelineError::InvalidWidth);
        }
        let current = self
            .tree
            .as_ref()
            .map(|tree| tree.generation)
            .ok_or(PreviewPipelineError::NoDocument)?;
        if current != generation {
            return Err(PreviewPipelineError::GenerationMismatch {
                requested: generation,
                current,
            });
        }
        let normalized_scale = scale.max(0.5);
        if self.layout.as_ref().is_some_and(|layout| {
            layout.generation == generation
                && layout.width_px == width_px
                && layout.scale.to_bits() == normalized_scale.to_bits()
                && layout.theme == theme
                && (!self.tree_has_local_images
                    || self.layout_has_image_source == image_source.is_some())
        }) {
            return self.paint_with_image_source(
                generation,
                height_px,
                scroll_y,
                selection,
                theme,
                image_source,
            );
        }
        self.prepare_text_scale(scale);
        let band = self.initial_image_band(scroll_y, height_px, scale);
        self.lay_out(width_px, scale, theme, image_source, band)?;
        self.paint_with_image_source(
            generation,
            height_px,
            scroll_y,
            selection,
            theme,
            image_source,
        )
    }

    /// Lays the current tree out, with the images around `band`, and installs the result: every
    /// layout goes through here, so what describes it is never left from the one before.
    fn lay_out(
        &mut self,
        width_px: u32,
        scale: f32,
        theme: PreviewTheme,
        image_source: Option<&dyn PreviewImageSource>,
        band: (f32, f32),
    ) -> Result<&LaidOutDocument, PreviewPipelineError> {
        let tree = self.tree.as_ref().ok_or(PreviewPipelineError::NoDocument)?;
        // Layout chunks lease cached image rasters. Drop the prior projection
        // before admitting a replacement so the strict cache budget can evict
        // rasters that are no longer visible instead of mistaking them for
        // still-live memory.
        self.layout = None;
        self.image_band = band;
        self.layout_has_image_source = image_source.is_some();
        self.image_horizontal =
            self.horizontal_offsets
                .for_layout(tree.generation, width_px, scale);
        self.counters.layouts = self.counters.layouts.saturating_add(1);
        Ok(self.layout.insert(layout_document(
            LayoutResources {
                horizontal_offsets: &self.horizontal_offsets,
                font_system: &mut self.font_system,
                fonts: &self.fonts,
                math_engine: &mut self.math_engine,
                image_source,
                image_cache: &mut self.image_cache,
                image_band: band,
            },
            tree,
            width_px,
            scale,
            theme,
        )))
    }

    pub fn paint(
        &mut self,
        generation: Generation,
        height_px: u32,
        scroll_y: f32,
        selection: PreviewSelection,
        theme: PreviewTheme,
    ) -> Result<PreviewFrame, PreviewPipelineError> {
        self.paint_with_image_source(generation, height_px, scroll_y, selection, theme, None)
    }

    pub fn paint_with_image_source(
        &mut self,
        generation: Generation,
        height_px: u32,
        scroll_y: f32,
        selection: PreviewSelection,
        theme: PreviewTheme,
        image_source: Option<&dyn PreviewImageSource>,
    ) -> Result<PreviewFrame, PreviewPipelineError> {
        let current = self
            .layout
            .as_ref()
            .map(|layout| layout.generation)
            .ok_or(PreviewPipelineError::NoDocument)?;
        if current != generation {
            return Err(PreviewPipelineError::GenerationMismatch {
                requested: generation,
                current,
            });
        }
        // The UI may enqueue several wheel events before the previous frame
        // returns. Use the current document extent for lazy-image admission,
        // otherwise an overscroll value can build a band beyond the document
        // while `paint_document` later clamps the visible frame to its bottom.
        let target = self.scroll_target.take();
        let viewport_height = height_px as f32;
        let notice_height = self.notice_bar_px;
        let effective_scroll = |layout: &LaidOutDocument| {
            let end = super::PreviewEnd::new(layout.height_px, viewport_height, notice_height);
            let scroll = end.clamp(scroll_y);
            target.map_or(scroll, |(target, notice_visible)| {
                let visible_height = if notice_visible {
                    (viewport_height - notice_height).max(0.0)
                } else {
                    viewport_height
                };
                end.clamp(
                    layout
                        .projection
                        .aligned_scroll(layout, target, scroll, visible_height),
                )
            })
        };
        let image_source_available = image_source.is_some();
        let needs_image_source_refresh = self.layout_has_image_source != image_source_available;
        // An adapter is always present in production, including text-only notes.
        // Only semantic local-image nodes need band admission or source refresh.
        let image_layout = self.layout.as_ref().expect("current layout checked above");
        let mut effective_scroll_y = effective_scroll(image_layout);
        let horizontal = self.horizontal_offsets.for_layout(
            generation,
            image_layout.width_px,
            image_layout.scale,
        );
        let needs_image_band = self.tree_has_local_images
            && (needs_image_source_refresh
                || (horizontal != self.image_horizontal
                    && image_layout.image_slots.horizontal_changed(
                        &image_layout.blocks,
                        &self.image_horizontal,
                        &horizontal,
                    ))
                || (image_source_available
                    && (effective_scroll_y < self.image_band.0
                        || effective_scroll_y + height_px as f32 > self.image_band.1)));
        let (width, scale) = (image_layout.width_px, image_layout.scale);
        if needs_image_band {
            // A new layout can move an alignment's target out of the band its old place chose; the
            // second pass then takes the images around the new place.
            for second in [false, true] {
                let band = image_band(effective_scroll_y, height_px, scale);
                let fresh_layout = second || self.image_band == (0.0, 0.0);
                let refreshed = (second || !needs_image_source_refresh)
                    && self.layout.as_mut().is_some_and(|layout| {
                        layout.theme == theme
                            && image_source.is_some_and(|source| {
                                layout.image_slots.refresh(
                                    &mut layout.blocks,
                                    source,
                                    &mut self.image_cache,
                                    band,
                                    &horizontal,
                                    fresh_layout,
                                )
                            })
                    });
                if refreshed {
                    self.image_band = band;
                    break;
                }
                let layout = self.lay_out(width, scale, theme, image_source, band)?;
                if target.is_some() {
                    effective_scroll_y = effective_scroll(layout);
                }
                if !image_source_available
                    || (band.0 <= effective_scroll_y
                        && effective_scroll_y + viewport_height <= band.1)
                {
                    break;
                }
            }
        }
        if self
            .layout
            .as_ref()
            .is_some_and(|layout| layout.theme != theme)
        {
            let layout = self.lay_out(width, scale, theme, image_source, self.image_band)?;
            if target.is_some() {
                effective_scroll_y = effective_scroll(layout);
            }
        }
        let layout = self
            .layout
            .as_mut()
            .ok_or(PreviewPipelineError::NoDocument)?;
        self.image_horizontal = horizontal;
        let frame = paint_document(
            PaintResources {
                font_system: &mut self.font_system,
                swash_cache: &mut self.swash_cache,
                math_engine: &mut self.math_engine,
            },
            layout,
            height_px,
            effective_scroll_y,
            self.notice_bar_px,
            selection,
            theme,
            &self.horizontal_offsets,
        )?;
        self.glyph_budget.after_paint(&mut self.swash_cache);
        self.counters.paints = self.counters.paints.saturating_add(1);
        Ok(frame)
    }

    pub const fn counters(&self) -> PreviewPipelineCounters {
        self.counters
    }

    fn initial_image_band(&self, scroll_y: f32, height_px: u32, scale: f32) -> (f32, f32) {
        if self.scroll_target.is_some() {
            // Inspect image dimensions for layout. Admit rasters after resolving the target.
            (0.0, 0.0)
        } else {
            image_band(scroll_y, height_px, scale)
        }
    }

    pub fn math_counters(&self) -> PreviewMathCounters {
        self.math_engine.counters().into()
    }

    pub fn current_generation(&self) -> Option<Generation> {
        self.layout.as_ref().map(|layout| layout.generation)
    }

    pub fn release_raster_caches(&mut self) {
        self.layout = None;
        self.swash_cache = SwashCache::new();
        self.glyph_budget = Default::default();
        self.math_engine.release_rasters();
        self.image_cache.clear();
        self.image_horizontal = Default::default();
    }

    /// Drops every document-sized Preview projection while retaining the
    /// reusable font database and bounded math layout cache.
    ///
    /// Returning to Preview therefore requires a fresh generation-tagged
    /// Build, but Source-only residency no longer scales with the last rendered
    /// Markdown document.
    pub fn release_document_projection(&mut self) {
        self.tree = None;
        self.release_raster_caches();
        self.image_band = (0.0, 0.0);
        self.layout_has_image_source = false;
        self.tree_has_local_images = false;
    }

    fn prepare_text_scale(&mut self, scale: f32) {
        if self
            .layout
            .as_ref()
            .is_some_and(|layout| layout.scale.to_bits() != scale.max(0.5).to_bits())
        {
            // Swash keys include effective font size but do not evict old sizes.
            self.swash_cache = SwashCache::new();
            self.glyph_budget = Default::default();
        }
    }

    pub fn image_cache_bytes(&self) -> usize {
        self.image_cache.bytes()
    }

    pub fn image_cache_entries(&self) -> usize {
        self.image_cache.entry_count()
    }

    pub fn image_cache_counters(&self) -> crate::image::ImageCacheCounters {
        self.image_cache.counters()
    }
}

fn image_band(scroll_y: f32, height_px: u32, scale: f32) -> (f32, f32) {
    // Keep at least one viewport predecoded on either side. A fixed 300 px
    // margin refreshed the image band every few wheel events on the default
    // 680 px window. Stable geometry now avoids relayout; the admission margin
    // remains unchanged so small scrolls also avoid unnecessary image reads.
    let margin = (300.0 * scale.max(0.5)).max(height_px as f32);
    (
        (scroll_y - margin).max(0.0),
        scroll_y + height_px as f32 + margin,
    )
}

#[cfg(test)]
#[path = "pipeline/audit_tests.rs"]
mod audit_tests;

#[cfg(test)]
#[path = "pipeline/resource_tests.rs"]
mod resource_tests;

#[cfg(test)]
#[path = "pipeline/image_refresh_tests.rs"]
mod image_refresh_tests;

#[cfg(test)]
#[path = "pipeline/text_reuse_tests.rs"]
mod text_reuse_tests;

#[cfg(test)]
#[path = "pipeline/display_math_flow_tests.rs"]
mod display_math_flow_tests;

#[cfg(test)]
#[path = "pipeline/inline_wrap_tests.rs"]
mod inline_wrap_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod horizontal_tests;

#[cfg(test)]
mod copy_rail_tests;
