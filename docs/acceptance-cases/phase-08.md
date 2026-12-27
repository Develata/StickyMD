# Phase 8 Acceptance Matrix — Native Window, Dock, Tray, Theme and Opacity

This matrix is the frozen verification projection for the Phase 8 Windows shell work. It does not
promote checked-in plans, unexecuted runtime scenarios, synthetic monitor facts, or compile success
into real Windows interaction receipts.

The Rust CLI owns automation. [`phase-08.ps1`](../../tools/smoke/phase-08.ps1) is only a stable
PowerShell entry point. `all --ci` may run headless tests and deterministic Release baselines;
copied-executable runtime and resource measurements are explicit local modes. Every real tray,
monitor-topology, IME, and visual-quality observation requires an applicable identity-bound receipt.

Tracked statuses preserve the source baseline; they are not a current release verdict. Later
exact-candidate receipts belong in ignored `dist/evidence/` under [plan 11](../plan/11_testing_and_release.md),
not in retrospective edits to these rows. Version-specific results and remaining gaps are linked
from the [release checklist](../release-checklist.md).

Every `Manual` row below is mapped, assertion by assertion, to a Phase 12 manual case scenario, an exact G3/G4
case, source-bound automation, a unit test, a USER-approved retirement, or a named open gap (plan 11 manual
obligation mapping; the table lives in the Rust tool and is checked against these rows). Readiness and
`stickymd-smoke acceptance manual list` print every open gap; the mapping is not completed coverage and changes no
row status. P08-M12 no longer lists
"accessibility": no plan defines an accessibility contract, and the USER retired the term on 2026-10-15
(`RETIRE-P08-M12-ACCESSIBILITY`).

P08-A19's historical wording refers to the tracked `receipt:` reference: the Markdown governance
check requires that marker for `MANUAL PASS`, but does not validate receipt contents or prove that
the receipt file was committed. Dynamic candidate identity and readiness need the separate plan 11
verification; a marker alone is not acceptance evidence.

## Acceptance Task Graph

