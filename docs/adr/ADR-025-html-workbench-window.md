# ADR-025: The Taper Surface workbench is an HTML page in a system web view

Status: Accepted (owner, 2026-12-05: approved the mockup with "the gui toolkit, Option A", WebView2 Fixed Version
packaged beside the program, with an option for its folder; "no phoning home or local servers or admin
requirements"). Narrows ADR-017 (egui front end) for this one workbench.

## Problem

The owner asked for a modern workbench and allowed another GUI technology for it. The approved design is an HTML
page (layered panels, a WebGL surface with a drawn overlay, native form controls and paste behaviour).

## Decision

1. **`taper-surface` holds everything that computes and the page** (`src/`, `ui/`). The page edits the project and
   draws; every number comes from the solver through a JSON request / reply interface (`api.rs`).
2. **`app-tui/src/taper_host` is the window**: `winit` plus `wry` (Apache-2.0 OR MIT). Windows uses WebView2, macOS
   the system WebKit. `wry` is a dependency of those two targets only, so Linux builds need no web toolkit and the
   window reports that it is unavailable there.
3. **No server, no network.** Pages are served from the program over a private protocol; messages go over the web
   view's IPC. The page's content security policy is `default-src 'none'`; navigation, new windows and downloads are
   refused; on Windows background networking is switched off and no host name resolves.
4. **A process of its own.** The page cannot be a tab inside the egui dashboard (ADR-024), so its tile starts
   `app-tui --gpu-taper [project]`.
5. **Runtime choice** (Windows): the folder chosen in Options, else the newest
   `Microsoft.WebView2.FixedVersionRuntime.*` folder beside `app-tui.exe`, else the runtime installed in Windows. A
   chosen folder that cannot be used is reported, not silently replaced.

## Consequences

- This is the one part of the application that needs a component the program does not contain: a WebView2 runtime.
  Shipping the Fixed Version folder beside the program keeps the no-install, offline, no-admin rule; every other
  workbench is unaffected and starts without it.
- A Fixed Version runtime is not updated by Windows: replacing the folder is how it is patched.
- On Windows 10, a copied Fixed Version folder (120 or newer, unpackaged application) needs read access for the app
  container accounts. The Options dialog shows the two `icacls` commands and runs them only when asked.
- WebView2's own diagnostic data follows the Windows privacy settings; the application cannot change that.

## Rejected

A local HTTP server with the user's browser (ruled out by the owner), Tauri (brings its own build system and
project layout for one window), and redrawing the approved design in egui.

## Amendment, 2026-12-12: the release ships the runtime

The release workflow fetches a pinned, hash-checked Fixed Version runtime from Microsoft and puts it in the release ZIP
(`docs/webview2-runtime.md`). One change to the decision above: for the runtime **shipped beside the program** the two
`icacls` grants are no longer only on request. They run at every window start, because a ZIP does not keep them, without
them Windows 10 shows no page, and the Options dialog that offered them is inside that page. They add read and execute
for app containers on the program's own copy of public Microsoft binaries, and need no administrator rights. A folder
the person chose elsewhere is still changed only when they ask.

