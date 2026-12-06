# Taper Surface workbench

Locates points on a surface with several tapers: the user gives nodes (X, Y, Z) and patches of 3 or 4 nodes, then
asks for points defined by offsets measured along that surface. Window: `app-tui --gpu-taper [project.taper.json]`
or the Taper Surface tile of the dashboard. Decision: `adr/ADR-025-html-workbench-window.md`.

## What a point can be

| Method | Definition |
|---|---|
| Cross offsets | Where two offset lines cross; a third offset is a cross-check (more than 0.005 in apart: "offsets disagree", best fit shown). |
| Point row | Points at a fixed spacing, or a given number, along one offset line, with start / end margins. |
| At X, Y | The surface at a typed X, Y; "Z near" picks a layer where several share it. |

An offset is a distance along the surface from: a line through nodes (a patch edge where two consecutive nodes share
one, else the shortest line), a typed or imported curve, a node, or a cut at constant X, Y or Z. Lines can be carried
straight on past their ends. On the map an edge, node or curve is picked by clicking; Shift-click extends a line.

## Geometry

- Four-node patch: Coons blend of its edges (bilinear / ruled when straight), or two triangles on either diagonal.
  Three-node patch: flat triangle, blended when edges are curved. Edges may be arcs or smooth curves through typed
  points.
- Past the surface edge the edge patch continues at its own slope, up to the project's margin; such points are
  flagged "extrapolated".

## Distance and accuracy

Distances are exact geodesics on a triangle mesh of the surface (window propagation, including saddle and boundary
vertices and sources along lines). The mesh is refined around each answer until the point moves less than the project
tolerance (default 0.0001); each point reports that last movement, and says when the target was not reached.

Evidence (`cargo test -p taper-surface --release`): flat and developable shapes against closed forms (planes, a
folded sheet, a cylinder helix), saddle, bumpy and three-patch-edge shapes against a dense Dijkstra reference, solved
points, rows, two layers, curved edges (including a straight continuation checked against the arc's tangent), and
three offsets.

Time on the built-in sample (12 nodes, 7 patches; Apple silicon, release): load under 0.1 s, a crossed point about
0.2 to 1 s, a row of 21 points about 3 s (about 6 s with a curved edge, 11 s measured on a loaded machine). The window
stays responsive: solving runs on its own thread, one point at a time, the selected point first.

## Files

- Project: JSON (`schema` 1). Lengths in the project's unit; switching in / mm restates every length.
- Import: nodes `ID, X, Y, Z` and patches `ID, N1, N2, N3[, N4]`, comma, semicolon or tab separated (an Excel paste).
  The unit of imported numbers must be chosen. Nothing changes unless every row reads.
- Export: CSV, one line per point (one per station of a row); unsolved points keep empty coordinates.
- Compare: solves another revision's geometry with the open project's definitions and lists what moved.
- The session is autosaved to `<app data>/GSEngineeringToolbench/taper-surface/autosave.json` shortly after each
  change and restored on the next start. Save writes the project file (the previous copy is kept as
  `*.previous.json`). Two open windows share the one autosave: the last change wins there; saved files are separate.

## WebView2 on Windows

Put the Fixed Version folder (`Microsoft.WebView2.FixedVersionRuntime.<version>.x64`, holding
`msedgewebview2.exe`) next to `app-tui.exe`, or choose it under Options. It cannot be on a network share or inside
the Edge browser's folder. On Windows 10, if the window stays blank or fails to start, grant the app container
accounts read access (the Options dialog shows the commands and can run them):

```
icacls "<runtime folder>" /grant "*S-1-15-2-2:(OI)(CI)(RX)"
icacls "<runtime folder>" /grant "*S-1-15-2-1:(OI)(CI)(RX)"
```

If no web view can start, the program says why and offers to choose a folder.

## Self test

`app-tui --gpu-taper --selftest [report.txt]` loads the sample, solves it, drives the page (3-D view, edge picking,
section, units, undo, export, import, options) and exits with a failure code if anything is wrong. It does not touch
the autosaved session. `.github/workflows/taper-surface-windows.yml` runs it on hosted Windows.

Evidence (2026-12-05, macOS, release build, system WebKit): 14 of 14 checks pass; the sample solved in 11.9 s on a
machine under load. The Windows host code type-checks for `x86_64-pc-windows-gnu`; it has not run on Windows yet.

## Limits

- Not validated against a physical part or a CAD system's measurements; it computes on the surface defined by the
  typed nodes and patch rules, which is an assumption about the real part.
- Hosted Windows CI runs the installed WebView2 runtime. A Fixed Version folder on Windows 10, an offline machine and
  a machine without administrator rights have not been tried.
- On macOS (development only) there is no Edit menu, so keyboard copy and paste may not reach the page.
