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

The release ships a Fixed Version folder (`Microsoft.WebView2.FixedVersionRuntime.<version>.x64`, holding
`msedgewebview2.exe`) next to `app-tui.exe` (`docs/webview2-runtime.md`); another can be chosen under Options. It cannot
be on a network share or inside the Edge browser's folder. On Windows 10 it needs read access for the app container
accounts: the program grants it itself on the shipped folder; for a chosen folder the Options dialog shows the commands
and can run them:

```
icacls "<runtime folder>" /grant "*S-1-15-2-2:(OI)(CI)(RX)"
icacls "<runtime folder>" /grant "*S-1-15-2-1:(OI)(CI)(RX)"
```

If no web view can start, the program says why and offers to choose a folder.

## Self test

`app-tui --gpu-taper --selftest [report.txt]` loads the sample, solves it, drives the page (3-D view, edge picking,
section, units, undo, export, import, options, animated numbers) and exits with a failure code if anything is wrong. It does not touch
the autosaved session. `.github/workflows/taper-surface-windows.yml` runs it on hosted Windows.

Evidence (2026-12-05, macOS, release build, system WebKit): 14 of 14 checks pass; the sample solved in 11.9 s on a
machine under load. The Windows host code type-checks for `x86_64-pc-windows-gnu`; it has not run on Windows yet.

## Animated numbers (NumberFlow)

The Search window (`app-tui/src/search_host`) serves these same vendored files; do not add a second copy.

Result (2026-12-06): **works**. `number-flow` 0.6.2 (MIT, the framework-agnostic `<number-flow>` web component) is vendored
in `app-tui/src/html_kit/ui/vendor/` (moved from `taper-surface/ui/vendor/` by ADR-030) (about 24 KB, six ES modules, no bundler), served by the `taper://` protocol and loaded by
`numberflow.js` as a module script. Nothing is fetched at run time; the CSP is unchanged (`script-src 'self'`; the
component's `<style>` inside its shadow root is covered by the existing `style-src 'unsafe-inline'`).

- **Where.** The selected point's X / Y / Z, the "Points (N)" heading, and the table summary line (point count, flagged
  count, last solve time). Not animated: the draft preview (it changes on every keystroke), table cells, the row list,
  the hover readout (pointer rate) and every input field.
- **Why persistent elements.** The panels are rebuilt through `innerHTML`, which would create a new element each time
  and animate nothing. `flow(key, value, digits)` writes a placeholder carrying the plain `toFixed` text; after the rebuild
  `mountFlows(root)` swaps each placeholder for the one `<number-flow>` kept per key and calls `update()`, so the old
  digits roll to the new ones. A key is scoped to its container and to the point id, so selecting another point does not
  animate from the previous point's value. Without the library (not loaded yet, or missing) the page shows the same text.
- **Precision.** `dec()` stays the only policy. The value handed to the element is the already-rounded number
  (`+v.toFixed(d)`) with `minimumFractionDigits = maximumFractionDigits = d`, `useGrouping: false` and `locales: 'en-US'`
  (a decimal comma would differ from `fmt()`). Rounding by `Intl` is therefore never what decides a digit: `toFixed` and
  `Intl` can round a half-way binary value differently. The self test checks the element's printed digits equal `fmt()`.
- **Reduced motion.** The component's `respectMotionPreference` is on by default; with `prefers-reduced-motion` it sets
  the value without animating.
- **Local changes to the vendored files.** `lite.mjs` and the `ssr-*.mjs` chunk import `BROWSER` from `esm-env`; the
  import points at `vendor/esm-env.mjs` (`export const BROWSER = true;`). Two comments in `lite.mjs` that quote
  web addresses were dropped (a test forbids web addresses in `ui/`). Updating the library means redoing both edits and
  adding any new file to `taper-surface/src/ui.rs` and the asset test in `app-tui/src/taper_host/mod.rs`.

Evidence (macOS, release build, system WebKit): the self test gains five checks that pass: the element is defined; three
animated coordinates; their printed digits equal `fmt()` (8.9968 / 1.4983 / 0.9077); the same element survives a panel
rebuild; the summary line is animated; and 51 Web Animations run at the peak when switching in to mm re-solves the points.
A separate page (served locally, Chromium) showed the rolling digits inside the `.xyz` cells and negative values
(`-0.0517`) printed correctly. Not verified: the real window was not captured on screen (macOS would not capture it), so the look
inside the window rests on that page; WebView2 on Windows has not run it here (the hosted Windows self-test job is the
check); a user with `prefers-reduced-motion` set was not run, only read from the library source.

Where the Search workbench could use it: any figure that changes in place while the user watches, for example the
running match / file counts and elapsed time during a search, the result total, and per-file progress percentages.
Keep the same rules: persistent elements keyed by the figure (the result list itself is rebuilt, so it should not
animate), `Intl` options derived from one precision function, and plain text as the fallback. Counters that tick
many times a second (files scanned) should be throttled to a few updates a second or left as text, or the
animation never settles. The vendored modules and the `mountFlows` helper can be shared by moving them to a common `ui/` folder
if Search becomes an HTML window.

## Limits

- Not validated against a physical part or a CAD system's measurements; it computes on the surface defined by the
  typed nodes and patch rules, which is an assumption about the real part.
- Hosted Windows CI runs the installed WebView2 runtime. A Fixed Version folder on Windows 10, an offline machine and
  a machine without administrator rights have not been tried.
- On macOS (development only) there is no Edit menu, so keyboard copy and paste may not reach the page.
