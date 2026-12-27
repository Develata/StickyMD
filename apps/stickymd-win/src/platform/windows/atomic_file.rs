//! Flush-before-publish atomic file replacement primitives.
//!
//! plan_ref: docs/plan/05_document_persistence.md#atomic-save

use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use thiserror::Error;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    DELETE, FILE_GENERIC_READ, FILE_RENAME_INFO, FileRenameInfo, FlushFileBuffers,
    MOVEFILE_WRITE_THROUGH, MoveFileExW, REPLACE_FILE_FLAGS, ReplaceFileW,
    SetFileInformationByHandle,
};
use windows::core::PCWSTR;

use super::file_identity::observe_open_file;

const ERROR_UNABLE_TO_REMOVE_REPLACED: u32 = 1175;
const ERROR_UNABLE_TO_MOVE_REPLACEMENT: u32 = 1176;
const ERROR_UNABLE_TO_MOVE_REPLACEMENT_2: u32 = 1177;
const FILE_ATTRIBUTE_REPARSE_POINT_VALUE: u32 = 0x400;
const FILE_FLAG_OPEN_REPARSE_POINT_VALUE: u32 = 0x0020_0000;
const SHARE_READ: u32 = 0x0000_0001;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceFailureKind {
    Unclassified,
    UnableToRemoveReplaced,
    UnableToMoveReplacement,
    PartialMutation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtomicStage {
    BeforeTempCreate,
    BeforeTempWrite,
    AfterTempWrite,
    AfterTempFlush,
    BeforeReplace,
}

pub const fn classify_replace_error(code: u32) -> ReplaceFailureKind {
    match code {
        ERROR_UNABLE_TO_REMOVE_REPLACED => ReplaceFailureKind::UnableToRemoveReplaced,
        ERROR_UNABLE_TO_MOVE_REPLACEMENT => ReplaceFailureKind::UnableToMoveReplacement,
        ERROR_UNABLE_TO_MOVE_REPLACEMENT_2 => ReplaceFailureKind::PartialMutation,
        _ => ReplaceFailureKind::Unclassified,
    }
}

/// Publish complete bytes through a fixed same-directory temporary file.
///
/// Existing targets use `ReplaceFileW(..., flags=0)`. A failed replacement is
/// never followed by a blind fallback; the temporary file remains as evidence.
pub fn atomic_publish(
    target: &Path,
    temporary: &Path,
    bytes: &[u8],
) -> Result<(), AtomicPublishError> {
    atomic_publish_with_observer(target, temporary, bytes, |_| Ok(()))
}

pub(crate) fn atomic_publish_with_observer<F>(
    target: &Path,
    temporary: &Path,
    bytes: &[u8],
    mut observe: F,
) -> Result<(), AtomicPublishError>
where
    F: FnMut(AtomicStage) -> std::io::Result<()>,
{
    if target.parent() != temporary.parent() {
        return Err(AtomicPublishError::DifferentDirectories);
    }

    observe(AtomicStage::BeforeTempCreate).map_err(|source| AtomicPublishError::Injected {
        stage: AtomicStage::BeforeTempCreate,
        source,
    })?;
    let mut file = open_fixed_temporary(temporary)?;
    observe(AtomicStage::BeforeTempWrite).map_err(|source| AtomicPublishError::Injected {
        stage: AtomicStage::BeforeTempWrite,
        source,
    })?;
    file.write_all(bytes)
        .map_err(AtomicPublishError::TempWrite)?;
    observe(AtomicStage::AfterTempWrite).map_err(|source| AtomicPublishError::Injected {
        stage: AtomicStage::AfterTempWrite,
        source,
    })?;
    file.flush().map_err(AtomicPublishError::TempFlush)?;
    flush_windows_handle(&file).map_err(AtomicPublishError::TempFlush)?;
    observe(AtomicStage::AfterTempFlush).map_err(|source| AtomicPublishError::Injected {
        stage: AtomicStage::AfterTempFlush,
        source,
    })?;
    drop(file);
    observe(AtomicStage::BeforeReplace).map_err(|source| AtomicPublishError::Injected {
        stage: AtomicStage::BeforeReplace,
        source,
    })?;

    publish_prepared(target, temporary)
}

/// Opens the regular file at `path` itself for reading and renaming while sharing only reads:
/// until the handle closes, no other handle can write, delete or rename the file object it names,
/// so a check made through it still holds when it is renamed through it
/// (`rename_handle_no_replace`). A link is not followed: a reparse point or any non-file object
/// is refused (`InvalidInput`), so a rename can never move a link's target out of its directory.
/// Fails with a sharing violation while another handle has the file open for writing or deleting.
pub(crate) fn open_for_verified_move(path: &Path) -> std::io::Result<std::fs::File> {
    let file = OpenOptions::new()
        .access_mode(FILE_GENERIC_READ.0 | DELETE.0)
        .share_mode(SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT_VALUE)
        .open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT_VALUE != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "note.md is a link or not a regular file; StickyMD does not move it",
        ));
    }
    Ok(file)
}

