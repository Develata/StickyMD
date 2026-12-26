//! The macOS spelling of the calls in `sys`.
//!
//! plan_ref: docs/plan/05_document_persistence.md#macos-storage

use std::ffi::{CStr, OsStr, OsString};
use std::io;
use std::os::fd::RawFd;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use super::check;

/// No symbolic link anywhere in the path; no libc constant yet, from <sys/fcntl.h>.
const O_NOFOLLOW_ANY: libc::c_int = 0x2000_0000;

/// Asks the drive itself to reach stable storage; `fsync` stops at the drive's cache.
pub(crate) fn full_sync(descriptor: RawFd) -> io::Result<()> {
    // SAFETY: the caller keeps the descriptor open for the call; F_FULLFSYNC takes no argument.
    check(unsafe { libc::fcntl(descriptor, libc::F_FULLFSYNC) }.min(0))
}

/// Moves `from` to `to` only if nothing is at `to`.
pub(crate) fn rename_no_replace(from: &CStr, to: &CStr) -> io::Result<()> {
    // SAFETY: both pointers are NUL-terminated strings that outlive the call.
    check(unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) })
}

/// Moves `from` in `from_directory` to `to` in `to_directory` only if nothing is at `to`.
pub(crate) fn rename_no_replace_at(
    from_directory: RawFd,
    from: &CStr,
    to_directory: RawFd,
    to: &CStr,
) -> io::Result<()> {
    // SAFETY: the caller keeps both descriptors open for the call; both names outlive it.
    check(unsafe {
        libc::renameatx_np(
            from_directory,
            from.as_ptr(),
            to_directory,
            to.as_ptr(),
            libc::RENAME_EXCL,
        )
    })
}

/// Opens `path` relative to `base` (or absolute) with `flags`, refusing a symbolic link anywhere
/// in the path. Returns the descriptor, or -1 with `errno` set.
pub(crate) fn open_no_links_at(base: RawFd, path: &CStr, flags: libc::c_int) -> libc::c_int {
    // SAFETY: `path` is NUL-terminated and outlives the call; the caller keeps `base` open for it.
    unsafe { libc::openat(base, path.as_ptr(), flags | O_NOFOLLOW_ANY) }
}

/// Whether the open file lies on this machine rather than a network volume.
pub(crate) fn on_local_volume(descriptor: RawFd) -> io::Result<bool> {
    // SAFETY: a zeroed statfs is a valid value for fstatfs to overwrite.
    let mut volume: libc::statfs = unsafe { std::mem::zeroed() };
    // SAFETY: the caller keeps the descriptor open for the call; `volume` is writable.
    check(unsafe { libc::fstatfs(descriptor, &mut volume) })?;
    Ok(volume.f_flags & libc::MNT_LOCAL as u32 != 0)
}

/// Where the open file or directory is now, after any move.
pub(crate) fn descriptor_path(descriptor: RawFd) -> io::Result<PathBuf> {
    let mut path = [0_u8; libc::PATH_MAX as usize];
    // SAFETY: F_GETPATH writes a NUL-terminated path of at most PATH_MAX bytes to the buffer,
    // which outlives the call; the caller keeps the descriptor open for it.
    check(unsafe { libc::fcntl(descriptor, libc::F_GETPATH, path.as_mut_ptr()) })?;
    let length = path
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(path.len());
    Ok(OsStr::from_bytes(&path[..length]).into())
}

/// Every extended attribute of `from`, Finder tags among them, onto `to`.
pub(crate) fn copy_extended_attributes(from: RawFd, to: RawFd) -> io::Result<()> {
    // SAFETY: the caller keeps both descriptors open for the call; a null state is documented as
    // valid, and the flag asks for attributes only, so neither data, times nor access change.
    let result = unsafe { libc::fcopyfile(from, to, std::ptr::null_mut(), libc::COPYFILE_XATTR) };
    check(result.min(0))
}

/// `ACL_TYPE_EXTENDED` of <sys/acl.h>; `libc` declares neither it nor the calls below.
const ACL_TYPE_EXTENDED: libc::c_uint = 0x100;

