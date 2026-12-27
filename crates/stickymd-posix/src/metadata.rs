//! What a user sets on a file, carried to the file that atomically takes its place: permissions,
//! group, ACL, extended attributes and creation time. Modification time is left alone, since the
//! content is new.
//!
//! plan_ref: docs/plan/05_document_persistence.md#macos-kept-metadata

use std::fs::{File, Permissions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _, fchown};

use crate::file::DirectoryHandle;
use crate::sys;

impl DirectoryHandle {
    /// A new, empty file at `name` in place of a regular file that may be there, so that nothing
    /// of an earlier file's access or attributes is on it. A `private` one is, from its creation,
    /// for its owner alone; otherwise it gets what any new file here gets.
    ///
    /// A link, a non-file or a file with another name at `name` is refused, as by
    /// [`Self::create_or_truncate`].
    pub fn create_fresh(&self, name: &str, private: bool) -> io::Result<File> {
        match self.open_own(name) {
            Ok(_) => {
                // Gone by now is as good: a caller takes `NotFound` for the directory's own end.
                if let Err(error) = self.remove_own(name)
                    && error.kind() != io::ErrorKind::NotFound
                {
                    return Err(error);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        if private {
            self.create_private(name)
        } else {
            self.create_new(name)
        }
    }

    /// Opens for reading a regular file that has no other name; anything else is refused.
    pub fn open_own(&self, name: &str) -> io::Result<File> {
        let file = self.open_read(name)?;
        if file.metadata()?.nlink() != 1 {
            return Err(io::Error::other("the file has another name"));
        }
        Ok(file)
    }

    /// A new, empty file for its owner alone; `AlreadyExists` if anything is at `name`.
    pub fn create_private(&self, name: &str) -> io::Result<File> {
        let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL;
        let file = self.open_at(name, flags, 0o600)?;
        // Entries the directory hands down could let others in despite the mode.
        if let Err(error) = sys::clear_acl(file.as_raw_fd()) {
            let _ = self.remove_file(name);
            return Err(error);
        }
        Ok(file)
    }

    /// Removes the program's own file at `name`, also one that an ACL entry copied onto it by
    /// [`keep_metadata`] forbids to delete. A link or a file with another name loses only `name`.
    pub fn remove_own(&self, name: &str) -> io::Result<()> {
        if let Ok(file) = self.open_read(name)
            && file.metadata()?.nlink() == 1
        {
            let _ = sys::clear_acl(file.as_raw_fd());
        }
        self.remove_file(name)
    }

    /// Puts `from` in the place of the program's own file at `to` in one step, also when an ACL
    /// entry copied onto that by [`keep_metadata`] forbids to delete it. What is at `to` stays
    /// whole until then; a link or a file with another name there is refused.
    pub fn replace_own(&self, from: &str, to: &str) -> io::Result<()> {
        let old = self.open_own(to)?;
        match self.replace(from, to) {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                // For its owner alone before the ACL goes, so that no failure lets anyone in.
                old.set_permissions(Permissions::from_mode(0o600))?;
                sys::clear_acl(old.as_raw_fd())?;
                self.replace(from, to)
            }
            outcome => outcome,
        }
    }
}

/// The permissions the new file may get without letting in anyone the old one kept out. Group and
/// other bits are read together with the old group and the ACL's deny entries; without either,
/// only the owner's stay.
const fn kept_mode(old: u32, group_kept: bool, acl_kept: bool) -> u32 {
    if group_kept && acl_kept {
        old & 0o777
    } else {
        old & 0o700
    }
}

/// Carries the metadata of `from` to `to`, a file made private by
/// [`DirectoryHandle::create_fresh`] whose content is written. Every step is tried; the first
/// failure is returned, and whatever failed, `to` is open to no more users than `from`.
pub fn keep_metadata(from: &File, to: &File) -> io::Result<()> {
    let old = from.metadata()?;
    let (source, target) = (from.as_raw_fd(), to.as_raw_fd());
    let attributes = sys::copy_extended_attributes(source, target);
    let created = sys::set_creation_time(target, old.st_birthtime(), old.st_birthtime_nsec());
    let group = fchown(to, None, Some(old.gid()));
    // Access widens last, the ACL before the bits it qualifies.
    let acl = sys::copy_acl(source, target);
    let mode = kept_mode(old.mode(), group.is_ok(), acl.is_ok());
    let mode = to.set_permissions(Permissions::from_mode(mode));
    attributes.and(created).and(group).and(acl).and(mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::unique_temp_path;
    use std::fs;

    #[test]
    fn without_the_old_group_or_acl_only_the_owner_is_let_in() {
        assert_eq!(kept_mode(0o100_640, true, true), 0o640);
        assert_eq!(kept_mode(0o100_640, false, true), 0o600);
        assert_eq!(kept_mode(0o100_604, true, false), 0o600);
        assert_eq!(kept_mode(0o104_755, true, true), 0o755);
    }

    #[test]
    fn a_fresh_file_replaces_a_stale_one_and_refuses_what_is_not_its_own() {
        let root = unique_temp_path("metadata-fresh");
        fs::create_dir(&root).unwrap();
        let handle = DirectoryHandle::open(&root).unwrap();
        fs::write(root.join("a"), b"stale").unwrap();
        let file = handle.create_fresh("a", true).unwrap();
        assert_eq!(file.metadata().unwrap().len(), 0);
        assert_eq!(file.metadata().unwrap().mode() & 0o777, 0o600);

        fs::write(root.join("note"), b"note").unwrap();
        fs::hard_link(root.join("note"), root.join("linked")).unwrap();
        std::os::unix::fs::symlink(root.join("note"), root.join("symbolic")).unwrap();
        for name in ["linked", "symbolic"] {
            handle.create_fresh(name, true).unwrap_err();
            assert_eq!(fs::read(root.join(name)).unwrap(), b"note");
        }
        fs::remove_dir_all(root).unwrap();
    }
}
