# Pressure Vessel workbench redesign (HTML window)

Status: built 2026-12-12 (one branch). Decision: `docs/adr/ADR-035-pressure-vessel-html-window.md`. Audit that fixed the
inventory: Pressure Vessel read-only audit at `main b507760` (ids VE-01..49, findings 1-13).

Request (owner, 2026-12-07 and 2026-12-12): move every remaining workbench to the HTML window design, add features that
clearly help, optimize; no feature removed.

Platform: an HTML page in a system web view (ADR-025/027/028/030). `app-tui/src/pressure_host/` (page, window, tests)
over `page_host` over the one backend, `editor::vessel::VesselSession`, started with
`--gpu-pressure-vessel-html [case]` (the dashboard tile starts that process). No mechanics in JavaScript. Layout mockup:
`.audit/pressure-vessel-workbench-modern-mockup.html`.

Layout: header (title, chips, Undo / Redo / Save / Export report, File / Edit / Tools menus, Help, theme), three steps
(1 Inputs, 2 Results, 3 Report), three panes. Left: one input card per form section. Centre: the 3D vessel or the line
run, with the through-wall plots under it. Right: the verdict as the hero, then the result cards.

## Every feature stays: inventory

| Id | Feature | Where it is now |
|---|---|---|
| VE-01..06 | OD, wall, corrosion, mill undertolerance, internal and external pressure | Left pane edit boxes |
| VE-07 | End condition | cycle button; Tools > End condition |
| VE-08..10 | Required MS, unsupported length, temperature differential | edit boxes |
| VE-11 | Code component | cycle button; Tools > Code component |
| VE-12..17 | Head radii, allowable stress, joint efficiency, design pressure | edit boxes |
| VE-18..20 | Material list and search, add a material, custom material travels with the case | value card (modal); Tools > Material |
| VE-21..24 | Requirement rows, material class, allowables, neutral seed hint | left pane cards |
| VE-25 | Line run on / off | Tools > Line run |
| VE-26..30 | Run fields, supports, point loads, load cases, segment and bound | left pane cards; case pills over the run |
| VE-31..36 | Result, failure checks, minimum wall, through-wall numbers, code check, drawing card | right pane cards |
| VE-37 | Minimum wall by requirement | right pane table; editable on the line run view |
| VE-38..41 | Tube, Governing, Segment bound, Reactions | right pane cards |
| VE-42 | Line run view | centre pane: pills, to-scale run with margin curve, table, bound table, note |
| VE-43 | 3D picture, five stress fields | 3D view, "Colour by" |
| VE-44, 45 | Tree and ribbon | Removed on purpose: the tree listed what the panes show; ribbon commands are header actions and menus |
| VE-46 | Menus File / Edit / Tools | header menus |
| VE-47 | Export report | header primary button, step 3 dialog |
| VE-48 | Save, Undo / Redo, recovery, save conflict, dirty mark, status line | header, keys, File > Restore / Reload from file, status bar |
| VE-49 | Step states | steps 1..3; Report is done once the case is saved |

## Reachability

`app-tui/src/pressure_host/tests.rs::every_inventory_feature_is_reached_through_the_page` drives the page's bridge over a
real session and fails if any id of VE-01..49 is not reached. `--selftest` drives the real page. VE-44 and VE-45 are the
documented removals.

## Added

- **Field tooltips** on every input row.
- **File > Reload from file**: the way out of a save conflict.
- **Report dialog**: read the report before exporting it.

No new analysis feature: the report export already existed, and the US/SI, sensitivity and A/B features belong to the
shared `html_kit` pass.

## Findings fixed with the port

| Finding | Fix |
|---|---|
| 1 stale comments naming deleted heads | rewritten |
| 2 open / Undo recomputed once per number (15 times) | set every field, recompute once |
| 3 Rust enum names shown to users | `Display` for the geometry, pressure and requirement errors |
| 4 a second window's added material was overwritten | adding merges with the file on disk |
| 5 a material leaked on every open / undo | interned: equal materials are leaked once |
| 6 a refused value closed the prompt and lost the text | the prompt stays with the reason |
| 7, 8 `unwrap` on the allowance; "No wall up to" for a radius | removed; "No outer radius up to" |
| 9 dead compile-time list | `NumberTarget::ALL` and a test |
| 10 US customary units only | kept; unit choice is the shared pass's decision |
| 11 negative pressure, efficiency above one accepted | refused with the reason (`NumberTarget::reject`) |
| 12 colliding tree ids | the tree is gone |
| 13 missing tests | library merge, recompute once, kept prompt, Escape order |

## Measured

Measured on the development Mac, release profile (`VESSEL_DUMP=/tmp/vessel.json cargo test --release -p app-tui --lib dump_the_vessel_messages -- --ignored --nocapture`).

| What | Figure |
|---|---|
| Open the session and the first messages | 13.2 ms |
| Typed edit to its new snapshot (slowest of 4, 3D view) | 1.65 ms |
| Typed edit to its new snapshot (line run on) | 4.22 ms |
| Snapshot message | 29.2 KB (38.3 KB with line run) |
| Scene message (3D vessel) | 289.8 KB |
