# Architecture Decision Records — issue #2

Index of ADRs for the native offline search engine epic (issue #2), in the
order the epic's own Section 21 names them. See `docs/native-search-assessment.md`
for the Phase 1 repo reconnaissance these build on, `docs/ffi.md` for the
implementation contract, `docs/benchmarking.md` and `docs/offline-build.md`
for Sections 13 and 15.

| ADR | Title | Status |
|---|---|---|
| [001](ADR-001-rust-native-search-boundary.md) | Rust Native Search Boundary | Accepted |
| [002](ADR-002-tantivy-primary-search-engine.md) | Tantivy as Primary Search Engine | Accepted |
| [003](ADR-003-unified-extraction-architecture.md) | Unified Extraction Architecture | Accepted (deferred: reuse existing C# extraction) |
| [004](ADR-004-fm-index-evaluation.md) | FM-Index Evaluation | Rejected (no incremental update support) |
| [005](ADR-005-suffix-array-evaluation.md) | Suffix Array Evaluation | Rejected (no incremental update support) |
| [006](ADR-006-bioinformatics-indexing-library-evaluation.md) | Bioinformatics Indexing Library Evaluation | Rejected (no incremental update support) |
| [007](ADR-007-index-persistence-location.md) | Index Persistence Location | Superseded by 011 |
| [008](ADR-008-incremental-indexing-strategy.md) | Incremental Indexing Strategy | Accepted |
| [009](ADR-009-ffi-serialization-strategy.md) | FFI Serialization Strategy | Accepted (JSON) |
| [010](ADR-010-multi-index-vs-tantivy-only-architecture.md) | Multi-Index vs. Tantivy-Only Architecture | Accepted (Tantivy-only) |
| [011](ADR-011-in-folder-index-location.md) | In-Folder Index Location | Accepted (`<SearchPath>\.native-search-index\`, by direct user direction) |
| [012](ADR-012-general-fea-kernel.md) | General FEA kernel (`fea-core`) alongside the special-purpose solvers | Accepted (direct user direction; not part of issue #2) |
| [013](ADR-013-eigen-and-transient-methods.md) | Eigenvalue (modal / buckling), transient and adaptive-strategy methods of `fea-core` | Accepted (direct user direction) |
| [014](ADR-014-native-cad-process-model.md) | Native CAD window: process model and benches | Accepted (direct user direction) |
| [015](ADR-015-parametric-sketch-history.md) | Parametric sketch + feature history model | Accepted (direct user direction) |
| [016](ADR-016-manual-mesh-model-lifecycle-and-learning-prior.md) | Manual meshing, explicit model lifecycle, refinement zones, simulated prior for the rankers | Accepted (direct user direction) |
| [017](ADR-017-egui-wgpu-front-end-and-real-3d-modelling.md) | egui on wgpu 30 for the native window, B-rep path for real 3D | Accepted in direction (kernel open) |
| [018](ADR-018-contextual-inspector-and-adaptive-layout.md) | Contextual inspector cards instead of a permanent dock; tree-row menus; adaptive layout | Accepted (direct user direction) |
| [019](ADR-019-solid-kernel-opencascade.md) | OpenCascade (via `opencascade`) is the B-rep kernel; tetrahedral volume mesher in `fea-core` | Accepted (spike evidence); binding changed to `cadrum` by addendum 2026-10-11 |
| [020](ADR-020-failure-guidance-diagnosis-remedies-questions.md) | Failure guidance: state-based diagnosis, remedies and questions as data, ranking only behind the measured gate | Proposed (core built, UI awaits approval) |
| [021](ADR-021-thermal-studies.md) | Thermal studies (steady conduction, thermal stress) as a study of the same `Problem`, not a second schema | Accepted |
| [022](ADR-022-hybrid-meshing-and-goal-oriented-adaptivity.md) | Hybrid structured/unstructured meshing and goal-oriented adaptivity in `fea-core` | Accepted (direct user direction; epic #25) |
| [023](ADR-023-retire-opencascade.md) | Retire OpenCascade; the native kernel is the only CAD backend | Accepted (owner direction, 2026-11-19; supersedes OCCT parts of ADR-019) |
| [024](ADR-024-in-window-workbenches.md) | Workbenches open inside the dashboard window with a nav strip; separate process only for Shift-click / New window | Accepted (owner direction, 2026-11-21; amends ADR-014 decision 1) |
| [025](ADR-025-html-workbench-window.md) | The Taper Surface workbench is an HTML page in a system web view, in a process of its own | Accepted (owner direction, 2026-12-05; narrows ADR-017 for this workbench) |
| [026](ADR-026-search-stays-native.md) | The Search workbench stays a native egui page; the redesign restyles it (no HTML front end) | Superseded by ADR-027 (2026-12-06) |
| [027](ADR-027-search-html-window.md) | The Search workbench is an HTML window over the one Search backend, a process of its own; the native page is removed | Accepted (owner direction, 2026-12-06; supersedes ADR-026, builds on ADR-025) |
| [028](ADR-028-bushing-html-window.md) | The Bushing workbench is an HTML window over the one Bushing session, a process of its own | Accepted (owner direction, 2026-12-07; builds on ADR-025, ADR-027) |
| [029](ADR-029-linux-html-workbench-windows.md) | Linux port of the HTML workbench windows: spec only (WebKitGTK window or loopback server) | Proposed, deferred (owner order, 2026-12-07; builds on ADR-025, 027, 028) |
| [030](ADR-030-html-workbench-kit.md) | One kit (`app-tui/src/html_kit`) under every HTML workbench window: window, runtime choice, page files, self test | Accepted (owner program, 2026-12-07; builds on ADR-025, 027, 028) |
| [031](ADR-031-eccentric-html-window.md) | The Eccentric Bushing workbench is an HTML window over `page_host`; the egui window is removed | Accepted (2026-12-08; follows ADR-028, ADR-030) |
| [032](ADR-032-materials-html-window.md) | Material Lookup is an HTML window over `MaterialLookupState`; the native window and its page plumbing were removed | Accepted (owner program, 2026-12-07; builds on ADR-030) |
| [033](ADR-033-lug-html-window.md) | The Lug Analysis workbench is an HTML window over the one Lug session, a process of its own | Accepted (2026-12-08; builds on ADR-030, ADR-031) |
| [034](ADR-034-preload-html-window.md) | The Preload Analysis workbench is an HTML window over `page_host`; the egui window is removed | Accepted (2026-12-12; follows ADR-031) |
| [035](ADR-035-pressure-vessel-html-window.md) | The Pressure Vessel workbench is an HTML window over `page_host`; the egui window is removed | Accepted (2026-12-12; follows ADR-031) |
| [036](ADR-036-html-3d-viewport.md) | FEA Workbench, Assembly Joints and dashboard as HTML windows; 3D in WebGL2, binary geometry over the private protocol | Proposed (owner direction, 2026-12-12; design and measurement only) |
| [038](ADR-038-shared-workbench-units-compare-sensitivity.md) | Shared US/SI display toggle, in-memory A/B compare, and background sensitivity chart in `page_host` / `html_kit` / `materials_host` | Accepted (2026-12-12; builds on ADR-030) |
| [039](ADR-039-graphite-amber-design-system.md) | Graphite Amber unified design system (`theme.rs`, `html_kit`, all 9 HTML workbenches, Warm Heritage library option) | Accepted (2026-12-13; builds on ADR-030) |
