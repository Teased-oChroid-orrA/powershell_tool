# Issue #44 / #234: multi-case analysis (cases, combinations, envelopes, probe, section cut)

Backlog items "Load cases: run all cases in one go and keep one result per case; combine cases with factors; compare results
between cases" (#44) and "Load-case envelopes, result probe, section cut" (#234), 2026-11-29. Solver side first
(`fea-problem`); the editor UI follows after the owner approves the layout.

## Model
- `Problem::combinations: Vec<CaseCombination>` (`name`, `terms: (case index, factor)`); factors are dimensionless. Removing a case
  drops its terms and renumbers the rest; one case left clears them.
- `case_set::solve_case_set` solves every case (a problem without cases is one entry), keeps a failing case's reason, then
  every combination. `CaseSet::entries` = cases then combinations, each `Result<Data, String>`, `Data` = `Solved` or `Superposed`.
- **Superposition is linear static only.** `Problem::superposition_refusal` names why not: thermal studies, bushings / contact
  pairs / bolts / contact ties, elastic-plastic materials. `combination_refusal` adds: cases with different supports are
  different structures; a prescribed displacement or a temperature change belongs to every case once, so the factors must
  add to 1. A refused combination is *solved* as a load case of its own (`Problem::combined_case`: the factored loads, the
  shared supports), never added.
- Superposition adds `u` and the nodal stress; every derived field (von Mises, principal, strain) is computed from the sum
  (the von Mises of a sum is not the sum of von Mises). Proof: `tests/case_set.rs` against a direct solve of the combined load
  case, 2D and 3D, to 1e-9 of the field maximum.
- **One mesh per problem.** The mesh predictor refines at Point supports/loads, so a case that switched one off used to mesh
  differently from the others and nothing could be added or enveloped. `resolved()` sets `Problem::case_features` (the
  feature points of the whole problem, serde-skipped) and `build::feature_points` includes them. For a structural 2D sketch,
  adaptive passes follow the dimensionless envelope of all cases' ZZ element error estimates on one mesh (`case_adapt`).
  Goal-oriented and elastic-plastic adaptivity still use the first-pass mesh for a case set, with a reason in `CaseSet::notes`.
  Cases on differing meshes are refused node-by-node with a message naming the entries (`case_set::same_mesh`).

## Compare, envelope, probe, section
- `CaseSet::difference(a, b, field)`: `a - b` node by node (for derived fields: the difference of the two fields).
  `extremes_table(field)`: min / max with node and position per entry.
- `CaseSet::envelope(field, entries)`: node min / max with the governing entry (first of equal values) and element min / max
  (element value = mean of its nodal values; global element order = blocks in order). Ties to round-off have no meaningful
  governing entry; tests compare governing entries only where one leads clearly.
- `probe::Probe`: weights on nodes from a node, an element (mean of its nodes) or a point (the element's shape functions at the
  point, via `fea_core::locate::Locator`; a node reads its own value to 1e-9). `CaseSet::probe_table` reads fields for every
  entry. `probe::line_probes` samples a line (`None` where it leaves the model).
- `section::Section::cut(mesh, Plane)`: 3D meshes. Each element's reference shape is split into tetrahedra, plane-crossing
  edges are bisected on the isoparametric map (a curved quadratic element is cut where it really is), vertices keep the shape
  functions, so any nodal field of any entry is a dot product (`Section::values`). A 2D (plane) model has no cut face: read it
  along a line with `line_probes`.

## Dimensionless
All of it runs in the problem's own unit system (`Problem::units`); nothing here converts a unit, factors are pure numbers,
tolerances are relative to the field or natural coordinates. Scaling tests: loads x k gives every envelope, difference,
extreme and probe value x k with the same governing entries; node coordinates x k leave probe weights and section values
unchanged and scale positions by k and the cut area by k^2.

