//! Whole-file publication by path, for files outside the note's own handle: `config.toml` and an
//! export the user placed somewhere.
//!
//! plan_ref: docs/plan/05_document_persistence.md#macos-storage

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use thiserror::Error;

use super::file::{DirectoryHandle, FileObservation, full_sync, rename_path_no_replace};
use super::metadata::keep_metadata;

#[derive(Debug, Error)]
pub enum AtomicPublishError {
    #[error("target and temporary paths must name files in one directory")]
    DifferentDirectories,
    #[error("cannot open the directory: {0}")]
    Directory(io::Error),
    #[error("cannot create the temporary file: {0}")]
    TempCreate(io::Error),
    #[error("cannot write the temporary file: {0}")]
    TempWrite(io::Error),
    #[error("cannot flush the temporary file: {0}")]
    TempFlush(io::Error),
    #[error("cannot replace the target: {0}")]
    Replace(io::Error),
    #[error("cannot flush the directory: {0}")]
    DirectoryFlush(io::Error),
}

struct Site {
    directory: DirectoryHandle,
    target: String,
    temporary: String,
}

fn site(target: &Path, temporary: &Path) -> Result<Site, AtomicPublishError> {
    let parent = target
        .parent()
        .filter(|parent| Some(*parent) == temporary.parent())
        .ok_or(AtomicPublishError::DifferentDirectories)?;
    let name = |path: &Path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .ok_or(AtomicPublishError::DifferentDirectories)
    };
    // The user may reach a destination through a link; only the last component is checked.
    let real = fs::canonicalize(parent).map_err(AtomicPublishError::Directory)?;
    Ok(Site {
        directory: DirectoryHandle::open(&real).map_err(AtomicPublishError::Directory)?,
        target: name(target)?,
        temporary: name(temporary)?,
    })
}

fn write_durably(mut file: &fs::File, bytes: &[u8]) -> Result<(), AtomicPublishError> {
    file.write_all(bytes)
        .map_err(AtomicPublishError::TempWrite)?;
    full_sync(file).map_err(AtomicPublishError::TempFlush)
}

fn publish(
    directory: &DirectoryHandle,
    temporary: &str,
    target: &str,
) -> Result<(), AtomicPublishError> {
    directory
        .replace(temporary, target)
        .map_err(AtomicPublishError::Replace)?;
    directory.sync().map_err(AtomicPublishError::DirectoryFlush)
}

pub fn atomic_publish(
    target: &Path,
    temporary: &Path,
    bytes: &[u8],
) -> Result<(), AtomicPublishError> {
    let site = site(target, temporary)?;
    atomic_publish_in(&site.directory, &site.target, &site.temporary, bytes)
}

/// The same inside a directory already held open, by name.
pub fn atomic_publish_in(
    directory: &DirectoryHandle,
    target: &str,
    temporary: &str,
    bytes: &[u8],
) -> Result<(), AtomicPublishError> {
    let file = directory
        .create_or_truncate(temporary)
        .map_err(AtomicPublishError::TempCreate)?;
    write_durably(&file, bytes)?;
    publish(directory, temporary, target)
}

/// The same for a file that only its owner may read.
pub fn atomic_publish_private_in(
    directory: &DirectoryHandle,
    target: &str,
    temporary: &str,
    bytes: &[u8],
) -> Result<(), AtomicPublishError> {
    let file = directory
        .create_fresh(temporary, true)
        .map_err(AtomicPublishError::TempCreate)?;
    write_durably(&file, bytes)?;
    publish(directory, temporary, target)
}

/// What the publish will replace.
enum Replaced {
    /// No file: nothing, or a link, which says nothing about who may read what it stood for.
    Nothing,
    File(fs::File),
    /// Something that cannot be read, so nothing is known about who may read it.
    Unknown,
}

