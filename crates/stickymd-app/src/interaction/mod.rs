//! Interaction-shell session state and event translation.
//!
//! plan_ref: docs/plan/07_editor_and_ime.md#ime-semantics

mod navigation;
pub mod rules;
mod search;
mod session;
mod words;

pub use search::{ParkedSearch, SearchField, SearchSession};
pub use session::{EditorSession, ImeSignal, SelectionUnit};
