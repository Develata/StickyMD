# Phase 04 Acceptance Matrix

> Verification projection for Portable Persistence, Autosave, Recovery and External Reconciliation.
> Rows map only the Phase 4 slice; they do not establish coverage of the broader v1 AC or UI/assets
> implemented in later phases.

Tracked statuses preserve the source baseline; they are not a current release verdict. Later
exact-candidate receipts belong in ignored `dist/evidence/` under [plan 11](../plan/11_testing_and_release.md),
not in retrospective edits to these rows. Version-specific results and remaining gaps are linked
from the [release checklist](../release-checklist.md).

| ID | Plan / AC mapping | Mode | Checked-in evidence | Status |
| --- | --- | --- | --- | --- |
| P04-A01 | AC-001 portable note/config bootstrap subset | Automated | startup tests + [`phase-04.ps1 -Runtime`](../../tools/smoke/phase-04.ps1) | AUTOMATED PASS |
| P04-A02 | AC-005 650 ms autosave and bounded coalescing | Automated | deterministic scheduler/worker tests | AUTOMATED PASS |
| P04-A03 | AC-006 manual-save intent and durable acknowledgement | Automated | coordinator/storage tests | AUTOMATED PASS |
| P04-A04 | AC-007 clean external reconciliation subset | Automated | watcher/reconciliation tests | AUTOMATED PASS |
| P04-A05 | AC-008 dirty conflict, Load External and Keep Local subset | Automated | OCC/coordinator/storage tests, including an old guarded completion superseding a queued Keep Local request and force-receipt-only resolution | AUTOMATED PASS |
| P04-A06 | AC-026/AC-027 same/different directory instance behavior | Automated | Windows adapter tests + [`phase-04.ps1 -Runtime`](../../tools/smoke/phase-04.ps1) | AUTOMATED PASS |
| P04-A07 | AC-030 recovery classification/choice subset | Automated | bootstrap/recovery/failure-injection tests plus occupied recovery/quarantine-name no-overwrite regressions | AUTOMATED PASS |
| P04-A08 | 20 KiB/100 KiB/1 MiB persistence stages | Automated | [`phase-04.ps1 -Performance`](../../tools/smoke/phase-04.ps1) | AUTOMATED PASS |
| P04-M01 | real Notepad clean reload and dirty conflict UI | Manual | Current-commit Notepad matrix required | NOT TESTED |
| P04-M02 | read-only note.md and permission error UI | Manual | Current-commit ACL/UI receipt required | NOT TESTED |
| P04-M03 | deterministic kill between temp flush and publish | Manual | Controlled kill-window receipt required | NOT TESTED |
| P04-M04 | greater-than-260-character portable Program Directory | Manual | Long-path-enabled Windows receipt required | NOT TESTED |
| P04-M05 | live ReplaceFileW 1175/1176/1177 filesystem states | Manual | Live Windows fault receipt required | NOT TESTED |
| P04-M06 | inherited Microsoft Pinyin/WeChat/candidate-position gate | Manual | [`phase-03 manual IME checklist`](../report/phase-03-manual-ime-checklist.md) | NOT TESTED |

Shared entry compatibility (parameter scope, routing, failure and caller-state restoration)
is verified by [P00-A11](phase-00.md); this does not change this phase's manual status.

## 2026-12-28 a leftover temporary is kept until the new text is durable

This supplements the frozen rows above; their statuses are unchanged.

- Contract: [`05` leftover temporary](../plan/05_document_persistence.md#leftover-temporary).
- Defect: a save that found a `note.md.tmp` left by an earlier one emptied it (Windows) or removed it (macOS) before it
  wrote the new text. While `note.md` was missing there was then no whole copy on disk, and a full disk, a crash or a
  power cut at that moment lost the note. Reproduced on macOS with 20 saves of 8 MiB while a second thread looked at the
  file: it was missing or incomplete in about 310,000 of 6.4 million looks, and in none of 6.9 million with the change.
  That test was a one-off and is not checked in. On Windows the defect was read from the code, not observed.
- Expected: a whole `note.md.tmp` left by an earlier save keeps its old text until the new text is flushed, also when a
  step before that fails. Then it holds the whole new text until the publish takes it or the save ends without one. A
  first save without a leftover may still leave an incomplete one.
- Automated entries, one set per host:
  - `cargo test -p stickymd-mac --locked -- persistence::temporary`, and
    `a_refused_save_does_not_block_the_saves_after_it` for a leftover whose ACL forbids its deletion. Failures are
    injected before the write, after it and after the flush; a partly written block is not simulated. Status:
    `AUTOMATED PASS` (macOS, 2026-12-28).
  - `cargo test -p stickymd-win --locked -- persistence::temporary`: five tests. Status: `AUTOMATED PASS` (Windows, CI
    run `52159134339` on `722b36c`, 2026-12-28).
- Not covered: a real power cut, and the live `ReplaceFileW` states of P04-M05 above.

## 2026-12-29 carriage returns: kept from the file, turned into line feeds on input

- Contract: [plan 05](../plan/05_document_persistence.md#text-encoding-newlines), the two rows on `\r` (USER 2026-12-29).
  The behaviour is not new; the row on input was missing.
- Preconditions: a note with a lone `\r`.
- Action: paste text with a lone `\r` and a `\r\n`; replace all matches by a `\r`; indent the line of the lone `\r`; type
  over it and undo.
- Expected: what was pasted or replaced in holds `\n` only. The note's own `\r` stays, and the undo brings it back.
- Automated entries: `crates/stickymd-app/src/flow/editor.rs:715`
  `a_lone_cr_of_the_note_stays_while_inserted_text_gets_line_feeds`; loading and saving are covered by
  `flow::note_io::tests::a_lone_cr_before_crlf_survives_every_way_a_file_enters_the_document` and `stickymd-core`'s
  `line_ending`. Status: `AUTOMATED PASS` (macOS, 2026-12-29).
