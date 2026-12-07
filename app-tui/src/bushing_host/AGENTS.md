# bushing_host: the Bushing workbench as an HTML window

`--gpu-bushing-html [case]` (and `--selftest [report]`). Decision: `docs/adr/ADR-028-bushing-html-window.md`; pattern
copied from `search_host` (ADR-027) and `taper_host` (ADR-025). Windows uses WebView2, macOS the system WebKit;
elsewhere `run` returns an error and everything but `window.rs` still compiles and is tested. Inventory (54 ids) and
the approved mockup: `docs/bushing-workbench-redesign.md`, `.audit/bushing-workbench-modern-mockup-c.html`.

## Map

- `model.rs`: `Workbench` + menus + `ValueCard` + status -> JSON (`snapshot`). Reuses `search_host::model::{Actions,
  dock_item, entry, entries, opt, tone}` (made `pub(crate)` for this). Adds the result kinds Bushing uses (verdict,
  figures, stat, bars, plot, table, compare) and `field_kind`: `number|text|pick|cycle|advanced|static` plus `pick`.
- `bridge.rs`: `Bridge` wraps `BushingSession` (not `Send`; stays on the window's main thread). `tick()` polls the
  session and returns a `snap` when the JSON changed; `handle(msg)` applies one page message (`ready`, `act`, `field`,
  `card`, `key`, `theme`). Headless; tested in `bridge.rs`.
- `window.rs`: winit + wry, adapted from `search_host/window.rs` (protocol `bushing://`, `window.__bushing.recv`).
- `ui/`: `index.html`, `style.css` (the mockup's CSS; colours only through variables set from `pal`), `app.js`
  (renders snapshots, no engineering). Embedded by `ui.rs`.

## Protocol

Program -> page: `pal`, `init {selftest}`, `snap {...Workbench, g, title, status, fix, menus, valueCard}`.
Page -> program: `ready`, `act {g, i}`, `field {g, i, text}`, `card {index, text}`, `key {key, ctrl, shift}`,
`theme {dark}`, `selftest {ok, lines}`.

## Pitfalls

- **Typing is the session's prompt, replayed as keys** (`Bridge::edit`): Row(Number) -> `TypeValue`, Backspace to clear
  the fresh prompt, the characters, Enter. Do not set a value any other way or undo and validation diverge from the
  native window. The page sends only the number, never the unit text shown in the value ("0.5000 in").
- **Never rebuild an input under the caret.** `paintInputs` and `paintOverlay` skip while a text box has focus and
  repaint on `focusout`; `commit` also repaints after 600 ms in case the program rejected the value and sent no change.
- **One action table per snapshot generation** (`TABLES_KEPT` = 8). Never keep an action number past its snapshot.
- **A label starting `! ` marks an input a failing check points at**; the page strips it and flags the row.
- **The right pane is split by card id**: `bushing-verdict` = hero, `bushing-fixes` = Ways to fix tab,
  `bushing-edge-check` + `bushing-quick-fe` = Cross-checks tab, everything else = Results. A renamed card id moves
  its card to the wrong tab silently.
- A disabled entry still takes the click and shows its `reason`.
- Selftest uses a scratch case and `BushingSession::set_library_dir`: it never reads or writes the real libraries.
- P1 draws no 3D view or sketches (P2): the centre shows the view switches and a note.
