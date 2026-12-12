# Preload Analysis workbench redesign (HTML window)

Status: built 2026-12-12 (one branch). Decision: `docs/adr/ADR-034-preload-html-window.md`. Audit that fixed the inventory:
Preload Analysis read-only audit at `main b507760` (ids PR-01..56, findings 1-8).

Request (owner, 2026-12-07 and 2026-12-12): move every remaining workbench to the HTML window design, add features that
clearly help, optimize; no feature removed.

Platform: an HTML page in a system web view (ADR-025/027/028/030). `app-tui/src/preload_host/` (page, window, tests) over
`page_host` over the one backend, `editor::preload::PreloadSession`, started with `--gpu-preload-html [case]` (the
dashboard tile starts that process). No mechanics in JavaScript. Layout mockup:
`.audit/preload-workbench-modern-mockup.html`.

Layout: header (title, chips, Undo / Redo / Save / Export report, File / Edit / Tools menus, Help, theme), three steps
(1 Inputs, 2 Results, 3 Report), three panes. Left: one input card per form section. Centre: the 3D joint or the
dimensioned section, with the joint-curves drawer under it. Right: the verdict as the hero, then the result cards.

## Every feature stays: inventory

| Id | Feature | Where it is now |
|---|---|---|
| PR-01..06 | Analysis mode and its number (torque, preload, turns, snug preload, embedment) | Left pane: cycle button and edit boxes; also Tools > Analysis mode |
| PR-07, 08 | Tightening from; head bearing radii | same card |
| PR-09..12 | Thread and bearing friction, bearing contact radii | left pane edit boxes (long labels wrap) |
| PR-13 | Bolt picker | value card (modal); Tools > Bolt |
| PR-14..16 | Thread major diameter, shank length and diameter | Fastener card |
| PR-17 | Joint template picker, Random joint | value card; Tools > Joint template |
| PR-18..20 | Member fields, add (up to 6) and remove (down to 1) | member cards; "Members (n/6)" chips |
| PR-21..23 | External load, slip check, strength limits | toggles and their numbers; their result cards |
| PR-24..34 | Advanced settings (friction model, prevailing torque, member stiffness, cone, thread detail, fastener E / nu, member OD, uncertainty, Monte Carlo, thread load distribution) | Advanced toggle and rows |
| PR-35 | Typed edit rules | The session's own prompt; text that is not a number is refused whole (see Findings) |
| PR-36 | Field hints | Tooltip on the input row |
| PR-37 | Verdict | Hero, plus a PASS / REVIEW / INVALID chip |
| PR-38..46, 48 | Joint stack, torque, stress, service, slip, deformation, rotation, uncertainty, thread load, warnings, drawing note | Right pane cards |
| PR-47 | Member FE cross-check and running state | Result card; "member FE running" chip |
| PR-49 | Picture: see-through members (35 %), solid bolt and cut faces, FE stress fields | 3D view (`view.js` blends the members) |
| PR-50, 51 | Tree and ribbon | Removed on purpose: the tree listed what the left and right cards show; ribbon commands are header actions, menus and chips |
| PR-52 | Menus File / Edit / Tools | Header menus |
| PR-53 | Export report | Header primary button, File menu, step 3 dialog |
| PR-54 | Save, Undo / Redo, recovery, save conflict, dirty mark | Header, keys, File > Restore, File > Reload from file |
| PR-55 | Status line | Status bar |
| PR-56 | Step states | Steps 1..3; Report is done once the case is saved |

## Reachability

`app-tui/src/preload_host/tests.rs` drives the page's bridge over a real session and names the ids beside each assert
(modes and tightening PR-01..12 and 14..16; typing, verdict and undo PR-35, 37, 54, 55; members and switches PR-18..34,
38..46, 48; pickers PR-13, 17, 52; section, curves, report PR-49, 53; save, reload, conflict, recovery PR-54, 56).
PR-36 and PR-47 are in the first-tick test. The session tests (`editor/preload/tests.rs`) cover the FE worker, file and
picker behaviour; `--selftest` drives the real page. PR-50 and PR-51 are the documented removals.

## Added

- **Section view**: dimensioned cut through the axis with the pressure cone (`editor/preload/section.rs`).
- **Joint curves**: torque to preload (with the uncertainty band) and bolt / clamp load against external load, from
  repeated calls of the solver (`PreloadModel::curves`), cached per edit.
- **Report**: verdict line, units and every input.
- **File > Reload from file**: the way out of a save conflict.

## Findings fixed with the port

1. Audit 1: a "member FE running" chip.
2. Audit 2: the solver accepted a member OD not larger than its hole, a bearing face hole not smaller than the cone, any
   cone angle, negative loads and unbounded Monte Carlo or engaged-thread counts (garbage or a hang). Now rejected, with
   a sentence instead of the debug form of the error.
3. Number boxes filtered typed text (`1/4` became 14, `1,5` became 15): refused now, in every `page_host` window.
4. Audit 3, 4: the dead test helper became a real test; unknown file keys are reported; repeatable random joints, sparse
   files and zero thickness are tested.
5. Terminal wording in value text and hints ("press g", "Enter to choose") removed (audit 8).

## Measurements

Measured on the development Mac, test profile (dependencies optimised). The egui window it replaces was not measured
before removal, so there is no before figure.

| What | Figure |
|---|---|
| Open the session and the first messages | 27 ms |
| Typed edit to its new snapshot (slowest of 6) | 34 ms |
| Snapshot message | 27-31 KB |
| Scene message (3D joint) | 370 KB before the FE answer, 490 KB with stress fields |

Nothing measured slow enough to change; the scene is sent only when it changes. Web-view start-up was not measured
separately.

## Open

- Units are US customary only (audit 5): the US / SI switch is a separate shared `html_kit` pass.
