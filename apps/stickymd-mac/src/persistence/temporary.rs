//! What a save writes before it publishes: the fixed temporary, complete and durable.
//!
//! A temporary left by an earlier save may be the only whole copy of the note, so it is neither
//! emptied nor removed. The new text is made durable under a second name and then takes its place
//! in one step.
//!
//! plan_ref: docs/plan/05_document_persistence.md#leftover-temporary

use std::fs::File;
use std::io::{self, Write};

use crate::platform::macos::file::{DirectoryHandle, full_sync};
use crate::platform::macos::metadata::keep_metadata;

use super::storage::{NOTE_NAME, TEMPORARY_NAME};

/// Where the new text waits while a leftover temporary is there. Never read back.
const STAGING_NAME: &str = "note.md.tmp.new";

/// The publish puts a new file in the note's place, so what the user set on the note goes to the
/// temporary first (plan 05). With a note there, the temporary is private from its creation: the
/// new text is at no time open to more users than the old.
pub(super) fn write_temporary(directory: &DirectoryHandle, bytes: &[u8]) -> io::Result<()> {
    write_temporary_with(directory, bytes, || Ok(()))
}

/// `step` runs after each step that leaves the staged text in a new state; its error is the
/// step's failure.
fn write_temporary_with(
    directory: &DirectoryHandle,
    bytes: &[u8],
    step: impl FnMut() -> io::Result<()>,
) -> io::Result<()> {
    // `Some(None)`: something is at the name that cannot be read, so nothing is known about who
    // may read it.
    let replaced = match directory.open_read(NOTE_NAME) {
        Ok(note) => Some(Some(note)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(_) => Some(None),
    };
    let private = replaced.is_some();
    let temporary = match directory.open_own(TEMPORARY_NAME) {
        Ok(_) => replace_leftover(directory, bytes, private, step)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // Exclusive: a file that appeared since is not this save's to replace.
            let mut fresh = if private {
                directory.create_private(TEMPORARY_NAME)
            } else {
                directory.create_new(TEMPORARY_NAME)
            }?;
            fresh.write_all(bytes)?;
            fresh
        }
        Err(error) => return Err(error),
    };
    if let Some(Some(note)) = &replaced {
        // What cannot be carried over is given up, never the save: every failure leaves the new
        // file with less access than the old one, not more.
        let _ = keep_metadata(note, &temporary);
    }
    full_sync(&temporary)
}

/// The staged file, durable and now at the temporary's name. On failure the leftover is untouched.
fn replace_leftover(
    directory: &DirectoryHandle,
    bytes: &[u8],
    private: bool,
    mut step: impl FnMut() -> io::Result<()>,
) -> io::Result<File> {
    let mut staged = directory.create_fresh(STAGING_NAME, private)?;
    let placed = (|| {
        step()?;
        staged.write_all(bytes)?;
        step()?;
        full_sync(&staged)?;
        step()?;
        directory.replace_own(STAGING_NAME, TEMPORARY_NAME)
    })();
    if let Err(error) = placed {
        let _ = directory.remove_own(STAGING_NAME);
        // The directory took the staged file, so a missing name is not the directory's own end,
        // which is what a caller takes `NotFound` for.
        return Err(if error.kind() == io::ErrorKind::NotFound {
            io::Error::other("a temporary file of this save disappeared")
        } else {
            error
        });
    }
    Ok(staged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::unique_temp_path;
    use std::fs;
    use std::path::PathBuf;

    fn fixture(label: &str) -> (PathBuf, DirectoryHandle) {
        let root = unique_temp_path(label);
        fs::create_dir(&root).unwrap();
        let handle = DirectoryHandle::open(&root).unwrap();
        (root, handle)
    }

    /// The note is missing, so the leftover is the only copy: whichever step fails, it is whole.
    #[test]
    fn a_leftover_temporary_stays_whole_until_the_new_text_is_durable() {
        let (root, handle) = fixture("temporary-leftover");
        let whole = || assert_eq!(fs::read(root.join(TEMPORARY_NAME)).unwrap(), b"only copy");
        fs::write(root.join(TEMPORARY_NAME), b"only copy").unwrap();
        for failing in 1..=3 {
            let mut steps = 0;
            let result = write_temporary_with(&handle, b"newer text", || {
                whole();
                steps += 1;
                if steps == failing {
                    Err(io::Error::from(io::ErrorKind::StorageFull))
                } else {
                    Ok(())
                }
            });
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::StorageFull);
            whole();
            assert!(!root.join(STAGING_NAME).exists());
        }
        write_temporary_with(&handle, b"newer text", || {
            whole();
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(root.join(TEMPORARY_NAME)).unwrap(), b"newer text");
        assert!(!root.join(STAGING_NAME).exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn what_a_crash_left_at_the_second_name_is_overwritten() {
        let (root, handle) = fixture("temporary-staging");
        fs::write(root.join(TEMPORARY_NAME), b"older").unwrap();
        fs::write(root.join(STAGING_NAME), b"half of a longer te").unwrap();
        write_temporary(&handle, b"new").unwrap();
        assert_eq!(fs::read(root.join(TEMPORARY_NAME)).unwrap(), b"new");
        assert!(!root.join(STAGING_NAME).exists());
        fs::remove_dir_all(root).unwrap();
    }

    /// `NotFound` would send the caller to recreate the directory, perhaps another one by now.
    #[test]
    fn a_name_that_disappears_is_not_reported_as_a_missing_directory() {
        for vanishing in [TEMPORARY_NAME, STAGING_NAME] {
            let (root, handle) = fixture("temporary-vanishing");
            fs::write(root.join(TEMPORARY_NAME), b"older").unwrap();
            let mut steps = 0;
            let error = write_temporary_with(&handle, b"new", || {
                steps += 1;
                if steps == 3 {
                    fs::remove_file(root.join(vanishing)).unwrap();
                }
                Ok(())
            })
            .unwrap_err();
            assert_ne!(error.kind(), io::ErrorKind::NotFound);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn without_a_leftover_the_second_name_is_not_used() {
        let (root, handle) = fixture("temporary-plain");
        write_temporary_with(&handle, b"text", || panic!("nothing is staged")).unwrap();
        assert_eq!(fs::read(root.join(TEMPORARY_NAME)).unwrap(), b"text");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_file_with_another_name_is_refused_and_kept() {
        let (root, handle) = fixture("temporary-linked");
        fs::write(root.join("theirs"), b"theirs").unwrap();
        for name in [TEMPORARY_NAME, STAGING_NAME] {
            fs::write(root.join(TEMPORARY_NAME), b"older").unwrap();
            fs::write(root.join(STAGING_NAME), b"other").unwrap();
            fs::remove_file(root.join(name)).unwrap();
            fs::hard_link(root.join("theirs"), root.join(name)).unwrap();
            write_temporary(&handle, b"new").unwrap_err();
            assert_eq!(fs::read(root.join("theirs")).unwrap(), b"theirs");
            assert_eq!(fs::read(root.join(name)).unwrap(), b"theirs");
            let (other, kept) = if name == TEMPORARY_NAME {
                (STAGING_NAME, b"other")
            } else {
                (TEMPORARY_NAME, b"older")
            };
            assert_eq!(fs::read(root.join(other)).unwrap(), kept);
            fs::remove_file(root.join(name)).unwrap();
        }
        fs::remove_dir_all(root).unwrap();
    }
}
