# ADR-030: One kit under every HTML workbench window

Status: Accepted (owner program, 2026-12-07: port the remaining workbenches to the HTML window design; step 0 is the
shared kit). Builds on ADR-025 (Taper), ADR-027 (Search), ADR-028 (Bushing).

## Problem

Three HTML windows existed, each written by copying the one before: `taper_host/window.rs`, `search_host/window.rs`
and `bushing_host/window.rs` were three near-identical ~300-line `winit` + `wry` apps (about 900 lines); the web view
runtime choice (`runtime_folder`, `choose_runtime`, `grant_arguments`, the environment prelude) lived in `taper_host`
and was duplicated in the others; every page repeated `$`, `esc`, `host`, `until`, the palette setter, the self test
harness and the NumberFlow glue, and Taper and Bushing carried 177 identical style rules. A fix to any of them had to be
made three times, and had been missed: the Bushing page did not forward script errors to its self test, Search's
"web view did not start" hint pointed at Taper's Options. Six more ports follow, each would add a fourth copy.

## Decision

`app-tui/src/html_kit/` is the shared part; a workbench host is only what is its own.

- Rust: `Launch` (one struct, `target` instead of folder/file/case), `runtime` (choice, options file, `Prefs`),
  `assets` (CSP, shared files, the `check_page` test every host runs) and `window` (`Spec`, the `Workbench` trait,
  `Cx`, `run`). The window owns the loop, the protocol, the navigation lock, the palette push, the poll timer, `ready`,
  the self test and the start-failure dialog.
- Page: `ui/kit.css` (rules identical in all pages), `ui/workbench.css` (the glass/button/dialog look Taper and Bushing
  share), `ui/kit.js` (helpers, palette, self test harness with script-error forwarding, NumberFlow glue) and the one
  vendored NumberFlow (moved from `taper-surface/ui/`). A host's `ui::asset` answers for its own files and falls back to
  `html_kit::assets::asset`.
- The self test protocol is the kit's: the page posts `{op:'selftest', ok, lines}`; the window prints the lines, adds
  `runtime:` and `window:` and ends the process. Taper's page used a different request (`host.selftest`); it uses the
  kit's now.
- Behaviour is unchanged. Evidence: computed style and rectangle of every element, before and after, for Search (idle,
  finished, light), Bushing (dark, light) and Taper (dark) were identical; macOS `--selftest` of all three passes.

## Consequences

- A new workbench is a `Spec`, a `Workbench` impl and a page (checklist in `app-tui/src/html_kit/AGENTS.md`).
- A change under `html_kit/` is a change to every window: all three Windows window jobs have it in their path filter.
- `taper-surface` no longer ships NumberFlow; its `ui::asset` serves only its own page, so a standalone use of that crate
  has to bring the kit (nothing does today).
- The options file stays at `<app data>/taper-surface/options.json` (compatibility with the Windows job and with
  runtimes people already chose).
- Not decided here: Linux (ADR-029) and which of the remaining workbenches stay native.
