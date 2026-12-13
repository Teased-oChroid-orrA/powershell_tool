# CLAUDE.md

> TL;DR: Rust-first GS Engineering Toolbench (search + engineering solvers), `app-tui` is the sole GUI head. Fix-Everything Policy applies to every request.

Context for Claude Code (or any fresh agent) picking up this repository with
no memory of how it got here. Read this before making changes.

**Before modifying code in a subdirectory, read its `AGENTS.md` first** (see
Downlinks below). This file only covers what's true project-wide; every
crate's own contracts, pitfalls, and code map live in its own node.

## Fix-Everything Policy (overrides default scope control for this project)

For **every** user request, any genuine, verified bug, defect, or worthwhile
improvement discovered while working - related to the request or not - must
be **worked in the same session**, not merely documented for later. This
includes: bugs, same-root-cause instances elsewhere, stale or wrong docs,
dead/duplicate code, missing regression tests, and clear, low-risk
improvements (correctness, robustness, performance, clarity) that need no
product judgment.

This deliberately overrides the general "don't fix unrelated things,
document and move on" default (root `~/.claude/CLAUDE.md`'s
engineering-orchestrator routing still governs *how* - investigate, verify,
test - not *whether*). Motivating incident: the Windows Caps-Lock/Ctrl-key
`KeyCode::Char` case bug shipped in several places because an earlier fix
documented the remaining instances instead of fixing them.

Rules:
- Classify and verify each finding before fixing it; never mass-apply an
  unverified pattern-match. Same bug class elsewhere -> fix every confirmed
  instance in the same pass.
- Improvements must be real and evidenced (measured, reproduced, or clearly
  demonstrable), not speculative "would be nice" or taste-only rewrites.
- Add or extend a regression test for every fix where practical.
- Report everything fixed beyond the request, separately and briefly, in the
  final summary.
- Still bound by "Ask First"/"Never" below and each crate's `AGENTS.md`.
- Exception: if a finding is too large or risky for one session (needs a
  product decision, touches a frozen reference tier, needs Windows hardware,
  etc.), document it clearly (`AGENTS.md` Pitfalls or `docs/`) and say so
  explicitly - never silently fix a smaller version of it.

## What this project is

A native Windows desktop app that recursively searches a folder for keyword
filters across text, Office (`.docx`/`.pptx`/`.xlsx`), `.zip` (including
nested), `.rtf`, `.pdf`, and dozens of code/config/data formats, producing an
HTML report plus optional CSV/JSON export. It has grown into a multi-tool
"Toolbench" for GS Engineering: Search, Fastener Holes, Bushing Workbench,
Thread Workbench,
Pressure Vessel Analyzer, Preload Analysis, Lug Analysis, Taper Surface (points on a multi-tapering surface), an FEA Workbench
(define a 2D / extruded / imported-mesh problem, solve it on `fea-core`, contour
the result) and Material Lookup
(placeholders remain for Dupes/Rename/Logs). Search, Taper Surface, Bushing, Eccentric Bushing, Pressure Vessel, Preload Analysis, Lug Analysis and Material Lookup are HTML
windows, each a process of its own started from the dashboard tile (ADR-025, 027, 028, 031..035); the other workbenches open in the dashboard's
native window (ADR-024: parked tabs behind a nav strip; Shift-click or New window gives it a process of its own); Pressure Vessel, Preload, Lug and Material Lookup
have no terminal toolbox any more (removed 2026-11-03).

**Migration complete: PowerShell -> C#/WinUI -> Rust.** The PowerShell and
C#/WinUI tiers were removed from the tree (recoverable from git history;
`docs/` keeps the record). Rust is the only implementation.

**`app-tui/` (ratatui/crossterm) is the sole active GUI head.** The earlier
Rust heads `app/` (dioxus-native) and `app-egui/` (egui) were deleted on
purpose once `app-tui/` reached parity on what it implements. Accepted
losses: axial cross-section sketches / Pressure-Vessel derivation view (a
terminal cannot render them) and the PINN/AMR Stress Solver (its source is
the separate sibling repo `NeuralNetwork-Stress-Solver`; nothing here
consumes it). Reviving either needs a fresh port; nothing remains to
resurrect. Per-toolbox detail lives in `app-tui/AGENTS.md` and its child
nodes.

