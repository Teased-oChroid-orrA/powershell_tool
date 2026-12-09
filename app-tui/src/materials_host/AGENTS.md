# materials_host: the Material Lookup workbench as an HTML window

`--gpu-materials-html` (and `--selftest [report]`). Decision: `docs/adr/ADR-032-materials-html-window.md`; the inventory
(ML-01..15) and what each became: `docs/materials-workbench-redesign.md`. The window, the runtime choice and the shared
page files are `html_kit` (ADR-030, read `html_kit/AGENTS.md`).

## Map

- `session.rs`: `MaterialsSession` = the shared `toolboxes::material_lookup::MaterialLookupState` + what the page draws as
  JSON: `rows()` (one array per listed material), `snapshot()` (choices with counts, chips, highlight, marks, the detail
  card, the status), `property_grid`, `compare_grid`, `export_to`. Every filter, sort, count, value, decimal, best-of-row
  mark and the report text is `material_lookup::model`'s; never format a material value here that the model formats
  differently.
- `bridge.rs`: the messages (listed in its header). `tick()` sends `rows` only when the list changed and `snap` only when the
  snapshot did; `reset()` (page `ready`) sends everything again.
- `window.rs`: `Spec` (no poll timer: nothing runs in the background) + `Workbench`. `export` is answered here: it owns the
  save dialog; a self test writes into its scratch folder.
- `ui/index.html`, `ui/style.css`, `ui/app.js`: three panes, two steps, the windowed table, the self test.
- `tests.rs`: `ml01_...` to `ml15_...` walk the inventory ids through the bridge; `check_page`; the page/bridge vocabulary
  test. A new feature needs an id in the design doc and a test.

## Pitfalls

- **A marked material that the filter has hidden** can only be unmarked (`toggle_mark_at`), never marked: the highlight
  cannot move to a row that is not listed.
- **The table is windowed** (`ROW_H` = 46 px in `app.js`, matching `.trow{height:46px}` in the CSS): change both together.
- **A slider being dragged keeps its own thumb** (the snapshot would move it under the finger); the other sliders follow.
- **No `Authoring`, no `page_host`**: this page has no inputs, undo or 3D picture. Do not route it through them.
- The catalog is MIL-HDBK-5J in US units; there is no unit switch (shared unit policy).
