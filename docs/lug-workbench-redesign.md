# Lug Analysis workbench redesign (HTML window)

Status: built 2026-12-08 (one branch, P1-P3). Decision: `docs/adr/ADR-032-lug-html-window.md`. Audit that fixed the
inventory: Lug Analysis read-only audit at `main b507760` (ids LU-01..56; findings 1-6 below).

Request (owner, 2026-12-07): move the remaining workbenches to the HTML window design (Taper, Search, Bushing,
Eccentric); no feature removed.

Platform: an HTML page in a system web view (ADR-025/027/028/030). `app-tui/src/lug_host/` (page, window, tests) over
`page_host` (the snapshot and the bridge shared with Bushing and Eccentric) over the one backend,
`editor::lug::LugSession`, started with `--gpu-lug-html [case]` (the dashboard tile starts that process;
`EditorKind::Lug.own_window()`). No engineering logic in JavaScript, no solver change. Page files shared with the others:
`html_kit/ui/{panes.js,panes.css,view.js}`; Lug's own: `lug_host/ui/{index.html,app.js}`.

Layout: header (title, chips, Undo / Redo / Save / Export report, File / Edit / Tools menus, Help, theme), three panes.
Left: the input cards (Lug Geometry, Material, Bushing, Pin, Load; the Advanced settings fold ends the Load card). Centre:
the lug on its finite-element mesh, contoured by the kernel's field (colour-by on the legend) or coloured by part with a
key until the field arrives or on the legacy solver; a drawer under it holds the bore-profile and load-travel plots. Right:
the verdict hero (PASS / REVIEW / FAIL, `current` / `stale`), a bar per margin, one stat per check, then the result cards.

## Every feature stays: inventory

| Id | Feature | Where it is now |
|---|---|---|
| LU-01, 02, 06, 07 | Hole dia, width, thickness, model length | Left pane, cards "Lug Geometry"; edit box (unit beside it) |
| LU-03..05 | Head shape (round / custom), edge distance, head corner radius | Head Shape cycle; the two numbers show only for a custom head |
| LU-08 | Lug material picker | Row "Lug Material" opens the material card (modal) |
| LU-09..13 | Bushing on/off, ID, interference, fit friction, material | Card "Bushing": switch row; four rows when on; picker card for the material |
| LU-14..19 | Pin body, pin dia, pin friction, load, load angle, temperature change | Cards "Pin" and "Load" |
| LU-20 | Advanced settings | Fold row at the end of the Load card (showing rows is not an edit) |
| LU-21, 22 | Mesh density cycle, elements around (override; the next density click clears it) | Advanced rows |
| LU-23, 24 | Max growth, first layer aspect | Advanced rows |
| LU-25 | Contact refinement | Advanced row (switch) |
| LU-26 | Mesh size test (runs with a live clock, then applies the recommendation for exactly these inputs) | Advanced row; Tools menu |
| LU-27..31 | Solver, plastic limit load, flow rule (+ elongation), ultimate model (+ failure strain), second order | Advanced rows "Analysis" |
| LU-32 | Pin bending (+ clevis offset, pin-strength picker, Fty and Fsu overrides) | Advanced rows |
| LU-33 | Typed edit rules | The page's edit box sends characters to the session's own prompt as keys: same characters, 40 limit, clamps, one undo step, "not changed: v is out of range" and no undo step when the model refuses, equal value is no edit |
| LU-34 | Material picker value card | Search box, 12 shown, current first, "N more", Esc / Close |
| LU-35, 56 | Result and verdict, status line | Verdict hero + bars + stats; status bar and chip carry the same word and lowest margin |
| LU-36..43 | Contact, Stress, Ultimate (plastic), Ultimate (finite strain), Bushing and fit, Pin bending, Solver comparison, Notes | Result cards under the hero |
| LU-44, 45 | Bore profile, load-travel curve | Tables (folded cards) and plots in the drawer under the picture |
| LU-46, 47 | Model card, Drawing card | Result cards |
| LU-48 | Error line for inputs the solver refuses; running indicator | Verdict card ("Cannot analyse: ..."), status text, chip "analysing" |
| LU-49 | Picture: kernel field (three fields), parts + key, front view, empty on invalid inputs | Centre pane (`view.js`), legend cycles the field |
| LU-50 | Tree | Not drawn: the cards are the list |
| LU-51 | Ribbon groups, Export report only with a current run | Header actions and Tools menu; a disabled one still takes the click and says why |
| LU-52 | Menus and context menu | Header menus File / Edit / Tools (the context menu is Tools) |
| LU-53 | Export report | Header action, File menu; writes `<case>.report.txt` |
| LU-54 | Save, Undo / Redo, recovery, save conflict, dirty mark | Header, Ctrl/Cmd+S / Z / Shift+Z; recovery is the bridge's (below) |
| LU-55 | Step states | Removed: no steps (inputs, run and results are one screen) |