## Intent Layer

> TL;DR: Rust-first, GS Engineering "Toolbench" desktop app (search +
> engineering solvers), migrated from PowerShell/C# to Rust, with
> `app-tui` as the sole active GUI head. Find your area below and read its
> `AGENTS.md` **before modifying code there**.

## Downlinks

| Area | Location | Node | Status |
|------|----------|------|--------|
| Search/matching/extraction core | `search-core/` | `search-core/AGENTS.md` | Active. Zero GUI deps. |
| Fast re-search index engine | `native-search/` | `native-search/AGENTS.md` | Active. Tantivy-backed. |
| ratatui GUI head | `app-tui/` | `app-tui/AGENTS.md` + per-toolbox `app-tui/src/toolboxes/{search (terminal Search Files),fastener_hole,eccentric_bushing,fea_workbench}/AGENTS.md` (terminal toolboxes) and `{bushing,pressure_vessel,preload_analysis,lug_analysis,material_lookup}/AGENTS.md` (window models; windows under `app-tui/src/gpu_viewer/editor/`) | Active. Sole GUI head (terminal + native windows). |
| Bushing press-fit solver | `bushing-solver/` | `bushing-solver/AGENTS.md` | Active. Consumed by `app-tui`. |
| Fastened joint preload solver | `fastened-joint-solver/` | `fastened-joint-solver/AGENTS.md` | Active. Consumed by `app-tui` Preload Analysis. |
| Edge-distance cross-checks (stress superposition / FE / allowables) | `edge-check/` | `edge-check/AGENTS.md` | Active on `main` (the contact FE is merged). Consumed by `app-tui` Bushing `c`/`C`. |
| Pin-loaded lug contact FE | `lug-solver/` | `lug-solver/AGENTS.md` | Active. Consumed by `app-tui` Lug Analysis, which runs it on the general kernel (`FeaLug`) by default; the condensed solvers are the legacy comparison. Design/validation in `docs/lug-analysis.md`, `docs/fea-core.md` Phase 7. |
| General FEA kernel (2D/3D elements, sparse solve, loads, contact, plasticity, modal / buckling / transient, heat conduction, sensitivities, verified adaptive solve) | `fea-core/` | `fea-core/AGENTS.md` | Active; phases 0-11 done (`docs/fea-core.md`; decisions `docs/adr/ADR-012`, `ADR-013`). `lug-solver` runs the lug on it (`lug-solver/src/fea*.rs`) and `app-tui` Lug Analysis uses that as its main solver; `fea-problem` / the FEA Workbench define and solve general problems on it (including interference-fit bushings with contact); `edge-check`'s plane-stress FE and Preload's member-compliance check run on it (Preload can also solve with the FE member stiffness: `Member Stiffness: Finite Element`). |
| Problem definition over the kernel (sketch / extrusion / imported mesh, supports, loads, solve, results, raster; bolt-joint member compliance) | `fea-problem/` | `fea-problem/AGENTS.md` | Active. Consumed by the `app-tui` FEA Workbench and Preload Analysis. |
| Plate Edge workbench (pin near a free edge: allowables by failure mode, 2D and 3D FE bearing response, library or custom material and fastener, fit types, mesh convergence) | `app-tui/src/gpu_viewer/editor/plate_edge/` | `app-tui/src/gpu_viewer/editor/plate_edge/AGENTS.md` | Active. Window-only. Advisory; `edge-check/src/modes.rs` and `lug-solver/src/bracket.rs` do the work. Design/evidence: `docs/plate-edge-workbench.md`. |
| Thread Workbench (Unified tapped threads, helical-coil STI, Keenserts, axial strength and damage comparison) | `app-tui/src/gpu_viewer/editor/thread_workbench.rs`, `fastened-joint-solver/src/thread_capability.rs` | `app-tui/AGENTS.md`, `fastened-joint-solver/AGENTS.md` | Active. Native window. Method and limits: `docs/thread-workbench.md`. |
| Eccentric bushing spin capacity (offset bore: friction torque of the fit vs F e sin(angle); maximum offset / load; meshed elastic pin, direct spin simulation, round boss or edge-limited plate) | `eccentric-bushing/` | `eccentric-bushing/AGENTS.md` + `app-tui/src/toolboxes/eccentric_bushing/AGENTS.md` + `app-tui/src/eccentric_host/AGENTS.md` | Active. Plane contact FE on `fea-core`; the terminal toolbox uses a default Bushing case (no case picker there). The window is an HTML page, `app-tui/src/eccentric_host/` (ADR-031, `--gpu-eccentric-html`), over `EccentricSession`, which reads the Bushing case file. Plan/evidence: `docs/eccentric-bushing.md`, `docs/eccentric-workbench-redesign.md`. |
| B-rep solids (ADR-019, ADR-023): face-tagged surface mesh with BVH signed distance, tetrahedral volume meshing, native STEP import and modelling (OpenCascade was retired, ADR-023) | `solid-kernel/` | `solid-kernel/AGENTS.md` | Active. No CAD library is linked. Volume mesher: `fea-core/src/tetmesh.rs`. |
| Pressure vessel solver (Lame, failure margins, UG-27 heads, shell-to-head junction FE on `fea-core`, supported-tube line run) | `pressure-vessel-solver/` | `pressure-vessel-solver/AGENTS.md` | Active. Sibling pattern to `bushing-solver`; line run: `docs/pressure-vessel-line-run.md`; heads and junction: `docs/pressure-vessel-heads.md`. |
| HTML workbench kit (the one window, web view runtime choice, shared page files and self test under the Taper, Search, Bushing, Eccentric, Lug, Material Lookup, Preload and Pressure Vessel windows; checklist for a new HTML workbench) | `app-tui/src/html_kit/` | `app-tui/src/html_kit/AGENTS.md` | Active. ADR-030. Windows job path filters include it. |
| Search workbench window (HTML page over the one `SearchSession` backend; dashboard tile starts it as its own process) | `app-tui/src/search_host/` | `app-tui/src/search_host/AGENTS.md` + `app-tui/src/gpu_viewer/editor/search/AGENTS.md` (backend) | Active. WebView2 / WebKit (ADR-027, supersedes ADR-026); the native egui page was removed. Design: `docs/search-workbench-redesign.md`. |
| Material Lookup window (HTML page over `MaterialLookupState`; search, facets, table, compare, report) | `app-tui/src/materials_host/` | `app-tui/src/materials_host/AGENTS.md` | Active. ADR-032 (`--gpu-materials-html`); the native egui window was removed. Design: `docs/materials-workbench-redesign.md`. |
| Preload Analysis window (HTML page over `PreloadSession`) | `app-tui/src/preload_host/` | `app-tui/src/preload_host/AGENTS.md` + `app-tui/src/gpu_viewer/editor/preload/AGENTS.md` | Active. ADR-034; `--gpu-preload-html`. |
| Margin Summary window (every saved case run again with its own solver, one table worst first, report and CSV) | `app-tui/src/margins_host/` | `app-tui/src/margins_host/AGENTS.md` | Active. ADR-037 (`--gpu-margins-html`); per-workbench rules in `gpu_viewer/editor/*/rollup.rs`. |
| Pressure Vessel window (HTML page over `VesselSession`) | `app-tui/src/pressure_host/` | `app-tui/src/pressure_host/AGENTS.md` + `app-tui/src/gpu_viewer/editor/vessel/AGENTS.md` | Active. ADR-035; `--gpu-pressure-vessel-html`. |
| Taper Surface solver and HTML front end (points located by distance along a multi-tapering surface) | `taper-surface/` | `taper-surface/AGENTS.md` | Active. No GUI dependency; window host `app-tui/src/taper_host` on `html_kit` (WebView2 / WebKit, ADR-025, ADR-030). |
| Shared math (Lamé, materials) | `engineering-math/`, `mechanics-core/` | *(no node)* | No re-export shim; import directly. |
| Vendored OCR engine (`ocrs` 0.12.2 plus per-character confidence) | `third_party/ocrs/` | `third_party/ocrs/NOTICE.md` | Active. Excluded from the workspace (own `[workspace]`); `search-core` uses it as a path dependency. Keep the `rten =0.24.0` pin. Standalone tests: `cargo test --release --manifest-path third_party/ocrs/Cargo.toml` (delete the `target/` and `Cargo.lock` it creates). To update: re-vendor upstream, re-apply the `TextChar::confidence` change in `recognition.rs`, rerun `ocr_confidence_eval` (`docs/search-benchmarks.md`). |
| CLI | `cli/` | *(no node)* | Second `search-core` consumer. |
| Current native CAD/meshing statement of work | `docs/issue-46-resume.md` | Live pointer and Claude continuation workflow | Active epic #46; scoped milestones and broad exit gates remain distinct. |
| Design/history docs + ADRs | `docs/` | `docs/AGENTS.md` | Append-only record + index. |

