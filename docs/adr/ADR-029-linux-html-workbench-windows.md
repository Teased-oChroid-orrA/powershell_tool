# ADR-029: Linux port of the HTML workbench windows (spec only)

Status: Proposed, deferred (owner order 2026-12-07 to spec it for later; nothing is built). The owner dropped Linux as
a design constraint on 2026-12-06 and said there is no time for Linux CI on 2026-12-07. Builds on ADR-025 (Taper
Surface window), ADR-027 (Search) and ADR-028 (Bushing). Evidence below was read from the repository on 2026-12-07;
anything marked **unverified** was not run on Linux.

## Problem

The three HTML windows (`app-tui/src/{taper,search,bushing}_host/`) run on Windows (WebView2) and macOS (system
WebKit) only. On Linux each `run` returns an error ("needs Windows (WebView2) or macOS"). The owner asked what a Linux
port would take, so it can be done later without redoing the analysis.

## What is true today

- `app-tui/Cargo.toml`: `wry = { version = "0.58", default-features = false, features = ["os-webview"], optional = true }`
  sits under `[target.'cfg(any(windows, target_os = "macos"))'.dependencies]`, with the comment "Not built on Linux".
  Each host's `window` module is `cfg(all(feature = "gpu-viewer", any(windows, target_os = "macos")))`.
- The window is `winit` 0.30 (features `x11`, `rwh_06` only: no `wayland`) plus `wry`: `WebViewBuilder::new_with_web_context`
  `.with_custom_protocol(..)`, `.with_ipc_handler(..)`, `view.evaluate_script(..)` to push messages, `.build(&window)`.
  The event loop is `winit`'s (`EventLoop::<Message>::with_user_event()`), driving a 100 ms tick.
- The code that matters is already window-free: `taper-surface` (`api.rs`, a JSON request / reply interface and the
  page in `ui/`), `search_host::{bridge, model, ui}` and `bushing_host::{bridge, model, ui}` (pages included with
  `include_bytes!`). Their unit tests run on every platform. Only `window.rs` and the Windows runtime options in
  `taper_host/mod.rs` (WebView2 Fixed Version folder, `icacls`) are platform code.
- The pages talk to the program through exactly two calls: `window.ipc.postMessage(JSON.stringify(..))` (page to
  program: `taper-surface/ui/app.js:21`, `search_host/ui/app.js:8`) and a global object per page (`window.__taper.reply`,
  `window.__search.recv`, `window.__bushing`) that the program calls with `evaluate_script` (program to page). Content security policy is
  `default-src 'none'; style-src 'self' 'unsafe-inline'; script-src 'self'; img-src data:` (no `connect-src`).
- Self test: `app-tui --gpu-search-html --selftest [report]` (likewise `--gpu-bushing-html`, `--gpu-taper`) types and
  clicks in the real window, reads the page back, prints `SELFTEST PASSED` / `SELFTEST FAILED`, exit code follows.
  Windows jobs `search-html-windows.yml`, `bushing-html-windows.yml`, `taper-surface-windows.yml` run it on hosted
  runners. No Linux job exists for the windows: `qualification.yml` still lists `ubuntu-latest` on `origin/main`;
  PR 445 removes it.
- `rfd` 0.17 is already built with `xdg-portal` and no `gtk3`, so Linux file dialogs would go through the desktop
  portal and need no GTK. `Cargo.lock` already contains `gtk` and `webkit2gtk` (wry's Linux dependencies resolve into
  the lock even though no Linux build uses them).
- Whether `app-tui` with `gpu-viewer` still builds and links on Linux (wgpu, egui, `rfd`, the `console` module) is
  **unverified**: the Linux CI jobs that would show it are removed.

## Option A: native web view (`wry` on WebKitGTK)

Same architecture as today: a window with a web view, private protocol, IPC, no network.

1. **Cargo.** Move `wry` to `cfg(any(windows, target_os = "macos", target_os = "linux"))` and widen the `cfg` of the
   three `window` modules and their `run` fallbacks. `wry` pulls `webkit2gtk`, `gtk`, `soup3`, `javascriptcore-rs`
   on Linux (wry 0.58.2 `Cargo.toml`).
2. **Event loop.** WebKitGTK is GTK. `wry`'s README says: with a windowing library without GTK support, as `winit`,
   call `gtk::init` before creating the web view and call `gtk::main_iteration_do(false)` while `gtk::events_pending()`
   alongside the `winit` loop (in `about_to_wait`). That works with the existing `ApplicationHandler`, but `build(&window)`
   on Linux is **X11 only** (wry README); under Wayland it needs `WebViewBuilderExtUnix::build_gtk` into a GTK
   container, which a `winit` window cannot provide. So:
   - A1, minimal: keep `winit`, X11 only (on Wayland sessions this means XWayland), pump GTK from `about_to_wait`. Small
     change confined to the three `window.rs` files; a shared helper for the pump avoids three copies.
   - A2, proper: a GTK/`tao`-style window and loop for Linux so Wayland is native; `window.rs` then has a second
     implementation behind `cfg(target_os = "linux")`. Costs a second event-loop path in three hosts (or one shared
     host abstraction) and a new dependency (`tao` or direct `gtk`). Choose only if native Wayland is required.
