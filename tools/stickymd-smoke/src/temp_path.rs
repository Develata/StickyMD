//! Names for the temporary directories this process creates.
//! plan_ref: docs/plan/11_testing_and_release.md#phase-verification-harness

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// A path under the system temporary directory that no other caller gets; the caller creates it
/// and removes it. The process id separates live processes and the sequence separates calls, so a
/// directory already there was left by a dead process with this id and is removed first.
pub(crate) fn unique(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "stickymd-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    // Usually nothing is there. A directory that cannot be removed fails the caller's create.
    let _ = std::fs::remove_dir_all(&path);
    path
}