## Why the migration happened

WinUI 3 cannot run, build, or be debugged off Windows, so every UI iteration
needed a tens-of-minutes CI round-trip. Rust closes that loop: build, run,
and debug on any platform. `app-tui/` (a terminal UI, no windowing system)
is the simplest way to satisfy that, which is why the two GUI-toolkit heads
were dropped.

## Removed tiers

The C#/WinUI app (`src/`), its test harness, the PowerShell tool and the
.NET solution files were deleted; their fixtures live on in
`search-core/test-data/` and `search-core/assets/`. **Never** reintroduce a
PowerShell or .NET dependency. Behavior can still be diffed against git
history if a discrepancy is ever suspected.

## Global Invariants

- **New engineering workbenches open in native windows from the dashboard.** Owner preference (2026-10-28): do not ship a new workbench as a dashboard tile that only opens a terminal toolbox. Hole Perpendicularity & Alignment (legacy internal ID: `bushing-stackup`) has no terminal view or terminal transfer route.

- **Target environment (do not relax without discussion)**: Windows 10
  1809+ / Windows 11, `win-x64`. No internet access, no admin rights, no
  pre-installed runtime of any kind required on the machine running the
  *built* app. Build-time internet access (crates.io/NuGet restore in CI) is
  fine — only the published, running application must be fully
  self-contained and offline-capable.
