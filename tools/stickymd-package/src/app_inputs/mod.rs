//! The macOS app's product input fingerprint (plan 11 #phase-16-macos-host): every tracked file
//! that can reach the app `build-app.sh` builds, with the release version normalized as for the
//! functional qualification modules, followed by the build identity (toolchain, SDK, target,
//! profile). `build-app.sh` writes it into the bundle's Info.plist, so it is part of the release
//! bytes and lives in this crate; the verification tool reads and compares it through the same code.
//!
//! The stream is the v1 macOS app stream the functional module fingerprints also use: a header
//! with the algorithm version and the name `mac-app`, then for every input in sorted order its
//! name length, name, content length and content (all lengths little-endian `u64`), then the
//! identity's length and bytes. Changing any of it changes every recorded fingerprint.
//! plan_ref: docs/plan/11_testing_and_release.md#phase-16-macos-host

pub mod build;
mod classify;
pub mod normalize;

pub use classify::is_input;
pub use normalize::VersionNormalizer;

use crate::temporary::TemporaryDirectory;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

const HEADER: &[u8] = b"StickyMD macOS app input fingerprint v1\0";
const NAME: &str = "mac-app";

/// The tracked and untracked-but-not-ignored files of the checkout at `root`, `/`-separated and
/// sorted: what a build of the worktree can read.
pub fn tracked_files(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(root)
        .output()
        .map_err(|error| format!("cannot start git ls-files: {error}"))?;
    if !output.status.success() {
        return Err("git ls-files failed while fingerprinting qualification inputs".to_owned());
    }
    let mut files = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| {
            let path = String::from_utf8(path.to_vec())
                .map_err(|error| format!("tracked path is not UTF-8: {error}"))?;
            // Git separates with `/` on every platform; a backslash is part of a name, which
            // Windows would read as a separator, so such a path has no portable meaning.
            if path.contains('\\') {
                return Err(format!("tracked path {path:?} contains a backslash"));
            }
            Ok(path)
        })
        .collect::<Result<Vec<_>, _>>()?;
    files.sort();
    Ok(files)
}

/// The per-file record of every v1 fingerprint stream: name length, name, length, bytes.
pub fn write_entry(writer: &mut impl Write, relative: &str, content: &[u8]) -> io::Result<()> {
    let name = relative.as_bytes();
    writer.write_all(&(name.len() as u64).to_le_bytes())?;
    writer.write_all(name)?;
    writer.write_all(&(content.len() as u64).to_le_bytes())?;
    writer.write_all(content)
}

/// The product input fingerprint of the checkout at `root` for a build described by
/// `build_identity` (see [`build::identity`]).
pub fn fingerprint(root: &Path, build_identity: &[u8]) -> Result<String, String> {
    let tracked = tracked_files(root)?;
    let scratch = TemporaryDirectory::new("app-inputs")?;
    let path = scratch.path().join("stream");
    let file = File::create_new(&path)
        .map_err(|error| format!("cannot create the app input stream: {error}"))?;
    let mut writer = BufWriter::with_capacity(64 * 1024, file);
    write_stream(root, &tracked, build_identity, &mut writer)?;
    // A private scratch stream needs completed writes, not durable publication.
    writer.flush().map_err(io_error)?;
    drop(writer);
    let digest = crate::integrity::sha256(&path)?;
    scratch.close()?;
    Ok(digest)
}

fn write_stream(
    root: &Path,
    tracked: &[String],
    build_identity: &[u8],
    writer: &mut impl Write,
) -> Result<(), String> {
    writer.write_all(HEADER).map_err(io_error)?;
    writer.write_all(NAME.as_bytes()).map_err(io_error)?;
    writer.write_all(&[0]).map_err(io_error)?;
    let normalizer = VersionNormalizer::read(root, tracked);
    for relative in tracked.iter().filter(|relative| is_input(relative)) {
        let path = root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(normalizer) = normalizer.as_ref()
            && VersionNormalizer::applies_to(relative)
        {
            let raw = fs::read(&path)
                .map_err(|error| format!("cannot read app input {relative}: {error}"))?;
            write_entry(writer, relative, &normalizer.normalize(relative, &raw))
                .map_err(io_error)?;
            continue;
        }
        let mut input = File::open(&path)
            .map_err(|error| format!("cannot open app input {relative}: {error}"))?;
        let length = input
            .metadata()
            .map_err(|error| format!("cannot stat app input {relative}: {error}"))?
            .len();
        let name = relative.as_bytes();
        writer
            .write_all(&(name.len() as u64).to_le_bytes())
            .and_then(|()| writer.write_all(name))
            .and_then(|()| writer.write_all(&length.to_le_bytes()))
            .map_err(io_error)?;
        let copied = io::copy(&mut input, writer)
            .map_err(|error| format!("cannot hash app input {relative}: {error}"))?;
        if copied != length {
            return Err(format!("app input {relative} changed length while reading"));
        }
    }
    writer
        .write_all(&(build_identity.len() as u64).to_le_bytes())
        .and_then(|()| writer.write_all(build_identity))
        .map_err(io_error)
}

