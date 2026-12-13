# HTML FEA Workbench, Assembly Joints and dashboard: design

Decision: [ADR-036](adr/ADR-036-html-3d-viewport.md). Design and measurement only; no product code changed.
Prototype and harness: `.audit/html-3d-prototype/`. Mockups: `.audit/fea-workbench-modern-mockup.html`,
`.audit/assembly-joints-workbench-modern-mockup.html`, `.audit/toolbench-dashboard-modern-mockup.html`.

## 1. Host shape

```
app-tui/src/cad_host/            one host for Members, Solid, Assembly (all `trait Authoring`)
  mod.rs window.rs bridge.rs ui.rs
  ui/index.html style.css app.js viewport.js (WebGL2) sketch.js (SVG layer)
app-tui/src/dashboard_host/      launcher page over `gpu_viewer/dashboard.rs` (pure data, kept)
```

- `editor/{session,solid,sketcher,assembly,state,camera,caps}` import no egui, wgpu or winit and stay unchanged as
  the model. `trait Authoring` (`editor/authoring.rs`) already gives all chrome as data: `tree`, `inspector`,
  `ribbon`, `menus`, `context_menu`, `tree_menu`, `take_popup`, `value_card`, `overlay`, `start_options`,
  `step_state`, `status`, `status_fix`, `key_labels`, `field_unit`, `translucent`. Inputs are `act(EditorAction)`,
  `key`, `click_with`, `select_at`, `box_select`, `hover`, `grab` / `drag` / `release_grab`, `card_field`, `poll`.
  The host serialises the first set and forwards the second. The page holds no model state.
- Page to program: the kit's IPC messages. Program to page: JSON state push (`evaluate_script`) for chrome, and a
  **binary protocol route** for geometry: `GET scene?rev=N`, little-endian, layout from `gpu_viewer/transport.rs`.
  The state push carries only the revision; the page fetches when it differs.
- The page owns the camera (orbit, pan, zoom are local, no round trip). Pointer messages carry the camera; one in
  flight, latest wins. Mapping to copy: `gpu_viewer/window/input.rs`. Scene resync rules: `window/sync.rs`.
- Solves, meshing and STEP loading stay on worker threads; `poll()` runs on the kit's poll timer. The 30 s recovery
  snapshot (`window/handler.rs`, `<file>.recovery.json`) moves to that timer.
- Menus and ribbon entries stay `menu::Entry { label, shortcut, action, enabled, reason, checked }`; `menus.rs`
  keeps composing View / Window / Help. The page sends back an entry's index in the last pushed revision, so no
  action needs a wire format.

## 2. Feature inventory

Every id below must be walked by a test through the bridge in its port phase (port brief rule). Assembly ids
`AJ-01..07` are the audit's (`audit/assembly-joints.md`).

### Shared CAD chrome (CH)

| Id | Feature |
|----|---------|
| CH-01 | Menus File, Edit, View, Insert, Tools, Simulation, Advisor, Window, Help, with shortcuts, check marks, and the reason on a disabled entry |
| CH-02 | Ribbon tabs with groups; step state (done / todo) per tab |
| CH-03 | Feature / model tree, tree context menu, popup menu at the pointer |
| CH-04 | Inspector cards with editable rows, focus, and typed value card |
| CH-05 | Status line with a one-click fix |
| CH-06 | Command palette (Ctrl/Cmd+K) and keyboard help (H) |
| CH-07 | Panel toggles (tool bar, tree, inspector, status); adaptive layout on/off, explain, reset, tree fold (ADR-018) |
| CH-08 | Themes, including the circadian setting |
| CH-09 | Start options on an empty window |
| CH-10 | Unsaved-change prompt on close (save / discard / cancel); Quit |
| CH-11 | Recovery snapshot every 30 s and File > Restore recovery snapshot |

### 3D view (V3)

| Id | Feature |
|----|---------|
| V3-01 | Orbit, pan, zoom, reset (R), seven standard views |
| V3-02 | Display styles, background presets and custom colours, shading adjustment |
| V3-03 | Mesh edges (M), contour (C), translucent body |
| V3-04 | Field cycle (F / Shift+F), result previous / next ([ ]) |
| V3-05 | Deformation (D), larger / smaller gain, true scale |
| V3-06 | Animation: play / pause (Space), rewind (Home), step (arrows), faster / slower |
| V3-07 | Legend with unit, colour key, movable panels, saved display settings (`display.rs` settings file) |
| V3-08 | Click, additive click and box selection; hover highlight |
| V3-09 | Load and support glyphs, refinement hint rings, overlay labels |

### FEA Members (MEM), `editor/session.rs`