- **Live progress reporting is a hard requirement, not a nice-to-have**: this
  app exists partly because the original PowerShell tool's PDF processing
  would go silent for many seconds with no way to tell "still working" from
  "stuck." Any change to search/extraction internals must preserve per-file
  progress reporting, a background ticker during parallel runs, and per-file
  in-flight status — never collapse this into a simpler "start/done" event
  model. Full detail in `search-core/AGENTS.md`.
- **A PINN/AMR Stress-Solver tool no longer exists anywhere in this repo.**
  It was previously integrated into the now-deleted `app-egui/` GUI head,
  which consumed the actual solver as a path dependency on a separate
  sibling repository, `NeuralNetwork-Stress-Solver` — that sibling repo,
  and its PINN training/AMR/Kt-convergence internals, are untouched by
  `app-egui/`'s removal, but nothing in this repo consumes it anymore.

## Global Pitfalls

- **Shared Cargo target directories can exhaust disk space** — a real
  incident: `.shared-cargo-target` (24GB) + `powershell_tool/target` (13GB)
  together filled a disk. Watch usage on this workspace, especially before
  long training/build runs, and don't assume `cargo clean` is unnecessary
  just because a build "worked last time."
- **Every worktree carries its own 5-7 GB `target/`; delete it when the session ends.** 2026-11-21: nine
  worktrees held 24 GB beside a 43 GB `target/` and the disk stood at 90 %. When a session's branch is merged or
  abandoned, `git worktree remove --force <path>` (copy any untracked work out first); for one still in use,
  `rm -rf <worktree>/target` is safe, the next build recreates it. Check with `git worktree list` and
  `du -sh .claude/worktrees/*/target`.
