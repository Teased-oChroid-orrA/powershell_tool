# Search workbench redesign (mockup B)

Status: built 2026-12-06 as an HTML window (ADR-027, P1-P4 done 2026-12-07); the native egui page it first took was
removed in P4. Visual spec: `.audit/search-workbench-modern-mockup-b.html` (approved by the owner; the start page is
the part they liked most). The first native attempt and why it was dropped: ADR-026 (superseded).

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

- `app-tui/src/gpu_viewer/editor/search/view.rs` fills `Document` / `DocSidebar` (`idle`, `presets`, `save_preset`,
  `index_actions`, `index_files`, `index_building`, `also_indexed`; `DocRow::snippets`; `Document::reading`,
  `Document::matching`): the one backend, `SearchSession`.
- `app-tui/src/search_host/` is the window: `model.rs` (`Document` to JSON, action numbering), `bridge.rs` (session
  tick, page messages), `window.rs` (winit + wry, `--selftest`), `ui/` (`index.html`, `style.css`, `app.js`, `pop.js`).
  Map, protocol and pitfalls: `app-tui/src/search_host/AGENTS.md`.
- The dashboard Search tile starts `app-tui --gpu-search-html [folder]` as a process of its own
  (`EditorKind::own_window`, the same route as Taper Surface).
- Stackup keeps the shared egui `Document` path (`gui/document.rs`); Material Lookup moved to HTML later (ADR-032).

## Verification

- Bridge and model unit tests run everywhere (`cargo test -p app-tui --lib`, `search_host::bridge`, `search_host::model`);
  session tests in `editor/search/tests.rs`.
- `app-tui --gpu-search-html --selftest` drives the real web view (macOS WebKit locally, WebView2 in the
  `search-html-windows` workflow): types, searches, reads the DOM back; it slows reads on purpose so a file is
  observably in flight and asserts the capsule lists it.
- Visual: the page is compared side by side with the mockup in each state (Idle, Running, Finished, No hits).

## HTML window (ADR-027, supersedes ADR-026)

Owner decision 2026-12-06: the native egui page did not look like mockup B, so Search moved to an HTML window like
Taper Surface. The `SearchSession`, `SearchAct` and `Document` stay the one backend; the page only draws snapshots.

- P1: shell, start page, Find / Search / Stop, folder, run capsule.
- P2: result feed (relevance ring, match counts), stats strip, Narrow facets, sort menu, preview related list,
  minimap, current-match mark.
- P3: header popovers (Presets, Projects, Options, Report, Help, index), NumberFlow counters, typed-value card, types
  modal, context menu, status strip, insight card, movable cards.
- P4: the dashboard tile opens the window as its own process; the native page, its parked tab, its tests and test-only
  helpers are gone.
