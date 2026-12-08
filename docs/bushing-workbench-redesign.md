# Bushing workbench redesign (HTML window)

Status: mockup C approved 2026-12-07; P1-P3 built (PRs 442, 443, 447); P4 (dashboard tile opens the page as its own process, native window removed) done 2026-12-07, see ADR-028. P3 audit: every inventory id is reachable through the page; gaps found and fixed were A13 (edge tabs), the picker search not updating while typing (C1-C5), the CV fields without edit boxes (G3), legend position (H1) and the header wrapping at 1280 px. Bridge tests `a_picker_reaches_its_library...`, `the_inputs_hold_the_advanced_sections...`, `the_cross_check_cv_fields...`, `the_quick_check_runs...`, `save_and_export...` cover the flows; the engineering behind them is `editor/bushing/tests.rs`.
Request (owner, 2026-12-07): "make it modern and aesthetically pleasing like the taper workbench. Do not remove any
existing feature. Transition to the new UI/UX platform."

Platform: an HTML page in a system web view (ADR-025 Taper, ADR-027 Search): `app-tui/src/bushing_host/` (new), started with
`--gpu-bushing-html [case]`. The Rust window model `editor::bushing::BushingSession` stays the one backend. The page
renders what the session already produces (`workbench()` cards, `value_card()`, `menus()`, `status()`, `title()`); no
engineering logic in JavaScript, no solver change.

Mockup: `.audit/bushing-workbench-modern-mockup-c.html` (every inventory id below carries `data-f="ID"` in the mockup;
`.audit/check-bushing-mockup.py` fails when an id is missing).

## Every feature stays: inventory

Source of each item: `bushing/cards.rs` (cards), `mod.rs` (session, keys), `picker.rs`, `library.rs`, `file.rs`,
`fe.rs`, `drawing.rs`, `sketch.rs`, `edge_matrix.rs`, `handoff.rs`, `toolboxes/bushing/{model,advice,report,edge_check}.rs`.

### A. Window, file, session

| Id | Feature | Behaviour to keep |
|---|---|---|
| A1 | Title and dirty mark | `Bushing | <case name> *` while unsaved. |
| A2 | Case identity | Case name, file path (`bushing-case.json` default; `--gpu-bushing-html [path]`). Units chip `in . lbf . ksi . degF`; inputs are US customary only. |
| A3 | Undo / Redo | `Ctrl/Cmd+Z`, `Shift+Ctrl/Cmd+Z`, `Ctrl+Y`; limit 100; disabled with reason ("nothing to undo"). Every typed, picked, toggled or fix edit is one step; a typed value equal to the current one is not an edit. |
| A4 | Save | `Ctrl/Cmd+S`; refused with "Save conflict: file changed externally; reopen before saving." when the file changed on disk. |
| A5 | Export report | Writes `<case>.report.txt` beside the case; status line says where. |
| A6 | Send joint to FEM... | Dialog: summary rows (Housing, Bushing, Load, File), option Plane stress 2D with fit contact (about 4 s) or 3D solid (about 30-60 s), Keep linked (always on, locked), solve-time note, Cancel (`Esc`), "Send and open FEA Workbench" (`Enter`). Disabled with the reason when no FE model exists. Saves the case first. |
| A7 | Status line | Last message (applied fix, save, export, errors), "Edge check running (n s)...", "Nothing to draw yet: why", FE solve status. A message stays until the next action. |
| A8 | Recovery | Autosave `<case>.recovery.json` every 30 s while dirty; restore offered at start. |
| A9 | FEA link | Chip "linked to the FEA Workbench" when `<case>.fea.json` exists; heartbeat; a change the FEA Workbench writes into the case file is taken in once a second as one undo step unless this window has unsaved edits (then a message says so). |
| A10 | Stackup provenance card | "Calculated stackup hole" (source file, member, revision, current hole, angularity cleanup, adopted hole, ENLARGED reason, wall policy) first in Inputs when the case came from Hole Perpendicularity & Alignment; survives edits and saves. |
| A11 | Menus | File (Save, Export report, Send joint to FEM), Edit (Undo, Redo), View (Split, 3D, Axial section, Cross-section, colour fields, Quarter cut, Reset view), Tools (Edge check, Edge check + contact FE, Cancel edge check `Esc`, Fixes, Quick FE check `Ctrl/Cmd+Enter`, Cancel FE check). Page: same entries in the header and a command menu. |
| A12 | Skipped values | Opening a case that holds values the model refuses: "Not applied from the file: ..." in the status line. Files declaring other units are refused; older files without a declaration read as in-lbf-ksi-F. |
| A13 | Narrow window | Below 1100 px the results leave the layout and open from an edge tab that shows the verdict chip; below 700 px the inputs do the same (drawer.html behaviour). |
| A14 | Keyboard | `Ctrl/Cmd+S`, `Ctrl/Cmd+Z`, `Shift+Ctrl/Cmd+Z`, `Ctrl+Y`, `Ctrl/Cmd+Enter` Quick FE, `Esc` cancels edge check / closes dialog or picker, `M` mesh edges, Enter/Esc in value edit. |

