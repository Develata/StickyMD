use super::*;

fn selected(paths: &[&str]) -> Selection {
    select(
        &paths
            .iter()
            .map(|path| (*path).to_owned())
            .collect::<Vec<_>>(),
    )
}

#[test]
fn ci_reverse_dependencies_cover_downstream_behavior_without_selecting_unrelated_experiments() {
    assert_eq!(
        selected(&["crates/stickymd-core/src/undo.rs"]).modules,
        [
            Module::Core,
            Module::Render,
            Module::App,
            Module::Desktop,
            Module::Windows,
            Module::Mac
        ]
    );
    assert_eq!(
        selected(&["crates/stickymd-render/tests/table_math_pipes.rs"]).modules,
        [
            Module::Render,
            Module::App,
            Module::Desktop,
            Module::Windows,
            Module::Mac
        ]
    );
    assert_eq!(
        selected(&["crates/stickymd-app/src/flow/save.rs"]).modules,
        [Module::App, Module::Desktop, Module::Windows, Module::Mac]
    );
    assert_eq!(
        selected(&["crates/stickymd-desktop/src/frame/plan.rs"]).modules,
        [Module::Desktop, Module::Windows, Module::Mac]
    );
    assert_eq!(
        selected(&["crates/stickymd-desktop/src/shell/mod.rs"]).modules,
        [Module::Desktop, Module::Windows, Module::Mac]
    );
    assert_eq!(
        selected(&["apps/stickymd-win/src/host.rs"]).modules,
        [Module::Windows]
    );
    // The macOS host is a leaf like the Windows host: nothing depends on it, and it selects no
    // other module.
    assert_eq!(
        selected(&["apps/stickymd-mac/src/main.rs"]).modules,
        [Module::Mac]
    );
    assert_eq!(
        selected(&["apps/stickymd-mac/src/platform/macos/file.rs"]).modules,
        [Module::Mac]
    );
    assert_eq!(
        selected(&["tools/stickymd-smoke/src/release/platform_inputs.rs"]).modules,
        [Module::Smoke]
    );
    // The verification tool checks what the packaging crate builds, so it is retested too.
    assert_eq!(
        selected(&["tools/stickymd-package/src/package_path.rs"]).modules,
        [Module::Package, Module::Smoke]
    );
    assert!(selected(&["tools/stickymd-package/src/json.rs"]).full);
    assert_eq!(
        selected(&["experiments/phase-01/persistence/src/main.rs"]).modules,
        [Module::Persistence]
    );
}

#[test]
fn ci_g5_image_fixtures_select_both_consumers_and_their_reverse_dependencies() {
    let selection =
        selected(&["crates/stickymd-render/tests/fixtures/qualification-images/g5.png"]);
    let mut expected = vec![
        Module::Render,
        Module::App,
        Module::Desktop,
        Module::Windows,
        Module::Mac,
        Module::Smoke,
    ];
    expected.sort_unstable();
    assert!(!selection.full);
    assert_eq!(selection.modules, expected);
}

#[test]
fn posix_sources_select_the_macos_host_without_windows_or_portable_lanes() {
    for path in [
        "crates/stickymd-posix/src/lib.rs",
        "crates/stickymd-posix/src/file.rs",
        "crates/stickymd-posix/src/sys/macos.rs",
    ] {
        let selection = selected(&[path]);
        assert!(!selection.full);
        assert_eq!(selection.modules, [Module::Posix, Module::Mac]);
        let checks = crate::ci::Checks::for_modules(false, &selection.modules, false);
        assert!(checks.mac && checks.dependency);
        assert!(!checks.quality && !checks.headless && !checks.release && !checks.portable);
    }
}

#[test]
fn ci_shared_and_unknown_inputs_choose_full_even_alongside_known_changes() {
    for path in [
        "Cargo.toml",
        "crates/stickymd-core/Cargo.toml",
        "experiments/phase-01/persistence/Cargo.lock",
        ".cargo/config.toml",
        "rust-toolchain.toml",
        "docs/plan/AGENTS.md",
        "docs/acceptance-cases/AGENTS.md",
        "docs/plan/diagram.png",
        "docs/features/00_v1_product_behavior.md",
        "tools/stickymd-smoke/src/ci/git.rs",
        "tools/stickymd-smoke/src/development/git.rs",
        "tools/stickymd-smoke/src/runner/headless.rs",
        "tools/stickymd-smoke/src/cli.rs",
        "tools/stickymd-smoke/src/cli/options.rs",
        ".github/workflows/ci.yml",
        "tools/release/package.ps1",
        "new-module/src/lib.rs",
        "docs/unknown.md",
        // Explanatory in form, but read by packaging or compiled into tests.
        "THIRD_PARTY_NOTICES.md",
        "assets/licenses/fallback-provenance.md",
        "assets/licenses/SIL-OFL-1.1.txt",
        "tests/fixtures/performance/typical-note-seed.md",
        "tests/fixtures/performance/resource-note-seed.md",
        "tools/manual/new-driver.ps1",
        "assets/readme/build.sh",
        "tools/stickymd-smoke-old/lib.rs",
        "apps/stickymd-win/build.rs",
        "crates/stickymd-render/tests/fixtures/rendering-stress.md",
    ] {
        assert!(
            selected(&["README.md", "crates/stickymd-core/src/undo.rs", path]).full,
            "{path}"
        );
    }
}

/// Contract documents run the tool's checks and nothing else, and hide no other change.
#[test]
fn ci_contract_documents_select_no_module_but_are_named() {
    for path in [
        "docs/plan/11_testing_and_release.md",
        "docs/acceptance-cases/phase-00.md",
    ] {
        let selection = selected(&["README.md", path]);
        assert!(!selection.full && selection.contract, "{path}");
        assert!(selection.modules.is_empty(), "{path}");
        let mixed = selected(&[path, "crates/stickymd-core/src/undo.rs"]);
        assert!(mixed.contract && mixed.modules.contains(&Module::Core));
        assert!(selected(&[path, "new-module/src/lib.rs"]).full);
    }
    assert!(!selected(&["README.md"]).contract);
}

#[test]
fn ci_documentation_keeps_governance_only_and_never_masks_owned_fixtures() {
    for path in [
        "README.md",
        "README.en.md",
        "CONTRIBUTING.md",
        "docs/README.md",
        "docs/release-checklist.md",
        "docs/adr/0000-template.md",
        "experiments/phase-01/README.md",
        "tests/fixtures/performance/README.md",
        "tools/manual/phase-14-guide.md",
        "assets/readme/stickymd-overview.png",
        "docs/report/audit.md",
        "docs/tasks/maintenance.md",
        ".github/ISSUE_TEMPLATE/bug-report.yml",
    ] {
        let selection = selected(&[path]);
        assert!(!selection.full && selection.modules.is_empty(), "{path}");
    }
    assert_eq!(
        selected(&["crates/stickymd-render/tests/fixtures/note.md"]).modules,
        [
            Module::Render,
            Module::App,
            Module::Desktop,
            Module::Windows,
            Module::Mac
        ]
    );
    assert!(selected(&[]).modules.is_empty());
}

#[test]
fn ci_union_deduplicates_modules_and_preserves_both_owners_of_a_move() {
    let selection = selected(&[
        "crates/stickymd-render/old.rs",
        "experiments/phase-01/markdown-math/new.rs",
        "crates/stickymd-render/another.rs",
    ]);
    assert_eq!(
        selection.modules,
        [
            Module::Render,
            Module::App,
            Module::Desktop,
            Module::Windows,
            Module::Mac,
            Module::MarkdownMath
        ]
    );
}
