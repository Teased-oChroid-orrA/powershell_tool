# docs/

## Purpose
Owns: navigation index into this repo's design/history documentation - ADRs,
per-issue phase-by-phase implementation logs, epic status reports, and
standalone topic docs (architecture, deployment, FFI, benchmarking, etc.).

**This is a navigation index, not a content digest.** `docs/` is ~132k tokens
of Markdown. Do not read it all; use the tables below to jump to the one file
that has the answer.

Does not own: the narrative content itself - don't duplicate phase-doc or ADR
prose into this file or into root `CLAUDE.md`. Link to the source file.

## Code Map

### Find It Fast — by architecture decision
| Looking for the decision behind... | Go to |
|---|---|
| Where Rust-native search sits vs. the C#/.NET app | `docs/adr/ADR-001-rust-native-search-boundary.md` |
| Why Tantivy over alternatives | `docs/adr/ADR-002-tantivy-primary-search-engine.md` |
| Unified extraction architecture | `docs/adr/ADR-003-unified-extraction-architecture.md` |
| FM-Index / suffix array / bioinformatics-library rejections | `docs/adr/ADR-004`, `-005`, `-006` (all Rejected: no incremental update) |
| Where the index is persisted | `docs/adr/ADR-007-index-persistence-location.md` (**superseded by ADR-011**) |
| Incremental indexing strategy | `docs/adr/ADR-008-incremental-indexing-strategy.md` |
| FFI serialization format (JSON) | `docs/adr/ADR-009-ffi-serialization-strategy.md` |
| Multi-index vs. Tantivy-only | `docs/adr/ADR-010-multi-index-vs-tantivy-only-architecture.md` |
| Final in-folder index location (current answer) | `docs/adr/ADR-011-in-folder-index-location.md` |
| Full ADR index + status column | `docs/adr/README.md` |

