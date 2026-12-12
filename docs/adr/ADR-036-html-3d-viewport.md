# ADR-036: FEA Workbench, Assembly Joints and dashboard as HTML windows; 3D in WebGL2

Status: proposed 2026-12-12 (owner direction: no workbench stays native). Builds on ADR-025, ADR-030. Supersedes, when
the port lands, ADR-017 (direct wgpu front end) for these windows and ADR-024 (in-window tabs).

## Context

The last native windows are the FEA Workbench (Members and Solid), Assembly Joints and the dashboard, drawn with egui
and a wgpu viewport. The open question was whether an HTML page in the system web view can carry a real-time 3D view
and a sketch canvas. The editor sessions themselves import no GUI library and already describe their chrome as data
(`trait Authoring`).

## Decision

1. One host `app-tui/src/cad_host` over `trait Authoring` serves Members, Solid and Assembly. The page holds no model
   state; Rust stays the authority. A second host serves the dashboard over the existing pure `dashboard.rs`.
2. The 3D view is **WebGL2**: a port of `gpu_viewer/shader.wgsl`, orthographic camera owned by the page, one sample
   buffer per scene with frames addressed by attribute offset.
3. Geometry crosses the bridge as a **binary protocol response** (`fetch`), laid out as `gpu_viewer/transport.rs`.
   JSON state pushes carry only the scene revision.
4. **Picking:** a GPU id pass in the page for hover highlight; selection is still decided in Rust (the existing
   `click_with` / `box_select`), one pick logic for the model.
5. **Sketch:** an SVG layer in sketch-plane coordinates under one affine matrix (orthographic projection of a plane is
   affine). Hit testing, snapping and the constraint solver stay in Rust.
6. Vendor no 3D library. The renderer is small (about 150 lines in the prototype).
7. Port by the phases in `docs/html-fea-assembly-dashboard-design.md`; native windows are removed per phase only when
   their ids are all reachable.

## Measurements

Prototype: `.audit/html-3d-prototype/` (cube-sphere meshes, 1200 x 800 canvas). Machine: Apple M1, 7 GPU cores, 8 GB,
on battery with **macOS Low Power Mode on**, shared with other builds (load average 17-27 during the WKWebView runs,
11-14 during the Chromium run). Times are therefore pessimistic. Two WKWebView runs agreed within about 15 % except
the sub-millisecond round trips and the smallest sketch; the table gives run 1.

### macOS WKWebView (the shipped engine on macOS)

| Vertices / triangles | Binary scene: size, fetch, upload + first frame | Frame GPU time, shaded / with all mesh edges | GPU pick | Pick round trip to Rust |
|---|---|---|---|---|
| 5 k / 9 k | 0.5 MB, 13 ms, 5 ms | 0.5 / 0.6 ms | 0.05 ms | 0.3 ms (run 2: 1.0) |
| 51 k / 99 k | 4.8 MB, 23 ms, 21 ms | 1.0 / 1.8 ms | 0.05 ms | 1.3 ms (run 2: 0.4) |
| 161 k / 319 k | 15 MB, 57 ms, 50 ms | 1.5 / 4.2 ms | 0.03 ms | 0.6 ms |
| 501 k / 995 k | 48 MB, 181 ms, 150 ms | 2.8 / 12.6 ms | 0.05 ms | 1.0 ms |

- Animation (24 frames): 20 MB at 51 k (59 ms fetch), 65 MB at 161 k (184 ms fetch, 112 ms upload); frame changes
  re-upload nothing.
- The first GPU pick after a camera change redraws the id buffer: 5-33 ms once.
- Same static scene (51 k / 161 k vertices) by other routes: JSON over the protocol 173 / 689 ms fetch plus 145 /
  541 ms parse, 17 / 55 MB; JSON pushed with `evaluate_script` 558 / 2125 ms; base64 pushed 76 / 240 ms.
- Frame interval was 33 ms at every size, including 5 k with 0.5 ms of GPU work: WebKit appears to cap animation
  frames at 30 Hz in Low Power Mode. The GPU times are the ones that scale.

### Chromium (the built-in browser, same machine; page-generated mesh, no program bridge)

60 Hz at every mesh size. Frame GPU time 0.7 / 1.1 / 2.1 / 3.5 ms shaded, 0.8 / 2.1 / 5.0 / 14 ms with all edges.
Upload plus first frame 10 / 44 / 204 / 705 ms (includes building the edge list in JavaScript). GPU pick 0.2-0.4 ms.

### Sketch layer and pointer traffic

| Entities | WKWebView canvas redraw | Chromium canvas redraw | Chromium SVG pan frame | JavaScript hit test |
|---|---|---|---|---|
| 200 | 1.7-2.5 ms | 6-14 ms | 16.7 ms (vsync) | 0.02-0.05 ms |
| 2000 | 5 ms | 20 ms | 16.7 ms | 0.2-0.5 ms |
| 20000 | 38 ms | 135 ms | 33 ms | 1.3 ms |

