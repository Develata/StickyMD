//! Native Markdown preview projection.
//!
//! plan_ref: docs/plan/06_markdown_math_rendering.md#owned-ast-projection
//!
//! Every value in this module is derived from an immutable `DocumentSnapshot`.
//! No preview type exposes a source mutation or persistence API.

mod copy;
mod copy_rail;
mod end_room;
mod export;
mod fonts;
mod horizontal;
mod image_layout;
mod image_requests;
mod image_resources;
mod inline_text_layout;
mod layout;
mod link_path;
mod math_layout;
mod model;
mod paint;
mod parser;
mod pipeline;
mod render_tree;
mod scroll;
mod selection;
mod semantic_conversion;
mod source_map;
mod table_layout;
mod text_layout;

pub use copy::PreviewCopyError;
pub use copy_rail::{COPY_RAIL_WIDTH_DIP, PreviewCopyRail};
pub use end_room::PreviewEnd;
pub use export::{
    ExportProjectionError, ImageOccurrence, ImageRewrite, collect_image_occurrences,
    rewrite_image_occurrences,
};
pub use link_path::{RefusedLinkPath, decode_local_path, relative_link_path};
pub use model::{
    BlockNode, CodeBlockNode, ImageKind, InlineNode, LinkKind, ListItem, ListNode, MathNode,
    OwnedDocumentTree, SourceRange, TableAlignment, TableCell, TableNode, TableRow,
};
pub use paint::{PreviewFrame, PreviewPaintError, PreviewTheme};
pub(crate) use parser::markdown_options;
pub use parser::{
    DestinationDecodeError, MAX_OWNED_NODES, MAX_PARSE_DEPTH, MAX_PREVIEW_SOURCE_BYTES,
    PreviewParseError, PreviewParseMetrics, PreviewParser, classify_link, decode_destination,
};
pub use pipeline::{
    PreviewMathCounters, PreviewPipeline, PreviewPipelineCounters, PreviewPipelineError,
};
pub use render_tree::{
    RenderBlock, RenderBlockKind, RenderSpan, RenderStyle, RenderTable, RenderTableRow, RenderTree,
    RenderTreeBuilder, SpanAction,
};
pub use scroll::PreviewScrollTarget;
pub use selection::{PreviewRect, PreviewSelection, PreviewTextBox, PreviewTextIndex};
pub use semantic_conversion::{
    MathDelimiterConversion, SemanticConversionError, convert_latex_math_delimiters,
};
pub(crate) use semantic_conversion::{
    convert_parsed_latex_math_delimiters, trimmed_math_literal, validate_scope,
};
use source_map::SourceMap;

pub use horizontal::{PreviewBlockId, PreviewHorizontalOffsets, PreviewHorizontalTarget};