- **Do not share one Cargo target between worktrees with divergent source.**
  A 2026-10-20 test of an uncommitted `fea-core` change resolved the library
  artifact from another worktree and reported missing symbols that were present
  in the source. Use each worktree's own target for qualification; a focused
  pass from a shared target is not evidence for the intended checkout.

- **Hosted Windows CI is the only Windows evidence.** The old test workflows (`ci.yml`, `windows-tests.yml`, `solid-kernel-occt.yml`)
  were removed. `qualification.yml` runs `scripts/qualify.py` (workspace tests) on macOS and
  Windows for code PRs (no Linux CI: owner dropped Linux support, 2026-12-07); `windows-step-runtime.yml` runs the native STEP import/mesh/solve tests and native benchmark rows on
  Windows for PRs touching those crates (`docs/issue-46-phase-167.md`). Rerun the Windows `app-tui` exe build (`app-tui-build.yml`) by hand. The separate `search-cli` Windows workflow was disabled and removed by owner request;
  the CLI source remains. A test workflow can be restored from git history. Hosted runners are not one machine: a numerical failure that appears only on some runs is first a
  hardware question (`Win32_Processor` name; `private-gemm-x86` 0.1.20 returned wrong products on AMD EPYC 7763 hosts, fixed by
  the 0.1.22 pin in `Cargo.lock`). New workflow files cannot be dispatched until they are on the default branch: give them a
  `pull_request` trigger. Every push cancels the in-flight run of the same workflow (batch pushes).
- **OpenCASCADE was retired (ADR-023, 2026-11-19).** No CAD library is linked and no LGPL notice is needed; `git log` before that date holds the `occt` / `occt-source` features and `cadrum` if one is ever needed again.

## Token-Efficient Tooling: CodeGraph, Graphify & RTK

This repository uses **CodeGraph**, **Graphify**, and **RTK** together on every session to minimize token usage and round-trips. Full CodeGraph engineering runbook: `docs/codegraph-workflow.md`.

### Verified tool split (always use the right tool first)

| Need | Primary tool | Why / limits (verified locally) |
|------|--------------|----------------------------------|
| Read & edit code, trace call flows, check pre-/post-edit blast radius | **CodeGraph** (`codegraph_explore` MCP / `codegraph` CLI; `.codegraph/`, live ~1 s watcher) | Code-only SQLite AST graph (Rust/Python/JS/YAML/XML). Returns **verbatim, line-numbered on-disk source** (Read-equivalent; do not re-`read_file` what it showed) plus call paths and callers/tests in one capped call. Blind to docs/PDFs/images; skips oversized files (`mechanics-core/src/handbook.rs`); warns on unindexed worktrees (fall back to source there). |
| Docs, ADRs, papers, design rationale, cross-subsystem architecture, doc↔code links | **Graphify** (`graphify` CLI; `graphify-out/graph.json`) | Multi-modal corpus graph (code + Markdown docs/ADRs + PDFs + images + Leiden communities). Use `graphify section "<heading>"` instead of opening whole `.md` files; use `graphify query`, `graphify path`, `graphify explain`, `graphify affected`, `graphify god-nodes` for architecture and cross-boundary links. |
| Ultra-terse `file:line` lookups without pulling full source bodies | **Graphify** (`graphify def`, `outline`, `importers`, `tests`, `callers --depth N`, `callees`, `chain`) | Tens of tokens per lookup; `callers` includes an `rg` cross-check so do not re-grep to confirm. |
| Shell / CLI command output (`cargo`, `git`, `ls`, tests) | **RTK** (`rtk`, active automatically via hook) | Condenses noisy command output while keeping errors/signals. Batch related commands into one call; use `rtk recall` / `rtk bypass` only if output is unusable or garbled. |
| Literal strings, config/comments, oversized/unindexed files, branch-only worktree diffs | Raw `read_file` / `rg` (last resort) | Only after the tools above cannot answer, or to read exact lines `graphify` pointed to. |

### Binding workflow rules

