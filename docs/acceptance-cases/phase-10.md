# Phase 10 — UX Corrections, Automation Consolidation and RC Requalification

## 2026-10-22 Resource attribution

| ID | Contract | Mode | Entry | Status |
| --- | --- | --- | --- | --- |
| P10-R01 | 10 preview-resource-assessment; fixed-scale glyph/math-layout growth | Automated | ignored render Release diagnostics and targeted tests through `tools/smoke/phase-10.ps1` | AUTOMATED PASS |

Preconditions: one fixed scale with successive new CJK/Emoji characters and distinct formulas.
Action: repeat replacements/scrolling, then release projections. Expected: separately attributed
glyph/layout/raster/live-reference growth, bounded policies where justified, and no growth from
retired document projections. Failure signals: misleading map-only accounting, global cache locks,
or a claimed memory improvement without an actual before/after measurement.
Font-database heap attribution remains unmeasured; glyph pixel totals are not total font memory.

> Historical source baseline. Phase 10 rows preserve the implementation-time RC state rather than
> a current release verdict. The later USER-approved Phase 14 startup policy superseded
> the historical warm-startup blocker for `v0.1.0`; its exact identity and dispositions remain in
> the [0.1.0 release notes](../release-notes/0.1.0.md). Later versions need their own evidence;
> the [release checklist](../release-checklist.md) links the `v0.1.1` USER exception and remaining
> gaps, without changing the historical rows below.

## Automated Contract Matrix