| ID | Contract / acceptance | Mode | Checked-in evidence | Status |
| --- | --- | --- | --- | --- |
| P08-A00 | Phase 8 smoke routing | Automated | Rust CLI P08 parsing, deduplicated headless/performance/runtime/resource plans and runner unit tests | AUTOMATED PASS |
| P08-A01 | AC-019..021 visibility and dock state machine | Automated | `phase8_` tests cover Floating, DockedExpanded, DockedCollapsed and Animating transitions | AUTOMATED PASS |
| P08-A02 | AC-019..022 exact timer and priority rules | Automated | `phase8_` virtual-clock tests cover 100/500/700/140 ms boundaries and event priority | AUTOMATED PASS |
| P08-A03 | AC-019..021 dock geometry | Automated | `phase8_` tests cover the current 24-DIP snap contract, greater-than-16-DIP undock, one-step transitions among all three dock edges, 3-DIP strip and left/right/top work-area geometry | AUTOMATED PASS |
| P08-A04 | AC-028/029 monitor recovery geometry | Automated | `phase8_` synthetic topology tests cover negative coordinates, primary fallback, mixed DPI, missing monitors and full visibility | AUTOMATED PASS |
| P08-A05 | AC-022 focus, IME, popup, conflict and recovery guards | Automated | `phase8_` reducer tests prove guards suppress auto-hide while Esc/manual collapse keeps priority | AUTOMATED PASS |
| P08-A06 | AC-023 lifecycle and tray model | Automated | `phase8_` tests prove Close hides, Show restores, the menu has exactly three commands, note-save failure cancels Quit, and GC/config failure follows the documented warning policy | AUTOMATED PASS |
| P08-A07 | AC-024 opacity reducer and adapter | Automated | `phase8_`/Phase 10 tests cover 40..100 clamp, integer-only commit, live preview, one durable commit and alpha conversion | AUTOMATED PASS |
| P08-A08 | AC-025 theme reducer and adapter | Automated | `phase8_` tests cover Light/System/Dark, default System, runtime System changes and configuration round-trip | AUTOMATED PASS |
| P08-A09 | Always-on-top and controls projection | Automated | `phase8_` tests cover typed topmost effects and control fade/hit-test behavior without document mutation | AUTOMATED PASS |
| P08-A10 | AC-026 same-directory wake | Automated | `phase8_` coordinator tests plus copied-Release `-Runtime` prove hidden primary wake, secondary exit and no secondary durable write | AUTOMATED PASS |
| P08-A11 | AC-027 different-directory isolation | Automated | copied-Release `WindowShell` checks distinct processes/HWNDs, independent seeds, bidirectional note/config edits with peer bytes/mtime unchanged, and target tray exit with the survivor editable; the isolation operation passed local targeted preflight `36-two-copies-preflight` (2026-10-22), while a complete updated `WindowShell` receipt is still pending; visual tray-icon distinction remains manual | AUTOMATED PASS |
| P08-A12 | Animation and idle redraw discipline | Automated | `phase8_` tests prove monotone ease-out endpoints, interruption convergence and no post-animation redraw deadline; copied-Release resources cover the cached-caret idle path | AUTOMATED PASS |
| P08-A13 | DPI/config/platform adapter boundaries | Automated | `phase8_` tests and governance cover PerMonitorV2, validated placement values, minimal Win32 features and SAFETY text | AUTOMATED PASS |
| P08-A14 | Source/Preview/persistence/assets regressions | Automated | workspace tests plus `phase8_` lifecycle regressions preserve document authority, safe Quit, split width and DPI cache keys | AUTOMATED PASS |
| P08-A15 | Phase 8 Release performance | Automated | [`phase-08.ps1 -Performance`](../../tools/smoke/phase-08.ps1) runs ignored `phase8_` state/geometry/layout baselines with median/p95/max output | AUTOMATED PASS |
| P08-A16 | Phase 8 copied-Release lifecycle | Automated | [`phase-08.ps1 -Runtime`](../../tools/smoke/phase-08.ps1) uses physical pointer drag plus real shell focus loss for consecutive Left -> Top -> Left -> Right snap-auto-collapse-sensor-reveal without a Floating intermediate state, runs Right while Pin is ON, drives both top-corner priority cases, WM_CLOSE and same-directory wake; exact 700-ms guards and `Top > Left > Right` ties also have deterministic reducer coverage | AUTOMATED PASS |
| P08-A17 | Phase 8 hidden resource gate | Automated | [`phase-08.ps1 -Resources`](../../tools/smoke/phase-08.ps1) measures five hidden-to-tray runs (reruns after 2026-12-21: two or five, `11` #resource-early-stop) after 30 s and selected 60 s idle CPU; hard gates are 36 MiB and 0.1% | AUTOMATED PASS |
| P08-A18 | CI headless ownership | Automated | `all --ci` includes P08 headless tests and Release baseline exactly once and excludes every P08 runtime/resource task | AUTOMATED PASS |
| P08-A19 | Manual evidence honesty | Automated | governance accepts manual PASS only with a checked-in `receipt:` and every row below is currently `NOT TESTED` | AUTOMATED PASS |
| P08-M01 | AC-019 left dock visual/timing | Manual | Real 100/125/150/200% DPI drag, 3-DIP strip, hover reveal, focus collapse and greater-than-16-DIP undock receipt required | NOT TESTED |
| P08-M02 | AC-020 right dock visual/timing | Manual | Real 100/125/150/200% DPI right-edge drag and timing receipt required | NOT TESTED |
| P08-M03 | AC-021 top dock visual/timing | Manual | Real top-edge horizontal strip, window-width sensor and timing receipt required | NOT TESTED |
| P08-M04 | AC-022 real IME/focus guard | Manual | Microsoft Pinyin and WeChat IME in Source/Split, three dock edges and 40/96/100 opacity receipt required | NOT TESTED |
| P08-M05 | AC-023 real tray lifecycle | Manual | Explorer tray icon and exact Show/Hide, Topmost, Quit menu interaction; failed-save Quit must keep the process alive | NOT TESTED |
| P08-M06 | AC-024 whole-window opacity visual | Manual | Background, text, formulas, images, controls and shadow at 40/70/96/100 with slider/input commit receipt required | NOT TESTED |
| P08-M07 | AC-025 real theme visual | Manual | Light/Dark/System screenshots and live Windows application-theme switch receipt required | NOT TESTED |
| P08-M08 | AC-026 same-directory user flow | Manual | Hidden/minimized/docked first instance must be visibly restored by a second launch under Windows foreground restrictions | NOT TESTED |
| P08-M09 | AC-027 distinct portable instances | Manual | Two copied directories must show independent windows, tray icons, note content and config behavior | NOT TESTED |
| P08-M10 | AC-028 live monitor topology | Manual | Left/right/up/down monitor arrangements, primary switch, disconnect/reconnect, sleep/resume and Remote Desktop receipt required | NOT TESTED |
| P08-M11 | AC-029 mixed-DPI and negative coordinates | Manual | Cross-monitor dock/undock plus real IME candidate, formula and image clarity at mixed DPI and negative coordinates | NOT TESTED |
| P08-M12 | Windows 11 shell visual contract | Manual | Supported Windows 11 builds, rounded corner, shadow, topmost and control fade receipt required | NOT TESTED |
| P08-M13 | inherited Phase 3 IME gate | Manual | Microsoft Pinyin and WeChat IME end-to-end matrix remains open | NOT TESTED |
| P08-M14 | inherited Phase 5/6 Preview/math visual gate | Manual | Native Preview selection and RaTeX Light/Dark/DPI visual receipts remain open | NOT TESTED |
| P08-M15 | inherited Phase 7 image/export visual gate | Manual | Native image quality, clipboard producers, export dialog and crash reconciliation receipts remain open | NOT TESTED |

## Frozen Definition-of-Done Trace

These rows keep individual Phase 8 obligations visible. An automated-capable obligation would remain
`BLOCKED` until its named `phase8_` test or opt-in smoke had actually been checked in and executed;
environment-sensitive behavior is never relabelled automated merely because a synthetic model passes.

| ID | Frozen DoD obligation | Mode | Checked-in evidence | Status |
| --- | --- | --- | --- | --- |
| P08-D001 | USER approved Phase 8 | Automated | Phase 8 task/report precondition must record the approval | AUTOMATED PASS |
| P08-D002 | Phase 7 inherited conditions are recorded completely | Automated | M13-M15 preserve the open gates; task/report inheritance record is recorded | AUTOMATED PASS |
| P08-D003 | main window is formally undecorated | Automated | A13 shell-construction test PASS | AUTOMATED PASS |
| P08-D004 | paper shell is complete | Manual | real shell visual receipt required by M12 | NOT TESTED |
| P08-D005 | fixed rounded corner is complete | Manual | real Windows 11 visual receipt required by M12 | NOT TESTED |
| P08-D006 | fixed shadow is complete | Manual | real Windows 11 visual receipt required by M12 | NOT TESTED |
| P08-D007 | custom drag is complete | Manual | real pointer drag receipt required by M01-M03 | NOT TESTED |
| P08-D008 | custom resize is complete | Manual | real edge/corner resize receipt required by M12 | NOT TESTED |
| P08-D009 | native Snap does not contaminate logical placement | Automated | A03/A04 placement-state tests PASS | AUTOMATED PASS |
| P08-D010 | Source/Split/Preview controls are integrated | Manual | real shell mode-control receipt required by M12 | NOT TESTED |
| P08-D011 | no settings page is introduced | Automated | A13 source/surface audit PASS | AUTOMATED PASS |
| P08-D012 | Always-on-top button works | Manual | real z-order/button receipt required by M12 | NOT TESTED |
| P08-D013 | Always-on-top stays synchronized with tray | Manual | real tray/button synchronization receipt required by M05 | NOT TESTED |
| P08-D014 | theme control has exactly Light/System/Dark | Automated | A08 enum/reducer tests PASS | AUTOMATED PASS |
| P08-D015 | first-run theme is System (USER 2026-12-22; Light before) | Automated | A08 default-config test PASS | AUTOMATED PASS |
| P08-D016 | System mode responds to runtime theme changes | Manual | synthetic event is A08; real Windows change remains M07 | NOT TESTED |
| P08-D017 | theme changes do not change Document generation | Automated | A08/A14 authority tests PASS | AUTOMATED PASS |
| P08-D018 | theme changes do not reparse Markdown | Automated | A08/A14 effect-count tests PASS | AUTOMATED PASS |
| P08-D019 | opacity range is 40..100 | Automated | A07 reducer tests PASS | AUTOMATED PASS |
| P08-D020 | opacity applies to the whole window | Manual | real whole-window receipt required by M06 | NOT TESTED |
| P08-D021 | opacity slider previews live | Manual | reducer is A07; real slider receipt required by M06 | NOT TESTED |
| P08-D022 | opacity has an integer numeric input | Manual | real input receipt required by M06 | NOT TESTED |
| P08-D023 | opacity clamps to 40..100 | Automated | A07 boundary tests PASS | AUTOMATED PASS |
| P08-D024 | opacity writes config only on release, Enter or focus loss | Automated | A07 effect-count tests PASS | AUTOMATED PASS |
| P08-D025 | opacity 100 removes unnecessary layered style | Automated | A07 adapter-style tests PASS | AUTOMATED PASS |
| P08-D026 | opacity changes do not mutate Document | Automated | A07/A14 authority tests PASS | AUTOMATED PASS |
| P08-D027 | tray icon is created | Manual | real Explorer tray receipt required by M05 | NOT TESTED |
| P08-D028 | tray has only Show/Hide, Topmost and Quit | Manual | exact real menu receipt required by M05 | NOT TESTED |
| P08-D029 | tray events do not use polling | Automated | A06/A13 scheduler/adapter tests PASS | AUTOMATED PASS |
| P08-D030 | close button hides to tray | Automated | A06 reducer and A16 copied-Release smoke PASS | AUTOMATED PASS |
| P08-D031 | Alt+F4 hides to tray | Manual | real keyboard/system-command receipt required by M05 | NOT TESTED |
| P08-D032 | hiding a dirty document saves safely first | Automated | A06/A14 ordering tests PASS | AUTOMATED PASS |
| P08-D033 | hide-save failure keeps the window visible | Automated | A06 failure-state tests PASS | AUTOMATED PASS |
| P08-D034 | hidden state purges caches | Automated | A06 cache-effect test and A17 process measurement PASS | AUTOMATED PASS |
| P08-D035 | Tray Show restores expanded state | Automated | A06 reducer and A16 copied-Release smoke PASS | AUTOMATED PASS |
| P08-D036 | Tray Quit is the only normal user exit | Automated | A06 lifecycle-model test PASS | AUTOMATED PASS |
| P08-D037 | Tray Quit orders save, GC and config correctly | Automated | A06/A14 ordering regressions PASS | AUTOMATED PASS |
| P08-D038 | same-directory launch wakes a hidden first instance | Automated | A10/A16 copied-Release lifecycle PASS | AUTOMATED PASS |
| P08-D039 | left dock works | Manual | real receipt required by M01 | NOT TESTED |
| P08-D040 | right dock works | Manual | real receipt required by M02 | NOT TESTED |
| P08-D041 | top dock works | Manual | real receipt required by M03 | NOT TESTED |
| P08-D042 | bottom dock is absent | Automated | A03 edge-enum tests PASS | AUTOMATED PASS |
| P08-D043 | snap threshold is 24 DIP | Automated | A03 exact-boundary tests PASS | AUTOMATED PASS |
| P08-D044 | detach threshold is greater than 16 DIP | Automated | A03 exact-boundary tests PASS | AUTOMATED PASS |
| P08-D045 | collapsed sensor is 2 DIP | Automated | A03 DPI geometry tests PASS | AUTOMATED PASS |
| P08-D046 | top sensor retains window width | Automated | A03 geometry tests PASS | AUTOMATED PASS |
| P08-D047 | left/right sensor retains window height | Automated | A03 geometry tests PASS | AUTOMATED PASS |
| P08-D048 | primary architecture uses one window as sensor | Automated | A06/A13 architecture tests PASS | AUTOMATED PASS |
| P08-D049 | sensor hover waits 100 ms | Automated | A02 virtual-clock test PASS | AUTOMATED PASS |
| P08-D050 | hover reveal does not take focus | Automated | A05 reducer/platform-effect test PASS | AUTOMATED PASS |
| P08-D051 | hover reveal does not steal foreground | Manual | real foreground behavior receipt required by M01-M03 | NOT TESTED |
| P08-D052 | hover leave waits 500 ms | Automated | A02 virtual-clock test PASS | AUTOMATED PASS |
| P08-D053 | focus loss waits 700 ms | Automated | A02 virtual-clock test PASS | AUTOMATED PASS |
| P08-D054 | focused window never auto-collapses | Automated | A05 guard test PASS | AUTOMATED PASS |
| P08-D055 | IME composition never auto-collapses | Manual | synthetic guard is A05; real IMEs remain M04 | NOT TESTED |
| P08-D056 | dragging/resizing never auto-collapses | Automated | A05 guard test PASS | AUTOMATED PASS |
| P08-D057 | popup interaction never auto-collapses | Automated | A05 guard test PASS | AUTOMATED PASS |
| P08-D058 | manual collapse has no delay | Automated | A02/A05 priority test PASS | AUTOMATED PASS |
| P08-D059 | Esc collapses a docked window | Automated | A05 transition test PASS | AUTOMATED PASS |
| P08-D060 | Esc does not edge-collapse a floating window | Automated | A05 transition test PASS | AUTOMATED PASS |
| P08-D061 | collapse/reveal animation lasts 140 ms | Automated | A02/A12 timing tests PASS | AUTOMATED PASS |
| P08-D062 | animation does not create a permanent 60 FPS loop | Automated | A12 scheduler test PASS | AUTOMATED PASS |
| P08-D063 | animation reuses the existing scheduler | Automated | A12 event-loop integration test PASS | AUTOMATED PASS |
| P08-D064 | stale timer tokens cannot commit | Automated | A02 token/race tests PASS | AUTOMATED PASS |
| P08-D065 | programmatic moves do not persist placement | Automated | A03/A04 effect tests PASS | AUTOMATED PASS |
| P08-D066 | collapsed physical rect is not persisted | Automated | A03/A04 config projection tests PASS | AUTOMATED PASS |
| P08-D067 | temporary sensor topmost is separate from configured topmost | Automated | A06/A09 state tests PASS | AUTOMATED PASS |
| P08-D068 | collapsed sensor remains hoverable when configured topmost is false | Manual | real covered-window hover receipt required by M01-M03 | NOT TESTED |
| P08-D069 | collapsed, hidden and unfocused-hover states cannot edit Document | Automated | A05/A14 input-authority tests PASS | AUTOMATED PASS |
| P08-D070 | clicking a hover-revealed window restores focus and editor input | Manual | real mouse/focus/typing receipt required by M01-M04 | NOT TESTED |
| P08-D071 | monitor identity does not persist HMONITOR | Automated | A04/A13 type/boundary tests PASS | AUTOMATED PASS |
| P08-D072 | CCD stable identity is implemented | Automated | A04 monitor-identity tests PASS | AUTOMATED PASS |
| P08-D073 | QueryDisplayConfig runs only when necessary | Automated | A04 adapter-call-count test PASS | AUTOMATED PASS |
| P08-D074 | monitor work area uses rcWork | Automated | A04 adapter/geometry test PASS | AUTOMATED PASS |
| P08-D075 | negative monitor coordinates are supported | Automated | A04 synthetic topology tests PASS | AUTOMATED PASS |
| P08-D076 | floating relative position is supported | Automated | A04 round-trip tests PASS | AUTOMATED PASS |
| P08-D077 | dock relative offset is supported | Automated | A04 round-trip tests PASS | AUTOMATED PASS |
| P08-D078 | size is persisted in DIP | Automated | A04 config tests PASS | AUTOMATED PASS |
| P08-D079 | 100% DPI geometry is correct | Automated | A03 geometry tests PASS | AUTOMATED PASS |
| P08-D080 | 125% DPI geometry is correct | Automated | A03 geometry tests PASS | AUTOMATED PASS |
| P08-D081 | 150% DPI geometry is correct | Automated | A03 geometry tests PASS | AUTOMATED PASS |
| P08-D082 | 200% DPI geometry is correct | Automated | A03 geometry tests PASS | AUTOMATED PASS |
| P08-D083 | missing monitor at startup falls back to primary | Automated | A04 recovery tests PASS | AUTOMATED PASS |
| P08-D084 | runtime monitor disconnect falls back to primary | Manual | synthetic recovery is A04; real disconnect remains M10 | NOT TESTED |
| P08-D085 | dock recovery preserves the same edge | Automated | A04 recovery tests PASS | AUTOMATED PASS |
| P08-D086 | visible disconnect recovery restores expanded state | Automated | A04 recovery-state tests PASS | AUTOMATED PASS |
| P08-D087 | hidden disconnect recovers correctly on next Show | Automated | A04/A06 recovery-state tests PASS | AUTOMATED PASS |
| P08-D088 | DPI change does not mutate Document | Automated | A04/A14 authority test PASS | AUTOMATED PASS |
| P08-D089 | DPI change updates IME rectangle | Manual | coordinate projection is A04; real candidate receipt remains M11 | NOT TESTED |
| P08-D090 | DPI change refreshes required math/image rasters | Automated | A14 cache-key/invalidation tests PASS | AUTOMATED PASS |
| P08-D091 | display-topology change uses events, not polling | Automated | A04/A13 scheduler/adapter tests PASS | AUTOMATED PASS |
| P08-D092 | config persistence has no write flood | Automated | A07-A09 coalescing/effect-count tests PASS | AUTOMATED PASS |
| P08-D093 | shell memory is measured | Automated | Phase 8 resource matrix extension PASS | AUTOMATED PASS |
| P08-D094 | hidden memory is measured | Automated | A17 hidden-to-tray route PASS (five runs, or as A17 states for reruns) | AUTOMATED PASS |
| P08-D095 | collapsed memory is measured | Automated | Phase 8 resource matrix extension PASS | AUTOMATED PASS |
| P08-D096 | tray memory delta is measured | Automated | Phase 8 before/after process matrix PASS | AUTOMATED PASS |
| P08-D097 | startup timing is measured | Automated | Phase 8 copied-Release timing route PASS | AUTOMATED PASS |
| P08-D098 | idle CPU is measured in each state | Automated | Phase 8 state resource matrix PASS | AUTOMATED PASS |
| P08-D099 | animation CPU is measured | Automated | Phase 8 animation resource route PASS | AUTOMATED PASS |
| P08-D100 | 1000 dock cycles show no obvious leak | Automated | repeated-cycle resource route PASS | AUTOMATED PASS |
| P08-D101 | 100 tray cycles show no obvious leak | Automated | repeated-cycle resource route PASS | AUTOMATED PASS |
| P08-D102 | dependency delta is complete | Automated | Phase 8 dependency report and governance PASS | AUTOMATED PASS |
| P08-D103 | Windows API delta is complete | Automated | Phase 8 API report and adapter audit PASS | AUTOMATED PASS |
| P08-D104 | core unsafe count remains zero | Automated | final workspace governance PASS | AUTOMATED PASS |
| P08-D105 | render unsafe count remains zero | Automated | final workspace governance PASS | AUTOMATED PASS |
| P08-D106 | no WebView is introduced | Automated | final dependency/source governance PASS | AUTOMATED PASS |
| P08-D107 | no Tauri runtime is introduced | Automated | final dependency/source governance PASS | AUTOMATED PASS |
| P08-D108 | no Tokio is introduced | Automated | final dependency/source governance PASS | AUTOMATED PASS |
| P08-D109 | no network client is introduced | Automated | final dependency/source governance PASS | AUTOMATED PASS |
| P08-D110 | no Mica or Acrylic is introduced | Automated | source governance PASS; real visual remains M12 | AUTOMATED PASS |
| P08-D111 | no automatic startup is introduced | Automated | source/surface governance PASS | AUTOMATED PASS |
| P08-D112 | documentation is updated | Automated | Phase 8 documentation set complete | AUTOMATED PASS |
| P08-D113 | coverage matrix is updated | Automated | coverage projection complete | AUTOMATED PASS |
| P08-D114 | Phase 8 task and report are complete | Automated | task/report complete | AUTOMATED PASS |
| P08-D115 | CI and all Phase 8 smoke paths pass | Automated | headless/product/runtime/resource receipts remain PASS | AUTOMATED PASS |
| P08-D116 | Phase 9 was not started automatically | Automated | final repository scope audit is recorded | AUTOMATED PASS |
| P08-D117 | Microsoft Pinyin final shell | Manual | real receipt required by M04/M13 | NOT TESTED |
| P08-D118 | WeChat IME final shell | Manual | real receipt required by M04/M13 | NOT TESTED |
| P08-D119 | Light real visual | Manual | real receipt required by M07 | NOT TESTED |
| P08-D120 | Dark real visual | Manual | real receipt required by M07 | NOT TESTED |
| P08-D121 | System theme live change | Manual | real receipt required by M07 | NOT TESTED |
| P08-D122 | whole-window opacity visual | Manual | real receipt required by M06 | NOT TESTED |
| P08-D123 | math visual | Manual | inherited real receipt required by M14 | NOT TESTED |
| P08-D124 | image visual | Manual | inherited real receipt required by M15 | NOT TESTED |
| P08-D125 | Source/Preview/Split visual | Manual | real receipt required by M12 | NOT TESTED |
| P08-D126 | Left Dock visual | Manual | real receipt required by M01 | NOT TESTED |
| P08-D127 | Right Dock visual | Manual | real receipt required by M02 | NOT TESTED |
| P08-D128 | Top Dock visual | Manual | real receipt required by M03 | NOT TESTED |
| P08-D129 | 2-DIP sensor visual | Manual | real receipt required by M01-M03 | NOT TESTED |
| P08-D130 | hover no-focus visual | Manual | real receipt required by M01-M03 | NOT TESTED |
| P08-D131 | tray visual and menu | Manual | real receipt required by M05 | NOT TESTED |
| P08-D132 | native Export dialog | Manual | inherited real receipt required by M15 | NOT TESTED |
| P08-D133 | real 125/150/200% DPI | Manual | real receipt required by M01-M03/M11 | NOT TESTED |
| P08-D134 | real dual monitor | Manual | real receipt required by M10 | NOT TESTED |
| P08-D135 | real mixed-DPI monitor | Manual | real receipt required by M11 | NOT TESTED |
| P08-D136 | real monitor disconnect | Manual | real receipt required by M10 | NOT TESTED |
| P08-D137 | real negative monitor geometry when available | Manual | real receipt required by M10/M11 | NOT TESTED |
| P08-D138 | sleep/resume when available | Manual | real receipt required by M10 | NOT TESTED |
| P08-D139 | RDP reconnect when available | Manual | real receipt required by M10 | NOT TESTED |

## 2026-10-16 quit-cancelled title and Esc decision maintenance

This supplements the frozen rows above; their statuses are unchanged.

- Contract: [`09` Esc order and modifiers](../plan/09_windows_shell.md#dock-auto-hide),
  [`09` quit-cancelled state and window title](../plan/09_windows_shell.md#tray-lifecycle),
  [`05` load external](../plan/05_document_persistence.md#external-change-conflict).
- Preconditions: Esc pressed in every input state (opacity popup, recovery or asset reconciliation pending, quitting,
  editor or Search composition, Search open, Preview with and without a selection) with every modifier combination; a
  quit cancelled by a failed note save, by a guard and by an unsettled paste; a recreate obligation followed by
  "load external".
- Expected: one pure decision (`stickymd_desktop::input::escape_action`) applies the plan 09 order and Esc routing ignores
  modifiers; the title text comes from one function (`app::title::window_title`) with the priority recovery → quit
  cancelled → conflict → dirty → formula hover → plain, and a formula hover never hides unsaved text; the only native
  write is `update_window_title` (a source guard rejects any other `set_title`); only a failed note save
  establishes the quit-cancelled notice, which clears after an event pass once the note no longer needs the quit
  barrier; accepting external content discharges a superseded recreate obligation.
- Automated entry: `cargo test -p stickymd-win --locked -- escape title persistence`. Status: `AUTOMATED PASS`.
- Also: the opacity pointer decisions (`stickymd_desktop::controls`), checked through the real preference reducer: every slider step
  is a `PreviewOpacity` the reducer does not persist, a valid release yields one `CommitOpacity` (persisted when the
  value changed) and a release after Esc yields nothing; the runtime's config submission is not exercised; the window guards are one projection
  (`interaction::rules::guard_snapshot`) in which an editor or a Search-field composition alone blocks auto-collapse. Automated entry:
  `cargo test -p stickymd-win --locked -- phase8_a_slider guards` and `cargo test -p stickymd-app --locked -- interaction::rules`.
- Not covered here: real keyboard delivery (G4-02), the read-only-note quit failure (G4-01), the end-of-pass hook in the
  live event loop and the winit wiring of the pointer and focus events remain coverage gaps owned by the exact layer.

## 2026-10-18 second-instance wake of a collapsed dock

This supplements the frozen rows above; their statuses are unchanged.

- Contract: [`09` single-instance wake](../plan/09_windows_shell.md#single-instance) (the second instance has the first
  shown and activated) and the four restore paths (current window, 3-DIP sensor, tray, second instance).
- Defect: a window resting collapsed at its dock edge, by the collapse button, Esc or auto-collapse, was only focused by
  a second launch: the reducer emitted `FocusWindow` alone, and gaining focus expands only a window still animating
  toward collapse, so the window stayed a focused 3-DIP strip that rejected editor input.
- Expected: `ShowRequested` on a visible window whose stable target is `DockedCollapsed` starts the 140 ms expansion and
  focuses it; a hidden window is restored as before.
- Automated entry: `cargo test -p stickymd-win --locked -- a_second_instance_expands_a_collapsed_dock` (Left, Right and Top;
  collapsed after 700 ms without focus, by the collapse button while focused, or at start): the wake focuses the window,
  ends the sensor's temporary topmost, expands over exactly 140 ms from the wake to the dock's expanded frame and leaves
  no deadline, and the focus it requested keeps it expanded. Status: `AUTOMATED PASS`. The real second launch while docked-collapsed (P08-M08
  `identity-wake state=docked`) remains G4-05 exact work.

## 2026-10-20 the opacity button closes its open popup

This supplements the frozen rows above; their statuses are unchanged.

- Contract: [`09` opacity](../plan/09_windows_shell.md#theme-opacity-and-content-zoom) (the field writes the config when
  it loses focus); the toolbar Opacity button toggles the popup.
- Defect: a press on the Opacity button while the popup was open lands outside the popup, which closed it, and then
  activated the button, whose toggle reopened it: the button could never close the popup.
- Expected: the button toggles the popup as the press found it, so the press closes it once; a focused field commits
  first, a press elsewhere outside the popup still closes it and acts on what it hits, and the 6-DIP resize border
  over the button's top edge keeps its precedence.
- Automated entry: `cargo test -p stickymd-win --locked -- the_opacity_button_closes_the_popup_it_finds_open` (the
  whole button lies above the popup at every scale and size; the decision for every control with the popup open and
  closed). Status: `AUTOMATED PASS`. It proves the decision, not that the handler applies it, nor native pointer
  delivery.
- Runtime entry: `./tools/smoke/phase-08.ps1 -Runtime`, in the copied-Release `WindowShell` lifecycle of P08-A11 (Phase 10
  runs it too). With the popup open at 100%, a second press on the button and then a press where the slider's 70% point
  was leave the window alpha and the committed `opacity = 100` unchanged 500 ms later; after the slider commits 70, a
  press on the field, a physical `4` and a physical second press on the button (ordered after the digit) commit 40 and
  close the popup, checked the same way; the note is unchanged once the lifecycle's following close to the tray has
  saved it. The probe, slider, field and other button presses are synthetic window messages, not physical pointer
  delivery. The check assumes the digit key reaches the field as the text `4` (as with an English layout); before D5
  the field takes no IME commit, so an input method that composes or converts the digit fails it. Phase 8 and
  Phase 10 local runs 2026-10-20: PASS; with the `control_at` site reverted to `activate_control`, the Phase 8 run
  failed at the first check (alpha 179, `opacity = 70`). The exact candidate (G4, G5) opens the popup but never
  presses the button again.

## 2026-12-24 app-mode-only theme change

This supplements the frozen rows above; their statuses are unchanged, and P08-M07, P08-D016 and P08-D121 stay
`NOT TESTED`.

- Contract: [`09` theme](../plan/09_windows_shell.md#theme-opacity-and-content-zoom): System follows the system's app
  theme and a change at run time shows at once.
- Defect: with System chosen, changing only the Windows app mode left the window on the previous colour, one step behind
  (Windows 11 10.0.26300, commit `bf94e9a`). Cause and alternatives:
  [report](../report/phase-08-system-theme-fallback.md).
- Expected: the Windows host reads the app theme on every settings change and the shell believes it over winit's answer;
  a changed theme is painted once and only while System is chosen; under high contrast winit's answer holds, as before.
- Automated entry: `cargo test -p stickymd-desktop --locked -- system_theme` (the shared boundary, painted pixels
  included). Status: `AUTOMATED PASS` (macOS, 2026-12-24).
- Automated entry, Windows only: `cargo test -p stickymd-win --locked -- system_theme phase8_sent_messages` (the mapping,
  a real read, and a sent `WM_SETTINGCHANGE` that reaches the sink). Status for `7a728a5`: `AUTOMATED PASS` (5 tests; the
  Windows headless job of GitHub Actions run `51430923997`, and a Windows 11 desktop as reported below). The
  sent-message test has since moved and grown with the subclass; its later result and a repeat of step 1 are in the
  next section.
- Windows check, status `NOT TESTED` as formal evidence; results of one run are below. Use Settings >
  Personalization > Colors > Custom and change only the app mode, leaving the Windows mode alone:
  1. System chosen, window shown: Light to Dark, then Dark to Light. Paper, text, Preview, toolbar and the window's edge
     follow at each step.
  2. System chosen, window in the tray: change the app mode, then show the window, in both directions. It shows the new
     colour.
  3. Light chosen: change the app mode in both directions. Nothing changes, the window's edge included.
  4. Light chosen: set the app mode to Dark, then choose System. It turns dark at once.
  5. System chosen: switch light and dark as a whole, both directions, as a regression check.
  6. System chosen, apps dark: turn a contrast theme on, then off, here and in a build without this change. Both show
     the same colours; write down which.
  7. Compare the startup time and the private bytes of an empty note with a build without this change.
- Failure Signals: a step that shows the previous colour means that the signal did not arrive or that Windows still gave
  the old colour when it was read. A debug build started from a terminal prints `system theme and display changes are not
  watched` or `the system theme could not be read` when one of the two calls failed.
- Results as reported by the Windows session, recorded 2026-12-24; the raw data was not examined here. Windows 11
  10.0.26300.10251, one 2560x1440 display at 96 DPI, local Release build of `7a728a5` next to one of `82718d5`, which
  lacks this change. This is not exact-candidate evidence.
  1. Passed: 4 of 4 switches in a debug and 4 of 4 in a Release build followed at once, in both directions; neither
     debug message appeared. The build without the change lagged one step in 4 of 4.
  2. Passed in both directions. A second launch showed the window; the tray menu itself was not used.
  3. Passed: toolbar, Source, Preview, text and the window's edge kept their pixels. `DWMWA_USE_IMMERSIVE_DARK_MODE`
     stayed 0 under Light and 1 under Dark; the build without the change set it wrongly at some steps.
  4. Passed: dark at the first look.
  5. Passed: 4 of 4.
  6. Passed: both builds showed the same sampled colours. Dark before; the ordinary Light colours under the "High
     contrast black" theme; still Light after it was turned off, because Windows had set `AppsUseLightTheme` to 1 when it
     was turned on. `SPI_SETHIGHCONTRAST` switched it, not the Settings page.
  7. Measured; no limit is defined, so no verdict. Medians, with the build without the change in brackets: start to
     visible window, not first frame, 404.7 ms (408.8), 12 runs; private bytes of an empty note in Source, 5 runs,
     7.40 MiB (7.29) with Microsoft Pinyin and 13.86 MiB (13.63) with WeChat Input.
- Raw data, on the Windows machine only: `dist\diagnostics\2026-12-23-windows-pr47-pr48` (`README.md`, `SHA256SUMS`).
- Not covered: other Windows versions, displays and DPI; a contrast theme switched from the Settings page; the tray menu
  in step 2.
- Why P08-M07, P08-D016 and P08-D121 stay `NOT TESTED`: all three are mapped to P12-M23 (`light`, `dark`, `system`,
  `system-to-dark`, `system-to-light`), and this change has no formal observation on a promoted candidate in the
  declared Windows environment. A local build and a script outside the repository cannot replace it (plan 11). The live switch of
  all three could move up to a program check, as the build without the change is a bad sample that a check must reject;
  that needs the script in the repository and the USER's approval of the Mode.

## 2026-12-24 display-change and resume messages

This supplements the frozen rows above; their statuses are unchanged, and P08-M10 and P08-D138 stay `NOT TESTED`.

- Contract: [`09`](../plan/09_windows_shell.md), the multi-display section: a display removed while the program runs, a
  switch of the primary display, and sleep and wake are followed.
- Defect, found by reading: the host looked for `WM_DISPLAYCHANGE` and `WM_POWERBROADCAST` in winit's message hook, which
  sees only messages taken from the queue. Windows documents the
  [first](https://learn.microsoft.com/windows/win32/gdi/wm-displaychange) as sent to top-level windows, so the hook never
  got it. For the [second](https://learn.microsoft.com/windows/win32/power/wm-powerbroadcast) this is inferred: it goes to
  the window procedure and asks for a return value. Only a change of the window's DPI led to a recovery.
  - Display changes: confirmed on Windows. In a build without this change the note does not follow a change of the
    resolution (step 4 below).
  - Sleep and wake: still inferred. No wake was tried, with or without this change.
- P08-D091 rested on a test that built the message by hand, so it never showed that the message arrives. The test below
  replaces it.
- Expected: the window's one subclass posts `DisplayTopologyChanged` for a display change and for
  `PBT_APMRESUMEAUTOMATIC`, and for no other power event.
- Automated entry, Windows only: `cargo test -p stickymd-win --locked -- phase8_sent_messages` (each message sent to a
  real hidden window). Status for `c127e6a`: `AUTOMATED PASS` (the Windows headless job of GitHub Actions run
  `51575130209`, and a Windows 11 desktop as reported below; 143 passed, 0 failed, 3 ignored in the whole crate each
  time). It shows that a sent message reaches the program, not that Windows sends one on a real wake.
- A recovery opens a note collapsed at its edge, by design. It now also starts the 700 ms collapse timer of
  [dock and auto-hide](../plan/09_windows_shell.md#dock-auto-hide), so a note without focus folds back; before, it stayed
  open after every wake. macOS shares this code and changes with it.
- Automated entry: `cargo test -p stickymd-app --locked -- a_note_opened_by_a_topology_recovery` (folds back without
  focus, stays open with it). Status: `AUTOMATED PASS` (macOS, 2026-12-24).
- The note goes back to its own display when that returns, as
  [the plan](../plan/09_windows_shell.md#display-return) says; before, a recovery saved the primary display as the note's
  own, and the note stayed there. macOS shares this code and changes with it.
- Automated entries, status `AUTOMATED PASS` (macOS, 2026-12-24): `cargo test -p stickymd-app --locked -- display_return`
  (each edge, three rounds, a changed display, moves, presses, the tray, an animation, a running drag),
  `cargo test -p stickymd-app --locked -- a_start_without_the_configured_display` and
  `cargo test -p stickymd-desktop --locked -- a_display_change_leaves_a_composition_alone`. They run the shared code, not
  either system's own signals; no macOS check with a real second display was made (`NOT TESTED`).
- Windows check. Step 4 passed on 2026-12-24, results below; steps 1, 2, 3 and 5 are `NOT TESTED`. Steps 1 to 3 need a
  second display, with the same scale as the first; steps 4 and 5 need only one:
  1. Note floating on the second display: unplug it. The note is fully visible on the remaining display. Click its title
     bar once without moving it, then plug the display in again: the note is back at its old place and size. Unplug and
     plug once more, then only switch the display off and on: the same each time. Then unplug it, drag the note
     somewhere else on the remaining display and plug in: the note stays where it was dragged.
  2. Note docked and collapsed on the second display: unplug it. The note is on the same edge of the remaining display.
     Plug in: it is back on that edge of the second display, and folds without focus. Unplug, quit, start the note, plug
     in: it goes back too.
  3. Note in the tray, last shown on the second display: unplug it, then show the note. It is fully visible. Hide it, plug
     in, show it: it is on the second display.
  4. Note docked at the right edge: lower the resolution, then restore it. The note stays on the edge both times,
     neither under the taskbar nor away from it.
  5. Sleep and wake with the note floating, then docked and collapsed. It is reachable and accepts text. The
     collapsed one may open, and without focus it folds back within about a second. Write down what `powercfg /a` lists
     as the sleep states.
- Failure Signals: a note left outside every display, or one that moves only after a drag or a restart, means that the
  signal did not arrive. A note that stays on the remaining display after steps 1 to 3 plug the other one in, without
  having been dragged or resized, means that the return failed.
- Results as reported by the Windows session, recorded 2026-12-25; the raw data was not examined here. Windows 11 build
  26300, one active 2560x1440 display at 96 DPI, taskbar at the bottom, local Release build of `c127e6a` in its own
  portable folder with a test note. This is not exact-candidate evidence.
  - Steps 1 to 3: `NOT TESTED`, there was no second display.
  - Step 4: passed. `ChangeDisplaySettingsEx` switched between 2560x1440 and 1920x1080, so the work area went from
    (0,0,2560,1392) to (0,0,1920,1032) and back; the DPI stayed 96. The window was sampled about every 15 ms, and nothing
    was dragged or restarted. Rectangles are left, top, right, bottom:
    - Right edge, open, with focus: (2040,356,2560,1036) to (1400,176,1920,856) and back to the first, each about 0.2 to
      0.3 s after the work area changed.
    - Right edge, collapsed, without focus: (2558,356,3078,1036), opened at (1400,176,1920,856), folded to
      (1918,176,2438,856). On the way back it opened at (2040,356,2560,1036) and folded to the first. Both times about
      0.8 s passed from opening to fully folded.
    - Floating in the lower right corner, an addition to the step: (2040,712,2560,1392) to (1400,352,1920,1032), fully
      visible, and back to the first.
    - Without this change (Release build of the merge base `a255d28`, same script): the note did not move in any of the
      three cases and stayed outside the smaller screen.
    - The first run reported the collapsed case as failed, because the script took collapsing for a narrower window. Its
      samples agree with those of the second run. All cases were run again with the corrected rule and passed; the data
      of both runs is kept.
  - Step 5: `NOT TESTED`; Develata chose not to put the computer to sleep this time. `powercfg /a` lists S3 as available,
    S0, S1 and S2 as not supported, and hibernation as not enabled.
  - Step 1 of the app-mode section above, again because the subclass moved: passed. With System chosen and the window
    shown, two switches to dark and two to light of the app mode alone each showed the new colour at the first sample,
    less than 1 s later. The window in the tray was not checked.
- Raw data, on the Windows machine only: `dist\diagnostics\2026-12-24-windows-pr53-c127e6a3`.

## 2026-12-27 the end of the Windows session

This supplements the frozen rows above; their statuses are unchanged.

- Contract: [`09` session end](../plan/09_windows_shell.md#session-end) and the immediate save points of
  [`05`](../plan/05_document_persistence.md#autosave-and-save-queue).
- Defect: the Windows host did not handle the end of the session. Reported by the Windows session on 2026-12-27 for a
  Release build of `d18529f`: text typed 50, 100, 200, 300, 400 and 500 ms before the two session messages were sent to
  the window, and the process ended about 10 ms after they returned, was lost in all six runs; typed 2,500 ms before, it
  was on disk in both runs. This simulates the end of a session and is no real sign-out. The raw data was not examined
  here.
- Expected: `WM_ENDSESSION` returns once no save is running: the newest text is on disk, or its save failed or was
  refused by an open choice. A save that takes longer is waited for about three seconds.
- Automated entries:
  - `cargo test -p stickymd-desktop --locked -- session_end_tests`: the last letters are on disk before the answer, also
    behind a save already running; a failed save answers and is not followed by another write; a note with nothing to
    save and an open conflict or recovery choice answer at once; an export hands unsaved text to the worker. Status: `AUTOMATED PASS` (macOS,
    2026-12-27). It runs the shared shell and a real worker, not Windows' messages.
  - Windows only: `cargo test -p stickymd-win --locked -- the_end_of_the_session`: the messages sent to a real hidden
    window, the time limit and late answers; and, in `tests/session_end_event_loop.rs`, a real winit event loop that gets
    its events during the wait while other posted messages stay queued. Status: `AUTOMATED PASS` (Windows, `5d18de9`,
    2026-12-27, as reported by the Windows session).
- Windows check; results as reported by the Windows session for `5d18de9`, in the
  [report's Resolution](../report/2026-12-27-windows-pre-release-check.md#resolution-2026-12-27):
  1. The simulation above again, on a build with this change: the marker is on disk at every interval, and
     `WM_ENDSESSION` returns well within three seconds. Passed, 12 of 12 runs.
  2. A real sign-out right after typing, from a script; after signing in again the marker is in `note.md` and the
     sign-out was not held up. `NOT TESTED`.

## Current Phase Gate

Phase 8 automated acceptance is **PASS** after the checked-in headless, Release-performance,
copied-Release window lifecycle and resource routes complete. `-Runtime` and `-Resources` remain
deliberately opt-in because they manipulate real windows and collect machine-specific process counters.
M01-M15 remain `NOT TESTED`; no synthetic or copied-Release smoke may close those manual gates.

Shared entry compatibility (parameter scope, routing, failure and caller-state restoration)
is verified by [P00-A11](phase-00.md); this does not change this phase's manual status.

## C2d shell checks (2026-10-22)

- Preconditions: a clean harness checkout, a copied executable with a recorded digest,
  exclusive desktop access, and a fixture owned by the harness. Status: `NOT TESTED`
  until the physical cases run; local preflight is not exact-candidate evidence.
- Action: G4-01 invokes tray Hide/Show and physical Alt+F4, then makes the fixture note
  read-only, edits it and invokes tray Quit. Expected: Hide/Show preserves the HWND and
  text; Alt+F4 hides without exiting; failed Quit leaves the process visible, retains
  memory text and the original durable note, and sets the exact save-failure title.
  Restoring attributes and saving must persist the pending text and clear that title.
- Action: toggle Pin from the tray and physical toolbar in both directions, then collapse
  and reveal the unpinned window. Expected: the native menu check state, HWND and config
  agree; the temporary sensor state does not change the user's Pin or durable config.
- Action: G4-05 collapses the left-docked primary, parks the pointer away and starts
  the junction alias. Expected: the secondary exits, the same HWND expands and gains
  focus through IPC, only the primary remains, and note/config bytes and modification
  times are unchanged. Failure signals include missing focus, duplicate processes,
  replacement HWNDs, any durable write, or failed fixture-attribute restoration.
- Entry: the existing Phase 14 G4 routing; explicit ignored preflight tests use the
  same case functions. Phase 08/14 PowerShell entry parameters are unchanged.

### D3 windowless shell application coverage (2026-10-22)

Preconditions: a real `StickyApp` in an exclusively owned temporary directory, with no
application window or physical input; native geometry and key observations supplied at
the adapter boundary. Action: run the application-state owners described in
[Phase 14 D3](phase-14.md#d3-windowless-shell-application-coverage-2026-10-22).
Expected: both scroll panes preserve canonical text/generation/dirty and session state;
gutter presses are consumed, each drag update applies, all four drag endings release the
guard, cached Preview height drives scrolling and stale receipts cannot replace pixels
or offset. On blur the editor's preedit is written into the note (plan 07 #composition-kept,
2026-12-24; it was cancelled before) and Search's is cancelled while the query remains. Quit notices
follow actual effects and settle once after scheduling from the canonical note barriers.
Failure Signals: any violated invariant, stale composition guard, or notice settled early.
Sixteen of the 19 named mapping gaps now have actual application unit owners, subject to
source-bound owner verification. P08-D022 Enter/blur and Preview outside-window native
capture remain gaps; opacity application tests alone do not prove native delivery or IME
switching. Manual status remains `NOT TESTED`; overall readiness remains `NOT_READY`.

### Native numeric input and Preview capture (2026-10-22)

Preconditions: a clean harness checkout, an identified Release executable copied into
owned fixture directories, an available desktop, Microsoft Pinyin and WeType. Fixture
words are neutral (for example, 数学/中文); no user note or input dictionary is changed.
Action: in Source, Search and Preview, edit the opacity integer with physical keys and
commit with repeated Enter or native focus loss. While editing, Ctrl+S must not commit
the pending opacity. Read native IME open status before, during and after field editing;
Source/Search must be open before/after and closed during editing, while Preview stays
closed. After the field ends, type a real candidate without resetting the input profile
or IME mode. In Source/Search, attempt field focus during a partial
composition, then finish and commit that same composition. Invoke idle export while
the numeric field is edited. Expected: the native alpha and saved integer agree;
Source/Search text is unchanged by numeric editing; their restored IME receives the
candidate, Preview does not accept text, active composition retains the keyboard, and
export contains the canonical note. A retained Search query is cleared before each
probe; a negative copy control excludes stale match selections.

Action: in Preview and Split, press the Preview scrollbar thumb with physical input,
move outside the window to both ends and the middle, release, then repeat with native
focus loss while held. Expected: native capture and visible thumb movement agree;
release and blur stop the drag; note bytes, modification time and clean title remain
unchanged. Failure Signals: a covered/wrong input target, missing capture, incorrect
thumb endpoints, motion after the drag ends, changed note, lost IME or export mismatch.

Entry: opt-in G4-02/G4-06 and their ignored local preflights, through the existing Rust
harness; windowless application owners supplement synthetic-key and exceptional-state
coverage. Local results and exact source identities are recorded separately in the
dated report. Manual rows remain `NOT TESTED`; these preflights do not qualify a release.