/// Renames the file object `file` names (not whatever its old path names now) to `destination`
/// without replacing an existing file. `AlreadyExists` when the name is taken.
pub(crate) fn rename_handle_no_replace(
    file: &std::fs::File,
    destination: &Path,
) -> std::io::Result<()> {
    let name: Vec<u16> = destination.as_os_str().encode_wide().collect();
    let name_bytes = name.len() * std::mem::size_of::<u16>();
    let header = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    // The header, the name and a terminating NUL that `FileNameLength` does not count.
    let size = header + name_bytes + std::mem::size_of::<u16>();
    let length = u32::try_from(name_bytes)
        .ok()
        .zip(u32::try_from(size).ok())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "path too long"))?;
    // u64 storage aligns the buffer for FILE_RENAME_INFO (align 8) and zeroes it.
    let mut buffer = vec![0_u64; size.div_ceil(8)];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: `buffer` is zeroed, 8-aligned and at least `size` bytes, enough for the header
    // and `name.len() + 1` UTF-16 units starting at `FileName`; the writes stay inside it.
    unsafe {
        (*info).Anonymous.ReplaceIfExists = false;
        (*info).FileNameLength = length.0;
        std::ptr::copy_nonoverlapping(
            name.as_ptr(),
            std::ptr::addr_of_mut!((*info).FileName).cast::<u16>(),
            name.len(),
        );
    }
    let handle = HANDLE(file.as_raw_handle());
    // SAFETY: `handle` is borrowed from the live `File` for this synchronous call, and `info`
    // points to `length.1` initialized bytes of a FILE_RENAME_INFO with a NULL root directory.
    unsafe { SetFileInformationByHandle(handle, FileRenameInfo, info.cast(), length.1) }.map_err(
        |source| {
            let raw_code = (source.code().0 as u32) & 0xffff;
            if raw_code == 0 {
                std::io::Error::other(source)
            } else {
                std::io::Error::from_raw_os_error(raw_code as i32)
            }
        },
    )
}

/// Create, write and flush a caller-selected temporary path only if it does
/// not already exist. This gives export cleanup a proof that the path belongs
/// to the current invocation; the note's own save uses a fixed name, which
/// startup recovery looks for.
pub(crate) fn prepare_temporary_exclusive(
    target: &Path,
    temporary: &Path,
    bytes: &[u8],
) -> Result<(), AtomicPublishError> {
    if target.parent() != temporary.parent() {
        return Err(AtomicPublishError::DifferentDirectories);
    }
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .share_mode(SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT_VALUE)
        .open(temporary)
        .map_err(AtomicPublishError::TempCreate)?;
    file.write_all(bytes)
        .map_err(AtomicPublishError::TempWrite)?;
    file.flush().map_err(AtomicPublishError::TempFlush)?;
    flush_windows_handle(&file).map_err(AtomicPublishError::TempFlush)
}

pub(crate) fn write_and_flush(
    mut file: std::fs::File,
    bytes: &[u8],
) -> Result<(), AtomicPublishError> {
    file.write_all(bytes)
        .map_err(AtomicPublishError::TempWrite)?;
    file.flush().map_err(AtomicPublishError::TempFlush)?;
    flush_windows_handle(&file).map_err(AtomicPublishError::TempFlush)
}

fn temporary_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    options
        .read(true)
        .write(true)
        .share_mode(SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT_VALUE);
    options
}

/// Fails with `AlreadyExists` if anything is at `path`.
pub(crate) fn create_new_temporary(path: &Path) -> std::io::Result<std::fs::File> {
    temporary_options().create_new(true).open(path)
}

/// An empty file at a fixed name, for a caller to whom an earlier file there means nothing. The
/// note's own temporary may be the only copy left and does not go through here (plan 05
/// #leftover-temporary).
pub(crate) fn open_fixed_temporary(path: &Path) -> Result<std::fs::File, AtomicPublishError> {
    match create_new_temporary(path) {
        Ok(file) => Ok(file),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let file = temporary_options()
                .open(path)
                .map_err(AtomicPublishError::TempCreate)?;
            require_own(path, &file)?;
            file.set_len(0).map_err(AtomicPublishError::TempCreate)?;
            Ok(file)
        }
        Err(error) => Err(AtomicPublishError::TempCreate(error)),
    }
}

