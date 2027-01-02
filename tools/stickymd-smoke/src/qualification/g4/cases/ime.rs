//! Exact Microsoft Pinyin and WeType functional qualification.
//!
//! plan_ref: docs/plan/11_testing_and_release.md#phase-verification-harness

use std::borrow::Cow;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;

mod numeric;

use super::super::super::exact_desktop::{
    Checks, copy_directory, io_error, seed_note, start_until_editor_ready_with_log,
    wait_for_config, wait_for_layout, wait_note as wait_raw_note, wait_until,
};
use crate::window_control::{ImeProfile, ImeProfileGuard, WindowHandle};

const AUTOSAVE_OBSERVATION: Duration = Duration::from_millis(800);
const INPUT_PROJECTION_OBSERVATION: Duration = Duration::from_millis(600);
const IME_COMMIT_SETTLE: Duration = Duration::from_millis(100);
const SOURCE_PREFIX: &str = "StickyMD IME baseline: ";
/// Separates the two matches of the Search fixture `{term}{SEARCH_SEPARATOR}{term}`.
const SEARCH_SEPARATOR: &str = "\n分隔\n";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OrdinaryInputRecovery {
    PhysicalModeCorrection,
    ProfileReassertion,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RecoveryAction {
    PhysicalShift,
    ReassertProfile,
    ConfirmOpen,
    ConfirmNative,
}

const PHYSICAL_MODE_CORRECTION_ACTIONS: &[RecoveryAction] = &[
    RecoveryAction::PhysicalShift,
    RecoveryAction::ReassertProfile,
    RecoveryAction::ConfirmOpen,
    RecoveryAction::ConfirmNative,
];
const PROFILE_REASSERTION_ACTIONS: &[RecoveryAction] = &[RecoveryAction::ReassertProfile];

impl OrdinaryInputRecovery {
    const fn for_session(composition_confirmed: bool) -> Self {
        if composition_confirmed {
            Self::ProfileReassertion
        } else {
            Self::PhysicalModeCorrection
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::PhysicalModeCorrection => "physical input mode correction",
            Self::ProfileReassertion => "profile reassertion",
        }
    }

    const fn actions(self) -> &'static [RecoveryAction] {
        match self {
            Self::PhysicalModeCorrection => PHYSICAL_MODE_CORRECTION_ACTIONS,
            Self::ProfileReassertion => PROFILE_REASSERTION_ACTIONS,
        }
    }
}

struct RealImeSession<'guard> {
    profile: ImeProfile,
    /// The `ime=` parameter of every label this session records.
    profile_key: &'static str,
    profile_guard: &'guard ImeProfileGuard,
    window: WindowHandle,
    mode_corrected: bool,
    composition_confirmed: bool,
    /// Checks that held for this profile; the case keeps them only if the profile passes.
    recorded: Checks,
}

impl<'guard> RealImeSession<'guard> {
    fn new(
        profile: ImeProfile,
        profile_key: &'static str,
        profile_guard: &'guard ImeProfileGuard,
        window: WindowHandle,
    ) -> Self {
        Self {
            profile,
            profile_key,
            profile_guard,
            window,
            mode_corrected: false,
            composition_confirmed: false,
            recorded: Checks::default(),
        }
    }

    /// Records `name` for this profile, with `params` besides `ime`.
    fn record(&mut self, name: &str, params: &[(&str, &str)]) {
        let mut all = Vec::with_capacity(params.len() + 1);
        all.push(("ime", self.profile_key));
        all.extend_from_slice(params);
        self.recorded.record(name, &all);
    }

    fn restore_input_mode(&mut self) -> Result<(), String> {
        if !self.mode_corrected {
            return Ok(());
        }
        crate::window_control::focus_source_editor(self.window)?;
        crate::window_control::press_escape(self.window)?;
        crate::window_control::press_shift(self.window)?;
        self.mode_corrected = false;
        Ok(())
    }

