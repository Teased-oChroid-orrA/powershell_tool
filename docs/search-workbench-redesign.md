# Search workbench redesign (mockup B)

Status: built 2026-12-06 in the native egui window. Visual spec: `.audit/search-workbench-modern-mockup-b.html`
(approved by the owner; the start page is the part they liked most). Decision to stay native: ADR-026.

## What changed

| Before | Now |
|---|---|
| Left rail (recents, index card, narrowing) plus a bar and a table | One scrolling page: header pills, spotlight card, then the results |
| Find bar with chips for reading and match mode | Start page: headline, spotlight card (Find, reading Auto / Words / Sentence, guide, Search / Stop, folder with Browse, `+ Indexed folders`, match mode, switches, Exclude row), cards for Recent searches, Presets and Fast index |
| Table rows | Result cards: type tile, name, cue pill, folder, up to two matching lines with the matched words marked, matches / size / modified, relevance ring |
| Progress card | Run capsule (floating, bottom centre) with a thin line along the page top |
| Rail narrowing | Facet menus (file type, folder, modified, text quality) with counts, "shown of total" and Clear |

After the first run the start headline and the three cards go away; the spotlight card stays, compact. A stats strip
(files with matches, matching lines, files checked, time) carries the summary line and Open report.

## Every feature stays

Recent searches (apply, remove, clear), presets (apply, delete, save), index state and actions (Build / update, Stop,
Verify content), Options / Report / Projects popovers, the Exclude row and its scope, suggestion pills and badge,
guide popovers, notices (stale index, proximity widening, errors), insight card, relevance feedback, typo corrections,
sort, name filter, narrowing chips, preview card (actions, signals, notes, related files, selectable text, match
navigation, minimap), movable cards (grip, splitter, double-click reset, stored `PageLayout`), the status strip.

## Progress requirement

The capsule shows the headline, rate / time left / elapsed, metrics, Stop and **every** file still being read with
its own status (`DocProgress::active`); the ticker repaint (100 ms) keeps it live. Index builds use the same capsule
with `CancelIndex`.

## Structure

- `search/view.rs` fills `Document` / `DocSidebar` (new: `idle`, `presets`, `save_preset`, `index_actions`,
  `index_files`, `index_building`, `also_indexed`; `DocRow::snippets`; `Document::reading`, `Document::matching`).
- `gui/document/search.rs` is the page (header, start page, stats strip, facet row, dropdowns, result cards).
- `gui/document/search/feed.rs` is the result feed card, a result card and the run capsule.
- Materials and Stackup keep the shared `Document` drawing path.

## Verification

Unit and window-input tests in `editor/search/tests.rs`, `window/tests/search_materials.rs` and `feed.rs`; ignored
snapshot test `search_snapshot` (idle dark / light / narrow, results, running with the capsule, cues, light).

## HTML window (ADR-027, supersedes ADR-026), in progress

Owner decision 2026-12-06: the native egui page did not look like mockup B, so Search moves to an HTML window like
Taper Surface (`app-tui/src/search_host/`, `--gpu-search-html [folder]`; `docs/adr/ADR-027-search-html-window.md`). The
`SearchSession`, `SearchAct` and `Document` stay the one backend; the page only draws snapshots. Phases: P1 shell,
start page, Find / Search / Stop, folder, run capsule (done: the `--selftest` driver passes on macOS WebKit); P2 result
feed (relevance ring, match counts), stats strip, Narrow facets, sort menu, preview related list, minimap and
current-match mark (done; selftest checks them in the real window; Windows by CI only); P3 header popovers (Presets, Projects, Options, Report, Help, index), NumberFlow counters, typed-value card, types modal,
context menu, status strip, insight card, movable cards (done on macOS: 35 self test checks; the Windows `window` job is the
Windows evidence; Exclude row details and notice polish not yet compared pixel by pixel with the mockup); P4 dashboard tile opens the window, the native page and parked tab go, docs rewritten. Until P4 the
egui Search page above still works and is the reference for every feature.