/// Refuses a link, a non-file or a file with another name at `path`, and changes nothing.
pub(crate) fn require_own_temporary(path: &Path) -> Result<(), AtomicPublishError> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT_VALUE)
        .open(path)
        .map_err(AtomicPublishError::TempInspect)?;
    require_own(path, &file)
}

fn require_own(path: &Path, file: &std::fs::File) -> Result<(), AtomicPublishError> {
    let metadata = file.metadata().map_err(AtomicPublishError::TempInspect)?;
    let links = observe_open_file(file)
        .map_err(AtomicPublishError::TempInspect)?
        .link_count();
    if !metadata.file_type().is_file()
        || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT_VALUE != 0
        || links != 1
    {
        return Err(AtomicPublishError::UnsafeTemporary {
            path: path.to_path_buf(),
            links,
        });
    }
    Ok(())
}

/// Publish a previously flushed temporary file without any fallback retry.
pub(crate) fn publish_prepared(target: &Path, temporary: &Path) -> Result<(), AtomicPublishError> {
    if target
        .try_exists()
        .map_err(|source| AtomicPublishError::StateInspection {
            path: target.to_path_buf(),
            source,
        })?
    {
        publish_prepared_existing(target, temporary)
    } else {
        publish_prepared_new(target, temporary)
    }
}

/// Replace an already-observed target. Callers must choose this disposition
/// before crossing the final OCC check-to-publish boundary.
pub(crate) fn publish_prepared_existing(
    target: &Path,
    temporary: &Path,
) -> Result<(), AtomicPublishError> {
    replace_existing(target, temporary)
}

/// Publish a newly-observed target without replace semantics. If a target
/// appears after the guard, MoveFileExW fails instead of changing disposition.
pub(crate) fn publish_prepared_new(
    target: &Path,
    temporary: &Path,
) -> Result<(), AtomicPublishError> {
    publish_new(target, temporary)
}

