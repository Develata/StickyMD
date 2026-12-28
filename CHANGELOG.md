# Changelog

All notable changes are recorded here.

## 0.4.0 - unreleased

Release notes (draft): [`docs/release-notes/0.4.0.md`](docs/release-notes/0.4.0.md).

- A note holding a rare paragraph separator (U+2029, U+0085, a lone carriage return or U+001C to U+001E) no longer
  crashes the editor or puts clicks on the wrong line. The source view shows such a character as a space; the note and
  the copied text keep it.
- A relative link to a file whose name needs percent escapes, such as `[x](my%20file.pdf)`, opens the file, and a
  `#fragment` is ignored; a link that is only a fragment does nothing.
- macOS: saving keeps the note's permissions, Finder tags and other extended attributes, ACL and creation time; before,
  every save reset them.
- macOS: with displays of different scales, the note comes back to the display it was on; before, it could open on
  another one.
- macOS: with one display above another, a note brought back to the upper one no longer stays above all windows, and the
  strip of a note docked at the top of the lower one is above the menu bar.
- Hiding the window also frees the drawn characters of the source view, and changing the theme no longer lays the Preview
  out again.
- An export that fails while it copies an image leaves no temporary folder behind.
- A save that follows a failed one no longer empties or removes `note.md.tmp` before the new text is on disk. When `note.md`
  was missing, that file could be the only copy, and a full disk, a crash or a power cut at that moment lost it.
- Windows: when Windows cannot describe one display, only that one is recognized by its temporary name; before, all
  displays were, and the note could move to the primary display.
- A new note follows the system's light or dark theme; before, it started in Light. A theme already saved in `config.toml`
  is kept.
- Windows: switching from a saved Light or Dark theme to System follows the system at once; before, it did so only after a
  restart.
- Windows: with the System theme, changing only the app mode in the Windows settings shows at once; before, the window
  stayed on the previous color.
- Windows: removing a display, changing its resolution or switching the primary display brings the note back into view at
  once, also when the displays share one scale; before, only a change of scale did.
- A note whose display was removed goes back to its old place there when the display returns, unless it was moved or resized
  meanwhile; before, it stayed on the primary display.
- A note collapsed at a screen edge folds back by itself after a display change or a wake opened it; before, it stayed open.
- A `config.toml` written by a newer version stays in place even when it holds values this version cannot read; before, such
  a file was renamed to `config.invalid-<timestamp>.toml` and replaced by the defaults.
- A click on a formula in a wrapped Preview paragraph lands on that formula; at some widths and scales it landed on the
  text beside it.
- In a Preview table, text beside a taller cell, such as one with a tall formula, is clickable again; a click or a drag on it
  could land elsewhere, and its selection highlight could go missing after scrolling. The same held for the lower edge of a
  list item whose first line has a tall formula.
- Undoing Replace All restores the selection from before it. It used to select the whole note, so the next key replaced
  everything.
- Tab with text selected indents the selected lines instead of replacing them with spaces; Shift+Tab outdents.
- macOS: a key held with Ctrl no longer types its letter into the note.
- With the Find panel open, clicking the note gives it the keyboard. Ctrl+F (Cmd+F) returns to the panel, and pressing it
  again closes the panel.
- The source view no longer stays scrolled past the end when a long note becomes short.
- Notices that were only in English now say in Chinese what happened, undo and redo with nothing left do nothing, and the
  reason a formula failed shows beside it on hover; it used to be only in the title of a window without a title bar.
- Replace and Replace All in the Find panel no longer change the note while the program quits or hides; a replacement made
  at that moment could be lost. The `$` button waits, like the keyboard, until a recovery choice is made.
- Double-click selects a word and triple-click a line, and dragging on extends by the same unit. Ctrl+Left/Right moves by
  words and Ctrl+Backspace/Delete deletes them (Option on macOS). PageUp and PageDown work in the source view.
- A selection dragged past the edge of a pane or of the window follows the pointer, and the pane scrolls by itself.
- Preview wraps a paragraph that holds formulas or images at the width of the window; its text could run past the right side.
- Clicking elsewhere, switching to another window or changing the view while an input method is composing keeps the text shown;
  before, it was lost.
