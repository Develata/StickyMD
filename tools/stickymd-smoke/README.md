# StickyMD Phase Smoke CLI

`stickymd-smoke` is a development-only, std-only Rust CLI. It is the reusable
execution engine behind the stable PowerShell entry points in `tools/smoke/`.
It is not linked into `StickyMD.exe` and is not included in the portable
release package.

## Stable entry points

`mac-latency` is a VM-only end-to-end input-latency diagnostic (plan 10 macOS gates; the
gate stays the edit benchmark). It launches copied bundles with the product's opt-in recorder
(`STICKYMD_DIAGNOSTIC_INPUT_LATENCY`), types `x` through CGEvent at the end of a 100 KiB and a
1 MiB Source note (a sustained burst, and single keys after idle gaps), sends SIGUSR1 so the app
writes its timestamps, quits through SIGTERM and checks injected = recorded = characters added.
Each key is paired with the first frame whose drawing started after the app saw it; stages are
event to main thread, main thread to the start of drawing, and drawing through `present`. What
follows `present` (commit, compositor, display) is not measured. Raw recordings are kept under
`<out>/raw`; a cancel or a failed cleanup stops the campaign. Each round's copy must have the
executable, bundle manifest and input fingerprint taken of its `--app` at the start. Several `--app` values run
interleaved for A/B; run the same app twice for an A/A bound first, on an otherwise idle host.
It needs Accessibility, PostEvent and an unwind build:

```bash
CARGO_PROFILE_RELEASE_PANIC=unwind cargo build --release --locked -p stickymd-smoke --target-dir target/unwind
target/unwind/release/stickymd-smoke mac-latency --app dist/macos/StickyMD.app --app dist/macos/StickyMD.app --out dist/evidence/mac-latency
```

The standalone macOS resource command is opt-in and opens copied app instances.
Run it later in an unlocked test VM with the display on and no interaction:

```bash
cargo run --quiet --locked -p stickymd-smoke -- mac-resources --app dist/macos/StickyMD.app --out dist/evidence/mac-resources
cargo run --quiet --locked -p stickymd-smoke -- mac-resources --help
```

Supply a Release bundle. Each Source/Preview/Split run uses `ditto` to copy it into
a fresh private program directory with a deterministic 20 KiB, 20-formula note.
The copy's executable, bundle manifest and product input fingerprint must match those the
evidence records for the input, checked before the product starts. `CGWindowListCopyWindowInfo`
checks the child's PID and a content-sized on-screen window, without titles or
screen capture. This is window readiness, not proof of rendered formula correctness.
The tool then warms up for 30 seconds, samples `proc_pid_rusage` V4 footprint,
and measures CPU and wake-ups over at least 60 seconds of monotonic elapsed time.
The clock is read just before and just after the counters; a gap over 5 ms is read again,
and a run that never gets a narrower one is invalid.
Mach ticks use the recorded timebase; 100% CPU means one logical CPU.
By default a scenario ends after two runs when both are valid and within 70% of every hard
limit, and otherwise runs five times (plan 11 #resource-early-stop); `--repetitions N` (at
least 5) runs exactly N. The evidence (schema 8) records which rule applied as `early_stop`,
and the reader derives each count again from the raw samples. SIGTERM has a three-second grace period, followed by SIGKILL
and a three-second reap deadline. Unreaped children prevent directory removal
and stop the campaign. Cleanup checks the created directory's device/inode and
canonical path and never follows a replacement root symlink.