    fn recover_after_ordinary_input(&mut self) -> Result<OrdinaryInputRecovery, String> {
        let recovery = OrdinaryInputRecovery::for_session(self.composition_confirmed);
        for action in recovery.actions() {
            match action {
                RecoveryAction::PhysicalShift => {
                    if self.mode_corrected {
                        return Err(format!(
                            "{} returned to ordinary ASCII after its physical input mode was already corrected",
                            self.profile.name()
                        ));
                    }
                    crate::window_control::press_shift(self.window)?;
                    // Set this immediately after the physical toggle so every
                    // later error path restores the desktop input mode.
                    self.mode_corrected = true;
                }
                RecoveryAction::ReassertProfile => {
                    self.profile_guard.reassert(self.window)?;
                }
                RecoveryAction::ConfirmOpen => {
                    crate::window_control::set_ime_open_status(self.window, true)?;
                }
                RecoveryAction::ConfirmNative => {
                    crate::window_control::set_ime_native_mode(self.window, true)?;
                }
            }
        }
        Ok(recovery)
    }

    fn confirm_composition(&mut self) {
        self.composition_confirmed = true;
    }
}

impl Drop for RealImeSession<'_> {
    fn drop(&mut self) {
        let _ = self.restore_input_mode();
    }
}

pub(super) fn g4_06(repository: &Path, program: &Path, checks: &mut Checks) -> Result<(), String> {
    let parent = program.parent().ok_or_else(|| {
        format!(
            "G4-06 program directory has no parent: {}",
            program.display()
        )
    })?;
    for (profile, suffix, key) in [
        (ImeProfile::MicrosoftPinyin, "microsoft-pinyin", "pinyin"),
        (ImeProfile::WeType, "wetype", "wetype"),
    ] {
        // Each profile owns a fresh portable directory. The first profile's
        // 40% opacity and left-dock coverage must not become the second
        // profile's startup state or move its physical input target off-screen.
        let profile_program = parent.join(format!("g4-06-{suffix}"));
        copy_directory(program, &profile_program)?;
        checks.extend(exercise_profile(
            repository,
            &profile_program,
            profile,
            key,
        )?);
    }
    Ok(())
}

/// Runs the functional matrix for `profile`; returns its checks only if every step and
/// every restore succeeded.
fn exercise_profile(
    repository: &Path,
    program: &Path,
    profile: ImeProfile,
    profile_key: &'static str,
) -> Result<Checks, String> {
    seed_note(program, SOURCE_PREFIX)?;
    let executable = program.join("StickyMD.exe");
    let log = if std::env::var("STICKYMD_LOCAL_PREFLIGHT_DIAGNOSTICS").as_deref() == Ok("1") {
        let path = program.join("local-ime-events.log");
        println!("LOCAL_PREFLIGHT_IME_LOG={}", path.display());
        Some(path)
    } else {
        None
    };
    let mut child = start_until_editor_ready_with_log(&executable, log.as_deref())?;
    wait_for_layout(program)?;
    let window = crate::window_control::visible_window(child.id())?;
    crate::window_control::focus_source_editor(window)?;
    crate::window_control::press_document_end(window)?;

    crate::window_control::focus_shell_desktop(window)?;
    crate::window_control::focus_source_editor(window)?;
    crate::window_control::press_document_end(window)?;
    let profile_guard = ImeProfileGuard::activate(profile, window)?;
    let mut ime = RealImeSession::new(profile, profile_key, &profile_guard, window);
    ime.record("ime-profile-activated", &[]);
    let checks = (|| {
        crate::window_control::set_ime_open_status(window, true)?;
        crate::window_control::set_ime_native_mode(window, true)?;
        let term = source_commit_and_undo(program, window, &mut ime)
            .map_err(|error| format!("source commit/Undo: {error}"))?;
        source_cancel_is_non_mutating(program, window, &mut ime)
            .map_err(|error| format!("source cancel: {error}"))?;
        selection_commit_is_one_undo(program, window, &mut ime)
            .map_err(|error| format!("selection commit/Undo: {error}"))?;
        search_fields_accept_real_ime(repository, program, child.id(), window, &mut ime, &term)
            .map_err(|error| format!("Search query/replacement: {error}"))?;
        runtime_states_accept_real_ime(program, window, child.id(), &mut ime)
            .map_err(|error| format!("runtime state matrix: {error}"))?;
        numeric::run(repository, program, child.id(), window, &mut ime, &term)
            .map_err(|error| format!("numeric field native matrix: {error}"))
    })();

    let mode_restore = ime.restore_input_mode();
    let recorded = std::mem::take(&mut ime.recorded);
    drop(ime);
    let child_cleanup = child.kill_and_wait();
    let profile_restore = profile_guard.restore();
    combine_profile_results(
        profile,
        checks,
        mode_restore,
        child_cleanup,
        profile_restore,
    )
    .map(|()| recorded)
}

