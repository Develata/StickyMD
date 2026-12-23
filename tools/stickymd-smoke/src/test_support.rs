//! Test-only filesystem fixture helpers.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_TEMP_PATH: AtomicU64 = AtomicU64::new(0);

/// A process-local unique path, not yet created. Parallel tests can read the same clock value
/// (macOS counts microseconds), so the sequence keeps them apart; the timestamp avoids reusing a
/// stale path after PID reuse.
pub(crate) fn unique_temp_path(label: &str) -> PathBuf {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let sequence = NEXT_TEMP_PATH.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "stickymd-{label}-{}-{timestamp}-{sequence}",
        std::process::id()
    ))
}