fn replaced_by_publish(site: &Site) -> Replaced {
    match site.directory.open_read(&site.target) {
        Ok(file) => Replaced::File(file),
        Err(error)
            if error.kind() == io::ErrorKind::NotFound
                || error.raw_os_error() == Some(libc::ELOOP) =>
        {
            Replaced::Nothing
        }
        Err(_) => Replaced::Unknown,
    }
}

/// Fails with `TempCreate(AlreadyExists)` when the name is taken; no other failure leaves a file
/// there. What the user set on the target goes to the temporary, which is then private from its
/// creation, as in a save of the note (plan 08 #macos-export-metadata). The result identifies the
/// file for [`remove_prepared`].
pub fn prepare_temporary_exclusive(
    target: &Path,
    temporary: &Path,
    bytes: &[u8],
) -> Result<FileObservation, AtomicPublishError> {
    let site = site(target, temporary)?;
    let replaced = replaced_by_publish(&site);
    let file = match replaced {
        Replaced::Nothing => site.directory.create_new(&site.temporary),
        Replaced::File(_) | Replaced::Unknown => site.directory.create_private(&site.temporary),
    }
    .map_err(AtomicPublishError::TempCreate)?;
    let prepared = FileObservation::of(&file)
        .map_err(AtomicPublishError::TempCreate)
        .and_then(|created| {
            (&file)
                .write_all(bytes)
                .map_err(AtomicPublishError::TempWrite)?;
            if let Replaced::File(old) = &replaced {
                // What cannot be carried over is given up, never the export.
                let _ = keep_metadata(old, &file);
            }
            full_sync(&file).map_err(AtomicPublishError::TempFlush)?;
            Ok(created)
        });
    if prepared.is_err() {
        let _ = site.directory.remove_own(&site.temporary);
    }
    prepared
}

/// Removes a prepared temporary that is still the file `created` names, also one whose copied ACL
/// forbids to delete it.
pub fn remove_prepared(temporary: &Path, created: FileObservation) -> io::Result<()> {
    let missing = || io::Error::other("the path names no file in a directory");
    let parent = temporary.parent().ok_or_else(missing)?;
    let name = temporary
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(missing)?;
    let directory = DirectoryHandle::open(&fs::canonicalize(parent)?)?;
    let found = FileObservation::of(&directory.open_read(name)?)?;
    if !found.same_file_as(&created) {
        return Err(io::Error::other("another file has the temporary's name"));
    }
    directory.remove_own(name)
}

pub fn publish_prepared(target: &Path, temporary: &Path) -> Result<(), AtomicPublishError> {
    let site = site(target, temporary)?;
    publish(&site.directory, &site.temporary, &site.target)
}

pub fn move_file_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    rename_path_no_replace(from, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::unique_temp_path;

    #[test]
    fn publishing_replaces_the_target_and_consumes_the_temporary() {
        let root = unique_temp_path("atomic");
        fs::create_dir(&root).unwrap();
        let (target, temporary) = (root.join("a.toml"), root.join("a.toml.tmp"));
        fs::write(&target, b"old").unwrap();
        atomic_publish(&target, &temporary, b"new").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert!(!temporary.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_exclusive_temporary_refuses_a_taken_name() {
        let root = unique_temp_path("atomic-exclusive");
        fs::create_dir(&root).unwrap();
        let (target, temporary) = (root.join("a.md"), root.join("a.tmp"));
        fs::write(&temporary, b"taken").unwrap();
        let error = prepare_temporary_exclusive(&target, &temporary, b"x").unwrap_err();
        assert!(matches!(
            error,
            AtomicPublishError::TempCreate(cause) if cause.kind() == io::ErrorKind::AlreadyExists
        ));
        assert_eq!(fs::read(&temporary).unwrap(), b"taken");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn files_in_different_directories_are_refused() {
        assert!(matches!(
            atomic_publish(Path::new("/a/x"), Path::new("/b/x"), b""),
            Err(AtomicPublishError::DifferentDirectories)
        ));
    }
}
