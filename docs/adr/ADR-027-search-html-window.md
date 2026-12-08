# ADR-027: The Search workbench is an HTML window over the one Search backend

Status: Accepted (owner, 2026-12-06). Supersedes ADR-026 (Search stays native). Builds on ADR-025 (HTML workbench
window: WebView2 on Windows, system WebKit on macOS, no server, no network).

## Problem

ADR-026 kept Search a native egui page and restyled it toward the approved mockup B
(`.audit/search-workbench-modern-mockup-b.html`). The built page did not look like the mockup, and egui cannot get
there cheaply: glass cards, blur, gradient text, per-element glow, container queries and CSS transitions are what the
mockup is made of. The Taper Surface window, built the ADR-025 way, has the look the owner wants for Search. The two
reasons for staying native no longer hold: the owner dropped Linux as a design constraint and dropped the dashboard
tab model (2026-12-06), so there is no longer a platform without a web view to serve and no tab to park Search in.

## Decision

Search becomes an HTML window, `app-tui/src/search_host/`, started with `--gpu-search-html [folder]` (the dashboard
tile opens it as a process of its own since P4). The page (`ui/index.html`, `style.css`, `app.js`) is built into the program and
served over a private protocol, exactly like Taper's.

The backend does not change and is not copied. The window owns one `SearchSession` on its main thread and talks to
the page through `search_host::bridge::Bridge`:

- `model.rs` turns the session's `Document` into JSON. Every `UiAction` in it becomes a small number; the page sends
  the number back with the generation of the snapshot it was drawn from, and the bridge looks the action up in that
  generation's table (the last eight are kept), so a click on a stale snapshot still means what it showed.
- A 100 ms timer calls `Bridge::tick`: poll the session, rebuild the document, send what changed. This keeps the live
  per-file progress requirement (`DocProgress::active`, the run capsule lists every file in flight) as it was.
- Result rows are sent as reset / append diffs, not resent per tick; the selected file's text is sent once per change
  with its match ranges converted to UTF-16 offsets; the page virtualises the feed and the text.
- Colours are the app's palette (`theme::palette`) sent as base colours; the page derives the rest, so themes and the
  circadian drift still apply.
- Materials and Stackup keep the shared egui `Document` path. The egui Search page and its parked tab were removed
  in P4 (2026-12-07), once the HTML window had every feature (`docs/search-workbench-redesign.md`, "Every feature
  stays").

Linux keeps building: the window is `cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))` and `run`
returns an error elsewhere, as Taper's does. No Linux CI job or other platform code is removed.

## Consequences

- One visual language for the HTML workbenches; mockup B is the spec and is checked side by side with the window.
- The page is a second renderer of `Document` (as egui was), so a new Search feature adds its model to `Document` and
  its drawing to `app.js`; there is no second backend and no search logic in JavaScript.
- Verification: bridge unit tests run everywhere; the window has a `--selftest [report]` driver that types, searches,
  and reads the page back (macOS locally; Windows through the hosted job that builds the exe).
- Phases: P1 shell, start page, run capsule; P2 results; P3 popovers, notices, movable cards; P4 dashboard tile,
  removal of the native page, docs.

## P4 (2026-12-07): what changed in the tree

- `EditorKind::Search` has the flag `--gpu-search-html` and `EditorKind::own_window()` (Search and Taper Surface):
  such a workbench is never built in the dashboard window. The tile (and Shift-click, Recents, "New window") calls
  `Dashboard::launch`, which starts `app-tui --gpu-search-html [folder]`; `run_workbench` hands the kind to
  `search_host::run`. A tile click on the dashboard does not park a Search tab any more.
- Removed: `gui/document/search.rs` and `search/feed.rs` (the egui page, capsule and feed), the `doc.sidebar`
  branch of `Gui::document`, the page's snapshot and window-input tests and their test-only session helpers.
  Kept: `editor/search` (`SearchSession`, `SearchAct`, `Document` builder: the backend the page draws), the
  classic `Document` drawing used by Materials, `PageLayout` (stored in `display.json`, now read by the HTML page).
- The terminal Search toolbox (`toolboxes/search`, `--toolbox search`) is separate and unchanged.
- Linux: the window needs WebView2 or WebKit (Windows, macOS). Linux keeps compiling and the terminal toolbox runs
  there; the dashboard Search tile starts a process that reports the missing window.
