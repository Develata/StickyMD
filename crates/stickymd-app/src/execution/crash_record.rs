//! What is kept of a crash: one short text for each panic. The host writes it, whole and in place
//! of the one before, to [`CRASH_LOG_NAME`] in the Note Directory.
//!
//! plan_ref: docs/plan/05_document_persistence.md#crash-record

use std::fmt::Display;

pub const CRASH_LOG_NAME: &str = "crash.log";
pub const CRASH_LOG_TEMPORARY_NAME: &str = "crash.log.tmp";

/// The product version. A build may not read it from the environment (plan 11, the product
/// boundary); a test compares it with Cargo's.
const VERSION: &str = "0.3.0";

/// A panic can carry the whole value it failed on, the note's text among them.
const MAX_MESSAGE_CHARS: usize = 1000;

/// From now on `write` gets the record of every panic of the process, on the thread that panics
/// and before anything unwinds or aborts. It must not panic itself and has nowhere to report a
/// failure to.
pub fn record_crashes(write: impl Fn(&[u8]) + Send + Sync + 'static) {
    let earlier = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let thread = std::thread::current();
        let place = panic
            .location()
            .map_or_else(|| "?".into(), ToString::to_string);
        let message = panic.payload_as_str().unwrap_or("?");
        write(record(thread.name().unwrap_or("?"), place, message).as_bytes());
        earlier(panic);
    }));
}

fn record(thread: &str, place: impl Display, message: &str) -> String {
    let kept = message
        .char_indices()
        .nth(MAX_MESSAGE_CHARS)
        .map_or(message.len(), |(end, _)| end);
    format!(
        "StickyMD {VERSION} {} {}\nthread: {thread}\nplace: {place}\nmessage: {}\n",
        std::env::consts::OS,
        std::env::consts::ARCH,
        &message[..kept],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    const CHILD: &str = "STICKYMD_TEST_CRASH_RECORD";

    #[test]
    fn the_record_names_this_version() {
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn a_long_message_is_cut_between_characters() {
        let text = record("main", "a.rs:1:2", &"稿".repeat(MAX_MESSAGE_CHARS + 1));
        assert!(text.contains("\nthread: main\nplace: a.rs:1:2\nmessage: 稿"));
        assert_eq!(text.matches('稿').count(), MAX_MESSAGE_CHARS);
    }

    /// The hook belongs to the process, so a process of its own sets it.
    #[test]
    fn a_panic_on_any_thread_is_recorded() {
        if std::env::var_os(CHILD).is_some() {
            record_crashes(|bytes| print!("[{}]", String::from_utf8_lossy(bytes)));
            std::thread::Builder::new()
                .name("worker".into())
                .spawn(|| panic!("lost {}", 7))
                .unwrap()
                .join()
                .unwrap_err();
            return;
        }
        let name = std::thread::current().name().unwrap().to_owned();
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{shown}");
        assert!(shown.contains("\nthread: worker\nplace: "), "{shown}");
        assert!(shown.contains("crash_record.rs:"), "{shown}");
        assert!(shown.contains("\nmessage: lost 7\n]"), "{shown}");
        // What a panic printed before is still printed.
        assert!(String::from_utf8_lossy(&output.stderr).contains("lost 7"));
    }
}
