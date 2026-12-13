# ADR-035: Pressure Vessel as an HTML window

Status: accepted 2026-12-12. Follows ADR-030 (the kit) and ADR-031 (Eccentric).

## Context

Pressure Vessel was a native egui window over `VesselSession`. The other workbenches are moving to HTML windows over one
Rust backend. It is a form, result cards, one 3D picture and, with the line run on, a to-scale run with a requirements
table, so it fits the shared page shell.

## Decision

- `--gpu-pressure-vessel-html [case]` is the only Pressure Vessel UI; the dashboard tile starts it as a process of its
  own. The egui cards, tree, ribbon and scrolling page were removed.
- The page is `pressure_host/ui/` on `html_kit` and `page_host`, as for Eccentric.
- The kit learned two things the line run needs: a `run` item (the supported line to scale with its margin curve) and
  editable table cells with an add-row button. No 3D change: the vessel uses `view.js` as it is.

## Consequences

- `panes.js` and the bridge are shared: a change must pass the Bushing, Eccentric, Preload, Lug and Pressure Vessel
  window self tests.
- A Windows job `pressure-vessel-html-windows.yml` runs `--gpu-pressure-vessel-html --selftest`.
- `Authoring::page()` and the egui painters for the page and the line drawing had no other user and were removed.
- Inventory and reachability: `docs/pressure-vessel-workbench-redesign.md`.
