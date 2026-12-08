# search_host: the Search workbench as an HTML window

`--gpu-search-html [folder]` (and `--selftest [report]`), started by the dashboard's Search tile as a process of its own
(`EditorKind::Search.own_window()`, `Dashboard::launch`; `gpu_viewer/window/launch.rs::run_workbench` calls `run`, as for Taper;
the tile, Shift-click and Recents pass an optional folder). Decision: `docs/adr/ADR-027-search-html-window.md` (supersedes
ADR-026; the egui page was removed in P4); the window, runtime choice and shared page files are `html_kit` (ADR-030). Windows uses WebView2, macOS the system WebKit; elsewhere
`run` returns an error and everything but `window.rs` still compiles and is tested.

## Map

- `model.rs`: `Document` -> JSON. `Actions` numbers every `UiAction` of one snapshot. UTF-16 conversion of byte match
  ranges (`utf16_marks`): JavaScript indexes strings in UTF-16 units, Rust in bytes.
- `bridge.rs`: `Bridge` wraps `SearchSession` (not `Send`; it stays on the window's main thread). `tick()` polls the
  session and returns the messages to send (`rows`, `text`, `snap`); `handle(msg)` applies one page message
  (`ready`, `act`, `row`, `field`, `card`, `key`, `theme`, `layout`). Headless; every behaviour is tested in `bridge.rs`.
- `window.rs`: winit + wry. 100 ms timer calls `tick` (this is the live per-file progress); page messages call
  `handle` then `tick` at once; sends the palette (`pal`) on change; `--selftest` driver.
- `ui/`: `index.html`, `style.css` (port of the mockup's CSS, colours only through variables set from `pal`),
  `app.js` (renders snapshots, no search logic), `pop.js` (P3 furniture, below). Embedded by `ui.rs`.

## Protocol

Program -> page: `pal` (palette), `init {selftest, layout}`, `rows {mode: reset|append, from, rows}`, `text {id, content,
marks}`, `snap {...document, g, status, title}`. Page -> program: `ready`, `act {g, i}`, `row {i, what}`,
`field {id, text}`, `card {index, text}`, `layout {layout|null}`, `key {key, ctrl, shift}`, `theme {dark}`, `selftest {ok, lines}`.

## Pitfalls

- **One action table per snapshot generation.** A click carries the generation it was drawn from; the bridge keeps the
  last `TABLES_KEPT` tables. Never put a `UiAction` number into anything that outlives a snapshot.
- **The bridge keeps row *keys* (print hash, select, open), not `Arc<Vec<DocRow>>`.** Holding the Arc would make the
  session's `RowsCache` deep-copy every row on each append (`Arc::make_mut`). Row changes are diffed on the keys.
- **Set an input's value from a snapshot only when it is not focused**, else typing races the 100 ms echo.
- **Do not rebuild DOM per snapshot.** `put()` in `app.js` skips unchanged HTML; the feed and the preview text are
  virtualised (fixed card height 120 px, line height 19.2 px: keep them in step with `style.css`).
- **A disabled entry still takes the click** and shows its `reason` (the egui page did the same).
- Palette colours are base variables only; derived ones (`--soft`, `--mark`, glow, primary gradient) are CSS
  `color-mix` of them, so themes and the circadian palette apply. Fixed colours are allowed only for the file-type
  tiles (categorical).
- Selftest uses `SearchSession::open_scratch` (no settings file read or written, no report).
- **P2 page parts and their sources.** Relevance ring: the cell of the column titled `Relevance` (only with the
  `neural-search` feature; without it cards have no ring). Narrow row: `sidebar.narrow.sections`, one button per section
  opening a menu of its options with counts (`menuItems('facet:k')`); `DocSlider`s are not drawn because Search has none.
  Sort menu: `table.columns[].sort` (`sorted` true = ascending). Related list: `detail.related` dock items. Minimap: one
  tick per line with a mark, built from the text message's marks.
- `detail.matches.current` is already one-based; the page shows it as is. The current match is the mark on line
  `detail.scrollToLine`.
- Set `#pvH`'s height before `scrollTop` on `#pvDoc`, or the browser clamps the scroll to 0 (the match was not scrolled
  into view on first paint in P1).
- **P3 page parts and their sources** (`ui/pop.js`, a classic script after `app.js` sharing its globals; `app.js` calls
  `paintFurniture(snap)`). Header popovers: `data-pop` buttons; Presets (`sidebar.presets` plus recent searches), index
  (`sidebar.index*`), Help (the Find / Exclude `help` guides, "Use" puts an example in the field), and `panel:Options|Report|
  Projects` from `snap.panels` (Options tabs are the cards by title; a panel's inputs are persistent rows). Value card:
  `snap.valueCard` (a typed setting or a preset name) in a `<dialog>`, typing sends `card`, Apply / Cancel are the
  snapshot's actions. File-types modal: `snap.modal`. Status strip: `snap.ribbon`. Right-click menu: `snap.contextMenu`
  (the page selects the row first, then asks for the menu). Movable cards: grip drag to a side, splitter, double-click
  to reset; the page sends `layout`, the bridge stores it in `display.json` (`DisplaySettings.page_layout`, the entry the
  egui page used) and `init` carries it back; the self test and unit tests do not touch the file
  (`Bridge::with_stored_layout` is window only).
- **NumberFlow** is the one vendored copy in `app-tui/src/html_kit/ui/` (`ui::asset` falls back to `html_kit::assets`).
  `flow(key, text)` turns a host string (`18,402`, `41.3s`; not `1m 20s`) into a placeholder, `mountFlows` swaps in the
  persistent `<number-flow>` of that key (`numberSuffix` is the unit; printed digits are `el._data.valueAsString`),
  updates are throttled to one per 350 ms. Used for the stats strip, the Narrow "shown of total" and the match counter;
  never for anything that changes per keystroke.
- **`Document::stats` is filled while a search runs too** ("Files with matches so far", "Matching lines"), so the strip
  shows live counts; `Export ▾` only opens the Report popover (the only export action besides per-file `ExportHits`).
- **The self test slows reads on purpose**: `search_core::orchestrator::set_read_pause_ms(700)` (`window.rs`), so a file
  is observably in flight on a six-file corpus; it asserts the file is listed in the capsule (live per-file progress is a
  hard requirement). The pause is process-wide and is never set outside `--selftest`.
- The self test (35 checks on macOS) also drives the Options popover and tabs, the value card (Apply stores, Cancel
  discards), Help, the file-types modal, the context menu, the layout reset and the NumberFlow digits.
- **`ready` is sent at the end of `pop.js`, not `app.js`.** The program answers `ready` with `init` (which calls `applyLayout`, defined in `pop.js`) and a snapshot; sent from `app.js` the answer could arrive before `pop.js` had loaded (suspected cause of the P3 Windows self test timing out with "no result from the page within 120 s"). Page script errors are forwarded as a failing `selftest` message so a CI log names them.
- **Windows evidence:** `.github/workflows/search-html-windows.yml` builds `app-tui` release on hosted Windows and runs
  `--gpu-search-html --selftest` in WebView2 (one job, installed runtime; pattern of `taper-surface-windows.yml`). Read its
  log before changing an assertion: hosted-runner WebView2 differs from a desktop (animations, timing).