fn combine_profile_results(
    profile: ImeProfile,
    checks: Result<(), String>,
    mode_restore: Result<(), String>,
    child_cleanup: Result<(), String>,
    profile_restore: Result<(), String>,
) -> Result<(), String> {
    let mut failures = Vec::new();
    if let Err(error) = checks {
        failures.push(error);
    }
    if let Err(error) = mode_restore {
        failures.push(format!("physical input mode restore: {error}"));
    }
    if let Err(error) = child_cleanup {
        failures.push(format!("StickyMD cleanup: {error}"));
    }
    if let Err(error) = profile_restore {
        failures.push(format!("original input profile restore: {error}"));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("{}: {}", profile.name(), failures.join("; ")))
    }
}

fn source_commit_and_undo(
    program: &Path,
    window: WindowHandle,
    ime: &mut RealImeSession<'_>,
) -> Result<String, String> {
    begin_preedit(program, window, SOURCE_PREFIX, "shuxue", ime)?;
    crate::window_control::press_arrow_left(window)?;
    crate::window_control::press_arrow_right(window)?;
    crate::window_control::press_backspace(window)?;
    crate::window_control::type_ascii_letters(window, "e")?;
    commit_first_candidate(window)?;
    wait_note(program, |text| {
        text.strip_prefix(SOURCE_PREFIX)
            .is_some_and(valid_cjk_commit)
    })
    .map_err(|error| format!("commit did not produce durable CJK text: {error}"))?;
    let committed = read_note(program)?;
    let term = committed
        .strip_prefix(SOURCE_PREFIX)
        .ok_or_else(|| format!("{} commit replaced the source prefix", ime.profile.name()))?
        .to_owned();

    type_mixed_ascii(program, window, &format!("{SOURCE_PREFIX}{term}"))?;
    crate::window_control::press_undo(window)?;
    wait_note(program, |text| text == committed)
        .map_err(|error| format!("mixed ASCII Undo did not restore CJK commit: {error}"))?;
    crate::window_control::set_ime_native_mode(window, true)?;
    crate::window_control::press_undo(window)?;
    wait_note(program, |text| text == SOURCE_PREFIX)
        .map_err(|error| format!("IME commit Undo did not restore source prefix: {error}"))?;
    ime.record("ime-commit-undo", &[("mode", "source")]);
    capture_search_fixture_term(program, window, ime)
}

fn capture_search_fixture_term(
    program: &Path,
    window: WindowHandle,
    ime: &mut RealImeSession<'_>,
) -> Result<String, String> {
    begin_preedit(program, window, SOURCE_PREFIX, "shuxue", ime)?;
    commit_first_candidate(window)?;
    wait_note(program, |text| {
        text.strip_prefix(SOURCE_PREFIX)
            .is_some_and(valid_cjk_commit)
    })
    .map_err(|error| format!("Search fixture commit did not produce durable CJK text: {error}"))?;
    let committed = read_note(program)?;
    let term = committed
        .strip_prefix(SOURCE_PREFIX)
        .ok_or_else(|| {
            format!(
                "{} Search fixture replaced the source prefix",
                ime.profile.name()
            )
        })?
        .to_owned();
    crate::window_control::press_undo(window)?;
    wait_note(program, |text| text == SOURCE_PREFIX)
        .map_err(|error| format!("Search fixture Undo did not restore source prefix: {error}"))?;
    Ok(term)
}

fn type_mixed_ascii(
    program: &Path,
    window: WindowHandle,
    committed_prefix: &str,
) -> Result<(), String> {
    let expected = format!("{committed_prefix}rust");
    crate::window_control::set_ime_open_status(window, true)?;
    crate::window_control::set_ime_native_mode(window, true)?;
    crate::window_control::type_ascii_letters(window, "rust")?;
    if !wait_for_dirty_projection(window)? {
        // Some Simplified-Chinese TIPs keep alphabetic input in composition
        // while native mode is active. Enter is the user-level operation that
        // commits that raw romanization; unlike a candidate-selection Space,
        // it deterministically yields `rust`.
        crate::window_control::press_enter(window)?;
        thread::sleep(IME_COMMIT_SETTLE);
    }
    wait_note(program, |text| text == expected)
        .map(|_| ())
        .map_err(|error| format!("mixed ASCII segment did not become durable: {error}"))
}