- Enter in a list item starts the next one, and in an empty item ends the list.
- Preview scrolls from the keyboard: arrows, PageUp/PageDown, Space, Home and End.
- Switching between the source and Preview keeps the reading position, and in Split, with scroll sync on, Preview follows the
  caret while you type.
- Find starts from the selection instead of the first match of the note, and typing replaces the old query.
- Deleting lines in a long note that had not been scrolled no longer leaves the lower part of the window blank until the next
  scroll.
- Editing a whole large note at once (indenting it, Replace All, a large paste, their undo, the `$` button) no longer freezes
  the window: for 1 MiB, 25 ms instead of 465 ms. Such an edit also keeps the line at the top of the window in place.
- Several Backspaces or Deletes in a row are undone together, and the text that comes back is not left selected.
- Switching to another window and back no longer scrolls the note back to the caret.
- Text composed with an input method while the note changes outside (a reload, the `$` button) goes in at the caret; it could
  land in the wrong place and replace other text.
- Keeping the local text in a conflict with the file replaces only the version of the file shown when you chose. If the
  file changed again meanwhile, it is left alone and you are asked again; before, a newer version could be overwritten
  without asking, then or by a later save. A file over the size limit is not read, so only its length can be compared.
- The `$` button keeps only the part of the note it changed for undo; in a large note one press used to take most of the
  undo history, or all of it.
- Quitting no longer waits forever when the note was reloaded from an outside change just as the program was tidying
  images.
- A lone carriage return just before a line break stays in the note when the file is loaded; it used to be dropped.
- It also stays when a note whose file uses LF line breaks is saved; before, it was gone after the next load. The line
  break after it is written as CRLF.
- macOS: when the note file was deleted while the program was quitting, the quit deadline no longer ends the program before
  the note is written again; the quit is cancelled instead.
- A line break in a Find or Replace field, or in text an input method is still composing, shows as a space; before, everything
  after it was not shown.
- Text composed over a selection replaces only what was selected when the composition began, and nothing once the note
  changed outside. Before, a reload, the `$` button, Select All or a drag still held during the composition could make it
  replace other text, even the whole note.
- Cancelling a composition with Esc, undo, redo, cut or paste, or by hiding the note, also ends it in the input method;
  before, text it still committed could replace what was selected by then. The caret keys, Select All and a held drag no
  longer scroll the source view during a composition; the drag goes on once the text is in.
- Text composed while the note takes no edits (images being checked, a recovery choice open) is given up; once the note took
  edits again, it could replace what had been selected meanwhile.
- Scrolling through a long note no longer keeps the layout of everything it passed: a 1 MiB English note scrolled to its
  end takes about 79 MiB instead of 437. Preview keeps about a third of what it kept for the same text.
- An edit that would make the note larger than 16 MiB, the largest file StickyMD opens, is refused with a notice; before,
  the note was saved and could not be opened again.
- When StickyMD crashes it writes the error and its place in the code to `note/crash.log`, only for the last crash. The
  message may hold a short piece of the note; nothing is sent anywhere.
- macOS: exporting over an existing file keeps its permissions, Finder tags and creation time.
- An export that fails after its image folder was put in place takes the folder away again.
- Hiding or quitting while a conflict with the file opens gives the keyboard back to the note and names the conflict; it
  could leave the note without input, or say that saving failed.
- With the caret in the area that Find or the opacity popup covers, it no longer shows through.
- Windows: signing out, shutting down or restarting saves what was typed in the last moments; before, up to 0.65 seconds of
  typing could be lost. StickyMD waits about three seconds for it at most and never refuses the shutdown. With an
  unanswered conflict or recovery choice nothing is saved.
- Opening the export dialog starts a save of what was just typed; before, it was saved only after the dialog closed.
- macOS: StickyMD starts also when the socket that a second start uses to bring it forward cannot be made.

## 0.3.0 - 2026-12-20

- Release 0.3.0. From this version a release ships Windows x64 and macOS arm64 together (Phase 18); each platform's
  release notes name its build source. Release notes: [`docs/release-notes/0.3.0.md`](docs/release-notes/0.3.0.md); candidate
  record: [`docs/report/2026-11-26-v0.3.0-candidate-preparation.md`](docs/report/2026-11-26-v0.3.0-candidate-preparation.md).
