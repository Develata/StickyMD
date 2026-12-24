//! Allowlisted preview-link activation through the Windows shell.
//!
//! plan_ref: docs/plan/09_windows_shell.md#windows-adapter-mapping

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use stickymd_render::preview::{LinkKind, classify_link, relative_link_path};
use thiserror::Error;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

#[derive(Debug, Error)]
pub enum ShellOpenError {
    #[error("preview destination uses a blocked URI scheme")]
    BlockedScheme,
    #[error("the link does not name a relative file")]
    RefusedPath,
    #[error("Windows Shell refused the preview destination (code {0})")]
    ShellRejected(isize),
}

pub fn open_target(
    destination: &str,
    kind: LinkKind,
    note_dir: &Path,
) -> Result<(), ShellOpenError> {
    let destination = destination.trim();
    if classify_link(destination) != kind {
        return Err(ShellOpenError::BlockedScheme);
    }
    let mut destination = match kind {
        LinkKind::Blocked => return Err(ShellOpenError::BlockedScheme),
        LinkKind::Relative => {
            let file = relative_link_path(destination).map_err(|_| ShellOpenError::RefusedPath)?;
            let Some(file) = file else {
                return Ok(());
            };
            let path = note_dir.join(file);
            match path.to_str().and_then(ordinary_path) {
                Some(ordinary) => ordinary.encode_utf16().collect(),
                None => path.as_os_str().encode_wide().collect::<Vec<_>>(),
            }
        }
        LinkKind::Http | LinkKind::Https | LinkKind::Mailto | LinkKind::File => {
            destination.encode_utf16().collect::<Vec<_>>()
        }
    };
    destination.push(0);
    // SAFETY: `destination` and the static `open` verb are valid, NUL-terminated
    // UTF-16 strings for the duration of the call. No handle ownership is
    // transferred; ShellExecuteW returns an integer-like status value.
    let status = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(destination.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    let code = status.0 as isize;
    if code <= 32 {
        Err(ShellOpenError::ShellRejected(code))
    } else {
        Ok(())
    }
}

/// The form without `\\?\` of a path on a drive, when it names the same file: Windows reads an
/// ordinary path only up to `MAX_PATH`, drops trailing dots and spaces from its names and takes
/// device names for devices, `NUL:` included. Whether `ShellExecuteW` accepts the prefixed form is not verified,
/// so it gets that one only where no ordinary form exists.
fn ordinary_path(path: &str) -> Option<&str> {
    const MAX_PATH: usize = 260;
    let ordinary = path.strip_prefix(r"\\?\")?;
    let on_a_drive =
        matches!(ordinary.as_bytes(), [drive, b':', b'\\', ..] if drive.is_ascii_alphabetic());
    let same =
        |name: &str| !name.ends_with(['.', ' ']) && !name.contains(['/', ':']) && !is_device(name);
    (on_a_drive
        && ordinary.encode_utf16().count() < MAX_PATH
        && ordinary[3..].split('\\').all(same))
    .then_some(ordinary)
}

/// Whether Windows takes this name for a device, whatever its extension.
fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || upper
        .strip_prefix("COM")
        .or_else(|| upper.strip_prefix("LPT"))
        .is_some_and(|number| {
            matches!(
                number,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_scheme_fails_before_calling_the_shell() {
        assert!(matches!(
            open_target(
                "javascript:alert(1)",
                LinkKind::Blocked,
                Path::new("C:\\note")
            ),
            Err(ShellOpenError::BlockedScheme)
        ));
    }

    #[test]
    fn a_verbatim_drive_path_loses_its_prefix_only_when_it_stays_the_same_file() {
        assert_eq!(
            ordinary_path(r"\\?\C:\notes\a b.pdf"),
            Some(r"C:\notes\a b.pdf")
        );
        let long = format!(r"\\?\C:\{}", "a".repeat(260));
        for kept in [
            r"C:\notes\a.pdf",
            r"\\?\UNC\server\share\a.pdf",
            r"\\?\C:\notes\a.",
            r"\\?\C:\notes \a.pdf",
            r"\\?\C:\notes\NUL.txt",
            r"\\?\C:\notes\com1",
            r"\\?\C:\notes\NUL:",
            long.as_str(),
        ] {
            assert_eq!(ordinary_path(kept), None, "{kept}");
        }
    }

    /// `join` on a verbatim base resolves `/`, `.` and `..` itself, which the ordinary form
    /// relies on.
    #[test]
    fn a_joined_relative_link_has_an_ordinary_form() {
        let note = Path::new(r"\\?\C:\Sticky\note");
        for (link, path) in [
            ("sub/a b.pdf", r"C:\Sticky\note\sub\a b.pdf"),
            ("./a.pdf", r"C:\Sticky\note\a.pdf"),
            ("../shared/a.pdf", r"C:\Sticky\shared\a.pdf"),
        ] {
            assert_eq!(note.join(link).to_str().and_then(ordinary_path), Some(path));
        }
    }

    #[test]
    fn forged_allowed_kind_cannot_bypass_adapter_reclassification() {
        assert!(matches!(
            open_target(
                "javascript:alert(1)",
                LinkKind::Https,
                Path::new("C:\\note")
            ),
            Err(ShellOpenError::BlockedScheme)
        ));
        assert_eq!(classify_link("C:\\note\\local.md"), LinkKind::Relative);
        assert_eq!(classify_link("HTTPS://example.com"), LinkKind::Https);
    }
}