fn source_cancel_is_non_mutating(
    program: &Path,
    window: WindowHandle,
    ime: &mut RealImeSession<'_>,
) -> Result<(), String> {
    begin_preedit(program, window, SOURCE_PREFIX, "nihao", ime)?;
    crate::window_control::press_escape(window)?;
    thread::sleep(AUTOSAVE_OBSERVATION);
    assert_note(
        program,
        SOURCE_PREFIX,
        "Escape cancel mutated canonical text",
    )?;
    ime.record("ime-cancel-non-mutating", &[]);
    Ok(())
}

fn selection_commit_is_one_undo(
    program: &Path,
    window: WindowHandle,
    ime: &mut RealImeSession<'_>,
) -> Result<(), String> {
    const SELECTED: &str = "selection target";
    replace_document(program, window, SELECTED)?;
    crate::window_control::press_select_all(window)?;
    begin_preedit(program, window, SELECTED, "nihao", ime)?;
    commit_first_candidate(window)?;
    wait_note(program, valid_cjk_commit)?;
    crate::window_control::press_undo(window)?;
    wait_note(program, |text| text == SELECTED)?;
    ime.record("ime-selection-commit-one-undo", &[]);
    Ok(())
}

fn search_fields_accept_real_ime(
    repository: &Path,
    program: &Path,
    process_id: u32,
    window: WindowHandle,
    ime: &mut RealImeSession<'_>,
    term: &str,
) -> Result<(), String> {
    let document = format!("{term}{SEARCH_SEPARATOR}{term}");
    replace_document(program, window, &document)?;

    crate::window_control::press_find(window)?;
    begin_preedit(program, window, &document, "shuxue", ime)?;
    commit_first_candidate(window)?;
    // A second composition is cancelled in the existing query. Ctrl+3 must
    // stay in Source while it is active; Esc must leave the Search open. The
    // later copied match is a positive witness that the committed query survived.
    begin_preedit(program, window, &document, "nihao", ime)?;
    super::diagnostics::step(repository, program, process_id, "search-01-preedit")?;
    crate::window_control::press_preview_shortcut(window)?;
    // The config already reads Source: hold it there so a wrong switch to Preview shows.
    super::hold("Ctrl+3 during composition keeps Source", || {
        if crate::qualification::exact_desktop::config_contains(program, "view_mode = \"source\"")?
        {
            Ok(())
        } else {
            Err("the config no longer reads view_mode = \"source\"".to_owned())
        }
    })?;
    super::diagnostics::step(
        repository,
        program,
        process_id,
        "search-02-after-preview-shortcut",
    )?;
    crate::window_control::press_escape(window)?;
    thread::sleep(IME_COMMIT_SETTLE);
    super::diagnostics::step(repository, program, process_id, "search-03-after-escape")?;
    crate::window_control::press_control_enter(window)?;
    thread::sleep(AUTOSAVE_OBSERVATION);
    assert_note(
        program,
        &document,
        "Find-only accepted a replacement command",
    )?;
    ime.record("ime-find-no-replace", &[]);
    crate::window_control::press_arrow_down(window)?;
    crate::window_control::press_arrow_up(window)?;
    crate::window_control::press_arrow_down(window)?;
    crate::window_control::press_find(window)?;
    crate::window_control::clear_clipboard()?;
    crate::window_control::press_copy(window)?;
    let mut selected = String::new();
    wait_until("Search IME copied match", || {
        selected = crate::window_control::clipboard_text()?.unwrap_or_default();
        Ok(selected == term)
    }).map_err(|error| format!("{} Search IME query did not select its committed source term: expected={term:?} observed={selected:?}; {error}", ime.profile.name()))?;
    ime.record("ime-find-query-selects-term", &[]);
    ime.record("ime-search-escape-retains-query", &[]);
    ime.record("ime-search-composition-blocks-preview", &[]);

    crate::window_control::press_replace(window)?;
    begin_preedit(program, window, &document, "nihao", ime)?;
    commit_first_candidate(window)?;
    crate::window_control::press_control_enter(window)?;
    wait_note(program, |text| text != document && text.contains(term))?;
    let replaced = read_note(program)?;
    if replacement_fragment(&replaced, term).is_none() {
        return Err(format!(
            "{} replacement did not replace one match with a committed CJK fragment: observed={replaced:?}",
            ime.profile.name()
        ));
    }
    ime.record("ime-replace-commit", &[]);
    crate::window_control::press_find(window)?;
    crate::window_control::press_undo(window)?;
    wait_note(program, |text| text == document)?;
    ime.record("ime-replace-undo", &[]);
    Ok(())
}

