//! The environment entries that redirect Git, and Git for the throwaway repositories of tests.
//! A caller's environment (a hook, `git rebase --exec`) can name another repository, and a
//! fixture's `init` or `config` would then write into that one.
//!
//! The CLI process tests include this file by path: they cannot import from the binary.

pub(crate) use stickymd_package::git_environment::REDIRECTIONS;
#[cfg(test)]
pub(crate) use stickymd_package::git_environment::isolate;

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
