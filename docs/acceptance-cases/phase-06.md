# Phase 06 Acceptance Matrix

## 2026-10-22 Formula resource lifecycle amendment

The prior 2026-09-07 pressure expectation (budget exhaustion becomes an error projection) is
superseded by AC-039 and Plan 06 `math-raster-lifecycle`; historical evidence remains historical.

| ID | Contract | Mode | Entry | Status |
| --- | --- | --- | --- | --- |
| P06-R01 | AC-039; distinct single-raster and residency limits | Automated | render math/pipeline tests through `tools/smoke/phase-06.ps1` | AUTOMATED PASS |
| P06-R02 | 10 preview-resource-assessment; budget alternatives | Automated | ignored Release diagnostics through the existing render test target | AUTOMATED PASS |
| P06-R03 | AC-039 dense formulas at 300%, first/middle/last | Manual | receipt: [2026-10-22 USER matrix](../report/2026-10-22-display-math-horizontal-scroll.md) | MANUAL PASS |

R01 covers a viewport larger than the cache, source copy, stable geometry and release after drawing.
R02 records candidate budgets, retained/temporary bytes, timing and measurement limitations; it is
local optimization evidence and does not replace OS resource or exact-candidate qualification.

The 300% / 100-formula Release fixture and human steps for R03 are in the
[2026-10-22 acceptance report](../report/2026-10-22-preview-resource-acceptance.md#人工验收入口).
Its ordinary 20-formula OS resource samples do not qualify this manual observation.

2026-10-22 USER feedback: formula copying, mode/theme/zoom changes and first/middle/last rendering
passed on the original bundle; USER then confirmed the horizontal-access correction in source
`613e82f` passed the three-item recheck. The local manual matrix, original feedback and exact EXE
identity are in the [dated fix report](../report/2026-10-22-display-math-horizontal-scroll.md).
R03 records this maintenance acceptance only; inherited visual/IME/resource and release gates
retain their own evidence requirements.

> Verification projection for RaTeX-native math layout, direct tiny-skia painting and bounded
> formula caches. Automated rows are owned by the checked-in Rust smoke graph. Visual quality and
> real-DPI appearance remain `NOT TESTED`; repeatable OS resource observations are kept separate
> from manual visual acceptance.

Tracked statuses preserve the source baseline; they are not a current release verdict. Later
exact-candidate receipts belong in ignored `dist/evidence/` under [plan 11](../plan/11_testing_and_release.md),
not in retrospective edits to these rows. Version-specific results and remaining gaps are linked
from the [release checklist](../release-checklist.md).

| ID | Plan / AC mapping | Mode | Checked-in evidence | Status |
| --- | --- | --- | --- | --- |
| P06-A01 | 06 delimiter ownership; AC-014 | Automated | Comrak four-delimiter tests prove RaTeX receives delimiter-free literals | AUTOMATED PASS |
| P06-A02 | 06 RaTeX parser/layout authority | Automated | representative formula fixture, 10,000 deterministic inputs and checked-in rendering-stress corpus: 32 math nodes / 27 unique formula-layout keys all parse, layout and raster through [`phase-06.ps1`](../../tools/smoke/phase-06.ps1) | AUTOMATED PASS |
| P06-A03 | 06 direct native painter | Automated | exhaustive DisplayItem/PathCommand tests, embedded-font raster golden, borrowed foreground substitution without DisplayList cloning, and dependency scan proving no PNG/WebView hot path | AUTOMATED PASS |
| P06-A04 | 06 inline/display geometry | Automated | baseline alignment, display centering, container and overwide-formula tests | AUTOMATED PASS |
| P06-A05 | 06 formula failure isolation; AC-015 | Automated | malformed/oversize/count-limit tests preserve original literal, atomic selection, border marker and hover detail | AUTOMATED PASS |
| P06-A06 | 06 exact copy semantics; AC-013/014 | Automated | four-delimiter, formula-only and select-all clipboard projection tests | AUTOMATED PASS |
| P06-A07 | 06 DPI/theme cache keys | Automated | 100/125/150/200% scale and Light/Dark rebuild tests | AUTOMATED PASS |
| P06-A08 | 06 bounded caches | Automated | 512-entry layout, 8 MiB raster and 4 MiB glyph-outline eviction tests; RenderTree/layout/raster keys share one formula-source allocation | AUTOMATED PASS |
| P06-A09 | 06 duplicate reuse | Automated | counters prove repeated formula layout/raster hits | AUTOMATED PASS |
| P06-A10 | 06 resize/scroll stability | Automated | counters prove 100 resizes and 1,000 scrolls add no parse or raster work; stress fixture clamps `f32::MAX` overscroll and admits the deep local image only after the bottom viewport becomes visible | AUTOMATED PASS |
| P06-A11 | 06 hidden cache policy | Automated | Source transition and worker tests release raster projection while retaining reusable layout/font state | AUTOMATED PASS |
| P06-A12 | 06 math resources | Automated | 64 KiB/formula, 2,000 formulas/document and pathological raster allocation guards | AUTOMATED PASS |
| P06-A13 | 06 CJK/Unicode fallback | Automated | native `\\text{中文}` raster test with non-empty alpha output | AUTOMATED PASS |
| P06-A14 | 10 math performance | Automated | cold/warm formula plus 20 KiB/100 KiB/1 MiB math-document Release baseline via [`phase-06.ps1 -Performance`](../../tools/smoke/phase-06.ps1) | AUTOMATED PASS |
| P06-A15 | 11 runtime source safety | Automated | checked-in rendering-stress tests plus copied Release Preview/Split process-survival and byte-exact source tests; Phase 5 copied-runtime uses the same stress source while focused Phase 6 runtime retains malformed-formula isolation via [`phase-06.ps1 -Runtime`](../../tools/smoke/phase-06.ps1) | AUTOMATED PASS |
| P06-A16 | 11 dependency/unsafe/CI governance | Automated | Rust smoke governance, cargo-tree denylist, core/render unsafe scan and CI Phase 6 task | AUTOMATED PASS |
| P06-M01 | AC-014 representative visual fidelity | Manual | Current-commit Windows 11 Release screenshot matrix for focused and rendering-stress formula fixtures required | NOT TESTED |
| P06-M02 | AC-014 inline baseline and display centering | Manual | 100/125/150/200% DPI Light/Dark mixed-typography receipt required | NOT TESTED |
| P06-M03 | AC-015 error border/icon/hover presentation | Manual | malformed-formula hover and readability receipt required | NOT TESTED |
| P06-A17 | 10 formula memory and idle CPU | Automated | Six-state, five-run (reruns after 2026-12-21: two or five, `11` #resource-early-stop) Private Working Set/Private Bytes matrix and 60 s CPU intervals through [`phase-06.ps1 -Resources`](../../tools/smoke/phase-06.ps1), with current-commit receipt in the Phase 6 report | AUTOMATED PASS |
| P06-A18 | 10 binary-size delta | Automated | Phase 5/Phase 6 stripped Release artifact byte count in the Phase 6 report | AUTOMATED PASS |
| P06-A19 | 10 source latency while math builds | Automated | 100 canonical 1 MiB source edits while the dedicated math worker is building, measured by the Phase 6 Release baseline | AUTOMATED PASS |
| P06-A20 | 04/05 persistence and reconciliation regression | Automated | Phase 6 Rust smoke reruns autosave, external clean reload/conflict, stale generation and byte-exact copied-runtime tests alongside math projection tests | AUTOMATED PASS |
| P06-A21 | 06 #display-math-in-paragraph (USER 2026-11-24); AC-013/014 | Automated | `cargo test -p stickymd-render --locked --lib display_math_flow` ([`display_math_flow_tests.rs`](../../crates/stickymd-render/src/preview/pipeline/display_math_flow_tests.rs)): paragraph-embedded `$$`/`\[` is Display, real inline math stays Inline, headings and the table cell keep exactly one Inline formula; own centered line (list and quote against their indented content); hard breaks (one absorbed per formula boundary, extras kept) and soft breaks (by identity, also inside a link; a one-space code span is kept); background and no rail also for `[$$x$$](/u)` and `*$$x$$*`; list item opening with the formula hits the formula; copy through two public `hit_test` calls, including a formula wider than the pane at the end of a paragraph | AUTOMATED PASS |
| P06-A22 | 06 #inline-line-breaking (USER 2026-11-27); AC-013/014 | Automated | `cargo test -p stickymd-render --locked --lib inline_wrap` ([`inline_wrap_tests.rs`](../../crates/stickymd-render/src/preview/pipeline/inline_wrap_tests.rs)): a CJK paragraph whose runs between formulas are wider than the pane, and the same in a list item, quote, heading and a note past 64 KiB, keeps every non-blank box inside the content edge, lays out every non-blank character, opens no line with a space or closing punctuation, keeps each formula on the line of the punctuation after it, uses at most one text buffer per row plus one per formula, and keeps its copy text; a Latin paragraph at 150 px; a table cell stays inside its content edge; a drag across a wrapped line copies the text between; text alone through the same path breaks into the rows of a plain paragraph (CJK, Latin, mixed styles and a link at three widths); text alone through the same path also places every glyph as a plain paragraph does, Hebrew included; a right-to-left paragraph keeps its formula between its words and starts it at its right edge, and a tab still separates its runs; clicks inside a tall and a short formula on one line land on each while each keeps its own rectangle, and a linked formula takes its link only there; opposite-direction paragraphs split by U+2029 each get rows; a combining mark after a formula and a pictograph-joiner before one stay text; a tab after a formula reaches the next tab stop; a formula and its punctuation wider than the line break by glyph onto different rows inside the content edge; an overwide formula in a right-to-left line starts at the left edge; a failed formula in a tall right-to-left row has its start at its right edge and is projected for a viewport meeting only its row's lower part; a line ending inside inline HTML still ends the line; in wrapped paragraphs at three width/scale pairs every row of the hit index reads left to right and a click inside either end of a formula lands on that formula; in a table with a tall formula beside wrapped text every box is hit, in either column order, and a list item with a tall formula on its first line is hit down to that line's bottom (hit lookups and clipped selection rectangles over overlapping rows are compared with a scan of every box in `selection.rs`) | AUTOMATED PASS |
| P06-M04 | 10 first-formula working-set delta | Manual | OS-level before/after first-formula memory observation required | NOT TESTED |
| P06-M05 | 10 Source-after-math cache release | Manual | Same-process Preview → Source working-set receipt required; automated cache/projection release remains covered by P06-A11 | NOT TESTED |
| P06-M06 | inherited Phase 3 real IME gate | Manual | [`phase-03 manual IME checklist`](../report/phase-03-manual-ime-checklist.md) | NOT TESTED |
| P06-M07 | inherited Phase 5 native preview visual gate | Manual | [`phase-05 matrix`](phase-05.md) | NOT TESTED |

## Current Phase Gate

The Rust CLI owns all headless Phase 6 checks. Passing them does not upgrade visual, IME, OS
or real first-formula memory observations; those rows deliberately remain `NOT TESTED`. P06-A17 is
the resource exception because it is a repeatable Rust-owned measurement, not a one-off manual log.

## 2026-09-07 maintenance regression coverage

This supplements the existing math raster-budget and release checks; it does not refresh v0.1.0 artifact evidence.

- Preconditions: multiple distinct formula rasters are still leased by the current layout; their combined charge would exceed the cache budget.
- Action: continue rendering formulas, repaint the bottom error projection, release the document, then build a small replacement.
- Expected: leased pixels remain accounted; excess admission fails before raster allocation, preserves copyable formula source and an error tooltip, and succeeds again after old leases are released.
- Failure signals: live pixels exceed 8 MiB while the cache reports compliance; missing formula source; stale leases prevent replacement after release.
- Entry: `cargo test -p stickymd-render --locked` includes the 4 KiB ownership regression and actual 8 MiB document-pressure test. Results and remaining OS-resource/visual gaps are in [the dated audit](../report/2026-09-07-runtime-audit.md).

### 2026-09-25 review regression

- Preconditions: a test cache retains a leased raster and its recency counter is explicitly placed at the `u64` rollover boundary.
- Action: trigger rollover through lookup and insertion, then request space while the lease is alive and again after release.
- Expected: recency rollover preserves cached ownership and byte charges; only unleased entries can make room.
- Failure signal: rollover clears the ledger while the old allocation is still alive.
- Entry: `cargo test -p stickymd-render --lib --locked byte_lru_`. This is an injected boundary check, not an observed production overflow.

Shared entry compatibility (parameter scope, routing, failure and caller-state restoration)
is verified by [P00-A11](phase-00.md); this does not change this phase's manual status.
