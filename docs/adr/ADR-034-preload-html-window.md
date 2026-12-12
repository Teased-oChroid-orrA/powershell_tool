# ADR-034: Preload Analysis as an HTML window

Status: accepted 2026-12-12. Follows ADR-030 (the kit) and ADR-031 (Eccentric).

## Context

Preload Analysis was a native egui window over `PreloadSession`. The other workbenches are moving to HTML windows over one
Rust backend. It is a form, result cards and one axisymmetric picture, so it fits the shared page shell.

## Decision

- `--gpu-preload-html [case]` is the only Preload UI; the dashboard tile starts it as a process of its own. The egui
  cards, tree and ribbon were removed.
- The page is `preload_host/ui/` on `html_kit` and `page_host`, as for Eccentric.
- The 3D joint stays (PR-49): `view.js` learned one translucent tail (`translucent {first, opacity}` in the scene
  message). A dimensioned 2D section is a second view, not a replacement.
- The joint curves come only from repeated solver calls in the Rust model; the page plots them.

## Consequences

- `view.js` and the bridge are shared: a change must pass the Bushing, Eccentric and Preload window self tests.
- A Windows job `preload-html-windows.yml` runs `--gpu-preload-html --selftest`.
- Inventory and reachability: `docs/preload-workbench-redesign.md`.