| Id | Feature |
|----|---------|
| MEM-01 | Tools 1-6: select, node, truss, frame, support, load |
| MEM-02 | Working plane (P), grid size (G), fit (Z), planar model (K) |
| MEM-03 | Node and member selection, move selection in x / y / z, delete (Del) |
| MEM-04 | Support presets, fix rotations, default load, edit / remove load, typed property editing (E) |
| MEM-05 | Convert member to frame (B) or truss (T), apply moment, property kinds |
| MEM-06 | Solve (Enter), cancel (Esc), show results (V), max displacement / axial stress / equilibrium lines, gain (, .) |
| MEM-07 | Undo / redo (200), save, reload from file, next template |
| MEM-08 | Show supports / loads; advisor suggestions and next step |

### FEA Solid (SOL), `editor/solid.rs` and `editor/solid/`

| Id | Feature |
|----|---------|
| SOL-01 | New part, templates, open problem or mesh file (file browser), clear model, reload saved file, save |
| SOL-02 | Geometry source, import mesh, convert to feature history, material library (group, sort, apply), units (convert or declare) |
| SOL-03 | Surface selection, assign to focused row, clear (Esc), remove entry (Del) |
| SOL-04 | Fixtures: fixed, roller, hold directions, edit, change kind |
| SOL-05 | Loads: pressure, force, traction, pin (bearing), gravity, edit, change kind keeping the resultant; bushing and contact entries |
| SOL-06 | STEP operations: hole, hole in face, boss on face, fillet edges |
| SOL-07 | Element type, element size, adaptive passes, target error, generate mesh |
| SOL-08 | Refinement hints: show, refine a region by level, refine all, clear |
| SOL-09 | Study kind (static, steady thermal, thermal stress), solve (Ctrl/Cmd+Enter), cancel, show results (V), progress stages |
| SOL-10 | Modal, buckling and load-release transient studies; previous / next mode; animation |
| SOL-11 | Load cases (new, edit, set, remove) and combinations; solve all |
| SOL-12 | Envelope, difference of two cases, margin against strength, probe at a node, section cut with plot, export cases (report, CSV, VTU) |
| SOL-13 | Failure guidance: findings, remedies, questions, preview highlight of a fix (ADR-020) |
| SOL-14 | Advisor: recommendations, record sessions (opt-in, local), learned ranking, train, delete recordings, build corpus, auto-train |
| SOL-15 | Edge check of a selected hole, quick or with contact FE |
| SOL-16 | Send to Bushing / Eccentric Bushing (`handoff` link and heartbeat files) |
| SOL-17 | Export report / VTU / CSV |
| SOL-18 | Undo / redo (100) |

### Sketch and history (SK), `editor/solid/sketching.rs`, `editor/sketcher/`

| Id | Feature |
|----|---------|
| SK-01 | Sketch on a plane or a flat face; edit; finish; finish as sweep path; cancel (undoes the whole session) |
| SK-02 | Tools select, line, polyline, rectangle, circle, arc, spline, dimension (keys s l p r c a b d) |
| SK-03 | Constraints, suggested constraints (learned order), accept, remove, conflict and over-definition messages |
| SK-04 | Dimension typing, fix point, construction toggle, grid snap, delete selection, drag points |
| SK-05 | Extrude, revolve, sweep |
| SK-06 | History: select, suppress, roll back, roll forward, delete, edit a feature parameter |

### Viewer and launches (VW)

| Id | Feature |
|----|---------|
| VW-01 | Standalone result viewer `--gpu-viewer <scene>` (terminal FEA `g` / `t` animation) |
| VW-02 | `--gpu-editor` / `--gpu-solid` launched from the terminal FEA Workbench (`f`, `g`, `t`, `w`) |

### Dashboard (DSH), `gpu_viewer/dashboard.rs`, `gui/dashboard.rs`

| Id | Feature |
|----|---------|
| DSH-01 | 15 workbenches in 3 groups, name and summary, glyph |
| DSH-02 | Filter box (every word, case-insensitive) |
| DSH-03 | Recent list (12), reopen with its file, relative age; `recent.json` unchanged |
| DSH-04 | Launch as own process; Stackup window lease |
| DSH-05 | "Open" marks and unsaved state (today from in-window tabs; from `handoff` heartbeat files after) |
| DSH-06 | Theme picker and circadian slider |
| DSH-07 | Side rail navigation |

ADR-024's parked tabs, nav strip, Shift-click "New window" and `handoff::take_asked` are removed on purpose once
every workbench is its own process (as Search, Taper, Bushing and Eccentric already are).

## 3. New features proposed

Each is small on the new base. None changes numerics.

| Id | Workbench | Feature | Why |
|----|-----------|---------|-----|
| NF-01 | Assembly | Load on a worker with stage text (reading, detecting, meshing) and cancel | Required by the live-progress rule; today the window freezes (audit AJ finding 1) |
| NF-02 | Assembly | Report export (HTML and CSV) of sites, interfaces, unmated holes, reasons | The advice list cannot leave the window (finding 2) |
| NF-03 | Assembly | Click a face on the model to select its advice row | Picking exists on the new base; face key is already stored |
| NF-04 | Solid | Value under the pointer on a contour (node and interpolated value) | Today only through the multi-case probe |
| NF-05 | Solid | Clipping plane to look inside a solid result | One shader test; internal stress is otherwise only a section plot |
| NF-06 | Solid | Report export includes the current view as a PNG | The page has the picture; the report today has none |
| NF-07 | Dashboard | Arrow keys and Enter to launch; recent files filtered by the same box | Keyboard use |