## Reachability: where each id is proved

Reachable means a test drives the id through the page's bridge (`page_host::Bridge` over a real `LugSession`: the snapshot
the page paints, and the messages it sends back) or, where marked, through the session or the page's own self test. Tests:
`lug_host/tests.rs` (host) and `gpu_viewer/editor/lug/tests.rs` (session).

| Ids | Proved by |
|---|---|
| (page) | host `the_page_assets_...`, `the_first_tick_...` (snapshot, picture message, unique card ids, quiet tick, reload) |
| LU-33 | host `lu33_...`; session `a_typed_value_reaches_the_solver_and_undo_returns` |
| LU-01..07, 09..19 | host `lu01_to_lu19_...` (typed values, clamps, custom head rows, bushing rows, pin body cycle, tooltips) |
| LU-08, 13, 32, 34 | host `lu08_lu13_lu32_lu34_...` (search, pick, undo, Esc, Close; three pickers) |
| LU-20..32 | host `lu20_to_lu32_...` (fold, every cycle, switch and number, the out-of-range status of Fty / Fsu) |
| LU-26 | host `lu26_...` (a test starts, no second one); session `the_mesh_test_row_applies_...` (apply, stale text, failure text) |
| LU-35..38, 43..47, 53, 56 | host `lu35_to_lu49_...` (hero, bars, cards, folded tables, plots, export, stale / current) |
| LU-40..42 | host `lu36_to_lu42_...` (bushing, pin bending, comparison; the legacy solver keeps the parts picture) |
| LU-39 | host `lu39_...` |
| LU-48 | host `lu48_...` |
| LU-49 | host `the_first_tick_...` (parts key), `lu35_...` (field, three fields on the legend), `lu36_...` (legacy: parts) |
| LU-51..54 | host `lu51_to_lu54_...` (menus with reasons, Tools entry, recovery written and restored, Save, Ctrl+S, conflict refusal) |
| LU-50, 55 | removed on purpose: no tree, no steps (the first-tick test checks the page gets neither) |

## Findings fixed with the port

1. Recovery had no HTML counterpart: the native window wrote `<case>.recovery.json` every 30 s when dirty and offered
   "Restore recovery snapshot"; the HTML hosts did neither. `page_host::Bridge` now does both for every workbench on it
   (Bushing and Eccentric too), tested in `lu51_...`.
2. Two cards had the id `lug-bushing` (the input section and the result card): the result card is `lug-bushing-fit`, and a
   test checks that ids are unique.
3. Dead code: the egui chrome of the session (`LugAct::Step`, tree, ribbon, step state, `all_pass`), the native window test
   and snapshot test of the Lug window.
4. Tests for the audit's gaps: the out-of-range status of Fty / Fsu, a refused value is no undo step, stale answers, the
   stale mesh-test text.

## Open

- Audit finding 1 (one `by_label` / `switches` helper for `lug/file.rs`, `preload/file.rs`, `fastener/file.rs`) and 2 (one
  material picker for Lug, Preload, Pressure Vessel and Eccentric): Preload and Pressure Vessel are other sessions' ports;
  the picker copies go when they move.
- Finding 5: the kernel path (`FeaLug`) has no cooperative cancel (only the legacy `bracket::try_run` does); a superseded
  job runs to the end and its answer is dropped (documented contract), not a defect.
- Finding 6: units are US customary only (ksi / in / lbf / psi are fixed in the cards): shared unit policy, product decision.
- Failure Strain and Elongation display percent but are typed as fractions (`0.2` gives `20.0 %`).