| ID | Plan / AC contract | Mode | Required checked-in evidence | Status |
| --- | --- | --- | --- | --- |
| P10-A01 | Phase 10 prompt archive and plan-first amendment | Automated | governance/coverage audit | AUTOMATED PASS |
| P10-A02 | Rust CLI is the automated planning/gate/evidence authority | Automated | CLI task-plan and authority tests | AUTOMATED PASS |
| P10-A03 | Human and JSON evidence share one result model | Automated | schema v1 serialization/golden tests | AUTOMATED PASS |
| P10-A04 | CLI exit 0=passed; nonzero=failed/blocked/not-verifiable request | Automated | subprocess exit-code tests | AUTOMATED PASS |
| P10-A05 | PowerShell Phase 10 wrapper is thin | Automated | source audit + wrapper invocation | AUTOMATED PASS |
| P10-A06 | CI invokes all headless Phase 10 work exactly once | Automated | `all --ci` task graph test + workflow audit | AUTOMATED PASS |
| P10-A07 | AC-031 Ctrl+Insert aliases CopySelection | Automated | keyboard translation/intent-equivalence tests | AUTOMATED PASS |
| P10-A08 | AC-031 Shift+Delete aliases CutSelection with failure atomicity | Automated | keyboard + clipboard-failure tests | AUTOMATED PASS |
| P10-A09 | AC-031 Shift+Insert aliases full PasteClipboard path | Automated | text/image/file-list route-equivalence tests | AUTOMATED PASS |
| P10-A10 | AC-031 Preview traditional shortcut boundary | Automated | Preview copy/no-mutation tests | AUTOMATED PASS |
| P10-A11 | AC-032 ContentZoomPercent 50..=300 default 100 | Automated | value/config validation tests | AUTOMATED PASS |
| P10-A12 | AC-032 keyboard zoom ±10 and Ctrl+0 | Automated | main/numpad keyboard mapping tests | AUTOMATED PASS |
| P10-A13 | AC-032 Ctrl+wheel ±5/notch with high-resolution accumulator | Automated | line/pixel delta accumulator tests | AUTOMATED PASS |
| P10-A14 | AC-032 one ConfigCoordinator authority and coalesced writes | Automated | revision/write-count/debounce tests | AUTOMATED PASS |
| P10-A15 | AC-032 Source/Preview/Split share zoom; Shell is unscaled | Automated | 50/100/300% toolbar paint-pixel/hit-target regression + copied-Release view-control clicks | AUTOMATED PASS |
| P10-A16 | AC-032 zoom does not mutate Document or reparse Markdown | Automated | generation/parse-counter tests | AUTOMATED PASS |
| P10-A17 | AC-032 math invalidation and image cache remain bounded | Automated | cache-key/budget/resource tests | AUTOMATED PASS |
| P10-A18 | AC-033 minimum 220×120, default 520×680 | Automated | builder/config/geometry boundary tests | AUTOMATED PASS |
| P10-A19 | AC-033 Source/Preview remain operable at minimum | Automated | layout/hit-test/scroll tests | AUTOMATED PASS |
| P10-A20 | AC-033 Split remains 50/50 with 1-DIP divider and no mode switch | Automated | compact Split layout/regression tests | AUTOMATED PASS |
| P10-A21 | AC-034 platform style is Tool Window without NOACTIVATE | Automated | HWND style readback and source audit | AUTOMATED PASS |
| P10-A22 | AC-034 tray/sensor/second-instance reachability model | Automated | lifecycle/reducer/copied-runtime tests | AUTOMATED PASS |
| P10-A23 | AC-035 capture threshold is 24 DIP in monitor-local DIP | Automated | mixed-DPI geometry boundary tests | AUTOMATED PASS |
| P10-A24 | AC-035 nearest eligible edge, tie epsilon 1 DIP | Automated | non-tie/tie/corner property tests | AUTOMATED PASS |
| P10-A25 | AC-035 Top>Left>Right applies only within tie; Bottom absent | Automated | counterexample tests | AUTOMATED PASS |
| P10-A26 | AC-035 release enters DockedExpanded; legacy collapse/detach remain | Automated | reducer/timer/detach tests | AUTOMATED PASS |
| P10-A27 | AC-036 opacity 40..=100 default 96 | Automated | config/control/reducer/adapter tests | AUTOMATED PASS |
| P10-A28 | AC-036 40% remains interactive; 100% style cleanup | Automated | HWND alpha/style/hit-test facts | AUTOMATED PASS |
| P10-A29 | startup readiness object is unique and previous process fully exits | Automated | startup harness unit/integration tests | AUTOMATED PASS |
| P10-A30 | final cold cohort has >=30 samples and p95 <=300 ms or exact USER waiver | Automated | 30 samples, p95 321.540 ms; original 300 ms USER WAIVED, 400 ms gate passed | AUTOMATED PASS |
| P10-A31 | final warm cohort has >=30 samples and satisfies the current USER-approved startup release policy | Automated | Phase 14 policy regression: 180 ms preferred, 400 ms diagnostic, 550 ms v0.1.0 hard boundary | AUTOMATED PASS |
| P10-A32 | 50/100/300 zoom performance/resource/leak gates | Automated | Release benchmark + copied-runtime resources at `b9f83f1` | AUTOMATED PASS |
| P10-A33 | AC-001..AC-030 automated regressions | Automated | final Rust CLI task graph | AUTOMATED PASS |
| P10-A34 | exact Phase 10 EXE/ZIP/SBOM/checksum/package verification | Automated | verified ZIP `70c8e6f5…fba7e0`, source `9c0e862` | AUTOMATED PASS |
| P10-A35 | Phase 9 artifact is superseded and not reused as final candidate | Automated | Phase 10 filename/hash and obsolete-artifact audit | AUTOMATED PASS |
| P10-A36 | core/render unsafe=0 and forbidden runtime dependencies absent | Automated | source/dependency/governance scan | AUTOMATED PASS |

## Required Manual UX Matrix