### B. Inputs (one card per section, form order; section content follows the model)

| Id | Section / row | Behaviour |
|---|---|---|
| B1 | Bore & Fit: Fit type (Press / Shrink / Clearance / Slip, direct segmented), Bore diameter (opens the reamer picker), Bushing ID (opens the ID picker), Interference | Fit type keeps its undo / thermal-assist behaviour. |
| B2 | Housing Geometry: Housing length, width, edge distance | |
| B3 | Materials & Friction: Housing material (picker), Bushing material (picker), Friction coefficient (picker of typicals), Delta T (degF) | |
| B4 | Load | lbf, toward the free edge. |
| B5 | Advanced settings (shown / hidden) | Reveals B6-B11; not an undo step. |
| B6 | Tolerances: entry mode (Nominal +/- Tol, Min / Max), Bore band, Interference band | Text forms `+0.001/-0.0005`, `+/-`, limits; characters digits . + - / , space +/- accepted. |
| B7 | Installation: End constraint (Free / One End / Both Ends), Min wall straight, Edge load angle (deg) | |
| B8 | OD Geometry: Bushing type (Straight / Flanged / Countersink (OD)); Flange OD and thickness only when Flanged; Min wall neck | |
| B9 | ID Geometry: ID type (Straight / Countersink (ID)); when Countersink: mode (Depth+Angle -> Dia, Dia+Angle -> Depth, Dia+Depth -> Angle) and only the two numbers that mode needs, each with its tolerance band | |
| B10 | External Countersink (OD countersink only): mode, dia / depth / angle, tolerance bands | |
| B11 | Install Thermal Assist: Enabled / Disabled; housing and bushing temperatures when enabled | |
| B12 | Value editing | Click a row: type, Enter applies, Esc cancels; first character replaces the value; numeric characters only; 40 characters; an invalid entry leaves the value and the status line says why. A row a failing check points at is marked `!` (`related_inputs`). The page uses real inputs, the backend still validates. |
| B13 | Units note | "US customary inputs only. ! marks an input a failing check points at." |

### C. Pickers and library (value cards)

