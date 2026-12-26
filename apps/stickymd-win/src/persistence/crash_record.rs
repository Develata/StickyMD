//! Writes the crash record into the Note Directory.
//!
//! plan_ref: docs/plan/05_document_persistence.md#crash-record

use std::path::Path;

use stickymd_app::execution::{CRASH_LOG_NAME, CRASH_LOG_TEMPORARY_NAME};

use crate::platform::windows::atomic_file::atomic_publish;

/// The program is ending: a failure has nobody to go to.
pub fn save_crash_record_in(directory: &Path, record: &[u8]) {
    let _ = atomic_publish(
        &directory.join(CRASH_LOG_NAME),
        &directory.join(CRASH_LOG_TEMPORARY_NAME),
        record,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::unique_temp_path;
    use stickymd_desktop::testing::contracts;

    #[test]
    fn the_newest_crash_record_replaces_the_one_before() {
        let root = unique_temp_path("crash-record");
        contracts::the_newest_crash_record_replaces_the_one_before(&root, save_crash_record_in);
    }
}
