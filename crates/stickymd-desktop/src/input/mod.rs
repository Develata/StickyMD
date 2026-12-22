//! Input decisions that need no window: the Esc order, the key table and the click count.
//!
//! plan_ref: docs/plan/09_windows_shell.md#dock-auto-hide
//! plan_ref: docs/plan/03_system_architecture.md#shared-crates

mod clicks;
mod escape;
mod keymap;

pub use clicks::ClickCounter;
pub use escape::{EscapeAction, EscapeContext, escape_action, is_escape};
pub use keymap::{ClipboardAlias, KeyCommand, Keymap, WindowKey, ZoomCommand};
