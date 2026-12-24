use super::*;
use crate::git_environment::{REDIRECTIONS, isolate};
use crate::temporary::TemporaryDirectory;

/// Git in the throwaway repository at `root`, whatever repository the environment names.
fn fixture_git(root: &Path, arguments: &[&str]) -> String {
    let mut command = std::process::Command::new("git");
    command.args(arguments).current_dir(root);
    let output = isolate(&mut command).output().expect("start git");
    assert!(output.status.success(), "git {arguments:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

struct Fixture(TemporaryDirectory);

impl Fixture {
    fn new() -> Self {
        Self(TemporaryDirectory::new("package-selection").unwrap())
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn repository(&self) -> (PathBuf, String) {
        let root = self.path().join("repository with spaces");
        fs::create_dir(&root).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[workspace.package]\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        fixture_git(&root, &["init", "--quiet"]);
        fixture_git(&root, &["add", "Cargo.toml"]);
        fixture_git(
            &root,
            &[
                "-c",
                "user.name=StickyMD test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--quiet",
                "-m",
                "fixture",
            ],
        );
        let commit = fixture_git(&root, &["rev-parse", "HEAD"]);
        (root, commit)
    }
}

#[test]
fn single_package_preserves_the_helper_behavior_without_claiming_validity() {
    let fixture = Fixture::new();
    let expected = fixture.path().join("StickyMD-old-windows-x64-portable.zip");
    fs::write(&expected, "not a verified archive").unwrap();
    fs::write(fixture.path().join("unrelated.zip"), []).unwrap();
    fs::create_dir(
        fixture
            .path()
            .join("StickyMD-directory-windows-x64-portable.zip"),
    )
    .unwrap();
    assert_eq!(resolve(fixture.path(), fixture.path()).unwrap(), expected);
}

#[test]
fn multiple_packages_select_the_current_clean_then_dirty_identity() {
    let fixture = Fixture::new();
    let (root, commit) = fixture.repository();
    let clean = fixture
        .path()
        .join(local_archive_name("0.1.0", &commit, false).unwrap());
    let dirty = fixture
        .path()
        .join(local_archive_name("0.1.0", &commit, true).unwrap());
    fs::write(&clean, []).unwrap();
    fs::write(&dirty, []).unwrap();
    assert_eq!(resolve(&root, fixture.path()).unwrap(), clean);
    fs::write(root.join("untracked.txt"), "dirty").unwrap();
    assert_eq!(resolve(&root, fixture.path()).unwrap(), dirty);
}

#[test]
fn ambiguity_and_missing_inputs_fail_without_choosing_an_old_package() {
    let fixture = Fixture::new();
    let (root, commit) = fixture.repository();
    for version in ["old-one", "old-two"] {
        fs::write(
            fixture
                .path()
                .join(format!("StickyMD-{version}-windows-x64-portable.zip")),
            [],
        )
        .unwrap();
    }
    let error = resolve(&root, fixture.path()).unwrap_err();
    assert!(error.contains(&local_archive_name("0.1.0", &commit, false).unwrap()));
    assert!(error.contains("2 package(s)"));
    assert!(resolve(&root, &fixture.path().join("missing")).is_err());
    assert!(resolve(&root, &root).unwrap_err().contains("0 package(s)"));
    assert!(resolve(fixture.path(), fixture.path()).is_err());
}

#[test]
fn local_archive_names_require_a_full_commit_and_normalize_sha_case() {
    assert_eq!(
        local_archive_name("0.1.0", &"A".repeat(40), true).unwrap(),
        "StickyMD-0.1.0-local-validation-aaaaaaaaaaaa-dirty-windows-x64-portable.zip",
    );
    for invalid in ["abc", &"z".repeat(40), &"中".repeat(14)] {
        assert!(local_archive_name("0.1.0", invalid, false).is_err());
    }
}

/// A caller's environment can name another repository. The child is this test again; every
/// redirection it is given points into a repository this test made.
#[test]
fn a_fixture_does_not_write_into_the_repository_the_environment_names() {
    const CHILD: &str = "STICKYMD_SCRATCH_PACKAGE_FIXTURE_CHILD";
    if std::env::var_os(CHILD).is_some() {
        Fixture::new().repository();
        return;
    }
    let outer = TemporaryDirectory::new("outer-repository").unwrap();
    let root = outer.path();
    fixture_git(root, &["init", "--quiet"]);
    let directory = root.join(".git");
    let config = fs::read(directory.join("config")).unwrap();
    let test = concat!(
        module_path!(),
        "::a_fixture_does_not_write_into_the_repository_the_environment_names"
    );
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", test.split_once("::").unwrap().1])
        .env(CHILD, "1");
    for variable in REDIRECTIONS {
        let target = match variable {
            "GIT_WORK_TREE" => root.to_path_buf(),
            "GIT_INDEX_FILE" => directory.join("index"),
            "GIT_OBJECT_DIRECTORY" | "GIT_ALTERNATE_OBJECT_DIRECTORIES" => {
                directory.join("objects")
            }
            _ => directory.clone(),
        };
        child.env(variable, target);
    }
    let output = child.output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{output:?}"
    );
    assert_eq!(fs::read(directory.join("config")).unwrap(), config);
    assert!(
        !directory.join("index").exists(),
        "a fixture wrote the outer index"
    );
}