- **Use CodeGraph + Graphify before deciding**, not just when connected: query callers, callees, types, dependents, and relevant ADRs/sections before architecture, API, refactor, removal, or shared-crate changes (`engineering-math`, `mechanics-core`, solver crates, `search-core`). Always trust verified source over graph summaries; neither graph replaces compiler/test checks.
- **Check freshness.** Respect CodeGraph staleness/worktree banners (sync/reindex or read changed files directly). After modifying code files, run `graphify update .` (AST-only, free) so `graphify-out/` stays current. Never present stale graph output as current, and never claim to have consulted a tool that was unavailable.
- **No duplicate reads or greps.** Treat source returned by `codegraph_explore` as already Read; do not re-open those files or re-grep callers already checked by `codegraph_explore` or `graphify callers`.
- **Local repo is the source of truth** over GitHub; never discard local work to sync.
- **Reuse before writing.** Look for existing implementations (materials, Lamé/press-fit/pressure-vessel math, precision/display, unit conversion, solvers, search/extraction in `search-core`) and keep one authoritative path. Re-check afterward for duplicates and bypassed shared modules.
- **Debug by tracing the real path** (GUI input -> solver -> validation -> stress/failure -> formatting -> export; or request -> orchestrator -> extraction -> matching -> progress -> report). Never "fix" a numerical or search discrepancy by loosening tolerances, raising iteration limits, or masking failures; find the cause first.
- **Numerical changes need numerical proof**: analytical/limiting cases, dimensional checks, differential tests (bushing-solver's discipline), and a measurement if the goal is speed or convergence. Keep full precision in calculations; round only at the display boundary; one precision policy.
- **Verify after**: re-check callers/dependents, update Graphify (`graphify update .`), then run tests. Neither replaces the other.

## Branching

Work happens on `main`. Use a short-lived sub-branch only for genuinely risky or long-running work, and delete it once merged. Do not leave stale branches on the remote.

**Automated-agent safety boundaries (owner decision, 2026-10-17).** These apply to all automated agent workflows in this repository:
- **No history rewrites.** The agent never performs interactive rebases, commit amendments, or other history alterations on public or shared branches.
- **No force pushing.** Standard `git push` is permitted. Any destructive update (`git push --force`, `git push --force-with-lease`) is forbidden.
- **Additive, linear, forward-only changes.** All automated integrations add commits on top of existing history.

**Pull requests, merges and branch cleanup.** The repository owner has approved the agent doing the following for work on any current or future issue or epic in this repository (#46, #12, and later ones), without asking per action: create short-lived feature branches; commit to them; push them with a plain `git push` (never `--force` or `--force-with-lease`); open pull requests; merge them into `main` with `gh pr merge --squash`; and delete the branches no longer needed, locally and on the remote, once merged. Conditions: the increment's own tests pass locally (`cargo test` for the touched crates), its phase or issue doc records evidence and limits, and the owner has not said otherwise in the current session. This does not cover other repositories, branches the agent did not create, or any history rewrite, unless the owner requests it. If the permission system blocks a step, stop and report the exact denial; do not work around it.

## Diagnosing Windows-only failures

The app writes `toolbench-debug.log` into the folder it was launched from (`app-tui/src/debug_log.rs`). Ask for it first for any index/search report that does not reproduce on macOS.

## Boundaries

### Always
- Run `cargo test -p search-core` before considering any `search-core`
  change done (zero GUI dependency, runs anywhere).
- Actually run/screenshot `app-tui` before claiming a layout or rendering
  fix works — `cargo check`/`cargo test` alone cannot verify a rendered
  TUI, and a `TestBackend` unit test can miss real-terminal-only failure
  zones (see `app-tui/AGENTS.md`'s Pitfalls for a confirmed example). A
  real `tmux` session has been used for this before; don't assume
  `TestBackend` coverage alone proves a rendering fix without checking.

- Measure any search-retrieval or ranking change (embeddings, keyword scoring, fusion, chunking, query expansion) with
  `search-core/examples/retrieval_eval.rs` on BEIR, MS MARCO, Cranfield and TREC data before adopting it (owner rule,
  2026-11-08; datasets, commands and results in `docs/search-benchmarks.md`). The small hand corpus cannot show a
  benefit.

### Ask First
- Deleting anything under `docs/` — it's an append-only historical record
  (see `docs/AGENTS.md`).

### Never
- Add a PowerShell or C#/.NET dependency or shell-out.
- Re-derive or duplicate the PINN/AMR narrative (now entirely in the
  separate `NeuralNetwork-Stress-Solver` sibling repo, with no consumer left
  in this one — see "What this project is" above) into this repo's docs.
  (This root file itself used to violate this rule — over 1400 lines of
  PINN/AMR epic history accumulated here before an earlier restructuring.
  Don't let it happen again: durable per-crate facts go in that crate's
  `AGENTS.md`; one-off epic narratives go in `docs/issue-N-*.md`, never
  here.)

## Architecture Decisions

<<<<<<< HEAD
Formal ADRs live in `docs/adr/` (ADR-001 through ADR-033, plus ADR-034, ADR-036 and ADR-037: ADR-001..011
=======
Formal ADRs live in `docs/adr/` (ADR-001 through ADR-036: ADR-001..011
>>>>>>> origin/main
cover the Rust/native-search boundary, Tantivy, extraction and index
location; ADR-012..024 cover the FEA kernel, eigen/transient methods,
native CAD, sketch history, mesh lifecycle, front end/layout, the
OpenCascade solid kernel, failure guidance, thermal studies and hybrid
meshing, OpenCascade retirement, in-window workbenches, the HTML workbench windows). See `docs/AGENTS.md` for the
full index mapping decision topics to ADR numbers.

## Entry Points

| Task | Start Here |
|------|------------|
| Change search/matching/extraction logic | `search-core/AGENTS.md` |
| Change the Search window (page, popovers, run capsule, selftest) | `app-tui/src/search_host/AGENTS.md`, `app-tui/src/gpu_viewer/editor/search/AGENTS.md` |
| Change the fast re-search index | `native-search/AGENTS.md` |
| Change the terminal (app-tui) GUI | `app-tui/AGENTS.md` |
| Change bushing/pressure-vessel solvers | `bushing-solver/AGENTS.md` |
| Change the edge-distance cross-checks | `edge-check/AGENTS.md` |
| Change the lug FE (mesh, contact, solve) | `lug-solver/AGENTS.md` |
| Change the Lug Analysis window (page, host, session cards) | `app-tui/src/lug_host/AGENTS.md`, `app-tui/src/gpu_viewer/editor/lug/AGENTS.md` |
| Change the Bushing or Eccentric Bushing window (inputs, checks, housing/bushing FE view) or the dashboard | `app-tui/src/gpu_viewer/editor/{bushing,eccentric}/AGENTS.md`, `app-tui/AGENTS.md` (Native window) |
| Change the Plate Edge workbench (allowables by failure mode, 2D/3D FE) | `app-tui/src/gpu_viewer/editor/plate_edge/AGENTS.md`, `edge-check/AGENTS.md`, `lug-solver/AGENTS.md` |
| Change the Taper Surface workbench | `taper-surface/AGENTS.md` |
| Change the Thread Workbench (Unified threads and inserts) | `app-tui/AGENTS.md`, `fastened-joint-solver/AGENTS.md`, `docs/thread-workbench.md` |
| Change the eccentric bushing spin check / maximum offset | `eccentric-bushing/AGENTS.md`, `app-tui/src/toolboxes/eccentric_bushing/AGENTS.md` |
| Change the FEA Workbench or the problem schema | `app-tui/src/toolboxes/fea_workbench/AGENTS.md`, `fea-problem/AGENTS.md` |
| Understand why an architecture decision was made | `docs/AGENTS.md` -> `docs/adr/` |
| Understand a past epic's implementation history | `docs/AGENTS.md` -> `docs/issue-N-*.md` |
| Continue issue #12 FEA roadmap / direct-wgpu work | `docs/issue-12-claude-handoff.md` -> `docs/issue-12-phase-12.md` .. `phase-18.md`; draft PR #13 |