3. **Packages.** Needs `libwebkit2gtk-4.1` (and GTK 3) at run time, plus the `-dev` packages and `pkg-config` to build
   (wry README: `libwebkit2gtk-4.1-dev` on Debian/Ubuntu, `webkit2gtk-4.1` on Arch, `webkit2gtk4.1-devel` on Fedora).
   This conflicts with the Windows rule "nothing pre-installed". Linux gets a documented prerequisite list instead,
   checked at start: on failure the window reports which library is missing, as Windows reports the WebView2 runtime.
4. **Network isolation.** The Windows host passes browser arguments that switch off background traffic and name
   resolution (`with_additional_browser_args`, Windows only). There is no equivalent in the code for WebKitGTK; the CSP
   and the navigation / new-window / download handlers (already platform neutral) remain. Whether WebKitGTK makes
   background connections, and how to prevent it (network session policy), is **unverified** and must be measured.
5. **Platform details to check, all unverified:** the custom-protocol URL form on Linux (`search://localhost/` is used
   today and works on macOS; Windows is rewritten to `http://search.localhost`; the `ours()` allow-list lists both),
   `evaluate_script` and IPC ordering under GTK pumping, `with_hotkeys_zoom`, clipboard (`with_clipboard(true)` is
   documented for Linux and Windows), the 100 ms timer cadence with a polled GTK loop (CPU use at idle).
6. **File dialogs.** `rfd` with `xdg-portal` needs `xdg-desktop-portal` and a backend at run time; absent, dialogs fail.
   Search's Browse needs a typed-path fallback (it already has an input field beside Browse, per the owner's design).
7. **Process model.** Unchanged: each window is its own process (`--gpu-taper`, `--gpu-search-html`,
   `--gpu-bushing-html`).
8. **Self test.** A Linux job like `search-html-windows.yml`: install the packages, build, run the three `--selftest`
   commands under `xvfb-run` (WebKitGTK needs a display), check for `SELFTEST PASSED`. WebKitGTK may need
   `WEBKIT_DISABLE_COMPOSITING_MODE=1` or sandbox settings in a container (**unverified**).

## Option B: loopback server and the system browser

The program serves the same `ui/` assets and carries the same JSON messages over a socket, and opens the default
browser. No GTK, no web-view library.

1. **Server.** Bind `127.0.0.1` only (never `0.0.0.0`), an OS-chosen port, one listener per window. The
   dependencies for it are not in `Cargo.lock` today (no `tiny_http`, `hyper`, `axum` or WebSocket crate; `tokio` is
   already a dependency of `app-tui` and could carry a small hand-written HTTP/1.1 plus Server-Sent Events handler).
   Asset serving reuses `ui::asset(path)`; the three `serve` functions are the template.
2. **Transport.** Page to program: `fetch` POST of the same JSON that goes to `window.ipc.postMessage`. Program to
   page: Server-Sent Events (or long poll) replacing `evaluate_script`. A thin shim script defines
   `window.ipc.postMessage` and calls each page's existing global (`__taper.reply`, `__search.recv`, ...) for inbound
   events, so the `app.js` files should not need to change (**unverified** for ordering and for large payloads).
   The CSP gains `connect-src 'self'`.
3. **Security.** The page can now be reached by any process of any user on the machine and by any web page in the
   user's browser (DNS rebinding, cross-site `fetch` to `127.0.0.1`). Required: a random per-launch token (128 bits or
   more) in the start URL, exchanged for a `SameSite=Strict`, `HttpOnly` cookie and required on every request; reject
   requests whose `Host` is not `127.0.0.1:<port>` and whose `Origin` is not that origin; no CORS headers; the token
   is never logged. This is a security boundary the web-view options do not have, and it needs a review before it ships.
4. **Lifecycle.** A browser tab is not a window the program owns. The program starts the server, runs
   the `open` crate (already an `app-tui` dependency, `open = "5"`; its use here is unverified), and must decide when to stop: when the
   page disconnects (event stream closed and no reconnect within a grace period) the server and process exit. Reload
   of the tab must reconnect rather than end the session. The bushing and search windows own sessions that save on
   close; the "window closed" path (`WindowEvent::CloseRequested`) needs a page-side `pagehide` message so save
   prompts still happen.
