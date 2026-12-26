//! The environment entries that redirect Git, and Git for the throwaway repositories of tests.
//! A caller's environment (a hook, `git rebase --exec`) can name another repository, and a
//! fixture's `init` or `config` would then write into that one.
//!
//! The CLI process tests include this file by path: they cannot import from the binary.

/// Environment entries that point Git at another repository, work tree, index or object store
/// than the checkout the tools read (review round 3, B1).
pub(crate) const REDIRECTIONS: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
];

/// The first redirection `set` reports as present in the environment.
// The CLI process tests include this file and use only the fixture helpers.
#[allow(dead_code)]
pub(crate) fn redirection(set: impl Fn(&str) -> bool) -> Option<&'static str> {
    REDIRECTIONS.into_iter().find(|name| set(name))
}

/// Refuses when `set` reports a redirection: Git would answer for another checkout than
/// the one named.
#[allow(dead_code)]
pub(crate) fn refuse_redirection(set: impl Fn(&str) -> bool) -> Result<(), String> {
    match redirection(set) {
        Some(name) => Err(format!(
            "the environment sets {name}, which points Git elsewhere than this checkout; unset it"
        )),
        None => Ok(()),
    }
}

/// `command` without the redirections, so that it acts on the repository it is started in.
#[cfg(test)]
pub(crate) fn isolate(command: &mut std::process::Command) -> &mut std::process::Command {
    for variable in REDIRECTIONS {
        command.env_remove(variable);
    }
    command
}

/// Git in the throwaway repository at `root`.
#[cfg(test)]
pub(crate) fn git(root: &std::path::Path) -> std::process::Command {
    let mut command = std::process::Command::new("git");
    isolate(command.current_dir(root));
    command
}

/// The trimmed stdout of a Git command that must succeed in the throwaway repository at `root`.
#[cfg(test)]
#[allow(dead_code)] // The CLI process tests need only `git`.
pub(crate) fn output(root: &std::path::Path, arguments: &[&str]) -> String {
    let output = git(root).args(arguments).output().expect("start git");
    assert!(output.status.success(), "git {arguments:?}: {output:?}");
    String::from_utf8(output.stdout)
        .expect("git output is UTF-8")
        .trim()
        .to_owned()
}