// SAFETY: the signatures of <sys/acl.h>, with `acl_t` as an opaque pointer.
unsafe extern "C" {
    fn acl_init(count: libc::c_int) -> *mut libc::c_void;
    fn acl_free(object: *mut libc::c_void) -> libc::c_int;
    fn acl_get_fd_np(descriptor: libc::c_int, kind: libc::c_uint) -> *mut libc::c_void;
    fn acl_set_fd_np(
        descriptor: libc::c_int,
        acl: *mut libc::c_void,
        kind: libc::c_uint,
    ) -> libc::c_int;
}

/// Sets `acl`, which must be a live list, on the file and frees it.
fn set_and_free(descriptor: RawFd, acl: *mut libc::c_void) -> io::Result<()> {
    // SAFETY: `acl` came from `acl_init` or `acl_get_fd_np` and is not null; the caller keeps the
    // descriptor open for the call.
    let set = check(unsafe { acl_set_fd_np(descriptor, acl, ACL_TYPE_EXTENDED) });
    // SAFETY: `acl` is owned here and freed once; `set` already holds what `errno` said.
    unsafe { acl_free(acl) };
    set
}

/// How a volume without ACLs answers; the manual names the second, `ENOTSUP` is the one seen.
fn has_no_acls(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(libc::ENOTSUP | libc::EOPNOTSUPP))
}

/// Removes every ACL entry, those inherited from the directory included. A volume without ACLs
/// has none to remove.
pub(crate) fn clear_acl(descriptor: RawFd) -> io::Result<()> {
    // SAFETY: allocates an empty list; a null result is checked before use.
    let empty = unsafe { acl_init(0) };
    if empty.is_null() {
        return Err(io::Error::last_os_error());
    }
    match set_and_free(descriptor, empty) {
        Err(error) if has_no_acls(&error) => Ok(()),
        result => result,
    }
}

/// Gives `to` exactly the ACL of `from`, none included.
pub(crate) fn copy_acl(from: RawFd, to: RawFd) -> io::Result<()> {
    // SAFETY: the caller keeps the descriptor open for the call; a null result is checked.
    let acl = unsafe { acl_get_fd_np(from, ACL_TYPE_EXTENDED) };
    if acl.is_null() {
        let error = io::Error::last_os_error();
        // ENOENT is how a file without an ACL answers.
        return if error.raw_os_error() == Some(libc::ENOENT) || has_no_acls(&error) {
            clear_acl(to)
        } else {
            Err(error)
        };
    }
    set_and_free(to, acl)
}

pub(crate) fn set_creation_time(
    descriptor: RawFd,
    seconds: i64,
    nanoseconds: i64,
) -> io::Result<()> {
    let mut wanted = libc::attrlist {
        bitmapcount: libc::ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: libc::ATTR_CMN_CRTIME,
        volattr: 0,
        dirattr: 0,
        fileattr: 0,
        forkattr: 0,
    };
    let mut time = libc::timespec {
        tv_sec: seconds,
        tv_nsec: nanoseconds,
    };
    // SAFETY: `wanted` names one attribute and `time` is that attribute's buffer, passed with its
    // size; both outlive the call, which keeps neither, and the caller keeps the descriptor open.
    check(unsafe {
        libc::fsetattrlist(
            descriptor,
            (&raw mut wanted).cast(),
            (&raw mut time).cast(),
            std::mem::size_of::<libc::timespec>(),
            0,
        )
    })
}

/// The per-user directory for this user's sockets. `$TMPDIR` can be overridden by whoever starts
/// the process, and two copies with different values would never find each other; `confstr`
/// answers per user regardless.
pub(crate) fn user_runtime_dir() -> Option<PathBuf> {
    let mut buffer = vec![0_u8; libc::PATH_MAX as usize];
    // SAFETY: the buffer is writable for the length passed.
    let needed = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
        )
    };
    if needed == 0 || needed > buffer.len() {
        return None;
    }
    buffer.truncate(needed - 1);
    Some(PathBuf::from(OsString::from_vec(buffer)))
}