5. **What the user loses.** No native window chrome, no `rfd` parent window, browser extensions and the browser's
   own zoom and keys act on the page, the tab can be duplicated (two pages, one session: needs a single-client rule),
   and the "no local servers" decision (below) is relaxed.
6. **Packages.** None beyond a desktop browser and `xdg-open`. Works on X11 and Wayland alike.
7. **Self test.** The self test cannot run in the program's own window. Either a headless browser driver (a test-only
   dependency or system `chromium`/`firefox --headless`, **unverified**) executes the same script, or the self test is
   re-expressed as an HTTP-level driver that posts the same messages and reads the same snapshots; the second tests the
   bridge but not the page, so it is weaker evidence than today's.

## Conflict with existing decisions

ADR-025 records the owner's constraint "no phoning home or local servers or admin requirements" and rejects "a local
HTTP server with the user's browser (ruled out by the owner)"; ADR-027 and ADR-028 repeat "no server and no network".
Option B reverses that for Linux. It therefore needs the owner's explicit approval, scoped to Linux, before any
work on it; Option A needs no such approval but adds the prerequisite packages.

## Decision drivers

- Smallest first step that gives a Linux user the workbenches: B has no GTK or event-loop work but needs a new server,
  a security review and a weaker self test; A1 is small in code but depends on X11 and on packages, A2 is large.
- Owner constraints: A keeps "no server, no network" and the real window; B breaks the first.
- Evidence quality: A keeps the `--selftest` mechanism unchanged; B changes what is tested.
- Maintenance: A adds a third platform engine (WebKitGTK versions vary by distribution); B adds a server surface to
  secure and maintain on every platform that shares the code.

## Recommendation (proposed, to be confirmed by the owner when Linux resumes)

Start with Option A1 if the no-server rule stays: it is the least departure from ADR-025/027/028 (three small `window.rs`
changes, a GTK pump, a prerequisite list, an `xvfb` self test), accepting X11 / XWayland. Use Option B only if the owner
lifts the no-server rule for Linux, as the cheapest route that avoids system web-view packages; do it as a Linux-only
host that shares `bridge`, `model` and `ui`. Move to A2 only if native Wayland is a requirement. This recommendation
is not measured: step 0 below exists to replace the guesses with evidence.

## Work breakdown

0. Build check: `cargo build -p app-tui` on a Linux host (or container) with and without `gpu-viewer`; list what fails
   (wgpu, egui, `rfd`, the `console` module). Nothing else starts before this. Restore a Linux CI job only for this
   check, by owner decision.
1. A1: widen the `cfg`s and `wry` target; `gtk::init`, GTK pump helper shared by the three hosts; Linux branch of
   `active` runtime text (no WebView2 hint); packages check with a clear error.
2. Run the three `--selftest`s under `xvfb-run`; fix what the page or the host does differently on WebKitGTK
   (protocol URL, `evaluate_script`, key handling, fonts, `backdrop-filter` and WebGL in the Taper surface).
3. Measure network behaviour of WebKitGTK offline and idle; close any gap or document it.
4. Linux workflow `*-linux.yml` per window (as the Windows ones, path-filtered, `pull_request` trigger), plus
   `qualification.yml` ubuntu entry if the owner wants it back.
5. Documentation: prerequisites in README, Linux notes in `app-tui/AGENTS.md` and each host's `AGENTS.md`.
6. (Only if chosen) Option B: server, shim, token / origin checks and their tests, lifecycle, then a test driver.

Acceptance, per window: `--selftest` prints `SELFTEST PASSED` and exits 0 on a hosted Ubuntu runner; bridge unit tests
still pass on all three platforms; Windows and macOS jobs are unchanged and green; a missing package produces a
readable message, not a crash; for B additionally: a request without the token or with a foreign `Origin` / `Host`
gets 403, and the server is not reachable from another host.

## Risks

- WebKitGTK versions differ by distribution (4.0 vs 4.1 ABI; `libwebkit2gtk-4.1` is what wry 0.58 expects); old
  distributions will not run the pages (CSS and JS features used by mockups B / C and `NumberFlow`: **unverified**).
- X11-only `winit` path under Wayland sessions (XWayland missing or disabled).
- GTK pumped from a `winit` loop is the documented but less common path; focus and IME issues are possible.
- B: a local web server is an attack surface (token leak, rebinding, other local users).
- Linux dependencies in `Cargo.lock` changing builds on the other platforms: none expected, since target-gated.

## Non-goals

- No change now. No code, no dependency, no workflow. Linux CI stays removed until the port starts.
- No Linux support for the terminal toolboxes or native egui windows beyond what builds today.
- No packaging format (AppImage, Flatpak, deb) decision.
- No change to the Windows runtime rules (WebView2 Fixed Version, offline, no admin).
