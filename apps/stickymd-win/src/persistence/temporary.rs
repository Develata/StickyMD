//! What a save writes before it publishes: the fixed temporary, complete and flushed.
//!
//! A temporary left by an earlier save may be the only whole copy of the note, so it is neither
//! emptied nor removed. The new text is flushed under a second name and then takes its place in
//! one step.
//!
//! plan_ref: docs/plan/05_document_persistence.md#leftover-temporary

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::platform::windows::atomic_file::{
    AtomicPublishError, create_new_temporary, open_fixed_temporary, require_own_temporary,
    write_and_flush,
};

/// Writing is split from publishing so that the final fingerprint check comes after the expensive
/// encoding, write and flush, immediately before the replacement.
pub(super) fn write_temporary(temporary: &Path, bytes: &[u8]) -> Result<(), AtomicPublishError> {
    write_temporary_with(temporary, bytes, || Ok(()))
}

/// `step` runs after each step that leaves the staged text in a new state; its error is the
/// step's failure.
fn write_temporary_with(
    temporary: &Path,
    bytes: &[u8],
    mut step: impl FnMut() -> io::Result<()>,
) -> Result<(), AtomicPublishError> {
    match create_new_temporary(temporary) {
        Ok(file) => return write_and_flush(file, bytes),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(AtomicPublishError::TempCreate(error)),
    }
    require_own_temporary(temporary)?;
    let staging = staging_path(temporary);
    let staged = open_fixed_temporary(&staging)?;
    let placed = (|| {
        step().map_err(AtomicPublishError::TempWrite)?;
        write_and_flush(staged, bytes)?;
        step().map_err(AtomicPublishError::TempFlush)?;
        // Replaces the name in one step; on failure the leftover keeps it.
        fs::rename(&staging, temporary).map_err(AtomicPublishError::TempReplace)
    })();
    if placed.is_err() {
        let _ = fs::remove_file(&staging);
    }
    placed
}

/// Where the new text waits while a leftover temporary is there. Never read back.
fn staging_path(temporary: &Path) -> PathBuf {
    let mut name = temporary.as_os_str().to_owned();
    name.push(".new");
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::unique_temp_path;

    fn fixture(label: &str) -> (PathBuf, PathBuf) {
        let root = unique_temp_path(label);
        fs::create_dir(&root).unwrap();
        let temporary = root.join("note.md.tmp");
        (root, temporary)
    }

    /// The note is missing, so the leftover is the only copy: whichever step fails, it is whole.
    #[test]
    fn a_leftover_temporary_stays_whole_until_the_new_text_is_durable() {
        let (root, temporary) = fixture("temporary-leftover");
        let staging = root.join("note.md.tmp.new");
        let whole = || assert_eq!(fs::read(&temporary).unwrap(), b"only copy");
        fs::write(&temporary, b"only copy").unwrap();
        for failing in 1..=2 {
            let mut steps = 0;
            let result = write_temporary_with(&temporary, b"newer text", || {
                whole();
                steps += 1;
                if steps == failing {
                    Err(io::Error::from(io::ErrorKind::StorageFull))
                } else {
                    Ok(())
                }
            });
            assert!(matches!(
                result,
                Err(AtomicPublishError::TempWrite(_) | AtomicPublishError::TempFlush(_))
            ));
            whole();
            assert!(!staging.exists());
        }
        write_temporary_with(&temporary, b"newer text", || {
            whole();
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(&temporary).unwrap(), b"newer text");
        assert!(!staging.exists());
        fs::remove_dir_all(root).unwrap();
    }

    /// Another program has the leftover open and lets no one replace it: the save fails, and what
    /// it would have replaced stays.
    #[test]
    fn a_leftover_that_cannot_be_replaced_fails_the_save_and_stays() {
        use std::os::windows::fs::OpenOptionsExt;
        const SHARE_READ: u32 = 0x0000_0001;
        let (root, temporary) = fixture("temporary-held");
        fs::write(&temporary, b"only copy").unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ)
            .open(&temporary)
            .unwrap();
        assert!(matches!(
            write_temporary(&temporary, b"new"),
            Err(AtomicPublishError::TempReplace(_))
        ));
        assert_eq!(fs::read(&temporary).unwrap(), b"only copy");
        assert!(!staging_path(&temporary).exists());
        drop(held);
        write_temporary(&temporary, b"new").unwrap();
        assert_eq!(fs::read(&temporary).unwrap(), b"new");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn what_a_crash_left_at_the_second_name_is_overwritten() {
        let (root, temporary) = fixture("temporary-staging");
        fs::write(&temporary, b"older").unwrap();
        fs::write(staging_path(&temporary), b"half of a longer te").unwrap();
        write_temporary(&temporary, b"new").unwrap();
        assert_eq!(fs::read(&temporary).unwrap(), b"new");
        assert!(!staging_path(&temporary).exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn without_a_leftover_the_second_name_is_not_used() {
        let (root, temporary) = fixture("temporary-plain");
        write_temporary_with(&temporary, b"text", || panic!("nothing is staged")).unwrap();
        assert_eq!(fs::read(&temporary).unwrap(), b"text");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_file_with_another_name_is_refused_and_kept() {
        let (root, temporary) = fixture("temporary-linked");
        let theirs = root.join("theirs");
        fs::write(&theirs, b"theirs").unwrap();
        let staging = staging_path(&temporary);
        for (name, other, kept) in [
            (&temporary, &staging, b"other"),
            (&staging, &temporary, b"older"),
        ] {
            fs::write(&temporary, b"older").unwrap();
            fs::write(&staging, b"other").unwrap();
            fs::remove_file(name).unwrap();
            fs::hard_link(&theirs, name).unwrap();
            assert!(matches!(
                write_temporary(&temporary, b"new"),
                Err(AtomicPublishError::UnsafeTemporary { links: 2, .. })
            ));
            assert_eq!(fs::read(&theirs).unwrap(), b"theirs");
            assert_eq!(fs::read(name).unwrap(), b"theirs");
            assert_eq!(fs::read(other).unwrap(), kept);
            fs::remove_file(name).unwrap();
        }
        fs::remove_dir_all(root).unwrap();
    }
}