fn runtime_states_accept_real_ime(
    program: &Path,
    window: WindowHandle,
    process_id: u32,
    ime: &mut RealImeSession<'_>,
) -> Result<(), String> {
    const BASELINE: &str = "真实输入法状态基线";

    replace_document(program, window, BASELINE)?;
    crate::window_control::switch_to_split(window)?;
    wait_for_config(program, "view_mode = \"split\"")?;
    commit_and_undo(program, window, BASELINE, "nihao", ime, "Split")?;
    ime.record("ime-commit-undo", &[("mode", "split")]);

    crate::window_control::switch_to_source(process_id)?;
    wait_for_config(program, "view_mode = \"source\"")?;
    // Move away from the default 96 before testing it; no default-state PASS.
    for (opacity, label) in [(40, "40"), (70, "70"), (96, "96"), (100, "100")] {
        crate::window_control::click_toolbar(
            window,
            crate::window_control::ToolbarControl::Opacity,
        )?;
        crate::window_control::commit_opacity_slider(window, opacity)?;
        wait_for_config(program, &format!("opacity = {opacity}"))?;
        commit_and_undo(program, window, BASELINE, "shijie", ime, label)?;
        ime.record("ime-commit-undo", &[("opacity", label)]);
    }

    use crate::window_control::PrimaryDockEdge::{Left, Right, Top};
    for (edge, label) in [(Left, "left"), (Right, "right"), (Top, "top")] {
        crate::window_control::move_to_primary_edge(window, edge)?;
        wait_for_config(program, &format!("dock_edge = \"{label}\""))?;
        crate::window_control::focus_source_editor(window)
            .map_err(|error| format!("{label}-dock focus: {error}"))?;
        crate::window_control::press_document_end(window)?;
        begin_preedit(program, window, BASELINE, "zhongwen", ime)
            .map_err(|error| format!("{label}-dock preedit: {error}"))?;
        super::dock::assert_edge(window, edge, false, "real IME typing guard")?;
        ime.record("ime-composition-no-collapse", &[("edge", label)]);
        commit_first_candidate(window)?;
        wait_note(program, |text| {
            text.strip_prefix(BASELINE).is_some_and(valid_cjk_commit)
        })?;
        crate::window_control::press_undo(window)?;
        wait_note(program, |text| text == BASELINE)?;
        ime.record("ime-commit-undo", &[("edge", label)]);

        begin_preedit(program, window, BASELINE, "nihao", ime)?;
        crate::window_control::press_escape(window)?;
        thread::sleep(AUTOSAVE_OBSERVATION);
        assert_note(program, BASELINE, "docked Esc committed the preedit")?;
        if title_is_dirty(&crate::window_control::title(window)?) {
            return Err(format!("{label}-dock Esc left the note dirty"));
        }
        super::dock::assert_edge(window, edge, false, "IME Esc must not collapse")?;
        commit_and_undo(program, window, BASELINE, "shijie", ime, label)?;
        ime.record("ime-escape-keeps-dock", &[("edge", label)]);
    }

    crate::window_control::move_to_primary_floating(window)?;
    wait_for_config(program, "dock_edge = \"none\"")?;
    focus_loss_keeps_the_composition(program, window, BASELINE, ime)?;
    crate::window_control::press_document_end(window)?;
    begin_preedit(program, window, BASELINE, "zaijian", ime)
        .map_err(|error| format!("refocus preedit: {error}"))?;
    commit_first_candidate(window)?;
    wait_note(program, |text| {
        text.strip_prefix(BASELINE).is_some_and(valid_cjk_commit)
    })?;
    crate::window_control::press_undo(window)?;
    wait_note(program, |text| text == BASELINE)?;
    ime.record("ime-refocus-commit-undo", &[]);
    Ok(())
}

