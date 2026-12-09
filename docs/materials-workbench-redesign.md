# Material Lookup workbench redesign (HTML window)

Status: built 2026-12-08 (one branch, P1-P3). Decision: `docs/adr/ADR-032-materials-html-window.md`. Audit that fixed the
inventory: Material Lookup read-only audit at `main b507760` (ids ML-01..15; findings 1-7 fixed here, 8 is the shared unit
policy, see "Open").

Request (owner, 2026-12-07): move the remaining workbenches to the HTML window design (Taper, Search, Bushing, Eccentric);
no feature removed.

Platform: an HTML page in a system web view (ADR-025/027/028/030). `app-tui/src/materials_host/` (page, window, tests)
over `MaterialsSession`, which is the shared `MaterialLookupState` (`toolboxes/material_lookup`, also the Lug picker's, the
Thread Workbench's, the solid editor's materials card and the terminal FEA Workbench's browser) plus the JSON the page
draws. Started with `--gpu-materials-html` (the dashboard tile starts that process; `EditorKind::Materials.own_window()`).
No file, no solver, no engineering logic in JavaScript. Unlike Bushing and Eccentric it does not use `page_host` (that is
the snapshot of an `Authoring` case editor with inputs, undo and a 3D picture; this workbench has none of them): the
bridge is `materials_host/bridge.rs`, about a hundred lines.

Layout: header (title, count chip, Refine, Export report, Help, theme), two steps (1 Browse, 2 Compare), three panes. Left:
the Refine rail (basis, form, property limits, group, each with the count it would show). Centre: the search box with the
sort choice, one chip per active choice, the virtualised table, the compare basket. Right: the highlighted material's
property grid, or the comparison of the marked ones. Below 1080 px the rail folds behind the Refine button.

## Every feature stays: inventory

| Id | Feature | Where it is now |
|---|---|---|
| ML-01 | Search box (alloy, temper, form, spec, table; best match first; Esc clears) | Search box above the table (`search`, `clearSearch`, `esc`); a new text starts at the best match |
| ML-02 | Basis A / B / S / any | Three pills in the rail; the chosen one again goes back to any (`basis`) |
| ML-03 | Group rail with counts, short names | Group list in the rail, one choice (`group`); the full name is the row's tooltip and the table's second line |
| ML-04 | Form multi-select with counts | Seven check rows in the rail (`form`) |
| ML-05 | Property limits (Fty, density, Fty/density), clear each | Three sliders (`floor`; the free end sends an empty text), a x per limit (`clearFloor`) |
| ML-06 | Clear all choices (keeps text and sort) | "Clear all" in the rail head (`clearFacets`) |
| ML-07 | Result chips | One chip per choice above the table, its x takes that choice back |
| ML-08 | Table: ~1,400 rows, 8 columns, 7 sort keys, second click reverses, mark badge, box, double click | Windowed list (only the rows on screen are built); header click (`sort`); the Sort choice also offers E / density; row box and double click post `mark` |
| ML-09 | Detail grid of the highlighted row | Right pane, Properties (`MaterialsSession::snapshot` -> `detail`), handbook facts or the curated solver values |
| ML-10 | Compare grid, best-of-row stars | Right pane, Compare; stars from `model::compare_rows` |
| ML-11 | Basket (4 slots, remove one, clear, Compare toggle) | Strip under the table; a slot's x, "Clear marks", "Compare" |
| ML-12 | Export report (txt), Ctrl+E | "Export report" (header, Compare pane), Ctrl/Cmd+E: a save dialog (the window owns it), the status line says where it went |
| ML-13 | Keys: Up/Down, Enter, Esc, Ctrl+E | The page posts `move`, `markCurrent`, `esc`, `export`; also PageUp/PageDown/Home/End, `/` and Ctrl/Cmd+F go to the search |
| ML-14 | Ribbon Browse / Compare, tree, menus, context menu, step states, stats, status line | Two steps (Compare is done at two marks), count chip, status line. The tree, menus and context menu were native-window chrome for the same actions; every action has a visible button or a key now |
| ML-15 | Responsive: rail hidden < 860 px, basket hidden < 340 px | The window cannot be narrower than 860 px; below 1080 px the rail is behind the Refine button. The basket wraps and never hides |

## Fixed on the way (audit findings)

1. **Report CSV columns** (`model::report_text`): the group name has commas for the beta titanium alloys, so those rows had an
   extra column. Name and group are CSV-quoted now (a name with a comma is no longer rewritten with `;`). Tests:
   `the_report_quotes_group_names_with_commas...`, `every_report_row_of_the_whole_catalog_has_seven_columns...`.
2. **E in the report** printed `0` for a missing value; it prints `-` like the other values (same test).
3. **Mark by index** re-implemented around the cursor in the window: `MaterialLookupState::toggle_mark_at`
   (test `toggle_mark_at_marks_a_listed_row_and_unmarks_one_that_is_filtered_out`).
4. **Dummy scene** of the page bench: gone with the egui window.
5. **Export** opened the default text editor on every Ctrl+E and silently overwrote one fixed file: a save dialog now, the
   path in the status line, nothing opened.
6. **Row cache cloned every frame**: the rows are sent once per change of the list (`rows` message), the page builds only
   the visible window.
7. **Missing tests**: Esc with Compare, a stale mark index, marking with nothing listed, the beta report (above).

## Reachability

Each id is walked through the bridge by a test in `materials_host/tests.rs`: `ml01_...` to `ml15_...` (ML-15 checks the page
files: its media query, the Refine button, the window's minimum size), plus `a_loaded_page_gets_the_rows_once...` (the
protocol) and `every_message_the_page_posts_is_one_the_bridge_knows` (the page and the bridge agree on the vocabulary).
`--selftest` drives the real page: search, keys, double click, Compare and its stars, every choice, sort, Export, clear.

## Open

- **Units** (finding 8): the catalog is MIL-HDBK-5J, in ksi, lb/in^3 and in; showing SI is the shared unit-policy decision.
- The page was checked in the built-in browser with a stubbed bridge and by `--selftest` on macOS; the Windows window job
  (`materials-html-windows.yml`) is the Windows evidence.
