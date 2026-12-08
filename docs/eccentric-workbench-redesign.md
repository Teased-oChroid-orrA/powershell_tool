# Eccentric Bushing workbench redesign (HTML window)

Status: built 2026-12-08 (one branch, P1-P3). Decision: `docs/adr/ADR-031-eccentric-html-window.md`. Audit that fixed the
inventory: Eccentric Bushing read-only audit at `main b507760` (ids EC-01..47; findings 1-5 and 8 fixed here, 6 and 7 are
product decisions, see "Open").

Request (owner, 2026-12-07): move the remaining workbenches to the HTML window design (Taper, Search, Bushing); no feature
removed.

Platform: an HTML page in a system web view (ADR-025/027/028/030). `app-tui/src/eccentric_host/` (page, window, tests) over
`page_host` (the snapshot and the bridge shared with Bushing) over the one backend, `editor::eccentric::EccentricSession`,
started with `--gpu-eccentric-html [case]` (the dashboard tile starts that process; `EditorKind::Eccentric.own_window()`).
No engineering logic in JavaScript, no solver change. The page files shared with Bushing are `html_kit/ui/{panes.js,
panes.css,view.js}`; Eccentric's own are `eccentric_host/ui/{index.html,app.js}`.

Layout: header (title, chips, Undo / Redo / Save / Analyse, File / Edit / Analysis menus, Help, theme), two steps (1 Inputs,
2 Analysis), three panes. Left: the input cards. Centre: the 3D picture with a switch between the picture of the inputs and
the solved model, colour-by choice for the solved model, the View popover, and a drawer for the interface-pressure
profile. Right: the spin check as the hero, then the Analyses card (runs, exports, profile switch) and the result cards.

## Every feature stays: inventory

| Id | Feature | Where it is now |
|---|---|---|
| EC-01 | Offset e | Left pane, card "Eccentricity": edit box (unit beside it); clamp `>= 0` by `commit_number` |
| EC-02 | Load angle | same card; wraps into 0..360 |
| EC-03 | Boss OD / Bore | card "Housing and pin"; `>= 1.5` |
| EC-04 | Pin clearance | same card |
| EC-05 | Pin friction | same card; 0..2 |
| EC-06 | Advanced settings fold | "Advanced settings" toggle button in the left pane; the switches work open or shut |
| EC-07..12 | Axial condition, Housing, Pin modulus, Pin Poisson, Capacity basis, Direct spin check | Advanced rows: cycle buttons and edit boxes |
| EC-13 | Typed number rules | The page's edit box sends the characters to the session's own prompt as keys, so the same rules apply (`0-9 . - + e E`, 40 characters, a non-number keeps the value and says so in the status line) |
| EC-14 | From the Bushing case (read-only) | Left pane card of the same name (note, case file and saved age, bore, ID, interference, friction, length, pin load, materials, edge distance, minimum wall) |
| EC-15 | Choose the Bushing case | "Choose the Bushing case" button opens the value card (modal): sibling `*.json` Bushing cases, current marked, "Other file" path, Use that file, Close, Esc |
| EC-16 / 17 | Reload the Bushing case / Edit it in the Bushing workbench | buttons in the same card (Edit starts a Bushing window process) |
| EC-18 | Auto-reload when the Bushing case changes on disk | 100 ms host poll -> `watch()`, status text; no overwrite while dirty |
| EC-19 | Edit in the FEA workbench | File menu; the chip "linked to the FEA Workbench" shows while a link exists |
| EC-20 | Analyse | Header primary button (Ctrl/Cmd+Enter), Analyses card chip |
| EC-21..23 | Maximum offset, Maximum load, Sweep | Analyses card chips, Analysis menu |
| EC-24 | Cancel | The header primary button turns into Cancel while a run is on (Esc); also on the Run card |
| EC-25 | Accept verified bracket | Run card, only when verified on the selected basis |
| EC-26 | Run card | Task, seconds, progress, solves done, queue, live bracket bar (`bracket` renderer), answer ranges |
| EC-27 | Spin check | Hero (HOLDS / SPINS / THIN WALL / NO SPIN TORQUE, margin, `current` / `stale`) + card of numbers; the picture switch is a header of the centre pane |
| EC-28 | Interface pressure profile | Plot in the drawer under the picture (switch: Analyses card, "Pressure profile") |
| EC-29..31 | Maximum offset, Maximum load, Margin sweep cards | right pane; the sweep is a bar chart; each marks stale |
| EC-32 | Earlier analyses | right pane (6, with points against the latest) |
| EC-33 / 34 | Start note, Basis note | right pane |
| EC-35 | Report, CSV, FE fields (.vtu) | Analyses card chips, File menu; the `.vtu` is written only for the run that was asked for (finding 1) |
| EC-36 | Pressure profile toggle | Analyses card chip (pressed state) |
| EC-37..40 | Picture of the inputs, solved model, key labels, read-only picture | Centre pane (`view.js`: orbit, zoom, pan, mesh edges, styles); the solved model opens at true size |
| EC-41 | Tree | Not drawn: the left pane's cards and the right pane's cards are the same list (rows with tones) |
| EC-42 | Ribbon groups with reasons | Header actions, menus, chips; a disabled one still takes the click and says why |
| EC-43 / 45 | Menus File / Edit / Analysis, context menu | Header menus (`menus()` of the session) |
| EC-44 | Step bar Todo / Done | Steps 1 and 2 |
| EC-46 | Undo / Redo, Save with conflict refusal, recovery, dirty mark | Header, Ctrl/Cmd+Z, Shift, Y, S; the session's own recovery file |
| EC-47 | Status line, Esc cancels | Status bar |

## Findings fixed with the port

1. `.vtu` export leak: the request is consumed by the next analysis to finish and cleared by Cancel and when nothing starts
   (`eccentric/mod.rs`, test `export_fields_request_does_not_leak`).
2. Template by position: `fea_problem::templates::by_name(BUSHED_LUG)` replaces `templates().remove(4)` here and in Bushing.
3. Error text: "The maximum offset failed: ..." instead of the `Debug` form of the task.
4. One `authoring::slug` instead of six copies.
5. `CLAUDE.md` row about case hand-off.
8. Tests: case file changing while dirty, a case path outside the folder, typed `1e`.

## Open

- Case change has no undo (audit finding 6) and units are US customary only (finding 7): product decisions, unchanged.
- The solved model draws the `.vtu` fields; the picture of the inputs uses the Taper-style 3D view without picking
  (EC-40 is read-only by design).