| ID | Required observation | Mode | Required receipt | Status |
| --- | --- | --- | --- | --- |
| UX10-01 | Ctrl+Insert copies real Source/Preview selection | Manual | current-candidate keyboard/clipboard receipt | NOT TESTED |
| UX10-02 | Shift+Delete cuts real Source selection | Manual | current-candidate keyboard/clipboard receipt | NOT TESTED |
| UX10-03 | Shift+Insert pastes Unicode text | Manual | current-candidate keyboard/clipboard receipt | NOT TESTED |
| UX10-04 | Shift+Insert pastes real image/file clipboard through asset transaction | Manual | current-candidate clipboard/preview/undo receipt | NOT TESTED |
| UX10-05 | 50% Source/Preview/Split visual and input | Manual | screenshots + actual/expected receipt | NOT TESTED |
| UX10-06 | Ctrl+0 restores 100% across all views | Manual | current-candidate interaction receipt | NOT TESTED |
| UX10-07 | 300% Source/Preview/Split, math/image and IME visual | Manual | screenshots + DPI/IME receipt | NOT TESTED |
| UX10-08 | Ctrl+wheel real mouse/trackpad behavior and ordinary wheel scroll | Manual | current-candidate device receipt | NOT TESTED |
| UX10-09 | 220×120 Source usability | Manual | screenshot/input/controls receipt | NOT TESTED |
| UX10-10 | 220×120 Preview usability | Manual | screenshot/scroll/selection receipt | NOT TESTED |
| UX10-11 | 220×120 Split remains Split | Manual | screenshot/input/scroll receipt | NOT TESTED |
| UX10-12 | taskbar item absent | Manual | Explorer shell observation receipt | NOT TESTED |
| UX10-13 | Alt+Tab/Win+Tab item absent | Manual | Windows switcher observation receipt | NOT TESTED |
| UX10-14 | Alt+Tab from focused StickyMD switches to another app | Manual | focused-switch sequence receipt | NOT TESTED |
| UX10-15 | tray restores hidden Tool Window | Manual | tray interaction receipt | NOT TESTED |
| UX10-16 | edge sensor restores collapsed Tool Window without focus theft | Manual | pointer/foreground receipt | NOT TESTED |
| UX10-17 | same-directory second instance restores hidden/collapsed Tool Window | Manual | copied-candidate process receipt | NOT TESTED |
| UX10-18 | 24 DIP capture feel at real DPI | Manual | three-edge pointer receipt | NOT TESTED |
| UX10-19 | nearest eligible edge wins outside tie | Manual | corner non-tie receipt | NOT TESTED |
| UX10-20 | Top wins <=1 DIP tie | Manual | corner tie receipt | NOT TESTED |
| UX10-21 | Left wins Right only in <=1 DIP tie | Manual | synthetic/manual topology receipt | NOT TESTED |
| UX10-22 | Bottom never docks or blocks a valid side edge | Manual | bottom/corner receipt | NOT TESTED |
| UX10-23 | 40% opacity is visually uniform, clickable, focusable and IME-capable | Manual | whole-window/IME receipt | NOT TESTED |

## Inherited Manual Gates

All Phase 9 manual rows remain `NOT TESTED` unless a later current-Phase-10-candidate receipt updates
the owning matrix. This Phase does not infer or synthesize manual success from HWND style readback,
unit tests, screenshots without an interaction protocol, or prior candidate evidence.

## 2026-09-07 maintenance regression coverage

This supplements the existing Content Zoom/cache lifecycle checks; the historical qualification and manual statuses above are unchanged.

- Preconditions: Source or Preview has painted text, so its glyph cache contains raster entries.
- Action: resize at the same scale, cycle content scales back to the original value, then release Preview rasters/document projection.
- Expected: a size-only change can reuse glyphs; obsolete scales are discarded; both Preview release paths clear text glyphs as well as formula/image rasters; text and generation remain unchanged.
- Failure signals: one zoom cycle retains all old scales, release leaves text raster entries, or a cache operation changes canonical text/generation.
- Entry: `cargo test -p stickymd-render --locked`; concrete counts and verification limits are in [the dated audit](../report/2026-09-07-runtime-audit.md). Cache counts do not substitute for the Windows process memory protocol.

Shared entry compatibility (parameter scope, routing, failure and caller-state restoration)
is verified by [P00-A11](phase-00.md); this does not change this phase's manual status.

## 2026-10-01 resource coverage correction

The historical P10-A32 receipt above is not evidence for the current checkout.
The current Rust registry now requires separate Source/Preview/Split cohorts at
50/100/300%, each with five memory samples (since 2026-12-21 two or five, `11`
#resource-early-stop) after a 30-second warmup. Previous
Split-only or five-second observations remain historical and fail the updated
coverage check. [P14-A62/A63/A65/A66](phase-14.md) cover the shared memory limits,
60-second Zoom CPU, the compact 220×120 window observations, generated fixtures, cache
rejection and wait budget. The matched default-size and normal-style arms were dropped
on 2026-12-21. Tooling coverage and local native
diagnostics do not establish current exact-candidate qualification or change the
manual UX statuses above; full native qualification remains P14-A46.