- The macOS package passes a row-by-row release gate (M5): the candidate and its promotion on the release commit, the source
  tests run on it, the VM runs recorded in a ledger and the USER's release receipts; it had one complete cross-model review
  before the source freeze.
- macOS: the app copied straight into an Applications folder keeps its note in
  `~/Library/Application Support/StickyMD/<app name>/note/`; anywhere else the note stays beside the app (Phase 18).
- macOS: the portable setup, its upgrade step and the not-writable prompt now say to drag `StickyMD.app` itself with Finder,
  because moving only the unzipped folder left the app translocated on macOS 27.2
  ([`RISK-macos-portable-folder-move`](docs/report/RISK-macos-portable-folder-move.md)).
- Copy semantics, the copy side strip, notices and the end-of-document room (Phase 17).
- macOS: a window placement is confirmed to the precision AppKit places windows (whole points), so a placement at scale 2 no
  longer ends in "窗口未能到达目标位置（Failed）" when its target falls on an odd physical pixel; Windows judges as before.
- Comrak goes from 0.59 to 1.2.0. Display math inside a paragraph now renders as display math, and the `$` button
  rewrites dollar and bracket math into the standard Markdown forms, reading the result back before it keeps it.

## 0.2.0 - 2026-11-18

- Release 0.2.0: the shared application and desktop layers move out of the Windows program (Phase 15), a macOS host can be
  built locally (Phase 16), and Comrak goes from 0.54 to 0.59. Internal crates now require `0.2.0` of each other.
- Add a macOS host (`apps/stickymd-mac`, arm64, macOS 27 and later) with the note storage, window docking, menu-bar icon, pasteboard, Cmd key table and quit barrier of the Windows host. It is built locally with `apps/stickymd-mac/packaging/build-app.sh` and is not distributed.
- The collapsed dock sensor is now 2 DIP on every host, and focus returning to a collapsed strip no longer revokes its temporary topmost.

- While a display change is waiting to be applied no placement is confirmed, a topmost value whose
  native bit is unknown can be retried explicitly, and running out of action ids sends no frame.
- Close the review findings on the window receipts: a display-scale change is recovered and read
  only after the native message returns; a placement is read only when one is waiting; a topmost
  read-back failure is an unobservable bit, not a startup failure. Every show, hide, focus and
  topmost request now has a deadline for a host that does not answer, always-on-top settles the
  native bit in one order, a topology change while hidden keeps an unconfirmed drag out of the
  saved placement, and a cancelled quit re-projects input from the window's current state.
- A window placement is now confirmed by reading the window back: a drag's end and a recovery from
  a display change reach the configuration only once the window is seen at the target (within a
  tolerance of 0 pixels, measured on one display at 100%; mixed DPI is unmeasured). A placement
  that fails or is not confirmed within 500 ms shows a diagnostic and writes nothing. Animation
  frames are not read back.
- A window show now commits only after the window reads back as visible and not minimized: the
  tray text, input, the IME and the Preview come back on success, and a rejected show keeps the
  window hidden, reports why and can be retried. Always-on-top reaches the configuration, its
  write and the tray check only after the window's topmost bit reads back; the edge sensor's
  temporary value stays out of the configuration. Neither receipt claims focus, covering or z-order
  against other windows.
- Close the Phase 15 move (D): the session now runs Search's replace transactions, decides when a
  zoom is written, which window step the tray's show/hide command takes, the Preview's scheduling
  and the startup asset boundary; a view change can only be committed as it was allowed. Outside
  test builds the shell reads the session's state only through read-only views, so it cannot step
  around the session's transactions. Behaviour and data formats are unchanged.
- Move the shell out of the Windows crate into `stickymd-desktop` as `DesktopShell<H>`, with the
  winit callbacks in `shell/handler.rs` (Phase 15 C6). The session now decides view changes, when a
  window preference is written, the startup display and how Search opens. The shell's tests run
  on a portable test disk and an in-memory clipboard, also on Linux; the rows that read and write
  the note's files run once on that disk and once on the Windows storage. Behaviour and data
  formats are unchanged.