## Editor UI (2026-11-30, layout approved by the owner from `.audit/load-cases-envelopes-mockup.html`)
`app-tui` solid editor: `solid/multi.rs` (state, actions, result-source scenes, probe marker and cut-plane overlays),
`multi_cards.rs` (the "Load cases" inspector card with the tabs Cases / Envelope / Probe / Section; value cards for a combination,
the probe and the cut), `multi_cut.rs` (clips the scene's surface at the plane and adds the cut face), tests `multi_tests.rs`,
render `multicase_snapshot`. Notes:
- A structural 2D sketch case set uses one adaptive mesh refined on the worst dimensionless ZZ element estimate across cases.
  Each pass solves every case on that mesh. A failed refinement pass cannot replace a mesh on which more cases solved.
  Goal-oriented or elastic-plastic case sets use one first-pass mesh and state why adaptivity is off in `CaseSet::notes`.
- Editing only the combinations recombines the solved cases without a solve (`CaseSet::recombine`); any other edit makes the
  results stale. A combination that needs its own solve (contact, plasticity) needs Solve all cases again.
- The element envelope is drawn element by element (follow-up 6); the governing result is drawn as its number (1-based, cases
  then combinations) with the shares in the Envelope tab.
- `Plane::axes` of an axis plane gives the other two axes in cyclic order (x plane: u = y, v = z), so the card's line coordinates
  read naturally; the default line runs along the longer side of the cut through the middle of the other.
- Everything prints in the model's own unit system; no conversion exists anywhere on the path.

## Follow-up 1: margin-of-safety envelope (2026-11-30)
`fea_problem::margin` (`CaseSet::margins`): `MS = allowable / demand - 1` at every node for every entry, the smallest over all
cases and combinations, the result that governs it (first of equal), and the smallest margin of each result. Checks and demands:
**Yield** von Mises against `yield_stress`; **Ultimate** the maximum principal stress (tension only: a node in compression has
no tensile demand) against `ftu`; **Shear** `(s1 - s3) / 2` against `fsu`. Allowables are the material's own, per region
(`region_materials`, the bushings' own); nothing is defaulted: a material without the allowable makes the check an error that
names the material. A node shared by two materials takes the lower allowable. No factor of safety is applied (the cases are
the loads to check). `fbru` is not a field (it needs the bearing stress at a fastener or pin; Bushing and Plate Edge work it
out) and the check says so. Margins above 10 are drawn as 10 (a node with no demand is infinite and would flatten the scale).
Dimensionless: a ratio of two stresses in the problem's unit; proof `tests/margin.rs`: loads and strengths times `k` leave every
margin unchanged, loads alone times `k` give `(m + 1) / k - 1`, same governing result and node.
UI: Envelope tab, section "Margin of safety" (strength selector, table, lowest margin with place and source,
`Colour the model by it`). A heat-only study with load cases shows a card saying cases do not apply (not silently hidden);
modal studies use no loads and so no cases.

## Follow-up 2: common adaptive mesh (2026-12-04)
For a structural 2D sketch, `case_adapt` solves every case on each candidate mesh and refines on the largest dimensionless
ZZ element estimate among them. Each case's error is divided by its energy scale before the envelope is formed, so a larger
load does not suppress another case's hot spot. The shared `fea_core::adapt::refine` rule keeps a candidate only when its
error improves; a candidate that loses a previously solved case is rejected. Cases, nonlinear combinations, differences,
envelopes and probes therefore use the same accepted mesh. Goal-oriented and elastic-plastic sets keep the first-pass mesh
with a reason in the result notes. `tests/case_adaptive.rs` checks the two hot spots, shared mesh, improving error histories,
superposition against a direct solve, load scaling, unsupported modes, nonlinear combinations, and progress callbacks.
Evidence on 2026-12-04: `cargo test -p fea-problem --test case_adaptive` passed 9 tests; the debug dependent run
(`fea-core`, `fea-problem`, `app-tui`, `lug-solver`, `eccentric-bushing`, `bushing-solver`, `edge-check`,
`fastened-joint-solver`, `pressure-vessel-solver`, `--no-fail-fast`) passed 3,090 tests with 147 ignored.
## Follow-up 3: linear-case factorization reuse (2026-12-04)
For structural 2D sketch case sets with identical supports and no plasticity, contact, bushings, fasteners or ties,
`case_adapt` assembles each load and calls the kernel's existing `Model::solve_static_many` on the common mesh.
The returned displacement and reactions pass through the same per-case recovery and checks as an independent solve.
This applies to both fixed meshes and every common adaptive pass. Different supports or an ineligible model retain
independent solves. The first case owns the shared factorization time; subsequent cases report zero factorization time.
`tests/case_adaptive.rs` compares every shared solution with an independent solve on the same mesh to 1e-11 relative
displacement. `cargo test -p fea-problem --no-fail-fast`: 344 passed, 15 ignored (2026-12-04, macOS debug).

## Follow-up 4: export of the case set (2026-12-05)
`fea_problem::case_export`: `CaseSet::export_files(&ExportRequest { probe, line, section })` returns text files, the report
first: `report.txt`, `extremes.csv`, `envelope.csv` (node envelope of von Mises, both principal stresses and displacement with
the governing result, plus the smallest margin of safety of every strength the materials give), `envelope-elements.csv`,
`envelope.vtu`, `probe.csv`, `profile.csv` and one `result-NN.vtu` per solved result (superposed results included). CSV files
carry full precision, name the unit in the column header and convert nothing; results, nodes and elements count from 1. A
failed result keeps its row with the reason; a table that cannot be worked out is left out and the report says why. A name that
would run as a spreadsheet formula is neutralised. Single-result `.vtu` and `.csv` now carry the plastic strain (it was
missing); both share `solve::result_vtu`.
Editor: `Export results` on the "Load cases" card and `Export load cases` in the File menu write into `<model>-load-cases/`
beside the model, replacing files atomically without backup copies, the report last. The probe and line are the ones the card
shows; stale results are not exported.
Unit-conversion check of the line plot: `fea-problem/tests/case_export.rs` (exported profile) and
`app-tui` `multi_tests.rs` (plot axes): distances scale by the length factor and stresses by the stress factor from inch to
mm-MPa and m-Pa. The check found three defects of the first editor version, fixed here with regression tests: the cut position,
section line and point probe kept their old numbers through a unit conversion and its undo (a re-declaration of units still
moves nothing); applying the Section card unchanged moved a plane model's line onto its bottom edge; and the line plot drew a
curve straight across a bore. Another model now also starts without the previous one's probe and cut.
Full debug run before the PR (2026-12-05, macOS, `--no-fail-fast`): `fea-core`, `fea-problem`, `lug-solver`,
`eccentric-bushing`, `bushing-solver`, `edge-check`, `fastened-joint-solver` and `pressure-vessel-solver` together 1650
passed, 0 failed, 98 ignored; `app-tui --lib` 1429 passed, 0 failed, 49 ignored.
Repeated after merging `main` at `c1e6c63` (head `20ca98e`): `app-tui --lib` 1430 passed, 0 failed, 49 ignored;
`fea-problem` and `eccentric-bushing` 387 passed, 0 failed, 23 ignored. Later `main` commits (up to `a60d15c`, Plate
Edge solve speed in `fea-core` / `lug-solver` and test-only changes) are covered by the PR's CI run.
Not done: no ribbon export entry (card button and File menu only); the terminal FEA Workbench has no case-set export.

## Follow-up 5: saved results, probe and cut (2026-12-05)
The model file keeps the probe, the cut plane and line and the plotted results under a `view` key (`multi::Places`, version 1).
A file with nothing to keep is written as before, and `Problem::from_json` passes over the key, so older files load unchanged.
Load-case results go to `<model>.cases` beside it when Save finds them current (`fea_problem::case_store`, schema 1: a header
with a checksum and a body; each distinct mesh once; superposed combinations added up again on load; numbers round-trip to
the bit). Opening, loading or starting on the file brings both back without a solve. A saved set is refused with the reason,
never adapted, when it is damaged, cut short, of a newer version, of a different model or of a changed imported mesh file. A
node or element probe returns, and survives a re-solve, only on the same mesh (fingerprint of nodes and connectivity); a point
probe always does. A solve and an edit of the probe, cut or plot choice mark the model as unsaved. The recovery file keeps
the view, not the results.

Also fixed: reading a changed imported mesh file again left the mesh, the single result and the case results shown as
current, because the model names the file and not its contents.

Full debug run before the PR (2026-12-05, macOS, `--no-fail-fast`, built on item 4's code at `e5f0b3b`): `fea-core`,
`fea-problem`, `lug-solver`, `eccentric-bushing`, `bushing-solver`, `edge-check`, `fastened-joint-solver` and
`pressure-vessel-solver` together 1658 passed, 0 failed, 99 ignored; `app-tui --lib` 1435 passed, 0 failed, 49 ignored.
The editor UI was not looked at in a rendered window (status text only, no new layout).

Not done: only load-case results are saved (not the single solve or a study); the terminal FEA Workbench drops the `view` key
when it saves; a `.cases` file left behind by an older version of the model stays on disk and is reported as not used.

## Follow-up 6: the element envelope drawn per element (2026-12-05)
The `Per element` envelope (maximum, minimum, governing result) is drawn element by element: `Scene::colour_by_element` gives
every element its own copies of its nodes, all carrying that element's value, so a triangle is one flat colour and the
colour range is that of the element values (before, an element's value was spread back to its nodes and smoothed). A 2D model
draws every element, a 3D model the faces on its boundary. `Scene::weld` names, for each vertex, the vertex it is a copy of, so
`feature_edges` draws the model's outline and creases and not the edge of every element; it is validated and not part of the
packed session transport (the editor draws its scenes in process). The Section tab cuts the element-coloured scene too: the cut
face takes each vertex's value from the element it passes through (`SectionVertex::element`), the cut edges stay welded. When the
copies would exceed the GPU budget (500 000 vertices or the sample budget) the scene stays nodal and the field label says so.

Also fixed (projectmem #0247), in the Governing view of the envelope: the probe label printed a result number with a stress unit
and now names the result that governs there (`P1  governed by <name>`); the probe started at the node of highest *result
number* instead of the envelope's peak node; and "per element" averaged result numbers (a mean of 1 and 4 names no result), which
is now the element's own governing result. An element probe on the element envelope reads the element's own value.

Tests: `multi_tests.rs` (flat triangles equal to an `envelope().elem_max` / `elem_min` value, the colour range, the outline equal
to the nodal scene's, whole governing numbers, probe labels, the 3D cut with cap, `weld` in step), `scene.rs`
`vertex_copies_joined_by_a_weld_draw_the_edges_of_one_vertex`, `fea-problem/tests/case_set.rs` (a section vertex's weights lie in
its `element`). Render check: `multicase_snapshot` now also writes `multi-element` (plate) and `multi-element-section` (3D cut),
looked at on 2026-12-05: flat colour per element, outline intact, cap and cut surface in element colours.

Full debug run before the PR (2026-12-05, macOS, `--no-fail-fast`, main at #431 merged in): `fea-core`, `fea-problem`,
`lug-solver`, `eccentric-bushing`, `bushing-solver`, `edge-check`, `fastened-joint-solver` and `pressure-vessel-solver` together
1658 passed, 0 failed, 99 ignored; `app-tui --lib` 1440 passed, 0 failed, 49 ignored.

Not done: the Per element drawing of a 3D model shows only boundary faces (the cut face shows the inside); the packed
transport (a second process opened with Shift-click) would draw an element scene without the weld, hence every element edge, if
an editor scene were ever sent through it.

## Follow-up 7: combination ranges, pattern loading (2026-12-06; layout approved by the owner from `.audit/loadcase-7-combination-ranges-mockup.html`)
A combination factor may be a range `lo..hi` (a live load `0..1.7`). `CaseCombination::terms` keeps the lower end and the new
`upper` the upper end of each ranged term (ascending by case; absent from the file when empty, so a model without ranges is
written and read exactly as before). The combination then stands for every loading with each ranged factor anywhere in its
range, independently of the others.

Why end patterns are enough: for a linear static problem the stress components and displacements are linear in the factors, so
over a box of factors each is extreme at a vertex of the box (both its minimum and its maximum). A convex function of them has
its maximum at a vertex too: von Mises, the larger principal stress and the displacement magnitude are norms or largest
eigenvalues of linear maps; a concave one (the smaller principal stress) has its minimum there. The other extreme of a convex
field can lie between the ends. The vertices, each ranged
factor at its lower or upper end (`CaseCombination::patterns`, `2^k` of them, bit `k` of the mask is the `k`-th ranged term),
become entries of the case set (`Problem::combination_entries`, in order after the cases; kind `EntryKind::Combination(j)`, so
envelope, governing view, margin of safety, probe, section, export and the saved `.cases` file read them like any entry). Each is
superposed from the solved cases (a recombination, no solve) or, for contact, plasticity and thermal studies, solved as a load
case of its own, so a ranged combination of such a model costs `2^k` solves (`Solve all cases` counts them in its progress).
Nothing is sampled between the ends. A pattern's name is the combination's with its factors, `1.4 D + (0..1.7) L [1.4 Pull + 1.7 Pressure]`.

Defaults the owner may veto (mockup, the owner named no change): the factor field takes `0..1.7` (no second field); at most
6 ranged factors (`MAX_RANGED`, 64 patterns), more is refused on the card and in the entry with the reason; the minimum of von
Mises (a convex field) over a range is the smallest end value, and the Envelope tab says that the true minimum can lie between
the ends (the maximum and the minimum of signed fields are exact). Differences from the mockup: the Cases table shows the end
patterns as rows with a `range end` chip (no collapsed parent row with sub-rows), and the ranged field is not coloured (the card
has no per-field colour). A saved `.cases` file keeps the format of follow-up 5: the entry order is that of
`combination_entries`, and a model whose ranges changed is refused as a different model.

Tests: `fea-problem/tests/combination_ranges.rs` (zero end of a range keeps its term, bit order of the patterns, invalid ranges
refused with the reason, file compatibility and round trip, `remove_case` renumbering, each end pattern equal to the hand-written
combination to 1e-12, factors sampled inside the ranges never leave the envelope at any node for eight fields, loads scaled by
1e-6 and 1e6 give the same governing patterns and scaled extremes to 1e-9, plastic ranged combination solved per pattern),
`tests/case_store.rs` (round trip to the bit), `multi_tests.rs` (card text `0..1.7`, refusal of `2..1` and `x..1`, chips, the
minimum note, recombination without a solve).
Full debug run on the merged tree (after `main` at `9925bad`): `fea-core`, `fea-problem`, `lug-solver`, `eccentric-bushing`,
`bushing-solver`, `edge-check`, `fastened-joint-solver` and `pressure-vessel-solver` together 1668 passed, 0 failed, 99 ignored;
`app-tui --lib` 1441 passed, 0 failed, 49 ignored. The headless renders `multi-cases` and `multi-envelope` (`multicase_snapshot`,
a ranged combination in the plate fixture) show the `range end` chips, both end patterns in the table and the envelope shares,
and the explanatory note. In that fixture the upper end of the ranged combination equals the plain `1.4 Pull + 1.7 Pressure`
entry, so the plain entry takes the governing share (ties go to the first entry).

## Limits (stated)
- Eligible linear 2D cases share one factorization; other cases solve independently. Nonlinear combinations are solved one after another.
- A combination of cases with different supports is refused, not approximated.
- The envelope is over the listed results (cases, combinations and the end patterns of ranged combinations as discrete members). Between the ends of a range it is exact for the maximum of every field and for signed fields' minimum; the minimum of von Mises (and of other convex fields) can lie between the ends and is not searched for.
