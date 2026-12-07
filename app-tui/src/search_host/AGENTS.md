# search_host: the Search workbench as an HTML window

`--gpu-search-html [folder]` (and `--selftest [report]`). Decision: `docs/adr/ADR-027-search-html-window.md` (supersedes
ADR-026); host pattern copied from `taper_host` (ADR-025). Windows uses WebView2, macOS the system WebKit; elsewhere
`run` returns an error and everything but `window.rs` still compiles and is tested.

## Map

- `model.rs`: `Document` -> JSON. `Actions` numbers every `UiAction` of one snapshot. UTF-16 conversion of byte match
  ranges (`utf16_marks`): JavaScript indexes strings in UTF-16 units, Rust in bytes.
- `bridge.rs`: `Bridge` wraps `SearchSession` (not `Send`; it stays on the window's main thread). `tick()` polls the
  session and returns the messages to send (`rows`, `text`, `snap`); `handle(msg)` applies one page message
  (`ready`, `act`, `row`, `field`, `card`, `key`, `theme`). Headless; every behaviour is tested in `bridge.rs`.
- `window.rs`: winit + wry. 100 ms timer calls `tick` (this is the live per-file progress); page messages call
  `handle` then `tick` at once; sends the palette (`pal`) on change; `--selftest` driver.
- `ui/`: `index.html`, `style.css` (port of the mockup's CSS, colours only through variables set from `pal`),
  `app.js` (renders snapshots, no search logic). Embedded by `ui.rs`.

## Protocol

Program -> page: `pal` (palette), `init {selftest}`, `rows {mode: reset|append, from, rows}`, `text {id, content,
marks}`, `snap {...document, g, status, title}`. Page -> program: `ready`, `act {g, i}`, `row {i, what}`,
`field {id, text}`, `card {index, text}`, `key {key, ctrl, shift}`, `theme {dark}`, `selftest {ok, lines}`.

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
- **Windows evidence:** `.github/workflows/search-html-windows.yml` builds `app-tui` release on hosted Windows and runs
  `--gpu-search-html --selftest` in WebView2 (one job, installed runtime; pattern of `taper-surface-windows.yml`). Read its
  log before changing an assertion: hosted-runner WebView2 differs from a desktop (animations, timing).