`mac-resources.json` is checkpointed atomically after each run and includes
environment/display dimensions, executable and fixture SHA-256, raw counters,
observed early-exit time/status, and median/max for memory, CPU and wake-ups (only the
maximum for a scenario that ended after two runs).
Schema version 4 (version 3 plus Hidden's per-run `status_item_wait_seconds`: how long the
status item took to appear in the AX tree, up to five seconds, before the hide; version 3 added
Hidden's per-run `hidden_seconds`, each scenario's `hidden_through_menu_bar`, and the top-level
status `SCENARIOS_PASS`, formerly `VISIBLE_SCENARIOS_PASS`) reports `interrupt_wakeups_per_second` (total interrupt wake-ups)
and `idle_wakeups_per_second` (package-idle wake-ups, Activity Monitor's "Idle Wake Ups")
separately in metrics and summaries. Package-idle wake-ups are a subset of interrupt
wake-ups in XNU; they are never added. The old summed `wakeups_per_second` is removed.
macOS uses its built-in `/usr/bin/shasum` for SHA-256. Failed and early-exit runs
remain in evidence but never supply derived metrics. The scenarios pass only if
every requested run is valid and their footprint maxima are at most
72/96/128/48 MiB and each scenario meets the 0.1% median idle CPU gate.
Wake-ups are observations. Hidden (48 MiB) opens in Source, then chooses the menu-bar item
`隐藏` through Accessibility (the `mac-gui` helper; this binary needs the
permission, checked before any run) and waits until the window is off screen.
Its 30 s warm-up starts from then, and the window must still be off screen at
all three samples (`NOT_HIDDEN` otherwise). The menu is opened through Accessibility,
not a mouse click; that path's own cost is part of the reading.
Exit 0 means both resource rows pass or the `--wrong-view` calibration succeeds.
Full acceptance remains incomplete, and
P16-R01/P16-R02 are not updated by this command. Off macOS, measurement refuses
with `NOT_TESTED` and a nonzero exit. Help and unit tests do not open windows.
Release provenance, screen lock/occlusion and actual render completion are not
attested by this tool; use the contract's macOS/scale-2 test environment.

```powershell
./tools/smoke/phase-00.ps1
./tools/smoke/phase-01.ps1 -Performance
./tools/smoke/phase-02.ps1 -Performance
./tools/smoke/phase-03.ps1 -Performance -Runtime
./tools/smoke/phase-04.ps1 -Performance -Runtime
./tools/smoke/phase-05.ps1 -Performance -Runtime
./tools/smoke/phase-05.ps1 -Resources
./tools/smoke/phase-06.ps1 -Performance -Runtime
./tools/smoke/phase-06.ps1 -Resources
./tools/smoke/phase-07.ps1 -Performance -Runtime
./tools/smoke/phase-07.ps1 -Resources
./tools/smoke/phase-14.ps1 -G3
./tools/smoke/phase-14.ps1 -G3 -G3Case G3-05
./tools/smoke/phase-14.ps1 -G4
./tools/smoke/phase-14.ps1 -G4 -G4Case G4-02
./tools/smoke/all.ps1 -Ci
```

All phases (00–14, including 11-b) and `all.ps1` retain their PowerShell parameter
names, types, order and per-entry availability. Their shared
`invoke-phase.ps1` adapter forwards bound values to `phase-entry`; Rust owns action
exclusivity, required companions, mappings and window-stress defaults. Semantic
values reuse the existing canonical parsers. Common PowerShell parameters stay in
the shell; explicit false switches and zero cycle counts remain distinguishable
from absent parameters. CWD and console encoding are restored on success/failure.
The legacy Phase 12/13 `-Candidate` flag still reaches the unsupported legacy command;
it is not silently reinterpreted as Source Freeze.
`all` shard selection and Phase 10/14 resource-module values use the same Rust
parsers as direct CLI calls. Unsupported combinations still fail before execution;
the shared adapter does not make newer phase flags available to older entries.

For offline route inspection without qualification, GUI work or receipts:

```powershell
cargo run --quiet -p stickymd-smoke --locked -- phase-entry-plan 14 --WindowStress=true --TrayCycles=0
cargo run --quiet -p stickymd-smoke --locked -- phase-entry-plan all --Ci=true --CiShard=tests
```

`contract-probe` runs one trivial Cargo command through the same execution and
evidence path as a phase and emits an evidence document of suite `contract-probe`.
It runs no check and is not a qualification run. The CLI process test uses it
because on Windows running `phase 00` would repeat the governance task of the same run.

`phase-entry-plan` validates through the same router and canonical CLI, then emits
one JSON document with `status: NOT_RUN` and the mapped arguments. `phase-entry`
executes the mapped existing command, preserving its output and exit code.

For a local diagnosis of one opt-in resource case, set
`STICKYMD_SMOKE_RESOURCE_CASE` to the exact case label before invoking the owning phase script.
This development filter is never set by CI or by the durable full-matrix receipts.

`-Ci` runs every headless check, including the Release performance entry
points. Stable hard thresholds may fail CI; machine-specific measurements are
diagnostic only. The full CI matrix runs the governance task in its tests shard
only, by passing `--governance-in-tests-shard` to the performance shard; a shard
run without that option keeps the check. `-Performance` reruns the same measurements explicitly on a
local machine. `-Runtime` creates native windows and remains local-only. The
CLI rejects combining either explicit local mode with `-Ci`.

Phase 14 performance includes both Preview selection geometry and the Windows
1 MiB Unicode case-insensitive Source search benchmark. The latter also runs once
in `all --ci`'s performance shard and `modules run windows --mode=performance`;
test-only and render-only plans do not select it. Both use locked Release builds
and serial test execution.

`phase-14.ps1 -G3` is the serial exact-candidate Windows desktop lane for
clipboard, native export, process-kill recovery, and asset-safety checks. Rust
owns isolation, assertions, and the exact receipt. The checked-in UI Automation
helper only selects a native export path or invokes tray Exit. Its headless
parser/receipt tests are included in `all --ci`; GitHub-hosted CI never starts
the interactive G3 lane.

`-G3Case G3-01..G3-05` runs one module for fast diagnosis and writes a
case-suffixed receipt. A targeted receipt is intentionally insufficient for
release readiness; only the default full five-case receipt can close G3.
Because Explorer tray elements do not expose the owning application PID, G3
fails closed when any StickyMD process already exists and rechecks sole-process
ownership before tray Exit. It never terminates an unrelated user instance.

`phase-14.ps1 -G4` reuses the same exact-candidate lifecycle for five serial,
isolated groups: tray lifecycle, primary-monitor three-edge docking/timing,
legacy clipboard shortcuts, toolbar math conversion, and junction identity.
`-G4Case G4-01..G4-06` is diagnostic only. G3 and G4 must run sequentially on
an exclusive interactive desktop; their receipts are independently required.
Mixed-DPI Left/Right sensor behavior remains a guided human observation.

`-Resources` is the long-running Windows resource measurement. It launches copied standalone
Release executables, waits 30 seconds, records private working set/private bytes over two to five
runs, and measures 60-second idle CPU for Source, Preview and Split. It is never part of headless CI.

Every case runs twice first. When both runs keep every reading that has a hard limit within 70%
of it, the case ends; otherwise it runs five times (plan 11 #resource-early-stop,
`resource_plan/early_stop.rs`). The visible, docked and hidden window states share a process and
end together. A two-run case reports its raw samples and maximum, no median or p95. Receipts
(`resource_protocol` 3) must hold exactly the count their own first two samples make due:
shortened and padded cases are both refused, and so are receipts of an earlier protocol.

**Input method** (plan 11 #resource-input-method): Windows loads the current input method into the
process that takes text, so its memory is measured too. Before the formal entry below, select the UK
or US keyboard or Microsoft Pinyin, and turn off the Windows setting "Let me use a different input
method for each app window" (Settings, Time & language, Typing, Advanced keyboard settings): with
it on, the tool cannot tell what the product uses. Otherwise the command stops with
`ENVIRONMENT_BLOCKED` before it samples. The tool changes neither. Do not change them during the run
either: a change seen at the next check fails the measurement. Diagnostics run whatever they are. Every group result records
both as `input_method`, where `per_window: true` marks the rest as unreliable, and every sample the
number of modules the product has loaded. An ignored, console-only probe shows what the tool reads
next to what the product loads:

```powershell
$env:STICKYMD_SMOKE_PROBE_REPOSITORY = "<absolute path of a clean checkout with a Release build>"
cargo test -p stickymd-smoke --locked native_input_method_probe -- --ignored --nocapture --test-threads=1
```

The complete Phase 14 resource entry is:

```powershell
cargo run --quiet -p stickymd-smoke --locked -- phase 14 --resources --json --evidence-file=dist/evidence/resources-qualification.json
cargo run --quiet -p stickymd-smoke --locked -- qualification modules
```

With a clean Source Freeze and valid Promoted Candidate, the full entry selects incompatible
groups from `source-preview`, `math`, `images`, `window`, and `zoom`. Each complete group
saves its own last-success receipt; a later failure preserves earlier successes. Readiness
requires all five compatible receipts. The aggregate JSON is a progress/source summary;
legacy aggregate success is not automatically imported. Reused results retain their original
source/EXE/ZIP identity and evidence hash. `qualification modules` reports missing, changed
or invalid receipts without launching desktop tests.

A Windows sample counts only in the state its case names (plan 11
#resource-module-qualification). The window state is checked just before the memory reading and in every
10-second CPU bucket. A process that is sampled once then receives one zoom key, and the
configuration the product writes in answer must show the next zoom and the case's view: this
proves the loaded configuration, not the drawn frame. Idle CPU is divided by the fixed 60
seconds, never by the time that passed.

Each group archive contains its complete raw observations and existing hard gates. Shared
cohorts copy those observations with a `shared_from` origin; they remain the same samples.
Recording/readiness validates run coverage, units, summary consistency and hard-gate results.
Count markers or `PASSED` alone cannot establish completeness.

The baseline 20 KiB Source/Preview/Split cohorts enforce private-working-set
maxima of 40/52/64 MiB. Their exact math aliases, per-case diagnostic cache and
group receipts consume the same Rust limits; an archive lacking the memory gate
is rejected even when its samples are below the limit. Other image/cache stress
observations do not silently gain a newly invented threshold.

The three filled-image-cache cases scroll Preview past every image before the warmup (plan 11
#resource-image-saturation, `resource_plan/saturation.rs`): 440 wheel notches in Preview and
1,800 in Split, four every 100 ms, after 5 seconds for the first frame. Before every step the
window must be in front and under the pointer. Each run records the notches and the private working set
before and after them, without a limit. The wheel injection exists only on Windows. That the
scroll fills the cache is proven on any host by
`cargo test -p stickymd-desktop --test image_cache_saturation`, which replays the same
generated fixture (`tests/fixtures/performance/image_cache_saturation.rs`).

Zoom measures Source, Preview and Split separately at 50/100/300%, with fresh-process
observations and a 30-second warmup for each combination. Source and
Preview cohorts never visit another view before sampling. The existing Split
toolbar checks and 100-cycle growth check remain. Every pair goes from 100% to 110%
and back to 100%. Each key must produce its new value in the written configuration
before the next key is sent. The growth check exercises repeated relayout with a
persistence wait between keys. Coverage, wait budgeting and
execution use `resource_plan/zoom.rs`; old three-cohort or five-second-warmup
receipts cannot claim the current matrix. Every observation also measures the
full 60-second idle CPU interval. The fixed wait budget of 1,620 to 4,050 seconds
excludes launch, probes and stress (the zoom stress's per-key persistence waits among them).
The stress stage reports 0 s of fixed-wait progress. Memory-only archives fail current coverage.

The Window group additionally measures Source, Preview and Split in the smallest window,
220×120 DIP, with the base cases' note, 100% zoom, warmup and 60-second CPU sampling.
`resource_plan/window_comparison.rs` owns these three cohorts; their private-working-set limits
are the base cases'. The product's tool-window style and the geometry are checked during every
CPU bucket; before/after DPI, client size in pixels, handle/GDI/USER counts are retained. The
size must equal the DIP size at the measured DPI exactly. The window stress procedure records
private bytes, handles, GDI and USER objects before and after, their growth and its four limits
(`resource_plan/window_stress.rs`). Invalid facts or
partial cohorts cannot complete the Window group. The default-size and normal-style cohorts are
no longer measured (USER 2026-12-21). Tool tests do not close P14-A46 or manual UX gates.

Equivalent scenarios share a complete cohort within one command: the 19 Source/Preview,
math and image names require 15 executions. The fixed waiting budget decreases by
600 to 1,410 seconds. The whole
matrix waits 4,866 to 11,625 seconds; the command prints both ends, and its remaining budget
starts at the minimum and grows by a case's other three runs when it needs five. These are
calculated budgets, not measured speedups.
Deduplication preserves each registered case's counts, warmup, CPU interval and gates. Operation history
is part of scenario identity, so Preview-to-Source cache release is a separate execution.
The command reports its waiting budget, per-case/group elapsed time and shared sample origins.

Runtime, Performance and Resources requests that consume a Promoted Candidate validate its
source and staged EXE/ZIP/SBOM instead of building an unused local Release EXE. The plan records
this as candidate verification, not a build. A missing or invalid candidate fails closed;
local preflight, packaging, release builds and headless CI keep their existing build steps.

Resource any/max gates stop after the first complete over-limit observation. Idle CPU still
uses the entire 60-second average, never an individual 10-second bucket. A failure preserves
raw memory/CPU observations, actual counts, thresholds and the error in JSON, leaves successful
ledgers intact, and stops later work. Startup p95 sampling is unchanged by this and by the
early stop.

`--resource-module=<group>` and `STICKYMD_SMOKE_RESOURCE_CASE` remain diagnostics.
Use a separate output such as `dist/evidence/window-diagnostic.json`; partial requests
are rejected when pointed at formal receipts. Diagnostics never replace last-success.
Filesystem aliases, including Windows verbatim/short paths and junctions, receive the same
protection before execution and writing; this also covers output files not yet created.
Ordinary Windows paths with trailing dots/spaces are checked before creation as well;
verbatim paths retain their literal identity. Ordinary paths with dots/spaces at the end
of an intermediate directory are rejected because ancestor lookup can change their meaning.
The entire `dist/evidence/module-success/`
ledger/archive directory is internal, including for G3/G4/G5 diagnostic output.
Resource reuse rechecks the current ledger, archived bytes and complete coverage at the
point of use; planning only decides which groups need measurement. If evidence disappears
or becomes invalid during the campaign, reuse fails without overwriting previous success.
An interrupted window stress group reruns the whole group. All native measurements still
require an exclusive interactive Windows desktop; the new harness has not yet received
its full desktop acceptance (P14-A46).

## Shared Runtime / Performance prerequisite

Full Phase 14 Runtime and Performance requests using their canonical evidence paths
share a successful `cargo test --workspace --locked` prerequisite when its inputs match:

```powershell
./tools/smoke/phase-14.ps1 -Runtime -EvidenceFile dist/evidence/runtime-qualification.json
./tools/smoke/phase-14.ps1 -Performance -EvidenceFile dist/evidence/performance-qualification.json
```

The source-only receipt at `dist/evidence/source-success/workspace-tests.json` binds the
clean Source Freeze, repository bytes, actual smoke executable, Rust/Cargo versions,
host/work directory and execution settings. Identity is checked again after execution
or before reuse. Failures and input changes preserve the previous success; a successful
prerequisite remains reusable even when a later desktop task fails. Partial requests,
ordinary diagnostics and CI cannot populate this receipt.

Unknown Rust/Cargo overrides, StickyMD test filters and unfamiliar Cargo configuration
disable sharing and run the full test command normally. Supported configuration is empty
or the repository's static MSVC CRT setting. Cargo's ordinary Rustup launch metadata is
included in the identity. Receipts contain hashes, never raw environment/configuration
values. A malformed, incomplete or mismatched receipt causes a fresh full test run.
Relative `CARGO_HOME` resolves from Cargo's repository working directory, including when
the smoke command itself starts in a repository subdirectory.
Empty `CARGO_HOME` uses the user-home fallback. Windows drive-relative values such as
`C:cache` disable sharing and run the complete test command normally.

`REUSED_PASS` reports its source and fingerprint. `workspace.origin_run_seconds` is
historical; `workspace.run_seconds` exists only for a new run. Task timing is emitted as
`TASK_TIMING` and, when the task has a result, `task.execution_seconds` in JSON. Identity
checks have separate measurements. Resource planning enumerates paths once and streams
each shared input once into buffered, independent v1 fingerprints. `RESOURCE_FINGERPRINT_BATCH`
reports batch time and actual source files/bytes read; `RESOURCE_COMPATIBILITY` reports
each group's receipt checks. Scratch streams are flushed before hashing and cleaned on
success, error or unwind. Reuse and promotion still recompute current inputs. Product dependency scopes
remain conservative; this optimization does not establish native acceptance or measured
end-to-end savings. See [plan 11](../../docs/plan/11_testing_and_release.md#shared-headless-prerequisite).

The optional local comparison reads the checkout without starting StickyMD or writing
qualification evidence; it is ignored by normal test runs:

```powershell
cargo test -p stickymd-smoke --bin stickymd-smoke --locked module_planning_profile -- --ignored --nocapture --test-threads=1
```

## Optional startup shell details

Startup observations also retain cumulative process CPU time when the observer
receives EDITOR_READY, and the lag between observing ready and completing the CPU
query. The wall timer stops before that query. Process CPU sums all threads, can
exceed elapsed time, and may include work just after ready; subtracting it from
wall time does not establish scheduler or I/O wait. This adds no gate or milestone.
If later startup sampling fails, completed raw samples and their actual counts
are retained without percentiles for the incomplete cohort; the result stays failed.

For targeted native investigation, the existing Rust test binary provides five
explicit opt-in diagnostics. Set `STICKYMD_SMOKE_PROBE_REPOSITORY` to a clean
checkout with a valid local Release build or matching promoted candidate, then run
one command at a time on an exclusive desktop:

```powershell
cargo test -p stickymd-smoke --locked --bin stickymd-smoke native_startup_cpu_diagnostic -- --ignored --nocapture --test-threads=1
cargo test -p stickymd-smoke --locked --bin stickymd-smoke native_startup_focus_diagnostic -- --ignored --nocapture --test-threads=1
cargo test -p stickymd-smoke --locked --bin stickymd-smoke native_window_interaction_diagnostic -- --ignored --nocapture --test-threads=1
cargo test -p stickymd-smoke --locked --bin stickymd-smoke native_zoom_cpu_diagnostic -- --ignored --nocapture --test-threads=1
cargo test -p stickymd-smoke --locked --bin stickymd-smoke native_window_comparison_diagnostic -- --ignored --nocapture --test-threads=1
```

These reuse the real startup/resource executors and candidate resolver. Frozen
checkouts cannot fall back to an unrelated local EXE. Results, including failures,
are written to unique `tmp/native-diagnostics/` directories in the probe checkout;
startup traces are archived before fixture cleanup. Source/EXE/harness identities
and desktop eligibility are checked before and after. A failed final environment
check preserves observations while failing the diagnostic. They do not write success ledgers, and targeted
window comparisons cannot stand in for the full Window stress/hidden matrix.
The repository ignores only `tmp/native-diagnostics/` for these outputs. The
diagnostic checks that rule before launch, so a fresh checkout cannot become
dirty solely from its own archived traces; unrelated untracked files stay visible.

The focus diagnostic starts Source, Preview and Split three times each in fresh
portable directories, including Chinese characters and spaces. It reads native
foreground/active/focused/capture facts immediately after EDITOR_READY, before
any harness input or activation helper, and checks the existing Tool Window style
invariant. Ready alone cannot prove focus. This is a regression diagnostic, not
a timing cohort, a real IME acceptance result or a replacement for manual checks.
Source and Split then receive a physical Enter key without another focus helper;
the diagnostic waits for a single saved newline, sends Undo and waits for the
original note bytes. These assertions prove input/save/undo in the copied fixture,
not Chinese composition or a frame-latency percentile.

The window interaction diagnostic reuses the existing Phase 10 executor for edge
collapse/reveal, pin/theme/opacity, close-to-tray and second-instance wake,
directory isolation, three-view toolbar controls at 50/100/300% zoom and the
compact window. It adds no independent product rules or timing threshold, and
remains separate from the full resource and manual matrices.

For headless attribution of Source initialization, the render crate also offers
an ignored Release probe:

```powershell
cargo test -p stickymd-render --release --lib --locked source_initialization_release_baseline -- --ignored --nocapture --test-threads=1
```

It reports system font scanning, initial buffer shaping, first/cached font
matching and individual font loading with the full system font database. These
in-process timings are exploratory; they do not measure native cold startup,
change font fallback, impose a performance gate or create qualification receipts.

For an isolated copied Release diagnostic, set both
`STICKYMD_DIAGNOSTIC_STARTUP_TRACE` (the legacy v2 output path) and
`STICKYMD_DIAGNOSTIC_STARTUP_DETAILS` (a separate, new sidecar path) on the child
process. With no legacy trace path, details stay disabled. Existing files are never
overwritten; use fresh paths for every run. `STICKYMD_DIAGNOSTIC_EXIT_AFTER_READY=1`
exits after the first ready frame even when capture fails: success returns 0;
ready-event/trace/sidecar failure is reported on stderr and returns 1 after normal
app cleanup. Without that explicit exit request, a diagnostic failure leaves the
interactive app running. Collect GUI diagnostics serially in an isolated
portable directory; do not reuse the user's running note or candidate receipts.

```powershell
cargo run --quiet -p stickymd-smoke --locked -- startup-details --trace 'tmp/启动 trace.txt' --details 'tmp/启动 details.txt' --json
```

The analysis command also runs outside a repository using the compiled CLI. It
reads UTF-8 regular files of at most 8 KiB and never starts a process or writes a
receipt. Output is `OBSERVATION_ONLY`, in microseconds: Split-mode application,
showing the window, reasserting tool-window identity, and the remaining time within
`tray_ready..window_visible`. Missing, duplicate, out-of-order, nonmonotonic or
out-of-interval timestamps, unsupported versions and mismatched trace pairs fail
with exit 1 and no partial stdout.
The `legacy_trace_begin` marker must occupy its own complete LF/CRLF-terminated
line; a marker attached to the preceding value is invalid.

The optional sidecar stores six bounded timestamps, PID and the exact v2 trace
text. The reader requires byte-for-byte equality with the supplied v2 file; it
does not treat PID or diagnostic text as release identity. Legacy v2 remains the
same 26 milestones. Both files are written after the ready event using the existing
atomic no-replace adapter. The formal startup harness explicitly disables details,
preserving its cohort, readiness definition and gates. This adds attribution detail,
not evidence of faster startup or a new successful qualification.

## Explicit headless modules

```powershell
cargo run --quiet -p stickymd-smoke --locked -- modules list
cargo run --quiet -p stickymd-smoke --locked -- modules run core
cargo run --quiet -p stickymd-smoke --locked -- modules run render,windows --mode=performance
cargo run --quiet -p stickymd-smoke --locked -- modules run all --mode=all --plan
```

The nine module names are `core`, `render`, `app`, `desktop`, `windows`, `mac`, `smoke`,
`phase1-markdown-math`, and `phase1-persistence`. The default mode is `tests`;
`performance` selects the existing headless Release baselines, and `all`
selects both. Cargo still builds dependencies as needed. Explicit selection
does not automatically add dependent modules: callers choose the validation scope.
The `windows` module requires Windows to execute and `mac` requires macOS (elsewhere the macOS host is a stub with
no tests, so a run is reported `NOT_TESTED`); plans can be inspected on any host. `dev-check` names an unrunnable
`mac` as `NOT_TESTED` and runs the rest. In CI only the `macos-host` job tests `mac`: no Windows or Linux lane runs
or lints it, and `phase 16` is refused off macOS.

The module adapter narrows the existing full plan's Cargo package selectors.
It keeps the same filters, profiles, thresholds and test-harness arguments;
selecting every module preserves the original plan exactly. Shared commands
are run once per request. Governance runs for every request. Workspace membership
comes from Cargo; an unregistered member or task target fails closed.

Release test recipes share one Rust implementation in `runner/performance.rs`.
Each recipe names the packages that own its tests; module selection and reports use
that. When a run holds several recipes, all of them select the union of those packages
and build unit-test targets only, so Cargo resolves one feature set and links each
fat-LTO test program once. No integration target holds a Release measurement, and
`runner/test_filters` checks the sources for them. Full CI and scoped CI that selects smoke
run this check. Ordinary product source changes usually leave smoke out of scope.
Both release self-checks also run it on the build source. `--plan` prints the commands as they run.
Every measurement still uses the locked Release profile and runs serially. Cargo owns artifact freshness and compilation
parallelism; no executable path cache bypasses its source checks.

`--plan` prints one JSON document marked `NOT_RUN` and does not execute tests.
Execution stops on failure and returns a nonzero exit code. A module run reports
only its requested scope and writes no qualification or last-success receipt.
The existing `all --ci` entry remains the complete headless check. Automatic CI
selection is a separate planner, described below.

## Local change-based checks

```powershell
cargo run --quiet -p stickymd-smoke --locked -- dev-check --plan
cargo run --quiet -p stickymd-smoke --locked -- dev-check
cargo run --quiet -p stickymd-smoke --locked -- dev-check --mode=all --plan
```

`dev-check` observes staged, unstaged and nonignored untracked inputs relative to
HEAD. Deletions and moves retain both original and destination owners. It reuses
the CI path classifier, Cargo module registry and reverse dependency closure;
the existing commit-only CI still falls back on dirty worktrees. Unknown inputs,
conflicts, invalid Git facts and registry drift select conservative full checks.
The `--plan` JSON is `NOT_RUN`, with observed paths, module/check reasons and exact
commands. It does not build, execute checks or write acceptance receipts.

The default mode is `tests`; `performance` and `all` include the existing explicit
headless Release baselines. Shared governance and formatting always run; applicable
Clippy, dependency policy and Windows Release/native checks come from the same CI
policy. Cargo invocations use locked dependencies. Tasks run in order, Cargo
manages compilation and independent libtest cases can overlap. Performance
measurements remain serial. A Windows selection requires Windows to execute.
The local native-runtime gate verifies the executable reported by this run's
successful Cargo build, including custom target directories; it does not resolve
a previously qualified candidate as a substitute for that output.
Local success only covers the requested checks; the command has no qualification
or last-success writer. Commit changes are outside its comparison scope: after
committing, use the existing CI base comparison or explicit module/full entry.

## Timing observations

```powershell
cargo run --quiet -p stickymd-smoke --locked -- timings --input target/diagnostics/math.json --json
cargo run --quiet -p stickymd-smoke --locked -- timings --input target/check.log --input target/diagnostics/math.progress.json
```

`timings` reads existing UTF-8 JSON/log files from any working directory. It
accepts evidence schema 2, resource progress/diagnostic-plan and shared-workspace
schema 1, existing `TASK_TIMING`/resource telemetry and Cargo's explicit compile/
test elapsed records. ANSI SGR color codes are ignored in logs, including CI's
forced-color output. Each input is an independent scope. The report keeps current
tasks, nested/group/identity observations, historical origins and fixed-wait
budgets separate. Missing timings stay missing. Inputs are read before stdout is
emitted; malformed values, ambiguous duplicates or a later invalid file return
nonzero without a partial report. Input files are preserved.

The summary is `OBSERVATION_ONLY`: it does not verify source/receipt identity or
grant acceptance. Overlapping task/subtask measurements and multiple files are
not summed. Wall-clock and agent-work totals remain unknown. A compile-profile
elapsed record includes Cargo work; it cannot distinguish lock/queue waits or
active compiler time. Fixed-wait budgets are predictions, and historical elapsed
values describe their origin run. No speedup is inferred from a summary.

For a development batch, inspect `dev-check --plan`, run the selected checks, then
summarize the captured log. PowerShell 5.1/7 can both write an accepted UTF-8 log:

```powershell
cargo run --quiet -p stickymd-smoke --locked -- dev-check 2>&1 |
    ForEach-Object { $_.ToString() } |
    Set-Content -LiteralPath target/dev-check.log -Encoding UTF8
$checkExitCode = $LASTEXITCODE
cargo run --quiet -p stickymd-smoke --locked -- timings --input target/dev-check.log --json
if ($checkExitCode -ne 0) { throw "Local checks failed with exit code $checkExitCode" }
```

For an affected resource case, use the existing Phase 14 module selector; inspect
`-ResourceResume -ResourceFailureFirst -ResourcePlan` before explicitly running
the diagnostic without `-ResourcePlan`. Resume needs an ignored `target/` evidence
path and the complete existing identity. Failures run fresh; unchanged successful
cases may reuse validated history. These diagnostics preserve the sampling
protocol and do not produce formal resource success or manual acceptance.

## Change-based CI

```powershell
cargo run --quiet -p stickymd-smoke --locked -- ci plan --base=<full-commit-sha>
cargo run --quiet -p stickymd-smoke --locked -- ci plan --full
```

The planner compares the supplied base with the actual checkout's HEAD. On PRs
the base is the target branch commit and HEAD is GitHub's checked-out merge commit;
on pushes the base is the event's `before` commit. It selects changed modules and
their reverse dependencies: core selects core/render/app/desktop/windows, render selects
render/app/desktop/windows, app selects app/desktop/windows, desktop selects
desktop/windows, and smoke-only changes select smoke. A change to smoke also plans the macOS job
with it, since its macOS-only code compiles nowhere else.

Shared build inputs, CI/planner changes, unknown paths, missing or zero
SHAs, a dirty worktree, failed Git comparisons and Cargo registry drift select
the original full CI shards. Renames retain both old and new owners. The shared
rendering-stress fixture also selects full CI because the smoke harness embeds it.
A change of only contract documents (`docs/plan/`, `docs/acceptance-cases/`,
except their `AGENTS.md`) runs fmt, governance and the Linux smoke job, whose tests
compare those documents. Known documentation-only changes retain fmt and governance. Planner regressions
run with the smoke module; changes to the planner itself select complete CI.

The Rust plan selects a separate Linux smoke job for strict CLI Clippy and tests
when it selects `smoke` or full coverage. After planning, that job runs alongside
the other isolated CI jobs and remains required by the aggregate result gate.
Windows desktop executors are compiled only for Windows; their pure
classification/repetition rules retain Linux unit coverage.
Shared evidence status names remain stable. A GUI qualification request on Linux
reports `UNSUPPORTED` / `NOT_TESTED` and returns a nonzero exit code.

Rust also projects the applicable lint, Linux portability, dependency-policy and
Windows Release checks. The GitHub adapter forwards those arguments and runs
selected modules on isolated runners. The stable `CI result` job uses `ci verify`
to reject failures, cancellations, missing results and unexpected skipped jobs.
`NOT_RUN` plans and partial job success are not qualification receipts.

Manual full runs, scheduled maintenance and release preparation retain complete
checks. Scheduled maintenance reuses the CI workflow; release and promotion
workflows preserve their existing artifact gates. Cargo download caches share an
OS/dependency identity across lanes; build caches additionally bind the lane and
toolchain. Both rotate by commit and restore only their matching prefix. A first
writer may have downloaded only part of the graph; Cargo fetches missing entries
normally and a cache hit never skips checks. Incremental compilation stays enabled
where Cargo enables it by default. Caches retain downloads/build outputs, never
candidate ledgers or note data. Daily CI superseded
by a newer commit can be cancelled. Actual savings require remote workflow timing.

The governing contract is [plan 11](../../docs/plan/11_testing_and_release.md#modular-headless-ci).

## Package path adapter

`tools/release/package-path.ps1` retains `Resolve-StickyMdPackagePath` and
delegates selection to `package-path --directory <path>`. Rust owns candidate
enumeration and clean/dirty local archive naming. A lone matching ZIP is returned
as before; selection does not prove its checksum, provenance or release readiness.
The PowerShell wrapper resolves relative paths against the caller's PowerShell
location, preserves Unicode paths and restores the caller's working
directory and console encoding on success and failure. ZIP processing and native
UI Automation remain platform adapters.

## Release tooling

The existing PowerShell parameter interfaces remain available:

```powershell
./tools/release/package.ps1 -OutputDirectory <directory> -AllowDirtyValidation
./tools/release/verify-package.ps1 -PackageDirectory <directory> [-ZipPath <zip>] [-ChecksumPath <manifest>] [-Runtime]
./tools/release/verify-promoted-artifact.ps1 -ArtifactDirectory <directory> -SourceSha <full-sha> -ExpectedZipSha256 <sha256> -ExpectedSbomSha256 <sha256> -ReleaseTag <release-tag>
./tools/release/generate-third-party-notices.ps1 -DestinationPath <new-file>
./tools/release/generate-sbom.ps1 -PackageDirectory <directory> [-ZipPath <zip>] [-OutputPath <sbom>] [-SyftPath <syft>]
```

Their reusable commands are in the std-only CLIs (verification here, packaging in
`stickymd-package`):

Replace `<release-tag>` with the tag for the approved source and artifact version.
Verification binds it to the checkout's full source SHA and workspace version; an old
release tag is not a reusable default for a later checkout or candidate.

Artifact, cache and evidence SHA-256 share `integrity`. On Windows its CNG adapter
streams each newly opened input through a bounded 64 KiB buffer, including empty
files, and returns failure for read/CNG errors. It neither implements cryptography
nor caches digests. Other platforms retain their existing `sha256sum` adapter.
Known vectors, interrupted/short/error reads, locked/missing inputs and fresh reads
after file changes are covered by tests; tool timings are not product benchmarks.
Measurements, wrapper overhead and verification limits are recorded in the
[routing/workflow/CNG report](../../docs/report/2026-09-30-phase-routing-release-workflows-cng.md).

```powershell
cargo run --quiet -p stickymd-smoke --locked -- release workspace-version
cargo run --quiet -p stickymd-smoke --locked -- release verify-package --package-directory <directory> [--zip <zip>] [--checksums <manifest>] [--runtime]
cargo run --quiet -p stickymd-smoke --locked -- release verify-promoted --artifact-directory <directory> --source-sha <full-sha> --expected-zip-sha256 <sha256> --expected-sbom-sha256 <sha256> --release-tag <release-tag>
cargo run --quiet -p stickymd-smoke --locked -- release verify-workflow --source-sha <full-sha> --workflow-json <utf8-file-or-dash>
cargo run --quiet -p stickymd-smoke --locked -- release verify-remote-state --kind <tag|draft> --source-sha <full-sha> --release-tag <tag> --query-exit <code> --http-response <utf8-file-or-dash> [--allow-missing]
```

The commands that build release bytes (package, README, notices, SBOM, checksums, the
Syft cache and the macOS package and product inputs) are in
[`stickymd-package`](../stickymd-package/README.md), which this CLI depends on and which
cannot depend on it (plan 11 #platform-artifact-reuse). The scripts above that build bytes
call it; the verification commands stay here.

macOS readiness (M5, plan 11 #macos-readiness-check), on a Mac:

```sh
cargo run --quiet -p stickymd-smoke --locked -- release macos-source-tests --release-source <R>
cargo run --quiet -p stickymd-smoke --locked -- release macos-ready --release-source <R> --macos-major <N> --driver target/macos-driver/release/stickymd-smoke [--batch <name>]
```

`macos-source-tests` starts only on a clean checkout of R. It records its own run identity,
removes any earlier receipt, runs the row's exact `cargo test --locked` over the eight packages,
then the explicit runs (P18-L08's two volumes and P16-S06's exFAT test, by exact name), and
builds the `mac-gui` driver on R into `target/macos-driver` (its intermediate artifacts too,
`CARGO_BUILD_BUILD_DIR=target/macos-driver/build`, recorded in the receipt's driver command),
which it empties first so no cache of another commit can stand in for R's build. The same holds
for the tests: target discovery, each target's listings, the main run and the explicit runs all
build with `CARGO_TARGET_DIR=target/macos-source-tests` and
`CARGO_BUILD_BUILD_DIR=target/macos-source-tests/build`, whatever build directory your shell
sets, and the runner empties that directory before discovery (Cargo
judges freshness by modification times, so a newer test program another source left in the
default `target/` could pass for R's). Every test is therefore rebuilt from R on each run, and
the runner refuses that directory if it, or `target` above it, is a link (a `target` linked to a
shared cache is refused rather than emptied) or if it holds the running `stickymd-smoke` (run the
runner with the default `cargo run` above, not from that directory). It writes
`dist/evidence/release-source-tests-macos.json` (schema 4) with every test of every target, how
each process ended, the source identity at both ends and the driver's SHA-256. `macos-ready` is
read-only and also runs only on a clean checkout of R, so the gate is judged with R's own tools:
it resolves the promoted candidate, reads the `mac-gui` ledger and that receipt, prints every
gate row and Phase 16 row with its verdict, and exits non-zero unless all hold. `--driver` must
be the driver that run built, `target/macos-driver/release/stickymd-smoke`; otherwise no
`mac-gui` row can PASS. A row counts a PASS of any driver built from the inputs the run recorded
in the receipt, unless a FAIL, NOT_TESTED or revoked PASS of one of those binaries stands. The bytes depend on that build directory's path, so a rerun on the same
checkout builds the same driver: copy that file into the VM for the release's `mac-gui` runs. `--macos-major` is the macOS major version the five download paths must
have run on. P16-S06 holds only by its explicit run.

The gate classifies every test a receipt lists as ignored by a table in
`src/release/macos/ready/source_receipt/ignored.rs`. On a Mac, `phase 18` checks that table
before R exists: it finds the eight packages' test targets and their `--list --ignored` the
way the runner does and fails unless the sorted listings and the table are the same sequence
(an ignored test the table lacks, an entry no listing names, or a test listed more often than
the table names it) and every target found is listed exactly once, so a renamed, added or moved
ignored test is classified before it merges. It builds in the default build directory, so it
assumes that cache agrees with the sources' modification times (plan 11, USER 2026-11-26).
Off macOS the task is NOT_TESTED.

The candidate is promoted on a clean checkout of R too:

```sh
cargo run --quiet -p stickymd-smoke --locked -- release macos-promote --run-id <run> --attempt <n> --release-source <R> --zip <downloaded ZIP>
```

`macos-promote` checks the source identity (HEAD is R, the checkout clean) before it takes its
lock or downloads anything, and again just before it writes the receipt. After the receipt it
writes `dist/evidence/release-promotion-macos.json`, naming R and the receipt's SHA-256.
`macos-ready` reads that record: when it is missing, malformed, or names another commit or
another receipt, the package and P16-P01 are `NOT_TESTED`. Promote again on R before
`macos-ready`, even a candidate promoted earlier on another commit: the receipt names neither R
nor a time, so the same attempt writes the same receipt and the USER records bound to its digest
still stand. The last reading of `macos-ready` (the candidate, then the source identity) holds
the promotion lock shared, so it fails while a promotion runs, and without printing verdicts
when there is no lock file at all (no promotion has run in this checkout yet). A replaced staging directory is deleted only when it holds nothing but what
a promotion writes (the one ZIP its old receipt names, the checksum file, the SBOM, the files
beside the app and the `.app` directory); anything else (a note written beside the staged `.app`,
say), or no readable old receipt, keeps it under a name not taken yet, and its path is printed.
`macos-promote` stops before changing anything when a link or a non-file lies at the receipt,
reuse-record or promotion-check path, or when the file at the promotion-check path is not such a
record.

The USER's records for a release go into the same ledger, bound to the candidate the resolver
returns for R:

```sh
cargo run --quiet -p stickymd-smoke --locked -- release macos-candidate --release-source <R>
cargo run --quiet -p stickymd-smoke --locked -- mac-ledger receipt --release-source <R> --candidate-sha256 <digest> --rows <ids> --quote <words> [--batch <name>] [--system <sw_vers file>] [--outcome <result>]
cargo run --quiet -p stickymd-smoke --locked -- mac-ledger waive --release-source <R> --candidate-sha256 <digest> --rows <ids> --quote <words> [--batch <name>]
cargo run --quiet -p stickymd-smoke --locked -- mac-ledger revoke --rows <id> --release-source <R> --quote <words>
```

`--candidate-sha256` is the digest `macos-candidate` prints for the candidate the USER checked;
if the resolver gives another candidate when the record is made, nothing is recorded.
`receipt` takes Manual Phase 16 rows and the download paths P18-D01..P18-D05 (these need
`--system`; P18-D04 also needs `--outcome gatekeeper-blocked|translocated-prompt-exit|portable-start`
and P18-D05 `--outcome blocked|not-blocked`); `waive` takes only rows that depend on the app
running and never stands for a FAIL. R03 cannot PASS until its probe runs on the candidate ZIP:
a FAIL of R03 in the batch is a FAIL, otherwise it is `NOT_TESTED`
([M5 report](../../docs/report/2026-11-24-m5-macos-readiness-check.md)). A plain `mac-gui` row
holds when one identity has a clean run even if another failed (the approved grouping rule);
Resource rows (R01, R02) follow the same grouping rule; Manual rows and R03 (in its batch) keep a recorded FAIL whatever another identity shows, and a resource row with a recorded FAIL cannot be waived.

`--ledger` may not be a symbolic link, nor occupy the source-test receipt, its lock or its run
record or the promotion-check record (which public evidence writers refuse too), nor be a lock
file itself or lie under one's name (any path component ending in `.lock`, in any case): such a
command reads and writes nothing. The ledger is read as strictly as it is written: each record kind
has exactly its fields, and program results and older USER receipts only in a field set some writer
of them wrote, so an unknown or misspelled member rejects the whole ledger rather than being dropped.
The P16-R01 and P16-R02 lines of one `mac-resources` evidence are read only together, alike but
for row and verdict; a ledger holding one without the other, or another program result naming
that evidence, is refused (a `mac-gui --only` run still records one row).


The release workflow uses `workspace-version` too. `verify-workflow` reads one
GitHub Actions run API observation from a UTF-8 JSON file, or stdin when
`--workflow-json -` is supplied. It requires a full matching `head_sha`,
`conclusion: "success"` and `name: "release"`, rejects missing/duplicate/mistyped
fields and emits only `WORKFLOW_IDENTITY=PASS` on success. `release/workflow.rs`
also supplies these predicates to qualification's remote-run recording path.
The CLI performs no network request and writes no receipt. The publish workflow
fetches the observation once, propagates GitHub/validation failures, and retains
its separate draft, tag and artifact checks. It must check out a Source Freeze
that includes this command; older released sources do not gain new tooling.

`verify-remote-state` consumes `gh api --include` observations. Tags use the REST
ref response; draft lookup uses GraphQL `repository.release(tagName:)`, because
drafts can have pending tags. The tool requires a full matching tag SHA, matching
ref/tag name, an unpublished draft, successful transport and no GraphQL errors.
The requested release tag must match the workspace version. It returns only
`{"exists":true}` for a matching object. With explicit `--allow-missing`, a tag
HTTP 404 with gh exit 1 or successful GraphQL release null returns `{"exists":false}`; missing
repository/data, 403, 5xx and transport failures are errors. This observation is
not authorization or a qualification result.
`github-observation.ps1` performs the read and preserves HTTP status separately
from native stderr. The workflow retains every GitHub write, permission and
tag/draft/publish boundary. Offline tests execute the actual step bodies with
simulated GitHub I/O and the compiled Rust validator, including refusal before
mutation. PowerShell 5.1/7 cases use an aliased Unicode/spaced caller directory and
compare its actual location before/after each step, while checking encoding separately.
They do not establish remote workflow acceptance or an atomic remote
transaction; state can still change after observation.

Phase package tasks and downloaded-artifact verification call the same typed
Rust verifier as `release verify-package`. They no longer launch the outer
PowerShell entry, Cargo and a second smoke process. ZIP/resource adapters and
locked dependency metadata remain in use. Diagnostics go through an explicit
writer: human CLI output is unchanged, while JSON phase runs keep them on stderr
and reserve stdout for their existing receipt format. Package verification alone
does not qualify a candidate or write a successful qualification receipt.

Rust-launched Windows release adapters start with the selected host's default
module search path. They do not inherit `PSModulePath` from a different PowerShell
edition through Cargo; this affects only the child environment. Wrapper tests
exercise a conflicting module path as well as preserving the caller's environment.

`integrity.rs` shares hash validation and strict two-member checksum manifests
between package checks, promotion input checks and existing candidate receipts.
Hash adapters parse the digest field, never hex-looking filename words; empty
files have their actual SHA-256 on Windows as well as Linux.
`release/identity.rs` binds the full source SHA and release tag/version. Duplicate
checksum members, unsafe names and ambiguous README source declarations fail
closed. The ZIP and SBOM checksum roles must have distinct artifact names;
one file cannot satisfy both roles. An explicit ZIP must be the file covered by the package directory's
manifest. Archive and SBOM checks operate on private snapshots of the supplied files.

`release/checksums.rs` uses the same manifest name/hash rules for generation.
`checksums` writes UTF-8 without BOM, lowercase SHA-256 and LF, then returns one
JSON object containing `zip_sha256` and optional `sbom_sha256`. Hashing a file
does not establish package or SBOM validity.

`publish-package` snapshots the completed ZIP and uses those same hash/path/
manifest rules. Existing identical bytes are accepted; different bytes are never
replaced. Atomic no-replace publication handles concurrent producers: an identical
winner is accepted, a different winner is refused. The input is preserved for the
caller's cleanup. UTF-8/LF checksums are written last and success retains the
checksum JSON shape. A manifest write failure leaves the completed ZIP and returns
failure, without a qualification receipt; retry is safe. ZIP and manifest are not
a multi-file transaction. `package.ps1` retains its success markers and exit behavior;
refusal text is emitted by Rust stderr through the existing release-tool wrapper.
Windows destination spelling is validated before normalization can erase an unsafe
trailing dot or space.

`release/sbom.rs` owns the existing SPDX 2.x version, nonempty package list and
four required packaged-file coverage checks. Both publication and package
verification use these checks; a correct checksum cannot make malformed SBOM
JSON valid. This is the repository's structural/coverage gate, not a complete
SPDX schema or license audit.

Syft writes into its private temporary directory, outside the scanned context.
`publish-sbom` snapshots and validates that output before replacing the final
SBOM and checksum manifest. Both destinations require existing parents and must
be distinct from each other and the inputs. Each replacement is atomic; the
manifest is written last. Generation/validation failures preserve both existing
outputs. This is not a multi-file transaction: if manifest replacement fails
after SBOM replacement, the command fails and verification rejects mismatched
bytes. No successful result or qualification receipt is written on that path.

`release/package_rules.rs` checks the shared inventory, Windows path safety,
30 MiB limit and version/icon facts. PE checks reuse `pe_dependencies`.
`release/package_runtime.rs` owns bounded bootstrap, same-directory secondary
exit and unchanged durable-file assertions, and independent ASCII/space/Chinese
directories. Children use the existing RAII owner; cleanup targets only the
processes and temporary directories created by this invocation. This check does
not send keyboard, clipboard, tray or mouse input. Run it serially on an interactive
Windows desktop.
Performance/resource preflight also recognizes leftover `stickymd-verify-*`
package-test children and blocks measurement without terminating those processes.

`release/notices/` invokes locked Windows-filtered Cargo metadata, follows normal
dependency edges through local packages, excludes build/dev-only edges, sorts
ordinally, and selects license files or the existing reviewed fallback list.
Missing graph/classification/license facts and unsupported runtime sources fail.
Output remains UTF-8 without BOM, with LF, and includes the Cargo.lock hash.
The destination parent must exist; an existing output is never overwritten.
Occupied destinations and missing parents are rejected before invoking Cargo metadata
or reading license files. This preflight does not reserve the path: final atomic
publication still rejects an output created concurrently during generation.
Publication uses a same-directory temporary file and a no-replace move on Windows
(an atomic hard link on Linux); unsupported filesystem operations return failure.

PowerShell keeps ZIP compression/extraction, native resource fact collection,
Syft download transport/invocation and existing UIA/COM adapters. `package.ps1`
delegates staging and README generation to Rust. No product dependency was added.
The general metadata JSON reader is confined to release tooling; qualification
receipt schemas and release permissions are unchanged.

`release/syft/` owns the unchanged Syft 1.50.0 archive/manifest pins, filenames,
download URLs and cache decisions. `syft-plan` is read-only JSON: a matching version
directory alone is insufficient; only matching file hashes are cache hits. Missing
or corrupt files become `downloads` entries, with the existing three-attempt limit.
`syft-publish` validates a private snapshot against the selected fixed pin and
atomically replaces only that role's cache file under `target/release-tools/syft/`.
Failed validation/publication preserves existing cache bytes. There is no CLI pin
override. `syft-verify` creates a new snapshot directory, validates both hashes and
the unique upstream archive checksum entry, and returns the verified archive path
for extraction. Later cache changes cannot change that private extraction input.
The upstream text-mode checksum format uses the existing integrity name/digest/
duplicate rules after separator normalization.

`-SyftPath` retains its existing caller-provided-tool bypass; `syft-plan --syft-path`
checks that file exists and returns `external: true` without accessing the cache.
It does not attest the provided executable's version or hash. The existing
`SYFT_VERSION` output names the configured pin, not verified external-tool identity.
`syft-fetch.ps1` handles one network transfer; `syft-execute.ps1` extracts archives
and invokes Syft with scoped environment settings. Rust owns the three-attempt
retry policy, 1/2-second backoffs, partial cleanup and verified cache publication.
Offline tests cover corrupted/interrupted downloads, early success, retry bounds,
cache preservation and cleanup without contacting GitHub.

`prepare-sbom` composes workspace version, existing package-path selection and the
Syft plan. On a pinned cache hit it also creates the existing verified private
snapshot. Its JSON contains `workspace_version`, `zip_path`, `syft` (the unchanged
plan) and `verified_archive` (path or null). No ZIP validation or qualification is
implied. Cache misses retain the download/publish/verify flow; external Syft keeps
its bypass and creates no pinned snapshot. The staging directory must be new when
a snapshot is created. `generate-sbom.ps1` now calls the composed `generate-sbom`
command once, reusing preparation and publication internally. The earlier two-call
step and its timing remain historical evidence in the
[follow-up report](../../docs/report/2026-09-30-release-cli-finalization.md).

These are distinct scopes: selecting a path, verifying a package, verifying
supplied promotion inputs, and qualifying a Promoted Candidate. None of the new
commands creates a candidate, updates a qualification ledger, authorizes a remote
action or advances manual acceptance. Tests run with `cargo test -p stickymd-smoke
--locked`; `release_wrappers` exercises PowerShell 5.1 and PowerShell 7 when available,
including actual packaged license bytes, failed Syft output, invalid SBOMs,
checksum contents and preservation of the caller's environment.
CLI, package-path and release-wrapper cases share the `headless` integration target,
so the default Rust test harness can overlap their independent work. They read the
same prebuilt CLI and repository; each owns distinct
temporary fixture/output directories, child environment and console state. The
PowerShell fixtures dispatch to the prebuilt CLI instead of invoking Cargo builds.
Git queries disable optional index writes; dependency metadata/cache access remains
with Cargo.
Cases within an edition retain their order because they share mutable fixture state.
`--test-threads=1` still serializes the integration cases when requested. This concurrency
does not apply to GUI, startup or resource qualification.

Focused integration checks use the module filter within that target:

```powershell
cargo test -p stickymd-smoke --locked --test headless cli_exit::
cargo test -p stickymd-smoke --locked --test headless package_path_wrapper::
cargo test -p stickymd-smoke --locked --test headless release_wrappers::
cargo test -p stickymd-smoke --locked --test headless release_workflow::
```

The workflow tests execute the actual promotion step with an offline GitHub
observation and the compiled CLI under PowerShell 5.1/7. They check a single query,
failure propagation and Unicode inputs, not remote authorization or publication.
Two ignored `release::package::diagnostics` tests can compare direct/wrapper
dispatch or exercise serial runtime verification. Set
`STICKYMD_PACKAGE_DIAGNOSTIC_DIRECTORY` to a freshly built isolated local package,
including its SBOM and manifest, and select one exact test with `--ignored
--test-threads=1 --nocapture`. The timing test alternates the two paths, excludes
one warmup pair and checks equivalent output. Run it without concurrent builds;
it measures local package verification, not product startup or remote CI latency.
The runtime test opens only its private package copies and checks cleanup; run it
on an interactive desktop with no other GUI verification campaign.

Automatic standalone integration-target discovery is disabled for this crate; register
new integration modules in `tests/headless.rs`. Existing module/phase/workspace commands,
unit tests and Cargo's documentation-test handling are unchanged.

## Acceptance status

Each measured resource group first runs a disposable desktop interaction probe.
It verifies real toolbar routing and persisted Source/Preview/Split transitions before
the long sampling windows. Probe processes never contribute resource samples.
Occlusion errors include the observed PID, executable basename and window class at
failure time, without window titles or full process paths. Other windows are not dismissed.
The probe cannot guarantee that the desktop remains undisturbed later in the run.

With `-Resources -Json -EvidenceFile <path>`, each completed matrix case saves an
`INCOMPLETE` group checkpoint to the evidence file. Window runs retain diagnostic
snapshots between complete repetitions; zoom cohorts checkpoint when complete.
The adjacent `<stem>.progress.json` reports the group, case, repetition, phase start,
phase duration and remaining fixed-wait budget. It is always diagnostic progress,
not a success receipt. File updates happen outside sampling windows; the budget
excludes process startup, fixture preparation, probes and stress work. No continuous
background timer consumes CPU during the 60-second measurements.

For **local diagnostics only**, opt into complete-case resume:

```powershell
./tools/smoke/phase-14.ps1 -Resources -ResourceModule math -ResourceResume -EvidenceFile target/diagnostics/math.json
```

The Rust flag is `--resource-resume`; it requires Phase 14 Resources and an ignored
JSON output under `target/`. Canonical qualification paths and aliases reject it.
Only complete, successful Source/Preview, Math and Images cases, or whole
Window/Zoom groups, enter `target/resource-diagnostics/v4/`. Whole groups retain every
fixture, stress and hard-gate check and require successful cleanup. Partial or failed units
run again from the beginning; old diagnostic JSON and v1–v3 caches
are not imported. No qualification ledger or readiness result consumes this cache.

Reuse binds all tracked and nonignored untracked input bytes, source commit, actual
Release EXE and harness hashes, host/boot/logon, single-monitor geometry/DPI/work area,
power state, the current input method with its per-window setting, and execution settings. Unknown identities disable resume; changes detected
during execution abort the diagnostic. Every record expires after 24 hours and must
pass checksum, raw-observation, sampling-protocol, statistic and hard-gate validation.
Missing, corrupt, expired or incompatible records cause a fresh complete case.
Instantaneous system load is not guaranteed to match historical observations.

With the same identity, complete equivalent Source/Math/Images cases can be reused
across commands. The requested case is checked first, followed by registered cases
with identical inputs, view, operation history and sampling protocol. Each candidate
passes all checks independently. Reused observations retain the original unit and
timestamp; relabeling does not write another record or renew its lifetime. Window
and Zoom remain whole groups. Planning uses the same lookup rules as execution.

When all remaining cases in a group are cached, resume reads them as one batch after
the desktop probe, with full fresh identity checks before and after. Each record is
still validated independently. A missing or invalid case discards the entire batch
and falls back to per-case execution. No batch survives a fresh measurement. The
`cache_batch.execution_seconds` metric separates shared validation cost from case
processing; same-command aliases do not receive a second budget credit.

Reused cases carry `DIAGNOSTIC_REUSED` and `diagnostic-cache:` sample origins, with
`origin_execution_seconds` separate from this invocation's `execution_seconds`.
Progress removes only the fixed waits actually avoided. Identity checks and cache
writes happen between cases, outside measurement windows.

Resume prints a per-unit plan before the desktop probe, with `RUN`, `REUSE_IF_VALID`
or `SHARE_IN_COMMAND`, specific miss reasons, and minimum and maximum fixed waits. It is advisory:
execution revalidates identity and records, and live progress credits only actual reuse.
The internal `latest/` pointer explains changes without authorizing another identity.
Private host/user/environment values are never printed.

To inspect without building or starting StickyMD, add `-ResourcePlan` (Rust:
`--resource-plan`) to the same resume command. It emits `DIAGNOSTIC_PLAN` / `NOT_RUN`
JSON on stdout and leaves `-EvidenceFile` untouched; that path still validates scope.
The JSON includes the same wait range for each unit and for the whole plan.
A missing program or unknown identity is shown as `RESUME_DISABLED`, never as a pass.
`RESOURCE_IDENTITY` reports Git, artifact hashing, environment and input hashing times
outside measurement windows.

To prioritize the last failed unit, add `-ResourceFailureFirst` (Rust:
`--resource-failure-first`) to a diagnostic resume command. Its group and case run
first after the usual prerequisites, within the selected module/case scope. The
selected unit runs fresh even if an older complete cache exists; Window/Zoom remain
whole groups. Sampling counts, durations and gates are unchanged. Combine with
`-ResourcePlan` to preview without starting the product or modifying evidence/hints.
Every diagnostic resume can record an advisory `last-failure.json` under the internal
cache directory. It contains a registered unit, timestamp and revision, with a
checksum and 24-hour lifetime. Missing, corrupt, expired or out-of-scope hints fall
back to the fixed order. Hints can survive source changes because they only guide
ordering; success reuse still requires the full current identity. Historical hits
do not clear hints. Fresh complete success clears only the still-matching revision;
this advisory comparison is not a cross-process scheduling lock. Formal evidence
paths and mixed qualification wrapper actions reject the option. If the hint expires
or becomes unreadable during measurement, clearing is skipped with a diagnostic;
the fresh result remains valid. Actual atomic clear-write failures still propagate.
The wrapper also rejects standalone `-ResourceResume` mixed with qualification actions.

An opt-in Windows test exercises alias and batch reuse with real observations:

```powershell
$env:STICKYMD_SMOKE_PROBE_REPOSITORY = 'E:\gitclone\StickyMD-resource-probe-0d89ca5'
cargo test -p stickymd-smoke --locked native_resource_alias_and_batch_reuse -- --ignored --nocapture --test-threads=1
```

Use a dedicated checkout with a matching Release executable and no existing
`preview-no-images` cache for its current identity. Leave `STICKYMD_SMOKE_RESOURCE_CASE`
unset. The test takes the desktop for two to five minutes: two registered cases each
retain every 30-second warmup. It saves real complete records, reopens the Store,
compares individual and batch reads, and checks alias observations and unchanged
origin bytes. It writes `target/acceptance-profiling/resource-native-reuse-review.json`
under the probe checkout. Do not edit probe inputs or rebuild during the run. This
tests native observations and Store reuse; it does not run the full resource matrix
or establish formal qualification.

The persistent result for each phase lives in
`docs/acceptance-cases/phase-XX.md`. Automated checks may be marked
`AUTOMATED PASS` only when their checked-in runner passes. Manual checks stay
`NOT TESTED` until a durable receipt is checked in; terminal output from a
one-off run is not such a receipt.

## macOS GUI evidence in a dedicated VM

`mac-gui` is a std-only Rust, external-observation driver. It must run in the
dedicated Tart macOS 27.2 VM, with auto-login and an unlocked desktop, **never on
the owner's desktop**. Only the built bundle and driver are needed in the VM;
there is no repository lookup or product control channel. Select the ABC/US
input source and a main display of at least 800×600 DIP. Do not interact with
the VM during a run. The clipboard is used by K02.

Build the tool without starting any GUI:

```sh
CARGO_PROFILE_RELEASE_PANIC=unwind cargo build --locked --release -p stickymd-smoke
```

A driver built this way has no record of its inputs, so no PASS of its runs is reused. To run
evidence that later runs can reuse, commit, then build the driver with
`stickymd-smoke mac-ledger driver` (into `target/macos-driver`, recording its inputs under its
SHA-256 in `dist/evidence/mac-gui-ledger/drivers/`).

For evidence a release gate counts, use instead the driver `release macos-source-tests` built on
R, `target/macos-driver/release/stickymd-smoke` (macOS readiness below): `--driver` must be that
file, and a `mac-gui` row also counts earlier runs of drivers built from the same inputs.

Copy that binary and `StickyMD.app` into the VM, then run there from the logged-in
user's session (SSH is suitable only when that user's GUI session is available):

```sh
./stickymd-smoke mac-gui --app "$PWD/StickyMD.app" --out "$PWD/gui-evidence"
./stickymd-smoke mac-gui --app "$PWD/StickyMD.app" --out "$PWD/gui-evidence-W03" --only W03,W04
```

The driver reads `sysctl -n kern.hv_vmm_present` first. Anything other than `1`
refuses before touching the app/output paths or calling a GUI API. `--allow-host`
is an explicit escape hatch for separately authorized machines; it is not
authorized for this owner's Mac. `--help` bypasses execution. Release builds
with the repository's default `panic=abort` are refused; use the unwind build
above. Permission checks never request access or open Settings. Grant access
to the driver in the VM, then rerun after a refusal.

| Scenarios | Required permission | Optional permission |
| --- | --- | --- |
| W01 | Accessibility (`AXIsProcessTrusted`), including Dock inspection | — |
| W02/W03/W04/W06/W07/W08/W09/W10/W11/W12/K02/E01/I03/F01 | Accessibility and PostEvent (`CGPreflightPostEventAccess`) | Screen Recording for the W02 strip and W10 caret captures (without it those checks are NOT_TESTED) and for F01's screenshot (`CGPreflightScreenCaptureAccess`) |
| R03 | PostEvent, for the Return posted to the product process alone (`CGEventPostToPid`); no Accessibility | — |
| Deferred rows | None; no app launch for those rows | — |

Every runnable scenario copies the bundle into a fresh private temporary Program
Directory. Note/config fixtures are atomically written **before** launch; the
driver never writes them while the app is alive. The shared `mac_common` owner
handles child termination/reaping, bounded helper commands, and directory identity
checks before cleanup. It is also used by `mac-resources`. Before opening the
fixture bundle, its owned child must still be running. After `open`, and again at
cleanup, a bounded same-UID process scan checks the exact private executable path.
Foreign PIDs receive SIGTERM, then SIGKILL after 3 seconds, with another 3 seconds
to confirm absence. The audit watches for delayed LaunchServices launches for at
least 3 seconds. Uncertain enumeration/exit retains the fixture and stops the run;
the retained path and reason are recorded in the cleanup evidence. Each injected press is
registered before posting and released in reverse order on success, error and
unwind. Failed injection stops all later input/scenario launches. SIGINT/SIGTERM
request cooperative cancellation and cleanup; SIGKILL, power loss and process
abort cannot run destructors. CGEventPost has no delivery receipt: release state
and product observations are evidence, not proof of delivery for each event.

Launch readiness waits for exactly one on-screen, content-sized window owned by the
child PID; later lookups use that window number, hidden or not. AppKit attaches
windows that are never shown to the PID (macOS 27.2 shows one 500×500 off-screen
window), so off-screen windows do not count at launch. Opening the status-item
menu with `AXPress` returns CannotComplete (-25204) because the reply waits for
menu tracking; that open is recorded as unconfirmed, and the menu-item tree and
the command's observed effect decide the check. Any other AX action error fails.
`lsappinfo info` does not accept `pid=N` on macOS 27.2, so the driver resolves the
application's ASN with `lsappinfo find pid=N` first. Before each click or drag start,
the system's own hit test (`AXUIElementCopyElementAtPosition`) must find an element of
the product's PID at the point; otherwise no press is injected and the scenario fails
naming the process that would receive it. Stacking can still change between the check
and the press. A VM run once lost W02/W04/W09 to a Tips window that macOS opened
mid-run; keep the VM desktop clear of other app windows. A drag holds the press for
60ms before moving. Without the hold the VM twice stopped the window one 25 DIP step
short of the edge; the cause (the native drag starting from wherever the pointer is
when the product handles the press) is inferred, and a fast drag stays undiagnosed.

Polled effects count only when a sample that satisfies them returned by the deadline;
a success first seen later is late. Hover animation completion (W03/W04) is dated
retrospectively: sampling continues 200ms past the deadline, the last sample is the
rest position, and completion is the first sample from which every later one equals
it. Being fully on screen is not completion. A W03/W04 scenario is one continuous
watch: from the sample read just before the first move onto the strip until the leave
has settled, the window and the frontmost app are read together about 10ms apart (plus
the query time), and every check reads that stream, so no stretch between phases is
unobserved. A phase (early leave, hover, top band, leave) is a pointer move, whose
request is the phase's zero, plus the sample read just before it, which must also be at
the place the previous phase established; that read closes the previous phase's checks
(its gap and front app count there). Motion is an on-screen sample whose bounds differ
from that read by more than 0.5pt, so movement inside the screen counts; a hidden sample
is not motion, and a PASS after one is NOT_TESTED. The moved sample is the first
completion sample; the rest is the first sample from which place, visibility and window
level all stay as in the last one, and only a passed completion hands its rest to the
next phase. The hover starts once the window has been seen on the strip, every sample in
the strip state, for at least 100ms. An unreadable front app (an Accessibility message
failure) stops the watch: what it no longer covers is NOT_TESTED. Limits: 0.5pt per
bound decides motion and exact equality decides rest, so sub-point jitter could move
either; times are whole milliseconds. A gap is
measured from one sample's request to the next sample's return; a check covering a gap over 60ms is
NOT_TESTED, and a FAIL needs an observed violation. For W03/W04 a completion first
seen after the earliest-onset deadline is late only if a moving sample was requested
at or after the latest-onset deadline; otherwise it is NOT_TESTED (elsewhere a success first
seen after its deadline stays late).

`mac-gui.json` (schema 2) is atomically checkpointed after every scenario with `"finished":false`; only the
write after the last scenario of a run that was not cut short (cancelled, or stopped after a panic,
a failed cleanup, or an error before a row's product process was spawned: its session directory,
the copy and its check, the fixture writes, the spawn itself; that row is NOT_TESTED, while a
failure after the spawn, a window that never appears included, is the product's FAIL) says
`"finished":true`, and `mac-ledger record` refuses any other file, and
any file with a row stopped by the shared stop or never started, and any older schema (whose
drivers could mark such a run finished). A driver built before that rule wrote an error before
the spawn as an `execution` FAIL in a finished run; `record` refuses a row whose check opens with
one of its fixed texts (`ditto failed: …`, `ditto exceeded 120 seconds`, `Copied executable
SHA-256 changed`, `copied bundle manifest changed; refused before launch`). `mac-gui --batch <name>` writes the acceptance batch the
run is for into the file; `mac-ledger record` takes it from there. It records OS,
VM/override/permission/display facts, fixed config, executable SHA-256, a sorted
bundle-content manifest SHA-256 (including Info.plist; excluding xattrs), PID,
fixture hash, timestamped requests, individual injected events, observations,
checks and row verdicts. Every copy (`mac-gui`, `mac-logout`, `mac-resources`, each
`mac-latency` round) is checked before launch against the executable, bundle manifest and input
fingerprint the evidence records. Stderr is retained as
`<ID>-stderr.log`; F01 optionally writes `F01.ppm`. Use a new output directory per
run to avoid confusing old screenshots/logs with the current JSON. Any FAIL exits
1, and so does a run cut short; NOT_TESTED alone exits 0. A row aggregates FAIL first, then NOT_TESTED, then
PASS. The acceptance matrix and qualification ledgers are never updated.

| Row | External oracle | Limits |
| --- | --- | --- |
| W01 | `lsappinfo` UIElement + Dock AX item titles | Cmd+Tab pixels remain NOT_TESTED; row remains incomplete |
| W02 | Drag input; CG window bounds/layer/on-screen; persisted `window.dock_edge`; per edge, the strip rectangle (window ∩ screen) captured three ways after the window list shows nothing in front that meets the strip (the Dock's screen-sized overlay at the Dock level, whose only painted part is the Dock bar, is not counted): the on-screen composite must equal the window alone (at most 2% of the pixels more than 6 apart in a channel: nothing covers it) and differ from the scene below the window in at least half of its pixels (it changes the screen) | Main display only; 2 DIP ±0.75, top layer >24; colour tolerance 6 per channel; a covered strip is NOT_TESTED (the scene), a strip that changes nothing fails |
| W10 | Launched with the product's input-latency diagnostic; after focus and one typed `x` (the presenter must count it) and 1.5s past the autosave, snapshots 300ms apart until two are equal (at most 6; else NOT_TESTED); then the window's first text lines are captured alone about every 60ms for 3.6s and the snapshot after must show presented, deferred and failed unchanged; the alternating pixels must be the inverse of what they cover, with each half period in 300–900ms and at least four state changes | A steady or absent caret fails when the frames cover the watch; a non-inverse or misshapen alternation fails whatever the gaps; any other changing pixel, an interrupted capture, or two frames possibly over 150ms apart (one request to the next return) is NOT_TESTED. One background and one position are watched: a colour fixed to that background's inverse, or a caret drawn at another line, would not be told apart (the product draws it with `differenceBlendMode`, which is code, not this evidence); the run sets `STICKYMD_DIAGNOSTIC_INPUT_LATENCY`, which the default configuration does not |
| W03 | Finder (the PID verified in front when docking) stays frontmost and StickyMD never is, read with every window sample from just before the first move onto the strip through the hover completion; StickyMD in front fails, another app in front is NOT_TESTED. An early leave after about 35ms moves nothing; hover onset bracket and settled bounds | Any change of place before 90ms fails; onset bracket within 90–170ms; a gap over 60ms or boundary overlap is NOT_TESTED; an early-leave trial the sampling cannot resolve (a dwell of 100ms or more, or a gap over 60ms) is repeated, at most 3 trials, and motion in any trial fails (the focus check covers the last trial and the hover; StickyMD seen in front in a repeated trial still fails); the hover starts only after the window has rested on the strip for 100ms with no gap over 60ms in that run (else the rest is NOT_TESTED); completion PASS by earliest onset +140ms +70ms, FAIL only if still moving when requested after latest onset +140ms +70ms |
| W04 | Top-band point held 850ms from the move: the sample before the move and every sample after it on screen at the settled expanded bounds (±0.5pt), StickyMD never frontmost; collapse after leaving | A collapsed, partly retracted or hidden sample fails even if the window returns; not at the settled place just before the move is NOT_TESTED; a gap over 60ms or a cut watch is NOT_TESTED; leave onset (any change of place) within 490–570ms; same completion limits as W03; no Spaces/mixed-DPI evidence |
| W07 | AX hide, `open` copied bundle; same owned PID alive, visible window and AX frontmost PID | Status item awaited in the AX tree up to 5 s, wait recorded; menu effects polled up to 2000ms, elapsed time recorded; does not prove all launch-service/translocation paths |
| W08 | Exactly three AX menu items; show back at the same bounds and opacity, topmost layer/config, quit process and saved note | Status item awaited in the AX tree up to 5 s, wait recorded; menu effects polled up to 2000ms, elapsed time recorded; layer is a system fact, not a visual occlusion test |
| W09 | Toolbar numeric field at layout-derived DIP offsets; CG alpha 40/70/100 and config | Alpha tolerance ±0.015; no full composited-pixel comparison |
| W11 | Cmd+Q with a failing save: the process keeps running, the title shows the cancelled quit and the old bytes stay; after the save succeeds the title clears and Cmd+Q exits | Fault injected by making the note directory read-only |
| K02 | Real Cmd keys, quiet note bytes, `pbpaste`, persisted view/zoom | ABC/US assumption; not IME evidence; save timing is not a durability/power-loss test |
| E01 | AX native panel cancel/dismiss, folder/name/save; exact exported Markdown bytes | No managed-image export fixture in this batch |
| F01 | `font selection` stderr names PingFang SC and Times New Roman (plan 02 defaults); optional CGWindowListCreateImage screenshot | The log does not name the code face, so Menlo and per-glyph review are NOT_TESTED; row incomplete |
| I03 | A scratch document in a TextEdit instance of its own (`open -n`) first: `a` held (one key-down, 15 key-downs flagged as automatic repeats 80ms apart, focus rechecked before each, the key-up) must open the accent menu, seen while the key is down as a new window of TextEdit's own process, and a real `2` must then pick an accented letter; only then the same hold in StickyMD must show no new window of StickyMD's process while the key is down, and after a real `2` the note must have gained 15 or 16 `a` then `2` | The repeats are injected (USER 2026-11-19), so the repeat rate is the driver's and "repeats at the system's rate" is not shown; if the control opens no menu or picks no accent, StickyMD is not held and nothing is judged (NOT_TESTED); another window appearing is NOT_TESTED; only the control's own TextEdit instance is killed, without saving; never reused across batches |
| R03 | The app under test zipped, its archive and every extracted file marked with quarantine flags `00c3` (the user-approved bit preset, USER 2026-11-19), opened through `open` (LaunchServices); the one StickyMD process runs from `/AppTranslocation/` with a read-only nullfs mount of the copy; a fully shown window of the process (alpha ≥ 0.9, at least 200×150 pt) on screen at the modal-panel level (8) or above, and on its stderr a line starting with `当前目录不可写` that is, character for character, the portable bundle's whole sentence `当前目录不可写，请先用访达把 StickyMD.app 本身拖进“应用程序”或别的文件夹。` (other stderr lines may come before it), and `Read-only file system` (the generic `请将程序移动到有写权限的文件夹` fails; any other line after the prefix, such as the older `请先用访达把 StickyMD.app 移到别处`, a sentence that negates the advice, or the sentence with more after it, is NOT_TESTED; a modal window whose stderr has no line starting with the prefix fails, another prefix before it included; a unit test holds the sentence to the string literal in `apps/stickymd-mac/src/paths.rs`); the process is the one whose executable lies in this copy's translocation mount (any other StickyMD is left alone); after `open` reactivates the instance, and only if that PID still shows that window, Return is posted to that PID alone and the process ends within 5s (still running is NOT_TESTED: no receipt says which window took the key); runningboard's termination record for the PID is an exit with status 1 (an unreadable log is NOT_TESTED); the download directory lists the same top-level names before and after. Cleanup, on every path, ends only processes started from this copy or its translocated mount | Skips the system's first-open confirmation; Gatekeeper assessment is off in the test VM, so neither path exercises it. The prompt is shown before launch finishes and answers no AX request (macOS 27.2: `kAXErrorCannotComplete`), so its text is read from stderr (the product's `fatal_startup` writes the same message just before the alert), not from the window; the window's image is kept as `R03-prompt.ppm` but not inspected. No translocation, no modal window seen while the process runs, or a prompt that could not be answered is NOT_TESTED; never reused across batches |

K02 covers typing, Cmd+S/Z/Shift+Z/A/C/X/V, Cmd+arrows, find and replace,
Cmd+1/2/3 and Cmd+=/-/0. Cmd+S polls `note/note.md` directly until 550ms after the
last typed key-down (100ms before autosave's 650ms debounce). Only bytes observed
by that deadline pass; a missed deadline is NOT_TESTED, with key/command/read
timestamps, because a slow VM and a missing binding cannot be distinguished.
Other saved-text checks retain the 1500ms wait and 1000ms quiet-byte requirement. W05, W06's Space
switch, W15 and I01/I02 remain NOT_TESTED with explicit reasons; W12's real logout runs in `mac-logout`. These are also documented in the module
comment. No native GUI code is exercised by the unit tests.

**`mac-logout` (W12's real logout).** A logout ends the GUI session and every process
connected to the window server, so `stickymd-smoke mac-logout --app <StickyMD.app> --case
<text|dialog|fault> [--out <dir>] [--batch <name>]`, run over SSH in the test VM, never touches
CoreGraphics itself: a child (`--prepare`, internal) starts the copied product through
LaunchServices (`open -n`), prints its PID, focuses it, selects the note and types (and opens the
export dialog with Cmd+Shift+S and aims it at `<fixture>/export.md` with the destination read
back, or takes write permission from the note directory), prints when its last key into the
note was posted (no receipt says when it arrived), then exits. The logout sender (`osascript`,
`«event aevtrlgo»` to loginwindow; no consent prompt) is started before the child and waits up to
10 minutes for a trigger file, so once the coordinator has read the note only the event is left
to send; without the trigger it sends nothing, and every return path stops it. The coordinator
outlives the logout and judges `/dev/console` owned by root, the note's bytes and modification
time before and after, the aimed `export.md`, and the product's AppKit and runningboard lines in
`log show` (read from 5 s before the case started, up to 120 s) for its PID, in log order, from
the first quit event logged no earlier than the trigger:

| Case | Expected (plan 09 系统终止) | Precondition (else NOT_TESTED) |
| --- | --- | --- |
| text | Quit event, then `NSTerminateLater`, then `YES`, then termination `(0, 0, 0)`; the note is exactly the typed text, written no earlier than the quit event and no later than the `YES` | The note still held its starting bytes when the request was sent |
| dialog | `NSTerminateCancel` (only an open modal dialog makes the product cancel and quit itself), then `(0, 0, 0)`; the note is exactly both lines, the second written no earlier than the quit event; `export.md` absent (`NotFound`) | The note held only the first line when the request was sent |
| fault | `NSTerminateLater`, then `NO`, then termination `(2, 9, 9)` only (a default SIGTERM death, `(2, 15, 15)`, fails); the note keeps the first line's bytes and modification time | The first line was on disk when the request was sent |

The product writes a clean note at no quit, so a note written no earlier than the quit event
shows the text was still unsaved when the request arrived; an autosave that wins the race leaves
the case NOT_TESTED, never PASS. The modification time shows when the file was written, not that
its directory was synced before the answer. An unreadable note, destination or log is
NOT_TESTED; a seen wrong decision, answer or order fails even when a later fact is missing. A
termination record counts only when the product had ended before the driver's cleanup began
(else the exit may be the cleanup's own, NOT_TESTED).

The private copy must have the executable, bundle manifest and input fingerprint the record
names before the product starts; a copy that does not stops the case before its first record is
written. It writes `mac-gui.json` (schema 2) with the row `P16-W12-logout-<case>`, the boot session
(`kern.bootsessionuuid`), the coordinator, child and product PIDs and the last key's time, for
`mac-ledger record`. The record is written with `finished:false` before anything starts and turns
`finished:true` only after the case ran (the GUI part finished), every process of the fixture is
gone, the note directory is writable again and the fixture is removed. `--out` defaults to `dist/evidence/mac-logout/<case>-<unix seconds>` and must not hold a
`mac-gui.json` yet. Run one case per fresh boot and restart the VM afterwards (it stays at the
login window); the coordinator refuses to start without a GUI session or when a case already
claimed this boot session, and claims it exclusively just before the logout
(`/private/tmp/stickymd-mac-logout-<boot session UUID>`).

**VM first-run gaps:** AX status-item actions/save-panel identifiers and actual
CGEvent routing are unverified. Missing or ambiguous AX nodes produce a bounded
tree diagnostic rather than guessed clicks. Only AX AttributeUnsupported (-25205)
and NoValue (-25212) mean an optional attribute is absent. Other AX errors, wrong
types, or tree budget exhaustion fail the observation; a cancel check passes only
on a complete tree without the save panel. Invalid-element races currently FAIL
with the AX status rather than retrying or assuming dismissal. The local SDK marks the requested
`CGWindowListCreateImage` obsolete since macOS 15; in the macOS 27.2 VM it captured the W02 strips,
the W10 caret and the R03 prompt (runs p6–p8, 2026-11-19/20). Capture errors are recorded, and no replacement
capture framework is silently introduced. Pure tests and compilation are not
real GUI acceptance evidence.
