//! Filesystem identity of evidence paths: alias-resolved, case-folded spellings, so a
//! junction, 8.3 name, verbatim prefix or `..` cannot make a reserved destination
//! look like an ordinary diagnostic path.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-verification-harness

use std::path::{Path, PathBuf};

pub fn matches_receipt(root: &Path, path: &Path, expected: &str) -> bool {
    normalize(&root.join(path)) == normalize(&root.join(expected))
}

/// Whether `path` reaches `reserved`: names it, lies below it, or passes through it on
/// the way elsewhere (`reserved/../x`). Every lexical ancestor is compared after alias
/// resolution and before `..` collapses, because creating the parents of `path` would
/// create `reserved`.
pub fn reaches(root: &Path, path: &Path, reserved: &str) -> bool {
    let reserved_path = root.join(reserved);
    let reserved = normalize(&reserved_path);
    root.join(path)
        .ancestors()
        .any(|ancestor| normalize(ancestor) == reserved)
        || is_within(root, path, &reserved_path.to_string_lossy())
}

pub fn is_within(root: &Path, path: &Path, directory: &str) -> bool {
    let path = normalize(&root.join(path));
    let directory = normalize(&root.join(directory));
    path == directory
        || path
            .strip_prefix(&directory)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

/// A `/`-separated path with its `.` and `..` components resolved by name, as compilers write
/// the path of an `include_str!`.
pub fn lexical(path: &str) -> String {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

pub fn normalize(path: &Path) -> String {
    #[cfg(windows)]
    let win32_path = win32_spelling(path);
    #[cfg(windows)]
    let path = win32_path.as_path();
    // Resolve existing filesystem identity before lexical cleanup: Windows verbatim/8.3
    // paths and directory junctions can name the same reserved evidence destination.
    // New output files inherit the identity of their nearest existing ancestor.
    let resolved = path.ancestors().find_map(|ancestor| {
        ancestor
            .canonicalize()
            .ok()
            .map(|existing| existing.join(path.strip_prefix(ancestor).expect("ancestor prefix")))
    });
    let path = resolved.as_deref().unwrap_or(path);
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            component => normalized.push(component.as_os_str()),
        }
    }
    // `\\` separates only on Windows; elsewhere it is a character of a name.
    let normalized = normalized.to_string_lossy();
    if cfg!(windows) {
        normalized.replace('\\', "/").to_lowercase()
    } else {
        normalized.into_owned()
    }
}

#[cfg(windows)]
fn win32_spelling(path: &Path) -> PathBuf {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    if is_verbatim(path) {
        return path.to_path_buf();
    }
    // MoveFileExW receives ordinary Win32 paths for ordinary CLI output paths.
    // Only the final component is folded; verbatim paths keep their literal name.
    let Some(name) = path.file_name() else {
        return path.to_path_buf();
    };
    let mut units = name.encode_wide().collect::<Vec<_>>();
    while units
        .last()
        .is_some_and(|unit| matches!(*unit, 0x20 | 0x2e))
    {
        units.pop();
    }
    path.with_file_name(OsString::from_wide(&units))
}

#[cfg(windows)]
fn is_verbatim(path: &Path) -> bool {
    path.components().any(|component| {
        matches!(component, std::path::Component::Prefix(prefix) if prefix.kind().is_verbatim())
    })
}

#[cfg(windows)]
pub fn validate_output_spelling(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    // The evidence writer refuses this too: `/` is no separator in a verbatim path, but
    // joining the name would make it one.
    if is_verbatim(path) && path.as_os_str().encode_wide().any(|unit| unit == 0x2F) {
        return Err(format!(
            "verbatim evidence paths cannot contain '/': {}",
            path.display()
        ));
    }
    if !is_verbatim(path) {
        let mut components = path.components();
        components.next_back();
        if components.any(|component| {
            matches!(component, std::path::Component::Normal(name)
                if name.encode_wide().last().is_some_and(|unit| matches!(unit, 0x20 | 0x2e)))
        }) {
            // An ancestor becomes the final component while canonicalizing. Do not
            // let that fold an intermediate directory that Win32 would keep literal.
            return Err("ordinary Windows evidence paths cannot contain a directory ending in a dot or space; use a verbatim path or a diagnostic path without ambiguous directories".into());
        }
    }
    Ok(())
}