- Move the toolbar controls, scrollbars, Search layout and paint, Esc order, key table and
  window-independent pointer hit tests into `stickymd-desktop` (Phase 15 C3), and make
  `ControlLayout` the one geometry for paint, hover and press. The old second hit test of the view
  buttons is gone; no press at an integer position reached it.
- A selected toolbar button no longer paints its background into the resize band, the toolbar blank
  shows the normal arrow instead of the hand, and at 125% the Split sync button is painted on
  the rectangle it hit-tests.
- Put every native capability the shell uses behind narrow ports and make the shell generic over
  its host, with `WinHost` as the Windows implementation and `FakeHost` for tests (Phase 15 C5).
  Behaviour and data formats are unchanged.
- Move the shared application state and its business decisions into `AppSession` in
  `stickymd-app`, and the pure interaction rules into `interaction/rules.rs` (Phase 15 C4). The
  shell asks and answers through an ordered effect buffer, and a finished quit ends the event loop
  at the end of its callback. Behaviour and data formats are unchanged.
- Add the `stickymd-desktop` crate and move the view geometry, the title projection and the
  software frame path into it (Phase 15 C). Behaviour and data formats are unchanged; these
  tests now also run on Linux, where the crate selects its winit and softbuffer backends.
- Move the typed intents, coordinators, configuration model and Search and editor sessions into
  the new platform-free `stickymd-app` crate (Phase 15 A). Behaviour and data formats are
  unchanged; the moved tests now also run on Linux.
- Give the external-file, recovery-cleanup and canonical-preserve I/O receipts an identity:
  an external observation carries the Durable Fingerprint known when it was requested and is
  superseded (and re-checked) if that changed, and recovery receipts are accepted only for the
  pending recovery operation, closing a drift from the plan 04 generation rules.
- A save submitted after loading external content now supersedes the still-queued cleanup of
  the fixed temp, so a failed save's temp (the only durable copy of newer text) is not deleted;
  restoring over an unusable note.md now first checks it is still the observation that required
  preserving it, and a note.md changed while recovery waited becomes a conflict instead of being
  moved aside.
- At startup a valid note.md.tmp whose content differs from note.md is always offered for
  recovery, whatever the file times; it is no longer deleted for being older (it can hold the
  only copy of text from a save that failed against an external change). Recovery moves an
  invalid note.md aside only after checking its full content through a handle that shares only
  reads and renaming that same file through it; a too-large note.md is never read or moved
  automatically, and recovery asks the USER to move it aside first (USER decision).
- Make the manual acceptance items that need another machine, a VM or a second display optional:
  the previous Windows 11 role, the Clean VM, dual-monitor, display-disconnect, RDP and
  negative-coordinate cases no longer block a release when untested and need no waiver; an
  observed failure still blocks. Left/right dock under mixed DPI moves from M11/M12 to M36.

## 0.1.3 - 2026-10-23

- Release 0.1.3 with viewport-based formula bitmaps, bounded preview caches, lower image-read
  allocations, and horizontal scrolling for wide tables, code blocks and display mathematics.
- Fix Search replacement/navigation, compact Search layout, IME-owned key routing, opacity popup
  behavior and waking a collapsed dock; improve exact-candidate desktop verification.
- Extend the math conversion button to join standalone equals lines inside complete display blocks.
- Refreshed user, contribution, release and governance documentation after the first public release.

## 0.1.0 - 2026-08-30

- Published the first Windows 11 x64 portable release from exact source
  `64690ab8f86f63f3cbfeabbb0961276978c8f26d`.
- Added the native Source editor, Comrak Preview, RaTeX-compatible mathematics, managed images,
  Markdown export, autosave/recovery/external-conflict handling, tray lifecycle, three-edge docking,
  themes, opacity, content zoom, Split semantic scroll sync, and literal find/replace.
- Added deterministic packaging, checksums, SPDX SBOM, native-runtime import checks, exact-artifact
  qualification, module success ledgers, and independently authorized tag/draft/publish promotion.
- Published the unsigned portable ZIP, `SHA256SUMS.txt`, and `SBOM.spdx.json`; known environment
  qualification gaps and verification hashes are recorded in
  [`docs/release-notes/0.1.0.md`](docs/release-notes/0.1.0.md).