/// Losing the focus writes the displayed composition into the note, once and as one undo
/// entry (`docs/plan/07_editor_and_ime.md#composition-kept`). Leaves `baseline` in the note
/// and the Source editor focused.
fn focus_loss_keeps_the_composition(
    program: &Path,
    window: WindowHandle,
    baseline: &str,
    ime: &mut RealImeSession<'_>,
) -> Result<(), String> {
    const ROMANIZATION: &str = "nihao";
    let name = ime.profile.name();
    begin_preedit(program, window, baseline, ROMANIZATION, ime)
        .map_err(|error| format!("pre-refocus composition: {error}"))?;
    crate::window_control::focus_shell_desktop(window)?;
    // The write and its save both follow from the focus loss, so wait for them before asking
    // for the focus back: a text that arrives only then would be a late commit.
    let kept = wait_note(program, |text| {
        text.strip_prefix(baseline)
            .is_some_and(|written| is_displayed_composition(written, ROMANIZATION))
    })
    .map_err(|error| {
        format!(
            "{name} focus loss did not keep the composition: observed={:?}; {error}",
            read_note(program)
        )
    })?;
    crate::window_control::request_window_foreground(window)
        .map_err(|error| format!("post-composition native refocus: {error}"))?;
    crate::window_control::focus_source_editor(window)
        .map_err(|error| format!("post-composition refocus: {error}"))?;
    // A late commit shows as an unsaved edit and, after the autosave debounce, on disk; check
    // both before the next edit can mask it.
    thread::sleep(AUTOSAVE_OBSERVATION);
    if title_is_dirty(&crate::window_control::title(window)?) {
        return Err(format!(
            "{name} changed the note again after the focus loss"
        ));
    }
    assert_note(
        program,
        &kept,
        "the composition kept at the focus loss changed afterwards",
    )?;
    crate::window_control::press_undo(window)?;
    wait_note(program, |text| text == baseline)
        .map_err(|error| format!("one Undo did not remove the kept composition: {error}"))?;
    ime.record("ime-focus-loss-keeps-text", &[]);
    Ok(())
}

fn commit_and_undo(
    program: &Path,
    window: WindowHandle,
    baseline: &str,
    romanization: &str,
    ime: &mut RealImeSession<'_>,
    context: &str,
) -> Result<(), String> {
    crate::window_control::focus_source_editor(window)
        .map_err(|error| format!("{context} focus: {error}"))?;
    crate::window_control::press_document_end(window)?;
    begin_preedit(program, window, baseline, romanization, ime)
        .map_err(|error| format!("{context} preedit: {error}"))?;
    commit_first_candidate(window)?;
    wait_note(program, |text| {
        text.strip_prefix(baseline).is_some_and(valid_cjk_commit)
    })?;
    crate::window_control::press_undo(window)?;
    wait_note(program, |text| text == baseline)
        .map(|_| ())
        .map_err(|error| format!("{context} IME roundtrip failed: {error}"))
}

fn begin_preedit(
    program: &Path,
    window: WindowHandle,
    durable_before: &str,
    romanization: &str,
    ime: &mut RealImeSession<'_>,
) -> Result<(), String> {
    let _ = crate::window_control::focus_window(window)?;
    ime.profile_guard.reassert(window)?;
    crate::window_control::set_ime_open_status(window, true)?;
    crate::window_control::set_ime_native_mode(window, true)?;
    crate::window_control::type_ascii_letters(window, romanization)?;
    let ordinary_edit = wait_for_dirty_projection(window)?;
    if !ordinary_edit {
        thread::sleep(AUTOSAVE_OBSERVATION.saturating_sub(INPUT_PROJECTION_OBSERVATION));
        assert_note(
            program,
            durable_before,
            &format!(
                "{} preedit crossed into durable text before commit",
                ime.profile.name()
            ),
        )?;
        ime.confirm_composition();
        ime.record("ime-preedit-not-durable", &[]);
        return Ok(());
    }

    // A newly activated TIP can consume the tail of the first key sequence as
    // composition after committing its leading key as ordinary text. Cancel
    // that residual composition before Ctrl+Z; otherwise the IME, rather than
    // DocumentState, consumes the recovery shortcut.
    crate::window_control::press_escape(window)?;
    thread::sleep(Duration::from_millis(100));
    crate::window_control::press_undo(window)?;
    wait_note(program, |text| text == durable_before).map_err(|error| {
        format!(
            "{} could not roll back ordinary text emitted while opening composition: {error}",
            ime.profile.name()
        )
    })?;
    let recovery = ime.recover_after_ordinary_input()?.label();
    crate::window_control::type_ascii_letters(window, romanization)?;
    if wait_for_dirty_projection(window)? {
        crate::window_control::press_escape(window)?;
        crate::window_control::press_undo(window)?;
        let _ = wait_note(program, |text| text == durable_before);
        return Err(format!(
            "{} emitted ordinary ASCII instead of an active composition after one {recovery}",
            ime.profile.name(),
        ));
    }
    thread::sleep(AUTOSAVE_OBSERVATION.saturating_sub(INPUT_PROJECTION_OBSERVATION));
    assert_note(
        program,
        durable_before,
        &format!(
            "{} preedit crossed into durable text after {recovery}",
            ime.profile.name(),
        ),
    )?;
    ime.confirm_composition();
    ime.record("ime-preedit-not-durable", &[]);
    Ok(())
}