Pointer message to Rust and answer back (WKWebView): 0.3-3.3 ms with 1 or 50 preview segments, 6.0-6.8 ms with 2000.

### Windows WebView2 (hosted `windows-latest`, no GPU)

AMD EPYC 7763 (4 logical processors), video adapter "Microsoft Hyper-V Video", Edge WebView2 158, installed runtime.
**WebGL2 works with no GPU**: ANGLE used the Microsoft Basic Render Driver (WARP, Direct3D 11). One run of each
configuration (run 48984845822, commit 41e8856, artifact `html-3d-prototype-windows`).

| Vertices / triangles | Binary scene: fetch, upload + first frame | Frame time, shaded / all edges | GPU pick: first, then | Pick round trip to Rust |
|---|---|---|---|---|
| 5 k / 9 k | 10 ms, 11 ms | 6 / 6 ms | 11 ms, 0.3 ms | 0.4 ms |
| 51 k / 99 k | 65 ms, 42 ms | 31 / 36 ms | 61 ms, 0.3 ms | 0.5 ms |
| 161 k / 319 k | 197 ms, 109 ms | 90 / 101 ms | 166 ms, 0.3 ms | 0.6 ms |
| 501 k / 995 k | 540 ms, 320 ms | 261 / 299 ms | 184 ms, 0.4 ms | not valid (below) |

- Without a GPU the view follows the pointer at about 30 frames a second at 50 k vertices, 11 at 161 k and 4 at
  500 k. Picking stays fast because the id buffer is redrawn only after a camera change.
- Same static scene by other routes at 161 k: JSON over the protocol 636 ms fetch plus 114 ms parse, JSON pushed
  1871 ms, base64 pushed 734 ms.
- Sketch at 200 / 2000 / 20000 entities: canvas redraw 1.3 / 7.7 / 57 ms; SVG pan held vsync (15.6 ms) at all three.
  Pointer round trip 0.5 ms (2000 preview segments: 2.7 ms).
- The 500 k pick round trip (147 ms, 76/100 agreement) is a harness fault: the frame timer gave up after 5 s but its
  animation loop kept turning the camera under the pick test. The loop is now stopped on timeout (not re-run). The
  500 k frame interval with all edges is affected the same way and is left out.
- **Negative result:** the second run, with `--enable-unsafe-swiftshader`, drew nothing (renderer name null, frame
  time 0.002 ms, GPU pick wrong) and its GPU columns mean nothing. The cause was not established. The flag is not
  needed, because WARP already provides WebGL2, and it is not adopted.

## Rejected

| Option | Why |
|---|---|
| WebGPU | Not available in the shipped macOS web view (`navigator.gpu` absent in WKWebView here); WebGL2 is enough |
| three.js or another library | A vendored dependency and licence for about 150 lines of shader and buffer code |
| Rust / FEA core compiled to WASM in the page | Second copy of model state, a WASM toolchain, a weaker CSP |
| Model logic re-written in JavaScript | Two authorities for numerics |
| Frames rendered in Rust and sent as images | A 1200 x 800 frame is megabytes per update |
| A wgpu child window inside the web view window | Keeps egui-era window code and two compositors |
| Local HTTP server and the user's browser | Ruled out by the owner (ADR-025) |
| JSON geometry, `evaluate_script` geometry | 4-40 times slower than the binary route (measured above) |
| JavaScript BVH picking | 1.1 s to build at 500 k vertices; the GPU id pass needs no build |
| Canvas 2D for the sketch | Negative result: in Chromium a redraw of 2000 entities takes 20 ms (20 000: 135 ms), and splitting the path did not fix it (batches of 200: 120 ms at 20 000; one stroke per entity: 14 ms at 2000). SVG with one transform held vsync at 2000 |

## Consequences

- egui, egui-wgpu, wgpu and the `gpu_viewer/{gui,render,window}` code leave the tree at the end (P6).
- No window opens without a web view runtime on Windows. The release does not ship the Fixed Version folder today
  (design doc section 6); that is its own task and gates the end of the program.
- **No GPU:** WebGL2 was available on a runner without one (WARP), so no browser flag is added. Large models are slow
  there (90 ms a frame at 161 k vertices). P1 asserts in the window self test that a context exists and that a pixel
  was drawn; reduced resolution while dragging is a candidate to measure, not yet tried. The native viewport was not
  measured on such a machine, so this is not a comparison. One runner is not every machine: a PC where WebView2 has no
  WARP fallback would still get no 3D view, and the page must say so instead of staying blank.
- The meshes measured are up to 1 M surface triangles. A volume solve larger than that sends only its surface
  (OP-02); the biggest model on record (NEMA17, 319 k nodes, 205 k Tet10) is inside the measured range.
