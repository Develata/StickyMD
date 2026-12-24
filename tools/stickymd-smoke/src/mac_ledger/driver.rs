//! What a `mac-gui` or `mac-resources` driver was built from (plan 11 #phase-16-macos-host). The
//! fingerprint covers every local file Cargo's dep-info of the driver build lists, without the
//! CI planner, and the manifests, lockfile, Cargo configuration, toolchain and build command. It
//! is taken where the driver is built from a clean checkout and kept under the binary's SHA-256,
//! which evidence names; a driver with no such record has no inputs, and its PASS is never reused.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-16-macos-host

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use stickymd_package::app_inputs::{tracked_files, write_entry};
use stickymd_package::path_identity::lexical;

use crate::release::json;

const HEADER: &[u8] = b"StickyMD macOS driver input fingerprint v1\0";

/// Where the input records live, whatever `--ledger` names: one file per driver binary.
fn record_path(root: &Path, sha256: &str) -> PathBuf {
    root.join(crate::qualification::reserved_paths::MAC_GUI_LEDGER)
        .join("drivers")
        .join(format!("{}.json", sha256.to_ascii_lowercase()))
}

/// The fingerprint of the driver whose dep-info is `dep_info`, built in the checkout at `root`
/// with the toolchain `identity` describes and `command`.
pub(crate) fn fingerprint(
    root: &Path,
    dep_info: &str,
    identity: &[u8],
    command: &[String],
) -> Result<String, String> {
    let tracked = tracked_files(root)?;
    let mut inputs = BTreeSet::new();
    for path in dep_info_paths(dep_info)? {
        let relative = relative(root, &path)?;
        if !tracked.contains(&relative) {
            return Err(format!(
                "the driver was built from {relative}, which is not a file of the checkout"
            ));
        }
        if !crate::qualification::is_ci_planner(&relative) {
            inputs.insert(relative);
        }
    }
    // What decides the build beside the sources: features, dependencies, flags, toolchain.
    inputs.extend(tracked.into_iter().filter(|path| {
        path == "Cargo.lock"
            || path == "Cargo.toml"
            || path.ends_with("/Cargo.toml")
            || path == ".cargo/config"
            || path == ".cargo/config.toml"
            || path == "rust-toolchain.toml"
    }));
    let mut stream = HEADER.to_vec();
    for relative in &inputs {
        let content = fs::read(root.join(relative))
            .map_err(|error| format!("cannot read driver input {relative}: {error}"))?;
        write_entry(&mut stream, relative, &content).map_err(|error| error.to_string())?;
    }
    for part in [identity, command.join("\0").as_bytes()] {
        stream.extend_from_slice(&(part.len() as u64).to_le_bytes());
        stream.extend_from_slice(part);
    }
    crate::integrity::sha256_bytes(&stream)
}

/// The prerequisites of Cargo's dep-info: `target: path path`, a space in a path written `\ `.
fn dep_info_paths(text: &str) -> Result<Vec<String>, String> {
    let mut paths = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let (_, listed) = line
            .split_once(": ")
            .ok_or_else(|| format!("unexpected dep-info line {line:?}"))?;
        let mut path = String::new();
        let mut characters = listed.chars().peekable();
        while let Some(character) = characters.next() {
            match character {
                '\\' if characters.peek() == Some(&' ') => {
                    path.extend(characters.next());
                }
                ' ' => paths.extend((!path.is_empty()).then(|| std::mem::take(&mut path))),
                character => path.push(character),
            }
        }
        paths.extend((!path.is_empty()).then_some(path));
    }
    if paths.is_empty() {
        return Err("the driver's dep-info lists no file".to_owned());
    }
    Ok(paths)
}

fn relative(root: &Path, path: &str) -> Result<String, String> {
    let outside = || format!("the driver was built from {path}, outside the checkout");
    let canonical = root
        .canonicalize()
        .map_err(|error| format!("cannot resolve {}: {error}", root.display()))?;
    let path = lexical(path);
    [root, &canonical]
        .iter()
        .find_map(|root| {
            let prefix = format!("{}/", root.to_string_lossy().replace('\\', "/"));
            path.strip_prefix(&prefix).map(str::to_owned)
        })
        .ok_or_else(outside)
}

/// Keeps `inputs` as the record of the driver binary `sha256`. A record that names other inputs
/// for the binary stands: ledger records and receipts were made with it.
pub(crate) fn store(root: &Path, sha256: &str, inputs: &str) -> Result<(), String> {
    let path = record_path(root, sha256);
    match lookup(root, sha256)? {
        Some(found) if found == inputs => return Ok(()),
        Some(found) => {
            return Err(format!(
                "{} already records the inputs {found} for this binary, not {inputs}; the same bytes came from other inputs, so build a driver that differs, or move the record away and run its rows again",
                path.display()
            ));
        }
        None => {}
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    crate::atomic_evidence::write(
        &path,
        format!(
            "{{\"driver_sha256\":\"{}\",\"driver_inputs\":\"{inputs}\"}}\n",
            sha256.to_ascii_lowercase()
        )
        .as_bytes(),
    )
}

/// The inputs recorded for the driver binary `sha256`; `None` when it has no record. A record
/// that does not name that binary and a fingerprint is an error, not an absence.
pub(crate) fn lookup(root: &Path, sha256: &str) -> Result<Option<String>, String> {
    let path = record_path(root, sha256);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    let invalid = |problem: String| format!("{}: {problem}", path.display());
    let value = json::parse(text.trim_end()).map_err(invalid)?;
    let field = |key: &str| -> Result<String, String> {
        let digest = value.field(key)?.string()?.to_owned();
        crate::integrity::validate_hex(&digest, 64, key)?;
        Ok(digest.to_ascii_lowercase())
    };
    if field("driver_sha256").map_err(invalid)? != sha256.to_ascii_lowercase() {
        return Err(invalid("names another driver".to_owned()));
    }
    field("driver_inputs").map(Some).map_err(invalid)
}

#[cfg(test)]
mod tests;