fn commit_first_candidate(window: WindowHandle) -> Result<(), String> {
    crate::window_control::press_space(window)?;
    // The physical key returns before the target event loop has necessarily
    // reduced the asynchronous Ime::Commit into its Source/Search session.
    // There is no cross-process projection of that private state, so keep one
    // narrow bounded settle here rather than retrying a non-idempotent action.
    thread::sleep(IME_COMMIT_SETTLE);
    Ok(())
}

fn wait_for_dirty_projection(window: WindowHandle) -> Result<bool, String> {
    let deadline = std::time::Instant::now() + INPUT_PROJECTION_OBSERVATION;
    loop {
        let title = crate::window_control::title(window)?;
        if title_is_dirty(&title) {
            return Ok(true);
        }
        if title != "StickyMD" {
            return Err(format!(
                "unexpected StickyMD title while classifying IME input: {title:?}"
            ));
        }
        if std::time::Instant::now() >= deadline {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn title_is_dirty(title: &str) -> bool {
    title == "StickyMD *" || title.starts_with("StickyMD * — ")
}

fn replace_document(program: &Path, window: WindowHandle, text: &str) -> Result<(), String> {
    crate::window_control::focus_source_editor(window)?;
    crate::window_control::set_clipboard_text(text)?;
    crate::window_control::press_select_all(window)?;
    crate::window_control::press_paste(window)?;
    wait_note(program, |observed| observed == text).map(|_| ())
}

fn read_note(program: &Path) -> Result<String, String> {
    fs::read_to_string(program.join("note/note.md"))
        .map(|text| canonical_line_endings(&text).into_owned())
        .map_err(io_error)
}

fn wait_note(program: &Path, accepted: impl Fn(&str) -> bool) -> Result<String, String> {
    wait_raw_note(program, |text| accepted(&canonical_line_endings(text)))
        .map(|text| canonical_line_endings(&text).into_owned())
}

fn canonical_line_endings(text: &str) -> Cow<'_, str> {
    if text.contains("\r\n") {
        Cow::Owned(text.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

fn assert_note(program: &Path, expected: &str, context: &str) -> Result<(), String> {
    let observed = read_note(program)?;
    if observed == expected {
        Ok(())
    } else {
        Err(format!(
            "{context}: expected={expected:?} observed={observed:?}"
        ))
    }
}

/// What replaced exactly one `term` of the Search fixture, when everything else is unchanged
/// and it is a single-line CJK commit other than `term` itself (so neither an empty
/// replacement, a kept match nor leftover romanization qualifies).
fn replacement_fragment<'a>(replaced: &'a str, term: &str) -> Option<&'a str> {
    let (first, second) = replaced.split_once(SEARCH_SEPARATOR)?;
    let fragment = match (first == term, second == term) {
        (true, false) => second,
        (false, true) => first,
        _ => return None,
    };
    (valid_cjk_commit(fragment) && !fragment.contains('\n') && !fragment.contains(term))
        .then_some(fragment)
}

fn valid_cjk_commit(text: &str) -> bool {
    !text.is_empty()
        && text.chars().any(is_cjk)
        && !text.bytes().any(|byte| byte.is_ascii_alphabetic())
}

/// Whether `written` is the composition of `romanization` as an input method displays it: its
/// letters, once and in order, with at most one separator between two of them.
fn is_displayed_composition(written: &str, romanization: &str) -> bool {
    let mut rest = written;
    for (index, letter) in romanization.chars().enumerate() {
        if index > 0 {
            rest = rest.strip_prefix(['\'', '\u{2019}', ' ']).unwrap_or(rest);
        }
        match rest.strip_prefix(letter) {
            Some(after) => rest = after,
            None => return false,
        }
    }
    rest.is_empty()
}

fn is_cjk(character: char) -> bool {
    matches!(character, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}')
}

#[cfg(test)]
mod tests {
    use super::{
        ImeProfile, OrdinaryInputRecovery, RecoveryAction, canonical_line_endings,
        combine_profile_results, is_displayed_composition, replacement_fragment, title_is_dirty,
        valid_cjk_commit,
    };

    #[test]
    fn a_replacement_is_one_match_replaced_by_a_cjk_commit() {
        assert_eq!(
            replacement_fragment("你好\n分隔\n数学", "数学"),
            Some("你好")
        );
        assert_eq!(
            replacement_fragment("数学\n分隔\n你好", "数学"),
            Some("你好")
        );
        for rejected in [
            "\n分隔\n数学",
            "数学\n分隔\n数学",
            "你好\n分隔\n你好",
            "nihao\n分隔\n数学",
            "数学你好\n分隔\n数学",
            "你\n好\n分隔\n数学",
            "数学\n分隔\n数学\n你好",
            "你好数学",
        ] {
            assert_eq!(replacement_fragment(rejected, "数学"), None, "{rejected:?}");
        }
    }

    #[test]
    fn commit_predicate_rejects_romanization_and_accepts_cjk() {
        assert!(valid_cjk_commit("数学"));
        assert!(valid_cjk_commit("你好🙂"));
        assert!(!valid_cjk_commit(""));
        assert!(!valid_cjk_commit("shuxue"));
        assert!(!valid_cjk_commit("数学a"));
    }

    #[test]
    fn a_kept_composition_is_its_letters_once_with_separators_between_them() {
        for kept in ["ni'hao", "ni hao", "ni\u{2019}hao", "nihao"] {
            assert!(is_displayed_composition(kept, "nihao"), "{kept:?}");
        }
        for rejected in [
            "",
            "ni",
            "ni'ha",
            "'nihao",
            "nihao'",
            "ni''hao",
            "ni'haoni'hao",
            "ni\nhao",
            "hao'ni",
            "你好",
            "ni'hao你好",
        ] {
            assert!(!is_displayed_composition(rejected, "nihao"), "{rejected:?}");
        }
    }

    #[test]
    fn profile_failure_reports_all_cleanup_and_restore_failures_together() {
        let error = combine_profile_results(
            ImeProfile::MicrosoftPinyin,
            Err("functional failure".to_owned()),
            Err("mode restore failure".to_owned()),
            Err("child failure".to_owned()),
            Err("restore failure".to_owned()),
        )
        .expect_err("combined failures must fail");
        assert!(error.contains("functional failure"));
        assert!(error.contains("mode restore failure"));
        assert!(error.contains("child failure"));
        assert!(error.contains("restore failure"));
    }

    #[test]
    fn ime_projection_classifier_distinguishes_canonical_dirty_from_preedit() {
        assert!(title_is_dirty("StickyMD *"));
        assert!(title_is_dirty("StickyMD * — 外部修改冲突"));
        assert!(!title_is_dirty("StickyMD"));
    }

    #[test]
    fn durable_note_probe_normalizes_only_windows_line_endings() {
        assert_eq!(canonical_line_endings("a\r\nb\r"), "a\nb\r");
        assert_eq!(canonical_line_endings("a\nb"), "a\nb");
    }

    #[test]
    fn ordinary_input_recovery_never_toggles_after_composition_was_proven() {
        assert_eq!(
            OrdinaryInputRecovery::for_session(false),
            OrdinaryInputRecovery::PhysicalModeCorrection
        );
        assert_eq!(
            OrdinaryInputRecovery::for_session(true),
            OrdinaryInputRecovery::ProfileReassertion
        );
        assert_eq!(
            OrdinaryInputRecovery::PhysicalModeCorrection.actions(),
            &[
                RecoveryAction::PhysicalShift,
                RecoveryAction::ReassertProfile,
                RecoveryAction::ConfirmOpen,
                RecoveryAction::ConfirmNative,
            ]
        );
        assert_eq!(
            OrdinaryInputRecovery::ProfileReassertion.actions(),
            &[RecoveryAction::ReassertProfile]
        );
    }
}