Shared features (US/SI toggle, sensitivity chart, A/B compare) come from the program's `html_kit` pass, not here.

## 4. Optimizations

From the measurements in ADR-036.

| Id | Change | Evidence |
|----|--------|----------|
| OP-01 | Geometry as a binary protocol response, never `evaluate_script` JSON | ADR-036 table |
| OP-02 | Send surface vertices only (`scene::from_frames` uploads every mesh node, interior included) | Read; size gain depends on the mesh, measure in P1 |
| OP-03 | Selection, support and load colouring is one scalar column per vertex: resend that column only | 4 bytes per vertex instead of the whole scene |
| OP-04 | Animation frames live in one GPU buffer; frame change moves an attribute offset | Measured: no re-upload |
| OP-05 | Picking by a GPU id pass in the page; no JavaScript BVH | BVH build 1.1 s at 500k vertices |
| OP-06 | Sketch drawn as SVG in plane coordinates under one matrix (the camera is orthographic, so the projection of a plane is affine); today the lines are triangles rebuilt on every zoom in `set_view` | SVG pan 16.7 ms at 2000 entities in Chromium; `non-scaling-stroke` not measured, check in P4 |
| OP-07 | Above a triangle threshold draw feature edges, not every mesh edge | All edges at 1M triangles cost 4x the shaded frame |
| OP-08 | Coalesce pointer messages to one in flight | Round trip 0.3-7 ms |

## 5. Phase plan (one port session per phase)

| Phase | Content | Ids | Depends on |
|-------|---------|-----|-----------|
| P1 | `cad_host` skeleton, `viewport.js`, binary scene route, Assembly Joints over it; native assembly window removed | AJ-01..07, CH (subset in use), V3-01..03, V3-08, NF-01..03, OP-01..03, OP-05 | ADR-036 |
| P2 | Members on `cad_host`: tools, typed values, menus, ribbon, tree, inspector, save, recovery | MEM-01..08, CH-01..11 | P1 |
| P3 | Solid core: open and save, selection, fixtures and loads, cards, mesh, solve, results, legend, animation | SOL-01..05, SOL-07..09, SOL-17, SOL-18, V3-04..07, V3-09, NF-04..06 | P2 |
| P4 | Sketch and feature history (`sketch.js`) | SK-01..06, SOL-06, OP-06 | P3 |
| P5 | Studies, multi-case, guidance, advisor, edge check, hand-off | SOL-10..16 | P3 |
| D | Dashboard page (independent of P1-P5; can run at the same time) | DSH-01..07, NF-07 | none |
| P6 | Result viewer and terminal launches over `cad_host`; delete `gpu_viewer/{gui,render,window}`, egui, wgpu and winit-egui dependencies; release check | VW-01, VW-02 | P1-P5, D, every other port |

Until P4 lands, the native Solid window stays the dashboard's FEA entry; `cad_host` is reached by its own flag
(`--gpu-solid-html`), so no feature is lost between phases.

Windows window self-test: one workflow `cad-html-windows.yml`, extended each phase. It must assert that a WebGL2
context exists and that a pixel was drawn (ADR-036, no GPU); a machine without a context gets a message, not a blank view.

## 6. Release packaging gap (reported, not fixed here)

The release does **not** ship the WebView2 Fixed Version folder that ADR-025 relies on.

- `.github/workflows/app-tui-build.yml` stages `app-tui.exe`, `THIRD-PARTY-NOTICES.md` and `licenses/` only. No
  download step, no version pin, no hash.
- `html_kit/runtime.rs::choose_runtime` would find `Microsoft.WebView2.FixedVersionRuntime.*` beside the exe;
  otherwise it needs the installed Evergreen runtime.
- Also missing: the Windows 10 folder ACL grant (a zip does not keep ACLs; the program only prints the `icacls`
  commands), the runtime's licence notice, an update step, a CI test with the Fixed Version folder, and a release
  smoke test that still checks the native dashboard's window title.
- Once the dashboard is HTML, no runtime means nothing opens. The only fallback is the dialog in
  `html_kit/window.rs::no_view`; it must cover the dashboard and point at the terminal head.
- Unverified, check on Microsoft's page before quoting: WebView2 supports Windows 10 1709 and later; the Fixed
  Version folder is over 250 MB unpacked.

The manager is putting this in its own task. It must land before P6 and before the dashboard phase D ships.

**Update 2026-12-12:** the release now ships the pinned runtime, grants the access and self-tests it
(`docs/webview2-runtime.md`). Still open from the list above: the release smoke test checks the native dashboard's
window title, and once the dashboard is HTML its `no_view` dialog must be checked and point at the terminal head.