### Find It Fast — by epic/issue implementation history
| Looking for how epic/issue N was implemented | Go to |
|---|---|
| #2 — Native Offline Search Engine (Tantivy) foundation | `docs/native-search-assessment.md` (Phase 1 recon) → `docs/adr/*` → `docs/issue-2-status.md` (DoD checklist; **closed**) |
| #6 — index-first/incremental search engine (80-section epic) | `docs/issue-6-status.md` (gap analysis) → `docs/issue-6-phase-1.md` .. `phase-16.md` → `docs/issue-6-validation-report.md` (**closed**, all 16 phases + final validation) |
| Edge-distance cross-check (stress superposition / FE / allowables vs the legacy `Fbru + 0.8 p` check; merged to main, including the contact FE) | `docs/edge-distance-crosscheck.md` |
| Pressure line run (supported tube: beam / thermal / pressure / thrust load state, failure criterion by material class, sources and limits) | `docs/pressure-vessel-line-run.md` |
| Per-criterion minimum wall thickness (yield / von Mises / Tresca / ultimate / buckling, user factors and margins; cylinder and line run) | `docs/pressure-vessel-thickness.md` |
| Lug Analysis: rigid-pin contact FE (options considered, method, validation numbers, performance, what is not done) | `docs/lug-analysis.md` |
| Lug Analysis as an HTML window over `page_host` (inventory LU-01..56, reachability, open items) | `docs/lug-workbench-redesign.md`; `docs/adr/ADR-033-lug-html-window.md`; `app-tui/src/lug_host/AGENTS.md` |
| Lug solver upgrade pass (15 accuracy/robustness items, status and measured outcome of each) | `docs/lug-solver-upgrade-plan.md` |
| General FEA kernel `fea-core` (2D/3D elements, assembly, faer solver, validation, measured speed, phase plan; Phase 8: FEA Workbench, toolboxes on the kernel, point location, rigid-body check) | `docs/fea-core.md`; decisions `docs/adr/ADR-012-general-fea-kernel.md`, `docs/adr/ADR-013-eigen-and-transient-methods.md` (eigen / transient / adaptive strategy) |
| Parametric sketch, feature history, constraint / boundary recommendations (issue 12 phase 24) | `docs/issue-12-phase-24.md`; `docs/adr/ADR-015-parametric-sketch-history.md` |
| Manual meshing, New/Open/Clear model, AMR default, refinement zones + hints, simulated training corpus and continual learning (issue 12 phase 25) | `docs/issue-12-phase-25.md`; `docs/adr/ADR-016-manual-mesh-model-lifecycle-and-learning-prior.md` |
| egui front end, ZZ-driven refinement zones, real 3D (issue 12 phase 26) | `docs/issue-12-phase-26.md`; `docs/adr/ADR-017-egui-wgpu-front-end-and-real-3d-modelling.md`; `docs/adr/ADR-018-contextual-inspector-and-adaptive-layout.md`; `docs/adr/ADR-019-solid-kernel-opencascade.md` (addendum: `cadrum` binding); `docs/adr/ADR-020-failure-guidance-diagnosis-remedies-questions.md`; `docs/adr/ADR-021-thermal-studies.md` |
| Hybrid meshing + goal-oriented AMR (epic #25) | `docs/epic-hybrid-meshing-goal-amr.md`, `docs/hybrid-meshing-amr-audit.md`, `docs/hybrid-meshing-amr-evidence.md`, `docs/hybrid-meshing-amr-readiness.md`, `docs/adr/ADR-022-hybrid-meshing-and-goal-oriented-adaptivity.md` |
| OpenCascade retirement: native import 32 of 33 NIST files, capability losses, removed features and CI (epic #46) | `docs/issue-46-phase-182.md`, `docs/issue-46-phase-183.md`, `docs/issue-46-phase-184.md`, `docs/issue-46-phase-185.md`, `docs/issue-46-phase-186.md`, `docs/issue-46-phase-187.md`, `docs/issue-46-phase-188.md`; `docs/adr/ADR-023-retire-opencascade.md` |
| Native CAD window: benches, process model, studies in the solid editor (issue 12 phase 23) | `docs/issue-12-phase-23.md`; `docs/adr/ADR-014-native-cad-process-model.md` (decision 1 amended by `ADR-024-in-window-workbenches.md`: the dashboard window holds workbenches in-process) |
| Eccentric bushing toolbox (spin capacity, maximum offset; realistic meshed pin, direct spin simulation, edge-limited housing) + the FEA core upgrades it drove (follower loads, arc-length contact, anisotropy, rotation, consistent friction tangent) and every improvement-list item's outcome | `docs/eccentric-bushing.md` (sections 8-9), `docs/fea-core.md` Phase 9 |
| Hole Perpendicularity & Alignment line-reaming geometry (two full-stack axes, per-member required hole diameters, Bushing Workbench handoff) | `docs/bushing-stackup.md` |
| MIL-HDBK-5J material library (1,375 conditions in the Bushing / Pressure Vessel pickers; provenance, conversion rules, what is estimated) | `docs/material-handbook.md` |
| Index audit 2026-10 — freshness precision, scheduling, version stamp, measured rejections | `docs/index-audit-2026-10.md` |
| Performance profile 2026-11 — sampled hotspots of search extraction/index build, tet mesher, sparse solves, egui frame cost; the `line_quality` allocation fix | `docs/performance-profile-2026-11.md` |
| #8 — perf/indexing/scalability evidence report | `docs/issue-8-status.md` (single-file report against #6's shipped state) |
| #9 — general-purpose indexed query engine (regex-aware exec) | `docs/issue-9-status.md` (single-file; initial investigation/first pass, no phase docs follow) |
| #10 — 14-toolbox "Engineering Toolbox Platform" | `docs/issue-10-status.md` (explicitly scoped to Phase 1 only) → `docs/issue-10-phase-1.md`. **Remaining 13 toolboxes are on hold, not started** — don't assume this epic is done because a `-status.md` exists |
| #11 — Pressure Vessel Stress/Failure-Mode/Min-Thickness Analyzer | `docs/issue-11-status.md` → `docs/issue-11-phase-1.md` .. `phase-15.md` (no phase-8; folded elsewhere) (**closed**, 15 phases shipped). Also summarized in root `CLAUDE.md` — that summary is being trimmed to point here instead of duplicating it |
| #12 — FEA Audit 2.0 and core roadmap | `docs/issue-12-claude-handoff.md` (current verification/limitations/next steps) → `docs/issue-12-phase-12.md` .. `phase-19.md` (audit/core roadmap, direct-wgpu playback and interactive native workbench extension; draft PR #13) |
| #234 — Bushing edge-check uncertainty controls | `docs/issue-234-uncertainty-controls.md` (editable CVs, stale-run behavior, verification) |
| #44 / #234 — Multi-case analysis: all cases, combinations, envelopes, probe, section cut | `docs/issue-44-multi-case.md` |
| #234 — Bushings / pin loads on holes of every sketch region | `docs/issue-234-multi-region-bushings.md` (global hole numbering, scope, evidence) |
| #234 — Plasticity with bushings | `docs/issue-234-bushing-plasticity.md` (what the lift needed, Lame / Hill / fully plastic evidence, cost) |
| #383 — Tapped-hole pull-out qualification | `docs/issue-383-phase-1.md` (admission gate and initial screen) → `docs/issue-383-phase-2.md` (public data and companion-source screen) → `docs/issue-383-phase-3.md` (bounded group-level comparison) → `docs/issue-383-phase-4.md` (Figure 5(a) digitization and Item 1 no-public-match disposition) → `docs/issue-383-phase-5.md` (Kraus blind-hole benchmark and output tiers) → `docs/issue-383-phase-6.md` (dimensionless gate and yielding diagnosis) → `docs/issue-383-phase-7.md` (bounded initial yielding) → `docs/issue-383-phase-8.md` (adaptive plastic mesh check) → `docs/issue-383-phase-9.md` (stagnant multiplier passes) → `docs/issue-383-phase-10.md` (factorisation, travel limit, data request) → `docs/issue-383-phase-11.md` (support-plane defect, collapse bracket, Wu thin-sheet data) → `docs/issue-383-phase-12.md` (short-engagement caution, load-step finding, labelled guidelines, Wu M8 bracket) → `docs/issue-383-phase-13.md` (pilot runtime: `ep_step` and penalty, factorisations halved; peak Richardson check negative) → `docs/issue-383-phase-14.md` (initial-overlap diagnostic in the contact solver) → `docs/issue-383-phase-15.md` (finite-strain J2 update cost: 1.8x per call, element assembly -31 %; pilot step control is branch-sensitive to 1e-15 noise)) → `docs/issue-383-phase-16.md` (Wu 2021 Figure 8 load-deflection curves digitized into the offline Evidence tables, peak cross-check against Table 3, 64 KB request limit) |

### Find It Fast — by current/live status
| Looking for current status of... | Go to |
|---|---|
| app-egui feature parity vs. `app/` and the approved mockup | `docs/app-egui-parity-checklist.md` — **CLOSED/OBSOLETE**, `app/`+`app-egui/` both deleted (see root `CLAUDE.md`) |
| Rust/Dioxus rewrite, overall (`app/`-specific) | `docs/rust-rewrite-status.md` — **CLOSED/OBSOLETE**, `app/` deleted |
| Toolbench (multi-tool dashboard shell, `app/`-specific) | `docs/toolbench-status.md` — **CLOSED/OBSOLETE**, `app/` deleted; current dashboard shell is `app-tui/src/widgets/` |
| Bushing Workbench tool (`app/`-specific) | `docs/bushing-workbench-status.md` — **CLOSED/OBSOLETE**, `app/` deleted; current implementation is `app-tui/src/toolboxes/bushing/` |
| UI performance / visual-polish rework | `docs/epic-ui-performance-and-design.md` — epic doc that fed the issue-11 phase 10-15 UI rework and supersedes rust-rewrite-status's old polish TODOs |
| Hybrid meshing + goal-oriented AMR epic | `docs/epic-hybrid-meshing-goal-amr.md` — source epic text (phases 0-10); tracked in a GitHub epic issue, branch `feature/hybrid-meshing-goal-oriented-amr` |
| Assembly feature recognition + joint advice (coaxial holes, contact faces, fastener/constraint recommendations) | `docs/epic-assembly-feature-advice.md` - planned 2026-11-19; Phase A (detection in `solid-kernel/src/features.rs`) built and tested 2026-11-19, Phases B-D not started |

### Find It Fast — standalone topic docs
| Looking for... | Go to |
|---|---|
| Overall project structure / what goes where | `docs/architecture.md` |
| Native Bushing Workbench redesign, validation, and known limits | `docs/bushing-workbench-redesign.md` |
| Plate Edge workbench: pin near a free edge, allowables by failure mode, 2D and 3D FE, mesh convergence | `docs/plate-edge-workbench.md` |
| Thread Workbench: Unified axial strength, helical-coil STI and Keensert evidence gates, damage comparison | `docs/thread-workbench.md` |
| Taper Surface workbench: points on a multi-tapering surface, distance along the surface, HTML front end in a web view | `docs/taper-surface-workbench.md`; `docs/adr/ADR-025-html-workbench-window.md` |
| The WebView2 Fixed Version runtime in the Windows release: pin, size, update steps, licence duties, Windows 10 access | `docs/webview2-runtime.md`; `docs/adr/ADR-025-html-workbench-window.md` (amendment) |
| Search workbench redesign (mockup B: spotlight start page, result feed, run capsule), native-vs-HTML decision | `docs/search-workbench-redesign.md`; `docs/adr/ADR-026-search-stays-native.md` (superseded), `docs/adr/ADR-027-search-html-window.md` |
| Bushing workbench as an HTML window (host, bridge, page; inventory and mockup C) | `docs/bushing-workbench-redesign.md`; `docs/adr/ADR-028-bushing-html-window.md` |
| Shared HTML workbench kit (window, runtime choice, page files, self test; checklist for a new workbench) | `app-tui/src/html_kit/AGENTS.md`; `docs/adr/ADR-030-html-workbench-kit.md` |
| Shared US/SI toggle, A/B compare, and sensitivity chart across HTML workbenches | `docs/adr/ADR-038-shared-workbench-units-compare-sensitivity.md`; `app-tui/src/html_kit/AGENTS.md` |
| Graphite Amber design system (`theme.rs`, `html_kit`, all 9 HTML workbenches, Warm Heritage option) | `docs/adr/ADR-039-graphite-amber-design-system.md`; `app-tui/src/html_kit/AGENTS.md` |
| Eccentric Bushing workbench as an HTML window over `page_host` (host, shared panes kit, inventory EC-01..47) | `docs/eccentric-workbench-redesign.md`; `docs/adr/ADR-031-eccentric-html-window.md`; `app-tui/src/eccentric_host/AGENTS.md` |
| Material Lookup as an HTML window (inventory ML-01..15, host, page) | `docs/materials-workbench-redesign.md`; `docs/adr/ADR-032-materials-html-window.md`; `app-tui/src/materials_host/AGENTS.md` |
| Preload Analysis workbench as an HTML window (inventory PR-01..56, section view, joint curves) | `docs/preload-workbench-redesign.md`; `docs/adr/ADR-034-preload-html-window.md`; `app-tui/src/preload_host/AGENTS.md` |
| Margin Summary: every saved case run again, worst first | `docs/adr/ADR-037-margin-summary-window.md`; `app-tui/src/margins_host/AGENTS.md` |
| Pressure Vessel workbench as an HTML window (inventory VE-01..49, line run view) | `docs/pressure-vessel-workbench-redesign.md`; `docs/adr/ADR-035-pressure-vessel-html-window.md`; `app-tui/src/pressure_host/AGENTS.md` |
| HTML FEA Workbench, Assembly Joints and dashboard: design, feature inventory, phase plan, 3D measurements (not yet built) | `docs/html-fea-assembly-dashboard-design.md`; `docs/adr/ADR-036-html-3d-viewport.md`; prototype `.audit/html-3d-prototype/` |
| Linux port of the HTML workbench windows (spec only, deferred: WebKitGTK window or loopback server; work breakdown) | `docs/adr/ADR-029-linux-html-workbench-windows.md` |
| Dimensionless-solve audit: per crate, where units enter, absolute floors, scaling probes, conversion plan | `docs/dimensionless-audit.md` |
| FFI contract (native-search ⟷ app) | `docs/ffi.md` |
| Benchmarking methodology/results | `docs/benchmarking.md` |
| Search matching semantics (Unicode, literal/regex) | `docs/search-semantics.md` |
| PDF/OCR line quality: junk-line filter, `TJ` joining, MiniLM/LLM verdict | `docs/search-ocr-line-quality.md` |
| Search retrieval benchmarks: BEIR, TREC-COVID, MS MARCO, Cranfield; harness, data, variant results (fusion, stemming) | `docs/search-benchmarks.md` |
| Engineering retrieval baseline: AeroEngQA and ViDoRe aircraft manuals, conversion, scores and limits | `docs/search-engineering-evaluation.md` |
| Local knowledge intelligence engine: audit, privacy evidence, gap analysis, roadmap (issue #240; source directive beside it) | `docs/knowledge-engine-audit.md` |
| Natural-language Find: parsing, judging, evidence, corpus rounds | `docs/search-natural-language-find.md` |
| .NET/WinUI (`src/`) deployment | `docs/deployment.md` |
| Historical Rust (`app/`/`cli/`) deployment | `docs/deployment-rust.md` (obsolete `app/` head and separate CLI workflow) |
| Offline build (`native-search/` crate) | `docs/offline-build.md` |
| Pre-Rust native-search architecture recon | `docs/native-search-assessment.md` |

## Entry Points
| Task | Start Here |
|------|------------|
| Onboarding to this repo's history/architecture | `docs/architecture.md`, then `docs/adr/README.md` |
| Full CodeGraph-first engineering runbook (summarized in root `CLAUDE.md`) | `docs/codegraph-workflow.md` |
| Checking if a proposed change conflicts with a past decision | `docs/adr/README.md` (status column) before writing code |
| Finding what's still outstanding on app-egui | `docs/app-egui-parity-checklist.md` (not the issue-11 phase docs) |
| Understanding why root `CLAUDE.md`'s epic-#11 section is short | This file's Contracts section, then `docs/issue-11-status.md` |
| Writing up a new epic/issue's status doc | Follow the shape of `docs/issue-11-status.md` (status) + `issue-11-phase-N.md` (per-phase log) |

## Contracts
- **Phase docs and status docs are an append-only historical record.** Never
  delete or rewrite one when the work it describes is superseded — add a new
  phase/status file, or a note at the top of the old one, instead. Precedent:
  ADR-007 was superseded by ADR-011 by adding ADR-011 and marking 007
  "Superseded", not by deleting or editing 007's content.
- **Don't duplicate phase-doc/epic narrative into `CLAUDE.md` or any
  `AGENTS.md` node.** Root `CLAUDE.md` ballooned to 2273 lines by inlining
  issue #11's narrative in full; it's being slimmed to link here instead.
  This file must stay an index, not a digest, or it repeats that mistake.
- `issue-N-status.md` naming usually (not always) means a closed, point-in-
  time epic summary. `docs/issue-10-status.md` is the exception — it's a
  status doc for a *partially executed, on-hold* epic (Phase 1 shipped, rest
  explicitly not started). Verify with the file's own opening lines before
  treating any `-status.md` as "done".
- Standalone `*-status.md` / checklist files without an issue number
  (`toolbench-status.md`, `rust-rewrite-status.md`,
  `bushing-workbench-status.md`, `app-egui-parity-checklist.md`) are living
  documents, updated in place as that area evolves — not historical record.

## Boundaries

### Always
- Add new phase/status content as a new file (`issue-N-phase-M.md`) or a
  dated addendum inside a live status doc; keep prior phases intact.
- Link to the specific ADR/phase/status file rather than re-explaining its
  contents elsewhere in the repo.

### Never
- Delete or overwrite a completed `issue-N-phase-*.md` or a closed
  `issue-N-status.md` when the work it describes is superseded.
- Copy phase-doc or ADR narrative into `CLAUDE.md`, this file, or any other
  `AGENTS.md` node — link instead.

### Verify First
- Before treating any `*-status.md` as closed/superseded, check its own
  opening lines and `git log -1 --format=%ai -- <file>` — the filename
  pattern alone is not reliable (see `issue-10-status.md`).

## Pitfalls
- `docs/issue-11-phase-*.md` numbering skips phase 8 (jumps 7 → 9) — that's
  not a missing file; phase 8's work was folded into another phase.
- `docs/issue-10-status.md` looks like a closed epic summary (same filename
  pattern as #2/#6/#8/#11) but explicitly scopes itself to "Phase 1 only",
  with the rest of the 14-toolbox platform "on hold (not started, not
  planned further here)" per its own text.
- ADR-007 (index-persistence-location) reads as a normal Accepted decision
  but is superseded by ADR-011 — read 011 for the actual current answer.
- Reading only `issue-11-phase-14.md`/`-15.md` for "what's left" on
  `app-egui` gives a stale answer — the current, maintained list is
  `app-egui-parity-checklist.md`, which exists specifically because the
  phase docs' deferred-item prose aged silently.
- A status/phase doc's numeric section refs (e.g. "epic §54") point into the
  *external* GitHub issue's own section numbering, not to anything inside
  `docs/` — don't go looking for a "§54" file here.

## Downlinks
| Area | Node | What's There |
|---|---|---|
| ADRs | `docs/adr/README.md` | Ordered index of ADR-001..011 with a status column (Accepted/Rejected/Superseded) |

## Current reliability work

[Workbench reliability, STEP and units](workbench-reliability-2026-10-15.md) records the new branch, scope and verification evidence.

- [Workbench breadth roadmap (2026-10-15)](workbench-breadth-2026-10-15.md): proposed follow-on capabilities, ordered increments and release evidence; not implementation status.

- [Clean Linux workbench qualification report](workbench-qualification-linux-2026-10-15.json): exact tested commit and exits for workspace/CAD, terminal-only and explicit software-GPU phases.

## Native CAD and advanced meshing tracking

- [Issue 46 execution index](issue-46-execution-plan.md), [Claude Code handoff](issue-46-claude-handoff.md), and [tracking manifest](issue-46-tracking.json): prioritized native CAD/meshing and Pillar 7 autotuning work after reliability PR #45.

- [Issue 46 Phase 0 audit](issue-46-phase-0-audit.md), [Phase 1 implementation](issue-46-phase-1.md), and [verification](issue-46-phase-1-verification.json): current foundation milestone and native-CAD gates still open.

- [Issue 46 Phase 2](issue-46-phase-2.md): native STEP inventory, declared-unit resolution and remaining geometric B-Rep gates.

- [Issue 46 Phase 3](issue-46-phase-3.md): bounded raw body connectivity, source identity and the next native analytic-geometry gate.

- [Issue 46 Phase 4](issue-46-phase-4.md): bounded native analytic STEP geometry, declared unit normalization and independent reference checks.
- [Issue 46 Phase 5](issue-46-phase-5.md): sampled planar trim validation/classification and remaining periodic/solid gates.

- [Issue 46 Phase 6](issue-46-phase-6.md): cylindrical trim charts, explicit tilted-reference limit and current native support matrix; draft PR #65.

- [Issue 46 Phase 7](issue-46-phase-7.md): native chart CDT/surface assembly, independent volume convergence and remaining global validity gate; [dependency audit](issue-46-phase-7-dependency-audit.md).

- [Issue 46 Phase 8](issue-46-phase-8.md): sampled global intersections, checked distance-solid bridge and Tet4/Tet10 patch verification.

- [Issue 46 Phase 9](issue-46-phase-9.md): explicit cylindrical parameter canonicalization, complete adjustment reports and strict-mode preservation.

- [Issue 46 Phase 10: explicit atomic whole-face orientation repair](issue-46-phase-10.md), [verification](issue-46-phase-10-verification.json).

- [Issue 46 Phase 11: exact-document source associations](issue-46-phase-11.md), [dependency audit](issue-46-phase-11-dependency-audit.md).

- [Issue 46 Phase 12: regenerated source face selections and native volume bridge](issue-46-phase-12.md).

- [Issue 46 Phase 13: immutable validated triangulated PLC admission](issue-46-phase-13.md).

- [Issue 46 Phase 14: certified star-kernel boundary-conforming seeds](issue-46-phase-14.md).

- [Issue 46 native support snapshot, 2026-10-16](issue-46-native-support-matrix-2026-10-16.md); [Phase 15 hollow-domain/thin-wall verification](issue-46-phase-15.md).

- [Issue 46 Phase 16: source-tagged conforming-seed solver bridge](issue-46-phase-16.md).

- [Issue 46 Phase 17: bounded reported kernel-quality trial](issue-46-phase-17.md).

- [Issue 46 Phase 18: runnable PLC/seed CLI diagnostics](issue-46-phase-18.md), [verification](issue-46-phase-18-verification.json).

- [Issue 46 Phase 19: bounded rational B-spline curve evaluation](issue-46-phase-19.md).

- [Issue 46 Phase 20: native coordinate unit-underflow refusal](issue-46-phase-20.md).

- [Issue 46 Phase 21: bounded STEP spline declarations and source metadata](issue-46-phase-21.md).

- [Issue 46 Phase 22: bounded tensor-product rational surface evaluation](issue-46-phase-22.md).

- [Issue 46 Phase 23: STEP rational surface nets and allocation admission](issue-46-phase-23.md).

- [Phase 24 local spline differentials](issue-46-phase-24.md): shared Dual arithmetic, one-sided endpoints, singularity/work guards and qualification.

- [Phase 25 shared body/unit-context binding](issue-46-phase-25.md): strict source representation admission reused by analytic import.

- [Phase 26 source-bound spline surfaces](issue-46-phase-26.md): exact-document face selection and declared-unit integration.

- [Phase 27 source-bound spline curves](issue-46-phase-27.md): shared bounded wrapper resolution and exact-document edge/unit binding.

- [Phase 28 rational curve enclosures and sampling](issue-46-phase-28.md): shared outward-rounded recurrence, whole-interval Hausdorff bounds, progress/cancellation and resource limits.

- [Phase 29 global curve distance brackets](issue-46-phase-29.md): deterministic bounded search and positive-weight Cartesian hull conditioning.

- [Phase 30 surface patch enclosures](issue-46-phase-30.md): shared Bounds3, outward tensor recurrence, bounded patch work and indexed span queries.

- [Phase 31 merged foundations and surface distance](issue-46-phase-31.md): PR #65 transition, continuation branch and shared bounded curve/surface search.

- [Phase 32 source-bound spline edges](issue-46-phase-32.md): source scope and verification.

- [Phase 33 verified linear spline bodies](issue-46-phase-33.md): source scope and verification.

- [Phase 34 declared line/surface validation](issue-46-phase-34.md): source scope and verification.

- [Phase 35 structured spline cancellation](issue-46-phase-35.md): source scope and verification.

- [Phase 36 finite planar bilinear spline faces](issue-46-phase-36.md): exact convex/coplanar reduction and conservative 3D trim containment; p-curve agreement remains open.

- [Phase 37 finite active spline domains](issue-46-phase-37.md): explicit extended knots, evaluated endpoints and active-span sampling/distance; no inferred periodic wrapping.

- [Phase 38 source p-curve declarations](issue-46-phase-38.md): shared spline decoding, explicit raw parameter space/master choices and all-bracket declaration coverage; 3D agreement remains open.

- [Phase 39 source-plane interval maps](issue-46-phase-39.md): exact-source units/bounds and scoped agreement evidence.

- [Phase 40 finite plane/line locus agreement](issue-46-phase-40.md): exact-source units/bounds and scoped agreement evidence.

- [Issue 46 current execution pointer](issue-46-current.json): live branch/PR/main/qualification and remaining-gate navigation; dated progress snapshots remain historical.

- [Phase 127 focused OCCT parity and ABC chart topology](issue-46-phase-127.md): two post-Phase-125 model comparisons and separate diagnoses of the remaining chart refusals.

- [Phase 128 full OCCT parity and bounded chart repairs](issue-46-phase-128.md), [raw comparison rows](issue-46-phase-128-parity.txt): 19-model quality/solve evidence, Windows build, and the remaining native gate failures.

- [Phase 129 shallow cone seam and quality diagnoses](issue-46-phase-129.md): ABC `00007062` advances to PLC; focused tilted-hole, shared-quality, and `00006600` limits remain open.

- [Phase 130 solver-gate gain and early PLC cancellation](issue-46-phase-130.md): native box-with-boss clears its scaled-Jacobian gate; tilted-hole causal diagnosis and remaining limits.
- [Phase 131 tilted-hole chart-to-tet trace](issue-46-phase-131.md), [Phase 132 shared boss-rim diagnosis](issue-46-phase-132.md): bounded diagnostics; no retained code change or new quality-gate pass.
- [Phase 133 grading progress report](issue-46-phase-133.md), [Phase 134 boss-rim snap conflict](issue-46-phase-134.md): stalled grading no longer reports convergence; snapping creates the boss-rim short edges.
- [Phase 135 file browser](issue-46-phase-135.md): native editor and terminal FEA Workbench browse existing files while preserving typed paths.
- [Phase 136 rejected rim snap](issue-46-phase-136.md): a candidate cleared boss quality but degraded curved-body accuracy and was reverted.
- [Phase 137 connected boss-rim cavity diagnosis](issue-46-phase-137.md): ignored failing regression, rejected local transactions, larger-cavity proof blocker; no production mesher change.
- [Phase 148 NEMA17 boundary repair screen](issue-46-phase-148.md): reproduced the 12/11 boundary-cell baseline and rejected feature-erasing local edge swaps; no production mesher change.
- [Phase 149 NEMA17 boundary slide](issue-46-phase-149.md): preserves feature topology while reducing sub-gate cells to 10/9 on OCCT/native; the quality gate remains open.
- [Phase 150 OCCT fillet seam diagnosis](issue-46-phase-150.md): crossing boundary triangles require seam-conforming volume topology before face tagging.
- [Phase 151 Windows dashboard startup](issue-46-phase-151.md): bare Windows executable opens the dashboard in a hosted launch check.
- [Phase 152 fillet snap and seam evaluation](issue-46-phase-152.md): traces the out-of-box node to shared feature snapping and rejects two fallback rules after a native cross-bore quality regression; the seam-area gate remains open.
- [Phase 153 surface-constrained fillet prototype](issue-46-phase-153.md): PLC recovery preserves this fillet shell but five cells still fail the unchanged solver-quality gate.
- [Phase 154 tangent face selection](issue-46-phase-154.md): the 0.85 mm out-of-box fillet node is fixed without losing any of the 36 non-NEMA mesh gates; the 1 mm seam-area failure remains.
- [Phase 155 seam alignment](issue-46-phase-155.md): nearby straddling boundary vertices move onto proven CAD seams before Tet10 construction; the 1 mm fillet area and traction gates pass on both surface paths.
- [Phase 156 spline-edge grading](issue-46-phase-156.md): the ABC `00006600` chart-overlap refusal is cleared by midpoint splitting on spline edges; PLC quality and retirement remain open.
- [Phase 157 graded sample spacing](issue-46-phase-157.md): grading drops new edge samples nearer than the model's geometry tolerance; ABC `00006600` (4.7°) and `00007062` (2.9°) shells now conform in PLC but fail the default solver gate; one spline_surfaces bound re-baselined by owner decision.
- [Phase 158 required splits below the sliver floor](issue-46-phase-158.md): a required sub-facet's segment split is required too, ending a sliver-stage livelock that discarded every quality point on ABC `00006600` (cells under the gate 50,820 to 31,400 at the default clock; 483 given unlimited time); neither ABC file passes the gate yet.
- [Phase 159 incremental presence counts](issue-46-phase-159.md): the PLC recovery loop keeps every edge and face count current per insertion instead of rebuilding them from all cells each round; same insertions, `00006600` sliver stage about 5x faster (cells under the gate 31,400 to 3,380 at the default clock); neither ABC file passes the gate yet.
- [Phase 160 sliver point search and scaled-Jacobian reconnection](issue-46-phase-160.md): the sliver stage picks a better point than the circumcentre when it encroaches nothing, post-stage flips and smoothing judge cells by the scaled Jacobian, and speed work keeps the same insertions; ABC `00006600` converges inside the default clock on an idle CPU with 19 cells under the gate (all from cap triangles in its graded shell; a loaded CPU rolls it back to 28); `00007062` still fails far from the gate.
- [Phase 161 boundary diagonals without geometry](issue-46-phase-161.md): the final chart triangulation no longer splits a boundary diagonal whose split point lies within the geometry tolerance of the chord and whose ends share no neighbouring face or plane (grading keeps every split); the cap triangles of ABC `00006600` go, leaving 6 cells under the gate at its cone corners given time (12 at the default clock under load); `00007062` improves but stays far from the gate; neither file is solved.
- [Phase 162 band seam beside a loop sample](issue-46-phase-162.md): the synthetic seam of an unseamed cone/cylinder/torus/revolution band drops the loop-edge sample lying within the geometry tolerance of its end; the cone corners of ABC `00006600` go, leaving 1 cell under the gate (from the sliver stage) at the default clock on an idle CPU; `00007062` is unchanged and far from the gate; neither file is solved.
- [Phase 163 smoothing in the sliver recipe](issue-46-phase-163.md): the last ABC `00006600` cell came from the sliver floor (the shortest input segment of the whole shell), which Phase 162 raised; `abc-corpus --refine` now alternates the flip pass with two rounds of interior smoothing, and `00006600` passes the unchanged default solver gate and solves; `00007062`'s edge ratio drops under 50 but its scaled Jacobian stays far below the gate, so it is not solved.
- [Phase 164 facet meshes of a split segment by index](issue-46-phase-164.md): `split_segment` finds the facet meshes a segment bounds through a vertex-to-mesh index instead of testing every mesh (about 70% of the sliver stage on ABC `00007062`); same insertion sequence. `00007062`'s sliver stage now finishes inside the default 20 s clock on macOS arm64 (448 cells under 0.1, scaled Jacobian 0.019) with a thin margin; it still fails the gate.
- [Phase 165 licensed real-CAD corpus on the production path](issue-46-phase-165.md): `occt_vs_native` `table` over 35 licensed files (33 NIST PMI, 2 OpenCascade samples) with `STEP_DIR`; native refuses 33 at STEP import (21 on placement mapping), OCCT meshes 3 at its own default size (30 refused by the import's wall-rule size). Benchmark now holds and loads every coplanar extreme face (a tie had loaded different faces per kernel). A default-size floor was measured and dropped. Narrowed retirement-gate proposal with three owner decisions.
- [Phase 166 editor-operation capability matrix](issue-46-phase-166.md): every solid-editor operation (STEP open, re-tessellate, hole, boss, fillet, face carry-over, undo, STEP write-back, sketch features) with native (feature off) and OpenCASCADE support and the test behind each cell; native holes/bosses/fillets are partial and everything else is refused with a reason (no panic or silent fallback found over 30 fixtures); native refusals now name the editor's `faceN` and start "without OpenCASCADE".
- [Phase 167 feature-off STEP runtime on hosted Windows](issue-46-phase-167.md): new `windows-step-runtime.yml` workflow and `fea-problem/tests/native_step_benchmark.rs`; at `a820c5f` on a Xeon Platinum 8370C Windows Server 2025 host the feature-off native import, volume mesh and static solve pass the focused tests (3 + 7) and all 14 built-in native same-STEP rows solve in balance, 13 at the default quality gate (NEMA17 below, as on macOS); not the packaged clean-machine gate.
- [Phase 168 native STEP product structure and degree units](issue-46-phase-168.md): PMI-view mapped items ignored, assembly instances read in the root frame from a rigidly moved document copy, same-context duplicate representations bound once, degree plane-angle units stated in SI radians; on the Phase 165 corpus 33 of 35 files pass structure/binding/units (8 before), native still meshes 2 (OCCT 3), the rest stop at geometry checks
- [Phase 169 native STEP spline edges over part of their curve](issue-46-phase-169.md): a spline-edge vertex inside its curve is located by bounded curve distance and must be passed once; the edge samples its interval (`spline_vertex_parameter`). No corpus file refuses on spline coverage; `screw.step` now stops on its spindle-torus head (lemon part, cusp inside a face). Gate count unchanged (native 2, OCCT 3).
- [Phase 170 native STEP spindle-torus faces and far-nappe cone faces](issue-46-phase-170.md): `Surface::Spindle` charts a face on its own part (apple or lemon) and side by projection, normal `S_u x S_v` (OCCT's); `localized_cone` re-declares a far-nappe cone face on the near nappe. `screw.step` meshes natively; native now meshes every corpus file OCCT meshes (3 each, gate 1 each). The comparison table prints tessellated and exact (OCCT) volumes. Corrects Phase 169's "cusp in face #874".
- [Phase 171 benchmark load area on `screw.step`, face by face](issue-46-phase-171.md): the 3 % lower native reaction is the volume mesher's facet naming at the loaded face's sharp edges (OCCT path +2.7 % over traction x exact area, native -0.4 %), not chord sampling (surface face areas agree within 0.08 %). Compliance agrees within 0.12 %. Adds `benchmark_face_areas`.
- [Phase 172 facets at concave edges](issue-46-phase-172.md): the tilted facets named after a flat face come from concave edges only. No vertex is snapped onto a concave crease, so facets bridge it and the centroid rule names them (box + boss 2.35 mm², `screw.step` slot bottom about 3 mm² of steps on both paths). A fix needs crease edge splits under the repair transaction rules; not attempted. Adds the `facet_naming` (native, no OCCT) and two `occt_vs_native` diagnostics.

- [Phase 41: whole-interval planar spline p-curve bounds](issue-46-phase-41.md): source/budget guards and explicit unit qualification.

- [Phase 42: bounded source cylindrical parameters](issue-46-phase-42.md): explicit radian/length semantics and shared source placement; trim/master gates remain open.

- [Phase 43: unsigned planar circle carrier agreement](issue-46-phase-43.md): 13 whole-carrier checks; finite arc/master/body gates remain separate.

- [Phase 44 cylinder line/circle agreement](issue-46-phase-44.md): 28 generator and 24 circle carrier checks with shared numerical proofs.

- [Phase 45 spline/circle bounds and optional coverage](issue-46-phase-45.md): 15 complete-span quadratic checks with explicit closure/winding limits.

- [Phase 46 bounded body p-curve diagnostics](issue-46-phase-46.md): 228 scoped checks, aggregate budgets, progress, cancellation and runnable CLI.

- [Phase 47 bounded single-winding circle traces](issue-46-phase-47.md): stronger quadratic coverage and double-traversal refusal; general/finite trim gates remain open.

- [Phase 48 source spline parameter maps](issue-46-phase-48.md): composed p-curve bounds, single physical scaling and reproduced exact-boundary interval correction.

- [Phase 49 world-space p-curve distance brackets](issue-46-phase-49.md): shared bounded search, source units/cells/work caps and explicit candidate/projection limits.

- [Phase 50 bounded quadratic sampler acceleration](issue-46-phase-50.md): unchanged error tolerance, actual split-factor enclosures, work reduction and qualification.

- [Phase 51 explicit finite spline intervals](issue-46-phase-51.md): clipped bounded sampling, checked source endpoints/sense and unchanged raw parameters.

- [Current native CAD/meshing resume instructions](issue-46-resume.md): Claude Code continuation entry and evidence workflow.

- [Phase 52 shared source parameter queries](issue-46-phase-52.md): actual plane/cylinder/spline map dispatch and bounded world-space search.

- [Phase 53 finite p-curve endpoint checks](issue-46-phase-53.md): explicit parameters/order, source association and outward physical endpoint agreement.

- [Repository native CAD/meshing completion checklist](issue-46-completion-checklist.md): checked delivered increments and open priority exit gates.

- [Phase 54 p-curve endpoint candidate discovery](issue-46-phase-54.md): bounded per-vertex parameter search plus endpoint recheck; closed edges refuse to form an arc.

- [Phase 55 oriented finite arc selection](issue-46-phase-55.md): certified witness half-plane tests choose the interior or wrapping arc of a closed spline p-curve.

- [Phase 56 circle and cylinder arcs](issue-46-phase-56.md): periodic plane-circle and cylinder constant-V carriers; 32 oriented arcs on the bracket.

- [Phase 57 finite trims for every bracket edge](issue-46-phase-57.md): straight segments join the arcs; 228 associations resolved.

- [Phase 58 incremental Delaunay and conforming PLC recovery](issue-46-phase-58.md): Steiner recovery of well-conditioned closed shells; the NEMA17 shell is a documented non-convergent case.

- [Phase 59 tie alignment, extraction and radius-edge refinement](issue-46-phase-59.md): facet-diagonal flips, leak-proof inside/outside, quality refinement.

- [Phase 60 sliver reconnection](issue-46-phase-60.md): exact 2-3 flips and edge removal; solver-gate evidence on a refined slab.

- [Phase 61 registry v2 and input-angle gate](issue-46-phase-61.md): native constrained strategy gated on the shell's smallest angle; measured reasons for the bracket.

- [Phase 62 metric tensor fields](issue-46-phase-62.md): validated SPD metrics, gradation, curvature/error-driven sizes, complexity budgets (#57).

- [Phase 63 metric-driven refinement](issue-46-phase-63.md): terminal-edge splitting and metric-quality flips (first step of #58).

- [Phase 64 curved-element validity](issue-46-phase-64.md): Bernstein-bound Jacobian positivity for Tet10/Tri6 and the closed hole in the mesher's sampled guard (#55).
