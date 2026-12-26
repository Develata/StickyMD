//! Writes the crash record into the Note Directory the program opened at start.
//!
//! plan_ref: docs/plan/05_document_persistence.md#crash-record

use stickymd_app::execution::{CRASH_LOG_NAME, CRASH_LOG_TEMPORARY_NAME};

use crate::platform::macos::atomic_file::atomic_publish_private_in;
use crate::platform::macos::file::DirectoryHandle;

/// The record may hold a piece of the note, so it is for the owner alone. The program is ending:
/// a failure has nobody to go to.
pub fn save_crash_record_in(directory: &DirectoryHandle, record: &[u8]) {
    let _ = atomic_publish_private_in(directory, CRASH_LOG_NAME, CRASH_LOG_TEMPORARY_NAME, record);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::unique_temp_path;
    use std::os::unix::fs::MetadataExt as _;
    use stickymd_desktop::testing::contracts;

    #[test]
    fn the_newest_crash_record_replaces_the_one_before() {
        let root = unique_temp_path("crash-record");
        contracts::the_newest_crash_record_replaces_the_one_before(&root, |directory, record| {
            save_crash_record_in(&DirectoryHandle::open(directory).unwrap(), record);
            let log = std::fs::metadata(directory.join(CRASH_LOG_NAME)).unwrap();
            assert_eq!(log.mode() & 0o777, 0o600);
        });
    }
}