/// Move a same-directory file while failing if the destination already exists.
///
/// This is used when preserving recovery evidence: replacing an older
/// diagnostic file would be data loss, so destination collision must remain a
/// normal, retryable `AlreadyExists` result.
pub(crate) fn move_file_no_replace(source: &Path, destination: &Path) -> std::io::Result<()> {
    if source.parent() != destination.parent() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "source and destination must share a directory",
        ));
    }
    let source_wide = wide(source);
    let destination_wide = wide(destination);
    // SAFETY: both buffers are live, NUL-terminated same-directory UTF-16
    // paths. MOVEFILE_REPLACE_EXISTING is deliberately absent, so an occupied
    // destination fails without modifying either file.
    unsafe {
        MoveFileExW(
            PCWSTR(source_wide.as_ptr()),
            PCWSTR(destination_wide.as_ptr()),
            MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(|source| {
        let raw_code = (source.code().0 as u32) & 0xffff;
        if raw_code == 0 {
            std::io::Error::other(source)
        } else {
            std::io::Error::from_raw_os_error(raw_code as i32)
        }
    })
}

fn flush_windows_handle(file: &std::fs::File) -> std::io::Result<()> {
    let handle = HANDLE(file.as_raw_handle());
    // SAFETY: `handle` is borrowed from a live writable `File` and remains valid
    // for the duration of the synchronous call. Ownership stays with `File`.
    unsafe { FlushFileBuffers(handle) }.map_err(std::io::Error::other)
}

fn replace_existing(target: &Path, temporary: &Path) -> Result<(), AtomicPublishError> {
    let target_wide = wide(target);
    let temporary_wide = wide(temporary);
    // SAFETY: both buffers are live, NUL-terminated UTF-16 paths. Backup and
    // reserved pointers are null. Flags are deliberately zero; the documented
    // REPLACEFILE_WRITE_THROUGH value is unsupported.
    let result = unsafe {
        ReplaceFileW(
            PCWSTR(target_wide.as_ptr()),
            PCWSTR(temporary_wide.as_ptr()),
            PCWSTR::null(),
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )
    };
    if let Err(source) = result {
        let raw_code = (source.code().0 as u32) & 0xffff;
        let kind = classify_replace_error(raw_code);
        // A name that cannot be looked up counts as the worst case, the old file gone and the new
        // text only under its temporary name: whoever cleans up then keeps it.
        let target_exists = target.try_exists().unwrap_or(false);
        let temporary_exists = temporary.try_exists().unwrap_or(true);
        return Err(AtomicPublishError::Replace {
            kind,
            raw_code,
            target_exists,
            temporary_exists,
            source,
        });
    }
    Ok(())
}

fn publish_new(target: &Path, temporary: &Path) -> Result<(), AtomicPublishError> {
    let target_wide = wide(target);
    let temporary_wide = wide(temporary);
    // SAFETY: both buffers are live, NUL-terminated same-directory UTF-16 paths.
    // No replace flag is used, so a concurrently-created target fails closed.
    unsafe {
        MoveFileExW(
            PCWSTR(temporary_wide.as_ptr()),
            PCWSTR(target_wide.as_ptr()),
            MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(AtomicPublishError::PublishNew)
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

#[derive(Debug, Error)]
pub enum AtomicPublishError {
    #[error("target and temporary files must share a directory")]
    DifferentDirectories,
    #[error("cannot create or truncate the temporary file: {0}")]
    TempCreate(std::io::Error),
    #[error("cannot inspect the temporary file: {0}")]
    TempInspect(std::io::Error),
    #[error("temporary path is not a single-link plain file: {path}; links={links}")]
    UnsafeTemporary { path: PathBuf, links: u32 },
    #[error("cannot write the temporary file: {0}")]
    TempWrite(std::io::Error),
    #[error("cannot flush the temporary file: {0}")]
    TempFlush(std::io::Error),
    #[error("cannot put the new text in the place of the earlier temporary file: {0}")]
    TempReplace(std::io::Error),
    #[error(
        "ReplaceFileW failed ({kind:?}, code {raw_code}); target_exists={target_exists}, temp_exists={temporary_exists}: {source}"
    )]
    Replace {
        kind: ReplaceFailureKind,
        raw_code: u32,
        target_exists: bool,
        temporary_exists: bool,
        source: windows::core::Error,
    },
    #[error("cannot publish a new target: {0}")]
    PublishNew(windows::core::Error),
    #[error("cannot inspect replacement state at {path}: {source}")]
    StateInspection {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("injected failure at {stage:?}: {source}")]
    Injected {
        stage: AtomicStage,
        source: std::io::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::unique_temp_path;
    use std::fs;
    use std::path::PathBuf;

    fn unique_dir() -> PathBuf {
        unique_temp_path("atomic")
    }

    /// While the verified-move handle is open, no one else can write, rename or delete the
    /// file; renaming through the handle moves that file object and never replaces a name.
    #[test]
    fn a_verified_move_handle_pins_the_file_and_renames_it() {
        let root = unique_dir();
        fs::create_dir(&root).unwrap();
        let source = root.join("note.md");
        let taken = root.join("taken.md");
        let destination = root.join("moved.md");
        fs::write(&source, b"pinned").unwrap();
        fs::write(&taken, b"occupied").unwrap();
        let file = open_for_verified_move(&source).unwrap();
        assert!(fs::OpenOptions::new().write(true).open(&source).is_err());
        assert!(fs::rename(&source, root.join("elsewhere.md")).is_err());
        assert!(fs::remove_file(&source).is_err());
        assert_eq!(
            rename_handle_no_replace(&file, &taken).unwrap_err().kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&taken).unwrap(), b"occupied");
        rename_handle_no_replace(&file, &destination).unwrap();
        drop(file);
        assert!(!source.exists());
        assert_eq!(fs::read(&destination).unwrap(), b"pinned");
        fs::remove_dir_all(root).unwrap();
    }

    /// A link at the canonical name is refused, so neither the link nor its target moves. Creating
    /// a file symlink needs Developer Mode or the privilege; without it the test has nothing to
    /// check and says so.
    #[test]
    fn a_verified_move_refuses_a_link_and_leaves_its_target() {
        let root = unique_dir();
        fs::create_dir(&root).unwrap();
        let target = root.join("external.bin");
        let link = root.join("note.md");
        fs::write(&target, b"outside").unwrap();
        if let Err(error) = std::os::windows::fs::symlink_file(&target, &link) {
            eprintln!("skipped: cannot create a file symlink here: {error}");
            fs::remove_dir_all(root).unwrap();
            return;
        }
        let error = open_for_verified_move(&link).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        assert_eq!(fs::read(&target).unwrap(), b"outside");
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rare_replace_failures_are_not_collapsed() {
        assert_eq!(
            classify_replace_error(1175),
            ReplaceFailureKind::UnableToRemoveReplaced
        );
        assert_eq!(
            classify_replace_error(1176),
            ReplaceFailureKind::UnableToMoveReplacement
        );
        assert_eq!(
            classify_replace_error(1177),
            ReplaceFailureKind::PartialMutation
        );
        assert_eq!(classify_replace_error(5), ReplaceFailureKind::Unclassified);
    }

    #[test]
    fn new_and_existing_targets_are_published_as_complete_bytes() {
        let root = unique_dir();
        fs::create_dir(&root).unwrap();
        let target = root.join("note.md");
        let temporary = root.join("note.md.tmp");
        atomic_publish(&target, &temporary, b"old complete").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"old complete");
        for index in 0..100 {
            let bytes = format!("new complete {index} {}", "x".repeat(index));
            atomic_publish(&target, &temporary, bytes.as_bytes()).unwrap();
            assert_eq!(fs::read(&target).unwrap(), bytes.as_bytes());
            assert!(!temporary.exists());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn create_new_disposition_never_switches_to_replace_when_target_appears() {
        let root = unique_dir();
        fs::create_dir(&root).unwrap();
        let target = root.join("note.md");
        let temporary = root.join("note.md.tmp");
        fs::write(&temporary, b"local").unwrap();
        fs::write(&target, b"external").unwrap();
        assert!(publish_prepared_new(&target, &temporary).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"external");
        assert_eq!(fs::read(&temporary).unwrap(), b"local");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn exclusive_export_temporary_never_truncates_a_preexisting_file() {
        let root = unique_dir();
        fs::create_dir(&root).unwrap();
        let target = root.join("copy.md");
        let temporary = root.join(".stickymd-export-existing.tmp");
        fs::write(&temporary, b"user evidence").unwrap();
        let result = prepare_temporary_exclusive(&target, &temporary, b"new export");
        assert!(matches!(result, Err(AtomicPublishError::TempCreate(_))));
        assert_eq!(fs::read(&temporary).unwrap(), b"user evidence");
        assert!(!target.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fixed_temporary_rejects_a_hard_link_without_truncating_user_bytes() {
        let root = unique_dir();
        fs::create_dir(&root).unwrap();
        let target = root.join("note.md");
        let user_file = root.join("user-evidence.md");
        let temporary = root.join("note.md.tmp");
        fs::write(&user_file, b"user evidence").unwrap();
        fs::hard_link(&user_file, &temporary).unwrap();

        let result = atomic_publish(&target, &temporary, b"new note");
        assert!(matches!(
            result,
            Err(AtomicPublishError::UnsafeTemporary { links, .. }) if links >= 2
        ));
        assert_eq!(fs::read(&user_file).unwrap(), b"user evidence");
        assert_eq!(fs::read(&temporary).unwrap(), b"user evidence");
        assert!(!target.exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failure_stages_never_truncate_the_canonical_note() {
        for stage in [
            AtomicStage::BeforeTempCreate,
            AtomicStage::BeforeTempWrite,
            AtomicStage::AfterTempWrite,
            AtomicStage::AfterTempFlush,
            AtomicStage::BeforeReplace,
        ] {
            let root = unique_dir();
            fs::create_dir(&root).unwrap();
            let target = root.join("note.md");
            let temporary = root.join("note.md.tmp");
            fs::write(&target, b"old complete").unwrap();
            let result =
                atomic_publish_with_observer(&target, &temporary, b"new complete", |observed| {
                    if observed == stage {
                        Err(std::io::Error::other("injected"))
                    } else {
                        Ok(())
                    }
                });
            assert!(matches!(result, Err(AtomicPublishError::Injected { .. })));
            assert_eq!(fs::read(&target).unwrap(), b"old complete");
            if !matches!(
                stage,
                AtomicStage::BeforeTempCreate | AtomicStage::BeforeTempWrite
            ) {
                assert_eq!(fs::read(&temporary).unwrap(), b"new complete");
            }
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn phase9_disk_full_injection_before_write_preserves_canonical_note() {
        let root = unique_dir();
        fs::create_dir(&root).unwrap();
        let target = root.join("note.md");
        let temporary = root.join("note.md.tmp");
        fs::write(&target, b"durable old bytes").unwrap();

        let result = atomic_publish_with_observer(
            &target,
            &temporary,
            b"new bytes that must not publish",
            |stage| {
                if stage == AtomicStage::BeforeTempWrite {
                    Err(std::io::Error::from_raw_os_error(112))
                } else {
                    Ok(())
                }
            },
        );

        assert!(matches!(
            result,
            Err(AtomicPublishError::Injected {
                stage: AtomicStage::BeforeTempWrite,
                ..
            })
        ));
        assert_eq!(fs::read(&target).unwrap(), b"durable old bytes");
        assert_eq!(fs::metadata(&temporary).unwrap().len(), 0);
        fs::remove_dir_all(root).unwrap();
    }
}
