use super::{lookup, store};
use stickymd_package::temporary::TemporaryDirectory;

/// The fingerprint is taken only on macOS, from dep-info with that system's paths.
#[cfg(unix)]
mod built {
    use super::super::fingerprint;
    use std::path::Path;
    use stickymd_package::temporary::TemporaryDirectory;

    const FILES: [&str; 9] = [
        ".cargo/config",
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "tools/stickymd-smoke/Cargo.toml",
        "tools/stickymd-smoke/src/main.rs",
        "tools/stickymd-smoke/src/ci.rs",
        "tools/stickymd-smoke/src/mac_gui/tests.rs",
        "docs/note.md",
    ];

    fn checkout() -> TemporaryDirectory {
        let directory = TemporaryDirectory::new("driver-inputs").unwrap();
        let root = directory.path();
        for path in FILES {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), "one").unwrap();
        }
        let git = |args: &[&str]| {
            let status = crate::git_environment::git(root).args(args).status();
            assert!(status.unwrap().success(), "{args:?}");
        };
        git(&["init", "--quiet"]);
        git(&["add", "."]);
        directory
    }

    /// A dep-info as Cargo writes it for a driver built from `sources`.
    fn dep_info(root: &Path, sources: &[&str]) -> String {
        let root = root.canonicalize().unwrap();
        let listed: Vec<String> = sources
            .iter()
            .map(|path| format!("{}/{path}", root.display()).replace(' ', "\\ "))
            .collect();
        format!("{}/target/driver: {}\n", root.display(), listed.join(" "))
    }

    #[test]
    fn the_fingerprint_follows_what_the_driver_is_built_from_and_nothing_else() {
        let directory = checkout();
        let root = directory.path();
        let built = dep_info(
            root,
            &[
                "tools/stickymd-smoke/src/main.rs",
                "tools/stickymd-smoke/src/mac_gui/../ci.rs",
            ],
        );
        let command = ["cargo".to_owned(), "build".to_owned()];
        let take = || fingerprint(root, &built, b"toolchain", &command).unwrap();
        let before = take();
        let changed = |path: &str| {
            std::fs::write(root.join(path), "two").unwrap();
            let after = take();
            std::fs::write(root.join(path), "one").unwrap();
            after != before
        };
        for path in [
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".cargo/config",
            "tools/stickymd-smoke/Cargo.toml",
            "tools/stickymd-smoke/src/main.rs",
        ] {
            assert!(changed(path), "{path}");
        }
        // The planner the driver compiles but no run uses, and files it does not compile.
        for path in [
            "tools/stickymd-smoke/src/ci.rs",
            "tools/stickymd-smoke/src/mac_gui/tests.rs",
            "docs/note.md",
        ] {
            assert!(!changed(path), "{path}");
        }
        assert_ne!(
            before,
            fingerprint(root, &built, b"other", &command).unwrap()
        );
        assert_ne!(
            before,
            fingerprint(root, &built, b"toolchain", &command[..1]).unwrap()
        );
        directory.close().unwrap();
    }

    /// A dep-info that names a file the checkout does not hold gives no fingerprint.
    #[test]
    fn a_source_outside_the_checkout_or_unlisted_gives_no_fingerprint() {
        let directory = checkout();
        let root = directory.path();
        let take = |dep_info: &str| fingerprint(root, dep_info, b"toolchain", &[]);
        for bad in [
            "driver: /elsewhere/main.rs\n".to_owned(),
            dep_info(root, &["tools/stickymd-smoke/src/generated.rs"]),
            "driver:\n".to_owned(),
            "not a rule\n".to_owned(),
        ] {
            assert!(take(&bad).is_err(), "{bad}");
        }
        directory.close().unwrap();
    }
}

#[test]
fn a_record_is_found_by_its_binary_and_a_wrong_one_is_an_error() {
    let directory = TemporaryDirectory::new("driver-record").unwrap();
    let root = directory.path();
    let (binary, other, inputs) = ("a".repeat(64), "b".repeat(64), "c".repeat(64));
    assert_eq!(lookup(root, &binary).unwrap(), None);
    store(root, &binary, &inputs).unwrap();
    assert_eq!(lookup(root, &binary).unwrap(), Some(inputs.clone()));
    assert_eq!(lookup(root, &other).unwrap(), None);
    // The same inputs again are fine; others never replace the record.
    store(root, &binary, &inputs).unwrap();
    assert!(
        store(root, &binary, &other)
            .unwrap_err()
            .contains("already records")
    );
    assert_eq!(lookup(root, &binary).unwrap(), Some(inputs.clone()));
    let record = |sha: &str| super::record_path(root, sha);
    std::fs::copy(record(&binary), record(&other)).unwrap();
    assert!(lookup(root, &other).unwrap_err().contains("another driver"));
    std::fs::write(record(&binary), "{}").unwrap();
    assert!(lookup(root, &binary).is_err());
    directory.close().unwrap();
}
