# ADR-028: The Bushing workbench is an HTML window over the one Bushing session

Status: Accepted (owner, 2026-12-07: "make the Bushing workbench modern like Taper, keep every existing feature, move
it to the new platform"). Builds on ADR-025 (HTML workbench window) and ADR-027 (the same move for Search).

## Problem

The Bushing workbench is a native egui window (`gpu_viewer/editor/bushing/`). Its look cannot reach the Taper
Surface and Search windows (glass floats, steps strip, gradients, transitions), and the owner asked for that look
with every feature kept. The two reasons for staying native are gone: Linux and the dashboard tab model no longer
constrain the design (owner, 2026-12-06).

## Decision

The Bushing workbench becomes an HTML window, `app-tui/src/bushing_host/`, started with `--gpu-bushing-html [case]`
(and `--selftest [report]`). Like Taper's and Search's, the page (`ui/index.html`, `style.css`, `app.js`) is built
into the program and served over a private protocol; no server and no network.

The backend does not change and is not copied. The window owns one `BushingSession` on its main thread and talks to
the page through `bushing_host::bridge::Bridge`:

- `model.rs` turns the session's `Workbench` (inputs, results, menus, value card, dialog, status) into JSON. Every
  `UiAction` becomes a small number that indexes the snapshot's action table (`search_host::model::Actions`, shared);
  the page sends it back with the snapshot's generation, so a click on a replaced snapshot still means what it showed.
- A typed value goes back as `field {g, i, text}`. The bridge replays the session's own prompt keys (open the number
  prompt, clear it, type the characters, Enter), so which characters are accepted, what a number is, validation, the
  status line and one-undo-step-per-edit are the native window's, not a second implementation in JavaScript.
- A 100 ms timer calls `Bridge::tick`: poll the session (edge check, FE solve, case file changes on disk), rebuild the
  `Workbench`, send it only if it changed.
- Phases: P1 host, shell, inputs, verdict and results, undo / redo / save, pickers and the Send dialog; P2 the 3D
  view, drawings and plot; P3 library, files, edge matrix and Quick FE controls; P4 dashboard tile and removal of the
  native Bushing window, docs.
- Until P4 the native window stayed; nothing was removed in P1-P3.

## P4 (2026-12-07): what changed in the tree

- `EditorKind::Bushing` has the flag `--gpu-bushing-html` and `EditorKind::own_window()` (Search, Taper Surface and
  Bushing): such a workbench is never built in the dashboard window. The tile (and Shift-click, Recents, "New window",
  and a send-to-Bushing hand-off from Solid, Fastener Hole or Eccentric) starts `app-tui --gpu-bushing-html [case]`;
  `run_workbench` hands the kind to `bushing_host::run`. The old flag `--gpu-bushing` is gone. The special case in
  `main.rs` went too: the generic flag route reaches the same function.
- Removed: the egui Bushing window's launch arm (`build_workbench`) and its window and snapshot tests
  (`window/tests/workbenches.rs`, `snapshot_tests/fit_workbenches.rs`). Kept: `editor/bushing` (`BushingSession`, its
  `Authoring` impl, cards, pickers, library, `fe.rs`: the backend the page draws), the generic workbench renderer used by
  Thread, Plate Edge and the other windows, and the shared model code Eccentric Bushing uses.
- Linux: the window needs WebView2 or WebKit (Windows, macOS); see ADR-029.

## Consequences

- All 54 inventory ids of `docs/bushing-workbench-redesign.md` stay; the page is a second renderer of `Workbench`.
- A new Bushing feature adds its model to the session and its drawing to `app.js`; there is no engineering in JS.
- Verification: bridge unit tests run everywhere; `--selftest` drives the real window on macOS; Windows runs it in a
  hosted job (`.github/workflows/bushing-html-windows.yml`).
