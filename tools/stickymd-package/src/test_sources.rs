//! Which files hold nothing but tests, by name: one rule for the macOS app fingerprint and the
//! module ledger. No release build may compile such a file; the product check reads the
//! compiler's dep-info and refuses one that does.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#module-success-ledger

/// The trees whose files the rule reads; anything elsewhere is classified by its own rules.
const ROOTS: [&str; 3] = ["apps/", "crates/", "tools/"];

/// Whether `path` (repository-relative, `/`-separated) is a Rust file holding only tests:
/// `tests.rs`, `*_tests.rs`, or a file of a crate's `tests/` directory. Fixtures are not: release
/// builds embed some of them.
pub fn is_test_only(path: &str) -> bool {
    let Some(rest) = ROOTS.iter().find_map(|root| path.strip_prefix(root)) else {
        return false;
    };
    let Some(stem) = rest.strip_suffix(".rs") else {
        return false;
    };
    if rest.contains("/tests/fixtures/") {
        return false;
    }
    let name = stem.rsplit('/').next().unwrap_or(stem);
    name == "tests" || name.ends_with("_tests") || rest.split('/').nth(1) == Some("tests")
}

#[cfg(test)]
mod tests {
    use super::is_test_only;

    #[test]
    fn only_rust_files_named_as_tests_qualify() {
        for path in [
            "crates/stickymd-app/src/session/tests.rs",
            "crates/stickymd-desktop/src/shell/startup_tests.rs",
            "crates/stickymd-render/tests/phase6_math.rs",
            "crates/stickymd-desktop/tests/image_cache_saturation.rs",
            "apps/stickymd-win/src/config/tests.rs",
            "tools/stickymd-package/tests/cli.rs",
        ] {
            assert!(is_test_only(path), "{path}");
        }
        for path in [
            "crates/stickymd-desktop/src/testing.rs",
            "crates/stickymd-desktop/src/test_support.rs",
            "crates/stickymd-desktop/src/shell/shell_pins/hover.txt",
            "crates/stickymd-desktop/src/shell/tests/helper.rs",
            "crates/stickymd-render/tests/fixtures/rendering-stress.md",
            "crates/stickymd-render/tests/fixtures/generator.rs",
            "tests/fixtures/performance/image_cache_saturation.rs",
            "crates/stickymd-core/src/contests.rs",
            "crates/stickymd-core/src/lib.rs",
            "docs/tests.rs",
        ] {
            assert!(!is_test_only(path), "{path}");
        }
    }
}
