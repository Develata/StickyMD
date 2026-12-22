//! Platform-independent rendering projections for StickyMD.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#owned-ast-projection
//! plan_ref: docs/plan/07_editor_and_ime.md#source-editor
//!
//! `SourceProjection` may duplicate text inside a `cosmic_text::Buffer`, but the
//! duplicate is generation-tagged, replaceable, never persisted, and can never
//! mutate the canonical `DocumentState`.
#![forbid(unsafe_code)]

mod glyph_cache;
pub mod image;
pub mod list_continuation;
mod math;
pub mod math_action;
pub mod math_text;
pub mod preview;
pub mod scroll;
pub mod source;
pub mod system_fonts;
