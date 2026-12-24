//! plan_ref: docs/plan/05_document_persistence.md#macos-storage

use super::*;
use crate::test_support::unique_temp_path;
use std::fs;
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;
use stickymd_core::{Generation, LineEnding};

const TAGS: &str = "com.apple.metadata:_kMDItemUserTags";

fn run(program: &str, arguments: &[&str], path: &Path) -> String {
    let output = Command::new(program)
        .args(arguments)
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{program} {arguments:?}: {output:?}"
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The ACL entries `ls -le` lists under the file, without the line naming it.
fn acl(path: &Path) -> Vec<String> {
    run("/bin/ls", &["-le"], path)
        .lines()
        .skip(1)
        .map(str::to_owned)
        .collect()
}

fn attribute_names(path: &Path) -> String {
    run("/usr/bin/xattr", &[], path)
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

struct Note {
    root: PathBuf,
    files: NoteFiles,
}

impl Note {
    fn new(label: &str, text: Option<&str>) -> Self {
        let root = unique_temp_path(label);
        fs::create_dir(&root).unwrap();
        if let Some(text) = text {
            fs::write(root.join(NOTE_NAME), text).unwrap();
        }
        let files = NoteFiles::open(&root).unwrap();
        Self { root, files }
    }

    fn path(&self) -> PathBuf {
        self.root.join(NOTE_NAME)
    }

    fn temporary(&self) -> PathBuf {
        self.root.join(TEMPORARY_NAME)
    }

    /// A save based on what is at the path now.
    fn request(&self, text: &str) -> PersistRequest {
        PersistRequest {
            generation: Generation::initial(),
            text: Arc::from(text),
            line_ending: LineEnding::Lf,
            mode: PersistMode::expecting(&self.files.observe().unwrap()),
        }
    }

    fn save(&mut self, text: &str) {
        let request = self.request(text);
        let result = self.files.persist(&request).unwrap();
        assert!(matches!(result, PersistResult::Saved { .. }), "{result:?}");
        assert_eq!(fs::read_to_string(self.path()).unwrap(), text);
    }
}

impl Drop for Note {
    fn drop(&mut self) {
        let _ = Command::new("/bin/chmod")
            .arg("-RN")
            .arg(&self.root)
            .output();
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_save_keeps_the_permissions_of_the_note() {
    for wanted in [0o600, 0o640, 0o664, 0o400] {
        let mut note = Note::new("meta-mode", Some("old"));
        set_mode(&note.path(), wanted);
        note.save("new");
        assert_eq!(mode(&note.path()), wanted, "{wanted:o}");
    }
}

#[test]
fn a_save_keeps_tags_other_attributes_and_the_acl() {
    let mut note = Note::new("meta-xattr", Some("old"));
    run("/usr/bin/xattr", &["-w", TAGS, "tag"], &note.path());
    run(
        "/usr/bin/xattr",
        &["-w", "user.stickymd.test", "kept"],
        &note.path(),
    );
    run(
        "/bin/chmod",
        &["+a", "everyone deny writeextattr"],
        &note.path(),
    );
    let before = acl(&note.path());
    assert!(!before.is_empty());
    note.save("new");
    assert_eq!(acl(&note.path()), before);
    for (name, value) in [(TAGS, "tag\n"), ("user.stickymd.test", "kept\n")] {
        assert_eq!(run("/usr/bin/xattr", &["-p", name], &note.path()), value);
    }
}

/// The text is new, so the modification time is the save's; the creation time is the file's.
#[test]
fn a_save_keeps_the_creation_time_and_not_the_modification_time() {
    for text in ["new", ""] {
        let mut note = Note::new("meta-times", Some("old"));
        run("/usr/bin/touch", &["-t", "200001010000"], &note.path());
        let old = fs::metadata(note.path()).unwrap();
        assert!(
            old.st_birthtime() < 1_000_000_000,
            "touch moves the birth time back"
        );
        let started = SystemTime::now() - Duration::from_secs(1);
        note.save(text);
        let new = fs::metadata(note.path()).unwrap();
        assert_ne!(new.ino(), old.ino(), "still an atomic replacement");
        assert_eq!(new.st_birthtime(), old.st_birthtime());
        assert!(new.modified().unwrap() >= started, "{text:?}");
    }
}

/// An entry the directory hands to new files is not one the note had.
#[test]
fn a_save_adds_no_acl_entry_from_the_directory() {
    let mut note = Note::new("meta-inherit", Some("old"));
    set_mode(&note.path(), 0o600);
    run(
        "/bin/chmod",
        &["+a", "everyone allow read,file_inherit"],
        &note.root,
    );
    note.save("new");
    assert_eq!(acl(&note.path()), Vec::<String>::new());
}

/// A temporary left by an earlier save may be readable by more users than the note is now; the
/// new text must never be in such a file.
#[test]
fn a_stale_temporary_does_not_lend_its_access_to_the_new_text() {
    let mut note = Note::new("meta-stale", Some("old"));
    set_mode(&note.path(), 0o600);
    fs::write(note.temporary(), "stale").unwrap();
    set_mode(&note.temporary(), 0o666);
    run(
        "/usr/bin/xattr",
        &["-w", "user.stale", "x"],
        &note.temporary(),
    );
    run(
        "/bin/chmod",
        &["+a", "everyone allow read"],
        &note.temporary(),
    );
    let stale = fs::metadata(note.temporary()).unwrap().ino();
    let temporary = note.temporary();
    let request = note.request("new");
    note.files
        .persist_with(
            &request,
            |_| {
                assert_ne!(fs::metadata(&temporary).unwrap().ino(), stale);
                assert_eq!(mode(&temporary), 0o600);
                assert_eq!(acl(&temporary), Vec::<String>::new());
            },
            DirectoryHandle::sync,
        )
        .unwrap();
    assert_eq!(mode(&note.path()), 0o600);
    assert!(!attribute_names(&note.path()).contains("user.stale"));
}

/// An entry that forbids deleting makes the replacement fail, as before; the temporary that
/// received the entry must not block the saves after the user takes it off.
#[test]
fn a_refused_save_does_not_block_the_saves_after_it() {
    let mut note = Note::new("meta-deny-delete", Some("old"));
    run("/bin/chmod", &["+a", "everyone deny delete"], &note.path());
    let refused = note.request("refused");
    note.files.persist(&refused).unwrap_err();
    assert_eq!(fs::read_to_string(note.path()).unwrap(), "old");
    run("/bin/chmod", &["-N"], &note.path());
    note.save("new");
}

/// The temporary of a save the guard refused carries the note's entries, and it holds text the
/// user may give up: it must still be removable.
#[test]
fn a_temporary_that_may_not_be_deleted_is_still_removed() {
    let mut note = Note::new("meta-deny-cleanup", Some("old"));
    run("/bin/chmod", &["+a", "everyone deny delete"], &note.path());
    let request = note.request("given up");
    fs::write(note.path(), "changed").unwrap();
    let result = note.files.persist(&request).unwrap();
    assert!(matches!(result, PersistResult::Conflict { .. }));
    assert_eq!(acl(&note.temporary()).len(), 1);
    note.files.remove_temporary().unwrap();
    assert!(!note.temporary().exists());
}

/// With no note to take them from, the file gets what any new file of the user's gets.
#[test]
fn a_first_save_uses_the_default_permissions() {
    let mut note = Note::new("meta-first", None);
    fs::write(note.root.join("reference"), "x").unwrap();
    note.save("new");
    assert_eq!(mode(&note.path()), mode(&note.root.join("reference")));
}
