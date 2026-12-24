//! The environment entries that point Git at another repository than the checkout named. A
//! caller's environment (a hook, `git rebase --exec`) can set them, and a throwaway repository
//! of a test would then write into that other one. One list for this crate's and the
//! verification tool's tests and for the tool's refusals.
//! plan_ref: docs/plan/11_testing_and_release.md#phase-verification-harness

use std::process::Command;

/// Entries that point Git at another repository, work tree, index or object store.
pub const REDIRECTIONS: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
];

/// `command` without the redirections, so that it acts on the repository it is started in.
pub fn isolate(command: &mut Command) -> &mut Command {
    for variable in REDIRECTIONS {
        command.env_remove(variable);
    }
    command
}
