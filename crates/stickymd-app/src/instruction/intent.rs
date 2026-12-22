//! Typed editor, persistence, Preview, and native-window instructions.
//!
//! plan_ref: docs/plan/03_system_architecture.md#instruction-interface

use stickymd_core::{EditKind, Generation, Selection};
use stickymd_render::preview::SpanAction;

use crate::config::{ContentZoomPercent, ThemeMode, ViewMode};
use crate::line_shift::LineShift;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LiteralSearchOptions {
    pub case_sensitive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppIntent {
    /// `inserted` replaces `selection`. What a deletion key takes away is `Delete`.
    Edit {
        expected_generation: Generation,
        selection: Selection,
        inserted: String,
        kind: EditKind,
        timestamp_ms: u64,
    },
    /// A deletion key: `range` goes. `selection` is the user's own, a caret when the key found what
    /// to delete beside it: undo restores that, not the range, and one caret's deletions group.
    Delete {
        expected_generation: Generation,
        range: std::ops::Range<usize>,
        selection: Selection,
        kind: EditKind,
        timestamp_ms: u64,
    },
    Undo,
    Redo,
    CopySelection {
        expected_generation: Generation,
        selection: Selection,
    },
    CutSelection {
        expected_generation: Generation,
        selection: Selection,
        timestamp_ms: u64,
    },
    PasteClipboard {
        expected_generation: Generation,
        selection: Selection,
        timestamp_ms: u64,
    },
    /// Converts Comrak-recognized `\\(...\\)` / `\\[...\\]` nodes as one
    /// canonical edit. Source and Split may scope the operation to a non-empty
    /// selection; Preview always requests the whole document.
    ConvertLatexMathDelimiters {
        expected_generation: Generation,
        selection: Selection,
        scope_to_selection: bool,
        timestamp_ms: u64,
    },
    ReplaceLiteralMatch {
        expected_generation: Generation,
        range: std::ops::Range<usize>,
        query: String,
        replacement: String,
        options: LiteralSearchOptions,
        timestamp_ms: u64,
    },
    /// `selection` is the user's selection: the undo step restores it.
    ReplaceAllLiteral {
        expected_generation: Generation,
        selection: Selection,
        query: String,
        replacement: String,
        options: LiteralSearchOptions,
        timestamp_ms: u64,
    },
    /// Indents or outdents every line `selection` touches; the selected text stays selected.
    ShiftLines {
        expected_generation: Generation,
        selection: Selection,
        shift: LineShift,
        timestamp_ms: u64,
    },
    /// Enter: a line break, the next marker in a list item, or the end of the list in an empty one
    /// (plan 07 #common-editing).
    InsertNewline {
        expected_generation: Generation,
        selection: Selection,
        timestamp_ms: u64,
    },
    /// Clipboard-only projection effect. It never reads or mutates canonical
    /// document text and is used by read-only Preview selection.
    WriteClipboard {
        text: String,
    },
}

impl AppIntent {
    /// Whether carrying this out may change the note. A frozen note refuses these, whoever asks
    /// (`AppSession::dispatch`).
    pub const fn edits_note(&self) -> bool {
        match self {
            Self::Edit { .. }
            | Self::Delete { .. }
            | Self::Undo
            | Self::Redo
            | Self::CutSelection { .. }
            | Self::PasteClipboard { .. }
            | Self::ConvertLatexMathDelimiters { .. }
            | Self::ReplaceLiteralMatch { .. }
            | Self::ReplaceAllLiteral { .. }
            | Self::ShiftLines { .. }
            | Self::InsertNewline { .. } => true,
            Self::CopySelection { .. } | Self::WriteClipboard { .. } => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveReason {
    Manual,
    FocusLoss,
}

/// Non-editor instructions emitted by the shell. Persistence and lifecycle
/// coordination consume these before any execution-domain request is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistenceIntent {
    SaveNow(SaveReason),
    Export,
    ResolvePrimary,
    ResolveSecondary,
}

/// Read-only Preview instructions emitted by the interaction shell.
///
/// Preview instructions never mutate canonical Markdown text. Link targets
/// still pass through Flow Coordination before the host's launcher is called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewIntent {
    SetViewMode(ViewMode),
    Activate(SpanAction),
}

/// Durable and preview-only window preference instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowPreferenceIntent {
    SetTheme(ThemeMode),
    PreviewOpacity(u8),
    CommitOpacity(u8),
    SetAlwaysOnTop(bool),
    SetContentZoom(ContentZoomPercent),
    SetSplitScrollSync(bool),
}

/// Platform gestures requested by shell hit testing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowPlatformIntent {
    RequestDrag,
    RequestResize(WindowResizeEdge),
}

/// Platform-neutral resize edge/corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowResizeEdge {
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
}
