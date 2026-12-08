# ADR-031: Eccentric Bushing as an HTML window

Status: accepted 2026-12-08. Follows ADR-028 (Bushing) and ADR-030 (the kit).

## Context

The Eccentric Bushing workbench was a native egui window over `EccentricSession`. Taper, Search and Bushing are HTML
windows over one Rust backend. Eccentric reads a Bushing case and draws the same kind of 3D picture, so it can share the
Bushing page's shell.

## Decision

- `--gpu-eccentric-html [case]` is the only Eccentric UI; the dashboard tile starts it as a process of its own
  (`EditorKind::Eccentric.own_window()`). The egui window and its ribbon, tree and inspector were removed.
- The page is `eccentric_host/ui/` on the shared `html_kit/ui/{panes.js,panes.css,view.js}`; the snapshot and the bridge
  moved from `bushing_host` to `page_host` and are generic over `Authoring`, so both pages use the same code.
- The backend is unchanged in kind: `EccentricSession::workbench()` builds the `ui::Workbench` the bridge turns into a
  snapshot (`has_workbench()` is true).
- The `.vtu` of the solved model is the only data for the solved picture; it is rendered by `view.js` like Bushing's scene.

## Consequences

- Reachability of the 47 inventory ids is proved by named tests, not by the port itself: the map is in
  `docs/eccentric-workbench-redesign.md` ("Reachability"). Three are proved with synthetic results (EC-25, EC-29..31)
  because the real solves take minutes in a debug build.
- One shared page shell: a change to it must pass both the Bushing and the Eccentric window self tests.
- A Windows job `eccentric-html-windows.yml` runs `--gpu-eccentric-html --selftest`.
