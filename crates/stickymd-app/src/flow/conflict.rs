//! The one conflict between the local text and the file, and whether its answer is being carried
//! out. A choice is a state of its conflict, so none can outlive the conflict it was made on.
//!
//! plan_ref: docs/plan/04_runtime_state_model.md#conflict-state

use stickymd_core::{ExternalFileState, FileConflict};

use crate::ports::PersistMode;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) enum ConflictState {
    #[default]
    None,
    /// Waits for the user's answer.
    Open(FileConflict),
    /// "Keep local" from the choice until its save is settled, over the version of this conflict.
    KeepingLocal(FileConflict),
}

impl ConflictState {
    pub(super) const fn conflict(&self) -> Option<&FileConflict> {
        match self {
            Self::None => None,
            Self::Open(conflict) | Self::KeepingLocal(conflict) => Some(conflict),
        }
    }

    /// Takes in the conflict as last observed. The same version reported again leaves the choice
    /// standing; another version asks again.
    pub(super) fn observe(&mut self, conflict: FileConflict) {
        let stands = self.keep_local_mode() == Some(PersistMode::expecting(&conflict.external));
        *self = if stands {
            Self::KeepingLocal(conflict)
        } else {
            Self::Open(conflict)
        };
    }

    /// Chooses "keep local": the mode of the save that carries it out, `None` without a conflict.
    pub(super) fn keep_local(&mut self) -> Option<PersistMode> {
        *self = match std::mem::take(self) {
            Self::None => Self::None,
            Self::Open(conflict) | Self::KeepingLocal(conflict) => Self::KeepingLocal(conflict),
        };
        self.keep_local_mode()
    }

    /// The save of the choice ended without resolving the conflict, which waits again.
    pub(super) fn reopen(&mut self) {
        *self = match std::mem::take(self) {
            Self::None => Self::None,
            Self::Open(conflict) | Self::KeepingLocal(conflict) => Self::Open(conflict),
        };
    }

    /// The mode of the save that keeps the local text, while that choice stands.
    pub(super) fn keep_local_mode(&self) -> Option<PersistMode> {
        match self {
            Self::KeepingLocal(conflict) => Some(PersistMode::expecting(&conflict.external)),
            Self::None | Self::Open(_) => None,
        }
    }

    /// Whether the local text is the user's to decide about, dirty or not: they chose to keep it,
    /// or are asked to choose between it and readable text.
    pub(super) const fn holds_text(&self) -> bool {
        match self {
            Self::None => false,
            Self::Open(conflict) => matches!(conflict.external, ExternalFileState::Present(_)),
            Self::KeepingLocal(_) => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ConflictState;
    use crate::ports::PersistMode;
    use stickymd_core::{ExternalFileState, FileConflict, Generation};

    fn too_large(bytes: u64) -> FileConflict {
        FileConflict {
            external: ExternalFileState::TooLarge { bytes },
            detected_at_generation: Generation::initial(),
            previous_disk_fingerprint: None,
        }
    }

    /// The choice covers one version: it stands while that version is reported again, and ends
    /// with another one, with its save, and with the conflict.
    #[test]
    fn a_choice_lasts_as_long_as_the_version_it_was_made_on() {
        let mut state = ConflictState::default();
        assert_eq!(state.keep_local(), None);
        state.reopen();
        assert_eq!(state, ConflictState::None);

        state.observe(too_large(20));
        assert_eq!(state.keep_local_mode(), None);
        let chosen = Some(PersistMode::StillTooLarge { bytes: 20 });
        assert_eq!(state.keep_local(), chosen);
        assert_eq!(state.keep_local(), chosen);

        let mut again = too_large(20);
        again.detected_at_generation = Generation::initial().checked_next().unwrap();
        state.observe(again.clone());
        assert_eq!(state, ConflictState::KeepingLocal(again));

        state.observe(too_large(21));
        assert_eq!(state, ConflictState::Open(too_large(21)));

        assert!(state.keep_local().is_some());
        state.reopen();
        assert_eq!(state, ConflictState::Open(too_large(21)));
    }

    #[test]
    fn unreadable_content_holds_the_text_only_once_it_is_chosen() {
        let mut state = ConflictState::default();
        assert!(!state.holds_text());
        state.observe(too_large(20));
        assert!(!state.holds_text());
        state.keep_local();
        assert!(state.holds_text());
    }
}
