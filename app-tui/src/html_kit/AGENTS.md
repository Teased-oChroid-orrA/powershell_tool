# html_kit: what every HTML workbench window shares

> TL;DR: one `winit` + `wry` window, one web view runtime choice, one set of page files (style sheets, page glue,
> NumberFlow). A workbench (Taper Surface, Search, Bushing, Eccentric Bushing, Pressure Vessel, Preload, Lug Analysis, Material Lookup, the ports to come) supplies a `Spec` and a `Workbench`
> impl and its own page. Decision: `docs/adr/ADR-030-html-workbench-kit.md`.

## Map

- `launch.rs`: `Launch { target, selftest }`, from `--gpu-<name> [target] [--selftest [report]]` (with `--selftest` the target is dropped). `target` is the Taper
  project, the Search folder, the Bushing case.
- `macos.rs`: builds the web view inside winit's content view (wry would replace it, and winit then crashes when the
  window loses focus) and gives up key focus at the end of every self test, so that crash cannot come back unnoticed.
  Never call `WebViewBuilder::build` on a winit window on macOS without it.
- `runtime.rs`: which web view a window uses (Windows: Fixed Version folder chosen / beside the program / installed
  WebView2; macOS: system WebKit), `Prefs` (the one `options.json` in `<app data>/taper-surface/`, shared by all windows
  so a runtime chosen once serves them all), `activate` (sets `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`), the Options
  dialog's `runtime_report`, and `grant` (app container read access, run at every start on the runtime shipped beside
  the program only; `docs/webview2-runtime.md`). No window code: tested everywhere.
- `assets.rs`: `Asset`, the `CSP` every page carries, the shared files (`kit.css`, `workbench.css`, `kit.js`,
  `numberflow.js`, `vendor/*.mjs`) and `check_page` (the per-host asset test, see checklist).
- `window.rs` (Windows and macOS with `gpu-viewer`): `Spec`, `Workbench`, `Cx`, `run`. Handles the page protocol,
  navigation lock (only the built-in pages load), the palette push (`pal`), the optional poll timer, `ready`, the
  `--selftest` driver and the "web view did not start" dialog (offers the runtime picker on Windows).
- `ui/kit.css`: seven rules identical in every page. `ui/workbench.css`: the shared look of the Taper and Bushing
  pages (glass bars, buttons, dialogs); a page that links it loads it after `kit.css` and before its own `style.css`.
- `ui/kit.js`: `$ esc host until put` and `kit.palette / listen / closeDialogs / selftest / flows`. A classic script,
  loaded FIRST; a page must not redeclare those names. It also forwards script errors to the self test (a page that
  throws fails the test at once instead of timing out).

## Pitfalls

- **Cascade order is the contract.** `kit.css`, then `workbench.css`, then the page's `style.css`. The before/after
  render diff (computed style + rect of every element, Search, Bushing and Taper) was identical for the split; if a
  rule moves between files, redo that diff. Derive accent/surface shades from `var(--accent)`, `var(--accentInk)`, and
  `var(--line)` (Graphite Amber tokens via `palette_message`, ADR-039) rather than hardcoding hex colours.
- **`window.__<global>.recv`** is how the program talks to the page; the page's `kit.listen(name, fn)` must use the
  `Spec::global`.
- **`Workbench::tick` also runs after every page message** (a click shows at once), not just on the poll timer.
- **US/SI display conversion is boundary-only (`units.rs`, `page_host/si.rs`, `materials_host`)**: solvers, case files, and reports stay US customary; `Bridge` converts snapshots, drawings, and 3D scene fields in SI and converts typed inputs / floor sliders back via `units::to_us` (ADR-038).
- **Generic A/B compare and background sensitivity (`page_host/{bridge,sensitivity}.rs`)**: `PageAct::{Pin,Unpin}` stores US+SI baselines in memory; `PageAct::{RunSensitivity,CancelSensitivity}` runs central `±5%` differences via `Authoring::study()` on a cancellable background thread (ADR-038).
- **The web view is not `Send`**: slow work belongs on a thread of the workbench's own that answers with
  `Event::Reply` through the proxy `run`'s `make` closure receives (Taper's solver does).
- **NumberFlow has one copy** (`ui/numberflow.js`, `ui/vendor/`). Hosts' `ui::asset` fall back to
  `html_kit::assets::asset`; do not vendor it again. Licence: `THIRD-PARTY-NOTICES.md`.
- **The runtime is pinned in `scripts/webview2-runtime.json`** and shipped by `app-tui-build.yml`, which self-tests the
  window from the unzipped release under a basic user token. Never commit or log a runtime download address (licence).
- **The options file path is a compatibility choice**: `<app data>/taper-surface/options.json`, where the first window
  to offer the choice put it. The Taper Windows job writes it there.

## New workbench checklist

1. `app-tui/src/<name>_host/{mod,ui,window,bridge}.rs` + `ui/{index.html,style.css,app.js}`; `pub use crate::html_kit::Launch;`.
2. `ui::asset`: own files, then `other => assets::asset(other)`. `index.html`: the kit's CSP meta (copy from another
   page; `check_page` compares it), `kit.css` (+ `workbench.css`), then `<script src="kit.js">` first, `numberflow.js`
   module, then the page's scripts.
3. A test calling `crate::html_kit::assets::check_page(ui::asset, "<Name>")`.
4. `window.rs`: a `Spec` and a `Workbench`; `window::run(spec, launch, |launch, proxy| ...)`.
5. Page: `kit.listen`, `kit.palette` (if `Spec::palette`), `kit.selftest` for `--selftest`.
6. Windows workflow: copy `search-html-windows.yml`, add `app-tui/src/<name>_host/**` and `app-tui/src/html_kit/**` to
   its path filter; add `app-tui/src/<name>_host/**` to nothing else. A change under `html_kit/` should run every
   workbench's window job.
7. ADR or a section of the workbench's design doc; a host `AGENTS.md`; a downlink row in `CLAUDE.md`.
