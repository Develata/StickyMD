//! The optimistic-concurrency rule of a guarded save, independent of how a host observes the disk.
//!
//! plan_ref: docs/plan/05_document_persistence.md#external-change-conflict

use stickymd_core::ExternalFileState;

use crate::ports::PersistMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishVerdict {
    /// Nothing is at the canonical path and nothing was expected there.
    PublishNew,
    /// The canonical file is the one this save was based on.
    ReplaceExisting,
    /// Anything else: nothing may be published.
    Conflict,
}

/// Decides a save from the final observation made right before publishing: it replaces only
/// what its mode names. A too-large file has no fingerprint, so only `StillTooLarge` of the same
/// length matches it.
pub fn guarded_publish_verdict(observed: &ExternalFileState, mode: PersistMode) -> PublishVerdict {
    if PersistMode::expecting(observed) != mode {
        PublishVerdict::Conflict
    } else if matches!(observed, ExternalFileState::Missing) {
        PublishVerdict::PublishNew
    } else {
        PublishVerdict::ReplaceExisting
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stickymd_core::{ExternalFileFact, LineEnding, hash_bytes};

    fn present(text: &str) -> ExternalFileState {
        ExternalFileState::Present(ExternalFileFact {
            fingerprint: hash_bytes(text.as_bytes()),
            text: text.into(),
            line_ending: LineEnding::Lf,
            durable_len: text.len(),
        })
    }

    fn invalid_of(fingerprint: stickymd_core::DiskFingerprint) -> ExternalFileState {
        ExternalFileState::InvalidUtf8 { fingerprint }
    }

    #[test]
    fn every_observed_state_against_every_expectation() {
        let known = hash_bytes(b"known");
        let other = hash_bytes(b"other");
        let invalid = ExternalFileState::InvalidUtf8 { fingerprint: known };
        let too_large = ExternalFileState::TooLarge { bytes: 9 };
        let rows = [
            (ExternalFileState::Missing, None, PublishVerdict::PublishNew),
            (
                ExternalFileState::Missing,
                Some(known),
                PublishVerdict::Conflict,
            ),
            (present("known"), None, PublishVerdict::Conflict),
            (
                present("known"),
                Some(known),
                PublishVerdict::ReplaceExisting,
            ),
            (present("known"), Some(other), PublishVerdict::Conflict),
            (invalid.clone(), None, PublishVerdict::Conflict),
            (
                invalid.clone(),
                Some(known),
                PublishVerdict::ReplaceExisting,
            ),
            (invalid, Some(other), PublishVerdict::Conflict),
            (too_large.clone(), None, PublishVerdict::Conflict),
            (too_large.clone(), Some(known), PublishVerdict::Conflict),
        ];
        for (observed, expected, verdict) in rows {
            assert_eq!(
                guarded_publish_verdict(&observed, PersistMode::Guarded { expected }),
                verdict,
                "{observed:?} against {expected:?}"
            );
        }
        // Only the length of a too large file can be compared.
        let states = [
            ExternalFileState::Missing,
            present("known"),
            invalid_of(known),
            too_large,
        ];
        for observed in states {
            for bytes in [8, 9] {
                let replaces = matches!(observed, ExternalFileState::TooLarge { bytes: 9 });
                assert_eq!(
                    guarded_publish_verdict(&observed, PersistMode::StillTooLarge { bytes }),
                    if replaces && bytes == 9 {
                        PublishVerdict::ReplaceExisting
                    } else {
                        PublishVerdict::Conflict
                    },
                    "{observed:?} against {bytes}"
                );
            }
        }
    }
}
