# taper-surface

> TL;DR: Points on a multi-tapering surface (nodes and 3/4-node patches), located by distances measured along the surface. Rust solver plus the HTML front end; no GUI dependency. The window is `app-tui/src/taper_host`. Method, accuracy evidence and limits: `docs/taper-surface-workbench.md`; decision: `docs/adr/ADR-025-html-workbench-window.md`.

## Code Map
| Looking for... | Go to |
|---|---|
| Saved project (schema, offsets, point methods, settings) | `src/project.rs` |
| Model checks and fixes; edge curve construction | `src/check.rs` |
| Exact patch geometry, edge curves, continuation past edges | `src/surface.rs` |
| Triangle mesh, welding, extrapolation skirt, adaptive refinement | `src/mesh.rs`, `src/topology.rs` |
| Exact geodesic distance (window propagation) | `src/geodesic.rs` |
| Sources (node lines, curves, cuts) and straight continuation | `src/source.rs` |
| Offset lines and crossings | `src/offset.rs` |
| Points, rows, X/Y; accuracy refinement | `src/solve.rs` |
| Import / export / units; revision compare | `src/io.rs`, `src/revision.rs` |
| JSON request interface and the sample model | `src/api.rs` |
| Front end (page, styles, script) and how it is built in | `ui/`, `src/ui.rs` |

## Contracts
- The page computes no geometry that is reported: coordinates, distances and statuses come from `api.rs`. Its hover readout is labelled approximate.
- Every answer states its accuracy (`error`, `accurate`); never loosen the tolerance or hide the note to make a case pass.
- No network and no web addresses in `ui/` (a test in `app-tui` checks); the page's CSP is `default-src 'none'`.
- Animated numbers use the vendored `number-flow` (`app-tui/src/html_kit/ui/vendor/`, patched; see `docs/taper-surface-workbench.md`). Put a number in with `flow(key, value, digits)` and call `mountFlows(root)` after an `innerHTML` rebuild; never animate input fields, the draft preview or wholesale-rebuilt tables. A new file under `ui/` must be listed in `src/ui.rs`; the asset test (`html_kit::assets::check_page`) in `app-tui/src/taper_host/mod.rs` then checks the page. The page loads the kit's `kit.css`, `workbench.css` and `kit.js` (served by `html_kit`, not this crate).
- A new request: add it to `api.rs`, or, if it needs the machine (files, dialogs, options), as a `host.*` request in `app-tui/src/taper_host/window.rs` (`Taper::host`).

## Pitfalls
- A straight continuation takes its direction from the end of the line. For a curved patch edge use the curve's exact tangent (`source.rs::leaving`): the last mesh chord made a long offset line swing with the mesh (0.022 in on the sample).
- Distances on a saddle need pseudo-sources at saddle and boundary vertices; check any change to `geodesic.rs` against the dense reference in `tests/geodesic.rs`.
- Rows are the slow case (refinement of a long line). Measure before and after.

## Verify
`cargo test -p taper-surface --release`; for page or host changes also `cargo test -p app-tui --lib taper` and `cargo run --release -p app-tui -- --gpu-taper --selftest` (macOS or Windows).