| Id | Feature | Behaviour |
|---|---|---|
| C1 | Bore picker | Search field + list of 12 around the current bore: size label, nominal, tool tolerance, tags (Preferred / shipped); "n more: type to narrow"; "Type a value" for a non-catalog bore; choosing sets the bore and its band (reamer). |
| C2 | Bushing ID picker | Search + list (drill or saved sizes) with label and ID; "Type a value". |
| C3 | Material picker (housing, bushing) | Search + list; current first; E and Fy or alloy / temper / form per row. |
| C4 | Friction picker | Typical coefficients with label and note; "Type a value". |
| C5 | Manage library | Reamer, Material, Bushing ID libraries (#242): list with search, source (shipped / saved) and Preferred tag, Add an entry, Edit (form with the library's fields, Preferred toggle, Delete this entry, Save / Back), Import file (path field, "adds new entries; asks on a conflict"), Export (path shown), import conflict view (Keep saved, Overwrite, Keep saved all remaining, Overwrite all remaining), Back / Close. Saves read back before the model refreshes; a material in use cannot be deleted; shipped reamers are read-only except Preferred. |
| C6 | Library fields | Reamer: Size label, Nominal, Tool tolerance + / -, Notes. Material: Name, E, Fty, Fbru e/D 2, Fbru e/D 1.5 (0 = none), Fsu, Ftu, Poisson ratio, CTE. Bushing ID: Label, ID. Validation messages as today. |

### D. Verdict, checks, fixes

| Id | Feature | Behaviour |
|---|---|---|
| D1 | Verdict | PASS / REVIEW with "n failing" and "governing: <check> MS <margin>"; chip in the header and view footer. |
| D2 | Why? | Toggles the list of every check that is not passing (fail `x`, warn `!`) with its detail, each linking to its fixes; edge advisory line; "Every check passes."; last input error; "Applied: ..." line. |
| D3 | Fixes for <check> button | Opens the fixes of the governing failing check (or the first failing with a fix). |
| D4 | Ways to fix | Opens automatically while a check fails (folded otherwise): tag = option count; Keep chips (Bore, Interference, Edge distance, Load) filter options, saved in the case; options grouped by failing check; each: summary, what it changes, impact lines (two moved values when not selected), warnings; selected option shows "clears: ...", all impact lines, note, "Apply this option" or "Needs a manual change."; when nothing keeps the chosen values the options are listed with "(you keep ...)"; "Show every failing check" when filtered to one. |
| D5 | Margins of safety | Bars for every candidate margin on one scale (lo -0.5, hi 1.0), governing tagged, failing ones clickable to their fixes, non-finite margin shown n/a. |

### E. Result cards

| Id | Card | Content |
|---|---|---|
| E1 | Install | Figures: Install force (range min to max) and Retained force (at service delta T / in service, thermal assist note); printed formula F = mu p pi D L only while it reproduces the solver's number. |
| E2 | Fit | OD installed (range), Interference (target, range, thermal delta, install assist), Straight wall (range) and Neck wall with margin and fix link, Tolerance status OK / clamped / INFEASIBLE with note count, tolerance notes, Clearance / Slip with positive interference note. |
| E3 | Contact & stress | Contact pressure (range), Housing hoop and Bushing hoop with margin / fix link, Axial housing / bushing with end-constraint label (or "Axial, both 0 psi"). |
| E4 | Edge distance | Actual e/D (e, D), Needs sequencing and Needs strength with margins / fix links. |
| E5 | Through-wall stress | Plot of hoop (solid) and radial (dashed) Lame stress against r through the bushing and housing, bands Bushing / Housing to equivalent OD, mark at the housing bore value; under the 3D model in Model view, else in the results pane. |
| E6 | Checked stat rule | A stat tied to a check shows `MS +x.xx`, warning tone and "fixes" while that check fails; margins below `WARN_MARGIN` warn. |

### F. Views (centre)

| Id | Feature | Behaviour |
|---|---|---|
| F1 | Views | Split, 3D, Axial, Cross; a footer with PASS / REVIEW, governing check, margin. |
| F2 | 3D joint | Housing and bushing from the inputs (flange, countersinks, thickness); orbit by drag, zoom by wheel, pan; read-only (no click or selection). Fields: Hoop stress, Radial stress (closed-form Lame, psi, with colour legend and range), Parts (geometry only, key colours Housing / Support / Load / Bushing, editable colours, reset). Quarter cut on / off ("three-quarter section" / "whole joint"), Mesh edges (`M`; display tessellation, not FE), Reset view (isometric), standard views, display style, background. Hint: "View only; the inputs drive the picture". Empty state "Nothing to draw: why". |
| F3 | Axial section A-A | Hatched drawing through the bore with dimensions (ID, bore, e, t), free edge note, fit leader, flange leader, centre line. |
| F4 | Cross-section | The cross-section sketch with its dimensions and loads (as `sketch.rs`). |

### G. Cross-checks

| Id | Feature | Behaviour |
|---|---|---|
| G1 | Edge distance estimate | Tag: not run / running / current / stale; open after a run. Buttons: Run quick check, Run with contact FE (about 3 s), Cancel (also `Esc`); running line with elapsed time; "Inputs changed since this run; it re-runs when they settle." (auto rerun after 400 ms). |
| G2 | Matrix | Summary line (e/D, load, bearing limit, fit pressure); one table per target (applied load, bearing limit): rows = models, columns Nominal / P90 / P95 / P99, chips green when the actual e/D carries it, amber when short; roles: contact FE "best estimate", legacy "governing" (tinted); footer with actual e/D and amber note; models not evaluated listed with reason; best estimate sentence; governing / advisory sentence ("never changes PASS / REVIEW"); NACA TN 1503 validation text; 3D bracket note; first-yield and chance-of-failing lines; recommended lines of the run. |
| G3 | Uncertainty | CV percent fields (overall and per model), 0..100, session only (not in the case), rerun after 400 ms. |
| G4 | Quick FE check | Plane-stress FE of the joint with fit contact (about 8 s) as a check on the closed form: Run / Cancel, "Solve running, n s", FE mean / peak pressure, Lame closed form, FE minus Lame (psi and %, warn above 15 %), Open arc, Max von Mises, caveat text, stale note, "Not available: why". Tag not run / running / current / stale. Never changes the verdict. |

### H. Shared viewer controls the 3D view inherits from the window

| Id | Feature |
|---|---|
| H1 | Orbit, pan, zoom, standard views (Front, Back, Left, Right, Top, Bottom, Isometric), display style (shaded, edges,
hidden lines, wireframe), background, colour key with editable colours and reset, result legend, legend positions,
help overlay, theme (light / dark / circadian palette). The page keeps all of them in the 3D toolbar (View menu) or the header. |
| H2 | Host options | WebView2 runtime folder choice (Windows), as Taper and Search. |

Layout decisions for the owner (mockup C): Through-wall stress is a collapsible drawer under the views (was in the results pane unless the 3D view was alone); results are tabs (Results, Ways to fix, Cross-checks) under a fixed verdict card; Ways to fix is the open tab while a check fails (the native window opened it under the verdict). Nothing is removed.

## Page architecture (after approval)

Same as Search (ADR-027): `bushing_host/{bridge,model,window,ui}`; `model.rs` serializes `Workbench`, the open
`ValueCard`, menus, status, title; every `UiAction` becomes a small number valid for one snapshot generation; field text goes
back as `field {id, text}`; 100 ms tick; palette roles as CSS variables; 3D and plots drawn in the page from backend
data (vertices and stress values from `drawing::scene`, the Lame samples, the sketches); NumberFlow for animated numbers.
Phases: P1 host + shell + inputs + verdict/results; P2 drawings, 3D, plot; P3 pickers, library, Send, files, edge
matrix, Quick FE; P4 dashboard tile, remove the native window, ADR, docs.