/// The product input fingerprint of this checkout as `build-app.sh` builds it: the tracked inputs
/// of the macOS app, then the build identity (the Cargo and Rust toolchain, the Xcode tools). A
/// variable or a Cargo configuration outside the repository that could change the build
/// unrecorded is refused; `build-app.sh` runs this with a clean environment. `home` is the
/// caller's home directory, which a Cargo configuration's `[env]` cannot rewrite.
pub fn compute(root: &Path, home: Option<&Path>) -> Result<String, String> {
    refuse_unrecordable(root)?;
    let outside = outside_configs(root, home)?;
    if !outside.is_empty() {
        return Err(format!(
            "remove or move {}: Cargo configuration outside the repository can change the build but is not part of its input fingerprint",
            outside
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    fingerprint(root, &tool_identity(root)?)
}

/// The identity of a native release build run in `root` that records, rather than refuses, the
/// Cargo configuration outside the repository: the toolchain, then each such file's bytes in the
/// order Cargo reads them. What such a file points to is trusted, as for a tracked one; an
/// `include` is refused.
pub fn native_build_identity(root: &Path) -> Result<Vec<u8>, String> {
    refuse_unrecordable(root)?;
    with_outside_configs(tool_identity(root)?, root, None)
}

/// `identity` followed by the Cargo configuration outside the repository at `root`.
fn with_outside_configs(
    mut identity: Vec<u8>,
    root: &Path,
    home: Option<&Path>,
) -> Result<Vec<u8>, String> {
    for path in outside_configs(root, home)? {
        let content = fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        append_config(&mut identity, &content)
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(identity)
}

fn append_config(identity: &mut Vec<u8>, content: &str) -> Result<(), String> {
    // No TOML parser: `include` anywhere, or a backslash, with which an escaped key could spell
    // it. This refuses more than Cargo would include, never less.
    if content.contains("include") || content.contains('\\') {
        return Err(
            "it names `include` or holds a backslash, so it may include files whose content would not be recorded"
                .to_owned(),
        );
    }
    identity.extend_from_slice(&(content.len() as u64).to_le_bytes());
    identity.extend_from_slice(content.as_bytes());
    Ok(())
}

/// What no identity of a build in `root` can record, for the app and the driver alike.
fn refuse_unrecordable(root: &Path) -> Result<(), String> {
    refuse_untracked_root_config(root)?;
    refuse_variables()
}

/// Cargo reads the repository's own `.cargo` configuration, `config` before `config.toml`,
/// whether or not Git tracks it, and an ignored one is in no list of inputs. So each of the two
/// that is on disk must be in the index.
fn refuse_untracked_root_config(root: &Path) -> Result<(), String> {
    for name in [".cargo/config", ".cargo/config.toml"] {
        if !root.join(name).is_file() {
            continue;
        }
        let output = Command::new("git")
            .args(["ls-files", "-z", "--cached", "--", name])
            .current_dir(root)
            .output()
            .map_err(|error| format!("cannot start git ls-files: {error}"))?;
        if !output.status.success() {
            return Err("git ls-files failed while checking the Cargo configuration".to_owned());
        }
        if output.stdout.is_empty() {
            return Err(format!(
                "remove {name}: Cargo reads it and it is not tracked, so it is not part of the build's fingerprint"
            ));
        }
    }
    Ok(())
}

fn refuse_variables() -> Result<(), String> {
    let refused = build::refused(std::env::vars());
    if refused.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "unset {}: they change the build but are not part of its input fingerprint",
            refused.join(", ")
        ))
    }
}

/// The Cargo configuration files outside the repository that a build in `root` would merge.
fn outside_configs(root: &Path, home: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    // A home given by the caller wins over this process's environment, which a Cargo
    // configuration's `[env]` can rewrite before this program starts.
    let cargo_home = cargo_home_in(
        root,
        home,
        std::env::var_os("CARGO_HOME"),
        std::env::var_os("HOME"),
    )?;
    Ok(build::outside_cargo_configs(root, &cargo_home))
}

/// Cargo's home for a build run in `root`: `.cargo` in the `home` a caller gives, else what the
/// variables say. A relative one is relative to `root`, the directory Cargo runs in.
fn cargo_home_in(
    root: &Path,
    home: Option<&Path>,
    cargo_home: Option<std::ffi::OsString>,
    home_variable: Option<std::ffi::OsString>,
) -> Result<PathBuf, String> {
    match home {
        Some(home) => Ok(root.join(home).join(".cargo")),
        None => build::cargo_home(cargo_home, home_variable, root)
            .map(|found| root.join(found))
            .ok_or_else(|| "neither CARGO_HOME nor a non-empty HOME is set".to_owned()),
    }
}

/// The bytes [`build::identity`] records, from the tools a build in `root` would run.
fn tool_identity(root: &Path) -> Result<Vec<u8>, String> {
    // Both streams: `ld -v` reports its version on stderr.
    let output = |program: &str, args: &[&str]| -> Result<String, String> {
        let output = Command::new(program)
            .args(args)
            .current_dir(root)
            .output()
            .map_err(|e| format!("{program}: {e}"))?;
        if !output.status.success() {
            return Err(format!("{program} {} failed", args.join(" ")));
        }
        let mut text = String::from_utf8(output.stdout).map_err(|e| format!("{program}: {e}"))?;
        text.push_str(&String::from_utf8(output.stderr).map_err(|e| format!("{program}: {e}"))?);
        Ok(text)
    };
    let xcrun = "/usr/bin/xcrun";
    let tools = [
        ("cargo -V", output("cargo", &["-V"])?),
        ("rustc -vV", output("rustc", &["-vV"])?),
        ("xcode-select -p", output("/usr/bin/xcode-select", &["-p"])?),
        ("sdk path", output(xcrun, &["--show-sdk-path"])?),
        ("sdk version", output(xcrun, &["--show-sdk-version"])?),
        ("clang --version", output(xcrun, &["clang", "--version"])?),
        ("ld -v", output(xcrun, &["ld", "-v"])?),
    ];
    Ok(build::identity(&tools))
}

fn io_error(error: io::Error) -> String {
    format!("app input stream I/O failed: {error}")
}

#[cfg(test)]
mod tests;
