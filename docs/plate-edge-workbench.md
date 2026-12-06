# Plate Edge workbench

A native window (`app-tui --gpu-plate-edge`, dashboard tile "Plate Edge", `EditorKind::PlateEdge`, case file `plate-edge-case.json`) for one question: a pin or
fastener in a hole near a free edge of a plate, loaded toward the edge. What load does each failure mode allow, and which
governs? Advisory only: the legacy `Fbru + 0.8 p` check in the Bushing workbench stays the governing check and nothing here is
promoted to it (owner rule, `docs/edge-distance-crosscheck.md`).

## What the person gives

* **Plate material**: a library material (the MIL-HDBK-5J catalogue plus the curated table, found by typing part of an alloy,
  temper or id) or custom values (E, nu, Fty, Ftu, Fsu, Fbru and Fbry at e/D 2.0 and 1.5).
* **Fastener or pin**: a nominal size (the NAS6200-series diameters of `fastened-joint-solver`) and a source: a specification
  class (tension and double-shear ratings only), a library material (adds yield and bearing), or custom. Shear planes (1 or 2)
  and the bending span.
* **Fit**: clearance, press-fit, interference (diametral values) or a custom contact pressure. The hole is the pin diameter less
  the interference (plus the clearance).
* Edge distance, thickness, pin-hole friction, and the FE mesh mode (graded, graded + converge, fixed fine).

## What it computes, and from where

| Row | Source |
|---|---|
| Bearing onset (yield) | `Fbry(e/D) D t` from the material table, the 2 % D offset definition (`edge_check::modes`) |
| Bearing ultimate | `Fbru(e/D) D t` (`mechanics_core::materials::fbru_at_edge_ratio`) |
| Shear-out | handbook two-plane rule `2 Fsu t (e - a cos 40 deg)` less the fit's `p D t` (the 40 deg is the handbook's angular start of two parallel planes), and the elastic stress field's mean shear on the *derived* plane of least capacity (`edge_check::shear::scan`: start angle, inclination, up to planes of the two halves meeting at the load line); the tangent planes `y = +-a` stay as a labelled comparison |
| Tear-out | mean hoop tension across the ligament = `Ftu` (elastic field, mode `Splitting`) |
| First yield, collapse | elastic field; the 2D contact FE (plane strain, advisory) when run |
| Pin shear / bearing / bending | closed forms (planes x Fsu x pi D^2/4; Fbru of the pin x D t; Fty pi D^3/32 against `M = P L/8` double shear or `P L/2` single) |

A row that cannot be computed carries the reason instead of a number (a bolt specification gives no yield or bearing strength;
a material with no tabulated `Fbry`; e/D below the 1.5 where the handbook tables stop). The lowest finite row among the
governing ones is shown as "Governing". Each failure mode is asked of the shared models one at a time
(`edge_check::runner::mode_capacities`, the same bisection `capacity()` the report uses).

FE bearing response (`lug_solver::bracket`, the driver of the 3D bracket study moved out of the test): a rigid pin driven toward
the edge in a clearance or line-to-line hole, or an elastic pin (a ring of the pin's `E`, `nu` around a rigid core of 0.4 of the hole radius) pressed in by interference (in 3D only on the measured meshes, as an advisory guideline), as 2D plane strain, 2D plane stress and a 3D Hex27 solid (quarter model), the
housing elastic-perfectly-plastic at `contact_model::flow_stress`. Each gives three loads from its load-travel curve: the
onset of yielding (secant stiffness 5 % below its initial value), the 2 % D offset load, and the collapse load at 0.1 D of
travel, plus the deformed model coloured by equivalent plastic strain. The Results step shows them as a load against pin
travel plot (one curve per idealisation, onset marked, and the contact FE collapse as a point), a table with one column per
idealisation (the three lines in three palette colours, plane stress dashed, onset as a dot on each curve) (onset, yield, collapse, spread against plane strain, mesh, dof, seconds) and a mesh table (one row per mesh,
with the change from the previous one; a single graded mesh says it has no convergence check).

## The window (the mockup layout, 2026-11-24)

The owner approved the later interior layout in `.audit/plate-edge-modern-mockup.html` on 2026-12-04. The implementation keeps
the shared app frame and three-pane `Look::Boxed` shell. A hero above the model names the lowest current advisory capability,
its load, and the separate legacy `Fbru + 0.8 p` governing check. After an edit, the hero shows a computing state until the
quick allowables refresh. Undo, Redo and Evidence tables appear among the workbench actions; results still retain their
existing cards and FE limitations below. This changes the order and presentation of evidence, not the calculations.

The window is the three-pane workbench of `.audit/edge-workbench-mockup.html` (the Bushing window's `Workbench`, drawn with
`ui::Look::Boxed`): inputs on the left, the views and the load-travel plot in the middle, results on the right. The top bar has
the units, the verdict chip ("Governing: <mode> <load>"), an "advisory" chip and the actions (Save case, Report, Run 2D,
Run 2D + 3D, Cancel while a run goes). Every input card opens with a segmented switch (plate Library | Custom; pin Class |
Material | Custom; fit Clearance | Press-fit | Interference | Pressure; mesh Graded | Converge | Fixed fine). The centre has two
switches: 2D plane | 3D solid and Geometry | Plastic strain, then the model, a status line of the last run and the plot. The
results are cards: Allowable loads (one table, columns Allowable / 2D FE / 3D FE, the governing row marked with an accent bar),
the handbook check, mesh convergence, FE bearing response and Limits. No card starts folded; each folds from its header.

What the mockup shows that the engines do not back (not added, nothing made up):

* von Mises, shear, bearing-pressure and pin fields: `lug_solver::bracket::Fields` is the mesh, the displacement and the plastic
  strain, so the field switch is Geometry | Plastic strain.
* Plate width and an inclined load: neither is an input of `edge_check::modes` or the bracket, so "Load direction" is a
  read-only row ("to free edge").
* FE numbers per mode: only the bearing yield (2 % D offset) and the collapse rows have a 2D FE and a 3D FE figure; the other
  rows show "-". The 2D FE column is plane strain; plane stress stays in the plot, the FE card and the convergence card.
* A Library | Custom pin switch: the engine distinguishes a specification class from a material, so the pin has three sources.

Before and after a run the plate's own annotations are overlays (`OverlayKind::Line` / `Dashes`): the dashed shear-out planes from the free edge to the hole on both sides, the e dimension with end ticks, each label on its geometry, and one caption line along the bottom of the view.

Overlay bug found on the way: the workbench branch of `Gui::build` returns before the common path, so `model_labels` was never
called and the load arrow, the pin disc and every caption were dropped (the hole drew black). Fixed by calling it in that
branch; a headless test runs the real `Gui` and checks the painted disc and captions.

## The picture

The solve is on half the plate (symmetric about the load line); the drawing mirrors the half model about the load line
(`scene::mirror`: nodes, triangles with reversed winding, every frame's displacement and scalar samples; nodes on the line are
shared, so the seam draws no line), so the hole and the pin are whole circles and the plastic-strain contour is symmetric. The
caption "half model, mirrored about the load line" says so. The viewport is framed on the hole, the ligament and the free
edge (about two hole diameters past the hole, two above and two below the load line), and the solved model is mapped onto the
same frame (`scene::Frame`), so the view does not jump when a result replaces the picture. Before a run the plate carries the
pin, the free edge, both dashed shear-out planes (at the derived geometry, mirrored; the caption names the source: elastic field, FE ridge, or the tangents when nothing is derived), the edge dimension `e` under the hole
and labels for `e`, `D`, the planes and the free edge; the load arrow `P` (pin toward the free edge) runs along the middle
before and after. In a result the pin is drawn as a filled disc in the key's pin colour at its travelled position (`OverlayKind::Disc`: the contour's colours have no neutral one), with the caption "pin travel 0.1 D: the hole elongates toward the edge", so the deformed hole reads as the pin plus the open crescent behind it and not as a second hole. The result is drawn with the deformation to scale (the automatic gain exaggerated it about five times, which
made the hole look larger than in the picture); the gain keys still scale it. The frame is fitted to the viewport height, so a
viewport narrower than about 0.6 of its height crops the sides: the snapshots use a 1500 x 1500 window. Snapshots:
`plate_edge_snapshot` in `render/snapshot_tests/fit_workbenches.rs`. The live window was not run in this environment (a screen
capture showed only the desktop), so rendering evidence is the headless GPU snapshots.

Face-on picture (2026-12-05): before a run the view is the 2D FE plane mesh seen from the front, shaded, with its mesh
lines, in the workbench's own key colours. The rigid pin, free edge, shear-out planes and edge dimension are window
overlays, not scene triangles (the mesh lines drew spokes across the pin and cut through the dashes), and the second hint line under the view was removed (the colour key covered it). `plate_edge_snapshot` now renders
with the window's own opening style, colours, mesh lines and view; it had passed `show_mesh = false`. A native window
screenshot was again unavailable (the terminal has no screen-recording permission).

## Mesh

The default is one mesh graded about the bore (36 elements around, 2 layers over half the thickness for 3D). "Graded + converge"
runs finer meshes (18 more elements around each step, and a layer from the third mesh in 3D) until the collapse load and the
yield load each change by less than the tolerance (default 0.5 %), at most 4 meshes in 2D and 3 in 3D, and reports the table.
This is a stop-on-measured-change rule, not remeshing: `fea-core::adapt` remeshes tetrahedra, the bracket is extruded hexes, and
contact AMR is 2D only and was deliberately not exposed (`docs/hybrid-meshing-amr-readiness.md`).

## Evidence

* 2D plane strain, NACA 75S-T 1x2 bar, e/D 1.5, t/D 0.5, 36 / 54 / 72 elements around: collapse 13728 / 13645 / 13624 lbf
  (changes -0.60 % and -0.16 %); departure 10329, 2 % offset 13595 / 13545 / 13529 (first mesh to third).
  A 0.5 % tolerance stops at the third mesh (`tests/edge_3d_bracket.rs`, `the_convergence_loop_stops_when_the_load_stops_moving`).
* 3D, same case, 2 layers: 12234 lbf in 148 s at 17205 dof (the recorded 12234; layers 2/3/4 differ by 0.08 %).
* The window's own default case with a 0.002 in clearance (0.25 in pin, handbook 7075 T651 plate 0.126-0.249 in [A], e = 0.5 in, e/D 1.98,
  t = 0.125 in, t/D 0.50, friction 0.12, the plate sized as the Bushing window's contact FE sizes it): collapse 3841 lbf plane strain,
  2304 lbf plane stress, 2754 lbf in 3D, so the 2D idealisations bracket the 3D solid (end to end through the window, 104 s,
  `a_three_d_run_adds_the_solid_below_plane_strain_and_draws_it`, ignored by default).
* **Friction in the bracket (2026-11-23).** The window's "Pin-hole friction" (0.12) reached `edge-check`'s contact FE but not the
  FE bracket: its rigid pin contact was frictionless, so the 3841 / 2304 / 2754 lbf above are frictionless numbers for the
  bracket (the "friction 0.12" in the case description was true only for the contact FE). `lug_solver::bracket::Case::pin_mu`
  now applies Coulomb friction to the rigid pin of an unbushed hole (a bushed case keeps a frictionless pin and uses the
  bushing's `mu` for its fit); the window sets it from its input. Same case, friction 0.12 (clearance fit 0.002 in, graded
  36 around, 2 layers in 3D): plane strain 4110 lbf (+7.0 % on 3841), plane stress 2679 lbf (+16.3 % on 2304), 3D 3176 lbf
  (+15.3 % on 2754; 120.6 s at 17205 dof, 99 to 105 s without friction). The bracket still holds: plane stress < 3D < plane
  strain. The 3D run with friction converges; it only needs a little over two minutes, so the window test that waits for it
  has a 600 s limit (a 120 s limit had made it look like a stall). Proofs in `lug-solver/tests/edge_3d_bracket.rs`: NACA 75S
  e/D 1.5 plane strain 13728.3 -> 14547.2 lbf (+5.97 %) with friction 0.12, `pin_mu = 0` unchanged, and a 3D model with every
  `uz` locked equals plane strain with friction (14547.4 vs 14547.2 lbf). The reason the friction gain is larger in plane
  stress and 3D than in plane strain was not investigated: the numbers are measured, the cause is not claimed.
* **The two 2D collapse numbers.** The allowables table's "Collapse (contact FE, plane strain)" is `edge-check`'s own
  contact FE (its Q9 lattice, penalty contact, the pin as a conformed core): 4248 lbf on this case. The FE bracket's "2D plane
  strain (FE bracket)" is `lug-solver` on the general `fea-core` kernel: 4110 lbf, **-3.2 %** against it. Before the friction fix
  the gap was -9.6 % (3841 against 4248), mostly the missing friction. Both read the load at 0.1 D of travel with the same
  flow stress (`contact_model::flow_stress`), the same friction and a rigid pin; what is left is two independent
  discretisations and contact algorithms, which is the size a mesh and a contact law move a collapse load. No cause beyond
  that is claimed. The window names each number by its model and plots the contact FE value on the bracket's load-travel curves.
* With the perfectly plastic housing the curve is flat by about 0.05 D, so the 2 % offset load is within about 1 % of the
  collapse load. The housing law has no hardening: the FE cannot separate bearing yield from ultimate the way the tabulated
  `Fbry` and `Fbru` do, which is why the bearing-onset row is the handbook number and the FE shows onset, yield and collapse
  of the load-travel curve.

* **The derived shear-out plane (2026-11-24, `edge_check::shear`).** The elastic column of the shear-out row is the plane of
  least capacity found by scanning where the plane leaves the wall (10 to 90 deg from the load line) and its inclination (-20
  to +40 deg, up to the two halves meeting at the load line), not the 40 deg of the handbook and not the tangent planes
  `y = +-a` (**correction:** earlier text said the elastic column used 40 deg; it integrated the tangent planes, and 40 deg
  only enters the handbook closed form). 7075, t 0.125, a 0.125: e/D 2 best start 57.5 deg, inclination -13.4 deg, 5128 lbf
  against 6400 (handbook 40 deg parallel planes on the same field) and 6000 (tangent); e/D 1.5: 49.4 / -17.8 deg, 3606 against
  4421 / 4500; e/D 3: 63.8 / -9.1 deg, 8126 against 10358 / 9001. The minimum sits on the boundary of the family (the planes of
  the two halves just meet at the load line): reported, not hidden. At inclination 0 the scan equals
  `2 Fsu t (e - a cos phi) / ((2 phi + sin 2 phi) / pi)` within 1 % (tests in `edge-check`).
* **The FE shear path (`lug_solver::shear_path`).** A ridge of equivalent plastic strain across the ligament, fitted by a line
  and intersected with the wall, then the mean shear along it at every step. Plane strain, e 0.5 in: leaves the wall at 42.8 deg,
  inclined +7.8 deg, mean shear 28.9 ksi of Fsu 48 ksi at 0.1 D; e 0.375 in: 61.4 / -2.4 deg, 38.1 ksi. Plane stress and the
  3D unbushed default give no path (the plastic zone off the load line spans 22 and 30 % of the ligament): the window says so.
  Validation: the mean shear along the plane tangent to the hole equals `P / (2 e t)` (elastic steps within 0.04 %, worst step
  4.8 % at 0.1 D; the test asserts < 0.1 % elastic, < 6 % worst). Mesh sensitivity, plane strain, 36 / 54 / 72 / 90 / 126
  elements around: e 0.5 in start 45.2 / 47.3 / 47.6 / 46.9 / 47.5 deg, inclination +7.5 / +7.3 / +6.8 / +7.4 / +6.6, mean shear
  29.0 / 31.7 / 32.2 / 31.4 / 31.2 ksi (the 36-element default reads 7 to 10 % low), collapse 4128 / 4114 / 4110 / 4107 / 4106
  lbf; e 0.375 in: 61.6-64.9 deg, -2.2 to -4.4, 37.2 to 38.6 ksi, collapse 3330 to 3304 lbf. The peak equivalent plastic strain keeps
  rising with refinement (0.16 to 0.22 at e 0.5), so it is shown but is not a result.
* **Elastic pin pressed in by interference (2D).** A ring of the pin's `E`, `nu` around a rigid core of 0.4 of the hole radius,
  installed by two-pass frictional contact, then pushed toward the edge (7075 plate, 0.25 in pin, e 0.5 in, t 0.125, friction
  0.12, 36 around). Fit pressure 19616 psi against Lame's solid pin 21041 (-6.8 %: the ring is more compliant) and against
  `edge-check`'s contact FE 19561 (+0.28 %). Zero-interference limit (1e-5 in) against the rigid line-to-line pin: plane strain
  4127 against 4128 lbf (-0.03 %), plane stress 2694 against 2690 (+0.14 %). Collapse at 1e-5 / 0.0008 / 0.003 in: 4127 / 4132 /
  4146 lbf in plane strain (fit 244 / 19616 / 64449 psi), 2694 / 2693 / 2685 in plane stress: collapse barely moves with the
  fit. Tests: `lug-solver/tests/bracket_interference.rs`. 3D with interference was refused when first measured (the pin stage did
  not finish in 25 minutes at 24420 dof, the fit stage took 5.1 s); it now runs on the measured meshes only, as an advisory
  guideline (last bullet of this list, 2026-11-29).
  **3D profile (2026-11-28, release, loaded machine, 2 layers, 36 around, 0.0008 in, penalty 10, 420 s deadline,
  `NL_PROFILE=1 BRACKET_TRACE=1 NL_TRACE=1`).** Fit stage 13.4 s, 9 factorisations (evaluation 4.2 s, 3.3 s of it element
  assembly; factorisation 8.0 s). Pin stage: the first 9 load steps converge in about 5 Newton iterations each; the 10th stalls
  with the residual fixed at 1.756e-6, `|dx|` about 9e-6, 3 to 5 fit-interface points "off their face" (fit contact falls from 126
  to about 64 points while the pin is pushed), 3 step cuts; no step finished again before the deadline. Whole run 406.9 s:
  evaluation 276.2 s (element assembly 242.5 s, contact 33.1 s), factorisation 109.2 s (248 of them), solves 18.9 s, 257 Newton
  iterations: about 1.6 s per iteration (assembly 1.0 s, factorisation 0.44 s). So the time is neither a slow factorisation nor
  a long step count: it is a Newton stall that burns 25-iteration attempts, and element assembly (plastic return map on Hex27)
  is the largest per-iteration cost. The stall has the signature of the master-face ownership flip of `fea-core/src/contact.rs`
  (hypothesis, not verified): repro and probe in the shared notes as `plate-edge-3d-stall-repro.md`. Not changed here; rerun
  against the contact fix and lift the refusal only if the pin stage then finishes.
  **3D elastic-pin study with the corner-ownership fix on main (#388/#389, `04d993d`; 2026-11-29; the refusal stays and
  nothing in the app changed).** Same case, 0.0008 in, penalty 10, release, a throwaway driver: 2 layers / 36 around (24420
  dof) finishes in 241 s with 3 cuts, collapse 3176.73 lbf, fit pressure 18580 psi; 2 layers / 48 around (33810 dof) finishes
  in 573 s with 4 cuts, 3171.57 lbf (-0.16 %), fit 18579. **3 layers / 36 around (34188 dof) does not converge**: penalty 10
  stalls after 10 cuts at 1605 s (residual 1.0e-6), penalty 5 stalls after 8 cuts at 2940 s (residual 2.4e-6), and the run was
  interrupted on penalty 3 at the 3000 s deadline. The line-to-line rigid 3D pin gives 3176 lbf, so the fit moves the collapse
  by 0.02 %, as in 2D. So the around direction agrees to 0.16 %, but the layers direction was not shown convergent (the third
  layer count does not even finish) and a run takes 4 to 10 minutes: the refusal stays. Reconsider only if a 3-layer run
  finishes and agrees within the 0.5 % convergence tolerance, and offer any lifted 3D interference output as an advisory
  guideline. Step convergence in 3D was not measured (each run is minutes to an hour).
* **The penalty ladder and its budget.** Plane stress with a yielded wall is nearly a mechanism: Newton converges or stalls with
  the contact penalty, not with the physics. A stalled rung used to burn the solver's whole step-cut budget (200 cuts of 25
  iterations, about 300 s) before the next rung ran, and with the old unscaled units 0.0008 in took 312 s in total (penalty 10
  stalled after 298 s, penalty 3 converged in 14 s). The ladder is now 10 / 5 / 3 / 30 `E / a` and a rung other than the last may
  spend 10 step cuts (`RUNG_CUTS`; tolerances untouched; the converging rungs of six cases needed 0 to 5 cuts). Measured, release:
  plane strain 0.6 s, plane stress 0.9 s, plane strain with fit 2.1 s (0.0008) and 2.5 s (0.003) at penalty 10 with 0 cuts; plane
  stress with fit 0.0008 in: rung 10 stalls at about 10 s, rung 5 converges, 12.7 s total, 2693 lbf; 0.003 in: rung 10 stalls, rung 5
  converges, 15.7 s, 2685 lbf (the unscaled units converged at rung 10 in 7.2 s with 2685.7: which penalty converges is not
  monotone and not unit-independent; rungs 3 and 5 stalled / converged differently at the two interferences). Opt-in
  `drop_stagnant_passes` (Thread Workbench) measured on the same four cases: identical loads and times on or off (0.6 / 0.8 / 2.0 /
  13.2 s against 0.6 / 0.8 / 2.1 / 13.6 s): not adopted, and it did not help a stalled rung (still on rung 1 at 420 s).
* **Dimensionless solve.** `edge_check::modes::analyse` and `lug_solver::bracket::try_run_with` scale length by the hole diameter
  and stress by the plate (housing) modulus, solve, and convert on the way out (`edge_check::scale::Scale`, `Out::dimensional`,
  the modes' `dimensional`); the modes' reference load is `1e-3 E D^2`. Proofs at 1e-9 relative: every length times 2 gives
  forces times 4 (`edge-check/tests/modes.rs`, `lug-solver/tests/edge_scaling.rs`: plane strain, plane stress, bushed with fit and
  friction), every modulus and strength times 2 gives forces times 2 (with a hardening law and friction), inches/psi to
  mm/MPa converts exactly, a non-positive or non-finite scale is refused, and the mesh gate decides the same in other units.
  Side fix: the contact FE used the validation steel (`PIN_E`) in a line-to-line hole and ignored the chosen pin material; it now
  always uses the case's own pin `E`, `nu` (`the_contact_fe_uses_the_chosen_pin_in_a_line_to_line_hole`).
* **Mesh accounting gate (Thread Workbench item, adopted).** Every mesh of a convergence run is refused unless its force balance
  (clamp reaction against pin force) and its penetration are under `1e-3` (of the force and of `D`); the numbers are ratios, so
  the gate is scale invariant. Measured over 36 / 54 / 72 / 90 around: balance <= 5.0e-5, penetration <= 3.6e-5 D. Collapse by
  mesh, plane strain 4128.4 / 4113.8 / 4109.9 / 4106.5 lbf, plane stress 2690.5 / 2662.0 / 2650.3 / 2641.5, plane strain with fit
  4131.8 / 4117.1 / 4112.6 / 4111.7. The stop rule stays "two consecutive meshes within the tolerance": already adaptive and
  cheaper than the thread's fixed three levels with a conditional fourth.
* **Limit-analysis bound (Thread Workbench item, adopted as a test).** `lug-solver/tests/limit_bound.rs`: with a frictionless pin
  the FE collapse at 0.1 D stays below the rigid-plastic shear-out bound `2 (flow / sqrt 3) t e` (two planes tangent to the hole,
  the only mechanism admissible for a pin that advances without friction). Plane strain 79 / 73 / 60 % of the bound at e 0.375 /
  0.5 / 0.75 in, plane stress 58 / 43 / 29 %: bearing crush, not the ligament, governs, as the window reports.
* **Graded meshing toward the free edge (Thread Workbench item): not adopted.** The bracket mesh already grades from the bore
  (growth 1.25); the sweep above shows collapse moving 0.55 to 0.7 % and the path angles about 3 deg from 36 to 126 elements around,
  so a ligament-targeted refinement has no measurable collapse benefit to buy. The shear reading is the one that moves (see
  above); the window states the sensitivity on the Shear-out plane card.
* **Load-step convergence (Thread Workbench finding "plastic contact needs at least 16 steps"): collapse is converged, the FE
  shear reading is not.** The bracket takes `ceil(0.1 D / (0.015 a))` = 14 steps for the 0.1 D travel. Re-run at 2x to 16x the
  steps (release, 36 elements around, 7075, 0.25 in pin, 0.125 in plate): collapse plane strain e 0.5 in 4098.7 / 4099.2 / 4099.5
  (14 / 28 / 56 steps; 4099.6 at 112, 4099.9 at 224), e 0.375 in 3307.3 / 3307.8 / 3308.0, plane strain with fit 4131.0 / 4131.8 /
  4132.2, plane stress 2657.8 / 2659.8 / 2660.2, plane stress with fit 2690.5 / 2692.2 (14 / 28): at most 0.06 % from 14 to 28 and
  0.02 % from 14 to 56 in the first case, no stall and no jump to another path. The load at 0.05 D moves 0.07 %. The mean shear on
  the FE path at the end of the travel does move (plane strain e 0.5 in: 28.9 / 27.7 / 26.5 / 25.7 / 25.3 ksi at 14 / 28 / 56 /
  112 / 224 steps, +16 % at 14 against a limit near 24.9; 0.02 D and 0.05 D values within 2.5 %; with fit 28.96 / 26.33 / 23.72
  at 14 / 28 / 56, e 0.375 in 38.1 / 37.7 / 37.1). It is first order in the step: 224 / 448 / 896 steps give 25.27 / 25.06 / 24.96 ksi (differences
  halve; limit about 24.86 ksi). It is the one-step return map of the plastic update (the trace re-evaluates each point from the
  start-of-step state), whose error grows with the plastic travel: against the limit the 14-step value is +3.8 % at 0.02 D, +3.6 %
  at 0.05 D and +16 % at 0.1 D (0.02 D 21.76 to 20.99 ksi, 0.05 D 27.87 to 26.96). So there is no step-size-independent point to
  sample (a fixed load fraction or travel drifts too) and no tuning of the sampling helps; the only converged definition is the
  limit, reached by refining or by Richardson from two runs (28 and 56 steps: 2 x 26.54 - 27.69 = 25.38 ksi, +2 % against the
  limit; 14 and 28: 26.44, +6 %), at about 6x the time. Not adopted. Not changed: 28 steps would double the time (plane strain with fit 1.7 s to 5.0 s, 25 s at
  56) and still leave about 11 % on that reading. The card footer states the sensitivity.
* **Penalty-ladder root cause (measured 2026-11-28).** The plane-stress + interference-fit stall at penalty 10 is a Newton
  two-cycle (the residual returns to the same value every second iteration, the other phase creeps down, so the kernel's
  "no 3 % gain in 8 iterations" test never starts), present with friction off too (mu 0 / 0.12 on both interfaces). It is the
  slave-point master-face ownership flip the thread session traced in `fea-core/src/contact.rs` (not yet on main when
  measured): with that fix alone (`nonlinear.rs` unmodified) penalty 10 converges with 0 cuts in 5.6 s / 5.4 s, 2693.5 / 2685.8
  lbf at 0.0008 / 0.003 in. A hold of the active set on a detected two-cycle (last four iterations before a step fails) also
  converged it (4.8 to 12 s, 2691.7 / 2685.5 lbf) but moved a thread case that only passed by step cuts by 0.013 %, so it was
  not kept. The ladder stays; the re-measure with the `contact.rs` fix that did land is the next bullet.
* **Ladder re-measured with the corner-ownership fix on main (#388/#389, `04d993d`; 2026-11-29).** Release, six cases (7075,
  pin 0.25 in, e 0.5, t 0.125, friction 0.12, 36 around), a throwaway driver, before (`d61c4bf`) and after the fix; seconds are
  indicative (machine load differs). Plane strain no fit / 0.0008 / 0.003 in: 4128.4 / 4131.8 / 4145.7 lbf at penalty 10, 0
  cuts, 1.2 / 3.2 / 3.9 s before, 4128.4 / 4131.8 / 4145.8 lbf, 0.6 / 2.0 / 2.5 s after; plane stress no fit 2690.5 lbf both.
  Plane stress with fit: **0.0008 in still stalls at penalty 10 after the fix** (residual 3.1e-5 after 6 cuts) and converges at
  penalty 5 (2693.0 lbf, 13.5 s, against 2692.9 lbf, 18.3 s before); **0.003 in now converges at penalty 10** (6 cuts, 2686.0
  lbf, 6.0 s, against a stall at 10 and convergence at 5 with 2685.4 lbf in 74.2 s before). So the fix helps one case and leaves
  another: the ladder is not simplified (a single rung would fail 0.0008 in), and loads agree to 0.1 lbf wherever both converge.
  `ContactSpec::with_overlap_ramp` is not a lever here: the pin stage starts from the converged fit state at full overlap
  (`start_after_fit`), and a ramp from load factor 0 would contradict that state. Simplify only if a later kernel change lets
  every case converge on the first rung.
* **Pin-stage stall root cause and fix (measured 2026-11-29; `stick_slip_guard` in the pin stage).** A residual scan along
  the stalled Newton step (throwaway `NL_SCAN` diagnostic, not kept) shows the residual jumping (3.0e-6 to 6.5e-6 within a
  step of 1e-4; 4.7e-7 to 1.8e-5 between steps 8e-3 and 1.6e-2) exactly where a `fit/b` slave point 4 % past the end of its
  committed master face (outside `CORNER_TOL` 0.02, so the #389 tie-break does not own it) flips to the neighbouring face:
  different master node weights and normal, so no consistent branch solution exists and Newton ends on a fixed point with the
  line search backing off to a zero step. The same node (-0.158, 0.474) stalls the 2D plane-stress and the 3D run, so it is
  one mechanism. `Tuning::collapse` has `stick_slip_guard: false`, so the kernel's hold (`hold_active_set`, which also pins a
  held point's master face) never engaged. `bracket.rs` now sets `stick_slip_guard = true` on the pin stage (the fit stage
  already runs `Tuning::friction`, guard on); no `fea-core` change. Before / after, release, same six cases: plane strain
  no fit / 0.0008 / 0.003 in 4128.4 / 4131.8 / 4145.8 lbf both, 0 cuts; plane stress no fit 2690.5 both; plane stress 0.0008 in
  stalled at penalty 10 (6 cuts) and converged at 5 with 2693.0 lbf in 72 s, now converges at penalty 10, 0 cuts, 2691.8 lbf,
  3.8 s (the regression test) to 17 s; 0.003 in 6 cuts and 2686.0 lbf before, 0 cuts and 2685.6 lbf now. The loads moved 0.04 %
  and 0.015 %. Negative results: a value-only friction-history point carried across a face change did not cure the stall (0.0008 in
  still stuck after 7 cuts), and ungating the hold from its plausibility test without the guard changed nothing. The ladder
  was kept as a fallback then, until a broader sweep (the 360-case bullet below, which removed it).
  **3D with the guard, 3 layers / 36 around, 0.0008 in (34188 dof, release):** converges at penalty 10 with 0 cuts, collapse
  3146.41 lbf (fit stage 32 s, whole run 1084 s; the 2-layer reference is 3176.73 lbf, so the third layer moves the load
  -0.95 %). That is outside the 0.5 % convergence tolerance and the layers direction was not shown convergent (a fourth layer
  would run well over half an hour), so the refusal stayed at that point (cost and layer convergence, not a stall); the
  3D interference bullet below measured the fourth layer and lifted it for one box. Step convergence in 3D was measured there.
* **Frictionless contact needs the guard too: the 360-case ladder sweep and the ladder's removal (measured 2026-11-29, release,
  8 cores shared with other runs, so times are indicative).** 360 plane cases: {7075, 2024, steel, 4340} x {plane strain, plane
  stress} x {D 0.1875 / t 0.0625, D 0.25 / t 0.125, D 0.5 / t 0.25 in} x e/D {1.5, 2, 3} x fit {0, 0.0008, 0.003 in} x {36 around
  mu 0.12, 54 around mu 0.12, 36 around mu 0 (D 0.25 only)}; throwaway driver, raw logs kept in the session notes, not in the repo.
  Three states of `fea-core`: (a) guard off in the pin stage (main before #393): 20 cases left penalty 10 (rungs 5 / 3), up to 9
  to 10 cuts, 6706 s in total; (b) `stick_slip_guard` on (main after #393): all 360 converge, but 6 cases still needed rung 5 or 3,
  and **all six were frictionless (mu 0) interference fits** (2024 stress e/D 2 at 0.003; steel strain e/D 2 at 0.003; steel stress
  e/D 1.5, 2 (rung 3, 125 s) and 3 at 0.003; 4340 strain e/D 3 at 0.0008), up to 7 cuts on others; (c) the gate fix below: **all
  360 converge at penalty 10 with 0 step cuts**. Root cause of the six: `Ctx::solve` in `fea-core/src/nonlinear.rs` enabled the
  stick-slip hold only when some contact spec has `mu > 0`, so a frictionless fit never got it, although the mechanism (a slave
  point just past the end of its master face flips to the neighbouring face, different normal and node weights, no consistent
  branch solution) is not friction specific and Plate Edge accepts friction 0 to 1. The gate is now `mu > 0 || the master is a
  deformable face set` (`Master::Faces`); a frictionless contact against a rigid master has neither mechanism and is unchanged.
  Loads: (c) against (b) differ by at most 0.073 % (only the 45 frictionless fits moved, all 315 friction cases are bit
  identical); against (a) at most 0.218 % (4340 stress D 0.5 e/D 3 at 0.003 in: 32960 against 33032 lbf), 3 cases above 0.1 %. The
  six cases moved 0.005 / 0.020 / 0.059 / 0.034 / 0.009 / 0.011 % and run 2 to 8 times faster (steel stress e/D 2 at 0.003 mu 0:
  3759.6 lbf on rung 3 in 125 s against 3760.9 lbf on rung 10 in 13.6 s); the sweep total is unchanged (3698 s against 3590 s with
  the guard on). **Decision: the ladder is removed.** `lug-solver::bracket` runs the pin stage once at penalty 10 `E / a`
  (`PIN_PENALTY`), with the solver's default cut budget; a stall is an error that names the penalty and the residual
  (`the pin run stalled at penalty 10 E/a: ...`), never a retry and never a looser tolerance. `Out::pin_penalty` was removed.
  Regression tests: `a_frictionless_plane_stress_fit_converges_on_the_one_penalty` (default, 15 s in debug) and the ignored
  `a_plane_stress_pin_run_converges_on_the_one_penalty`.
* **3D elastic pin pressed in by interference: convergence measured, refusal lifted for one box (2026-11-29, release).** 7075
  plate, pin 0.25 in, e 0.5, t 0.125, friction 0.12, 0.0008 in, penalty 10, guard on, collapse load at 0.1 D, the default pin-stage
  steps unless noted (34 for these bushed runs, not 14 as first written here: see the 2026-12-05 section):
  2 layers / 36 around (24420 dof) 3176.73 lbf in 241 s (#389 re-measure); same at 28 steps 3177.54 lbf (+0.026 %,
  780 s, 0 cuts); 2 / 48 (33810 dof) 3171.57 lbf (-0.16 % against 2 / 36, 573 s); **3 / 36 (34188 dof) 3146.41 lbf (-0.95 % against
  2 layers, 1084 s, 0 cuts); 3 / 48 (47334 dof) 3137.26 lbf (-0.29 % against 3 / 36, 2403 s); 4 / 36 (43956 dof) 3141.29 lbf
  (-0.16 % against 3 / 36, 2116 s)**. Fit pressure 18580 psi throughout; force balance <= 1.3e-4 and penetration <= 2.5e-4 D (gate
  1e-3). Tolerance 0.5 %, the window's own default `tol_percent` and its rule of two consecutive meshes within it: the step count
  (0.03 %), the around direction (0.29 %) and the layers 3 to 4 (0.16 %) pass; 2 layers read 1 % high. The three fine meshes
  agree within 0.3 % of each other. This initial 3/4-layer agreement was not proof of layer convergence: the later 5/6-layer
  results below scatter. The app retains the 3 to 4 layers by 36 to 48 around advisory mesh box, but refuses other meshes.
  `PlateEdgeInputs::solid_refusal` names the box; `solid_advisory` labels each result **an advisory guideline, not a verified
  result**. The 2D lines and handbook rows stay governing. Tests: fast
  `the_3d_interference_fit_runs_only_in_the_measured_box_and_is_advisory`; ignored
  `a_three_d_elastic_pin_on_three_layers_converges_within_the_tolerance` (lug-solver, 15 to 40 minutes) (passed in release: 3 / 36 read 3138.69 lbf in 604 s, 0.25 % from the table's 3146.41, accounting 9.4e-5 and 3.4e-5 D) and
  `a_three_d_interference_run_is_an_advisory_guideline` (app-tui, 2D and 3D end to end).

### 3D interference box, widened evidence (2026-12-02)

Release solves used penalty 10, the default 34 pin-stage steps (first written here as 14) and collapse at 0.1 hole diameter. Base case: 7075 plate, steel pin
`E = 29e6 psi`, `nu = 0.32`, pin diameter 0.25 in, edge 0.5 in, thickness 0.125 in, interference 0.0008 in and friction 0.12.
All logged runs passed accounting (balance 9.24e-6 to 2.41e-4; penetration 2.91e-5 to 4.62e-4 hole diameters). The base
3/36 run had one pin-stage step cut, the e/D 3.0 4/36 run had two, and the 3/60 run had one; other probe runs had none.
Wall times include variable shared-machine load. Raw
probe logs and `RESULTS.md` are retained in the `box-widen-2026-11-29` side-session notes.

| Case | 3 layers / 36 around, lbf (s) | 4 layers / 36 around, lbf (s) | Difference | 0.5 % gate |
|---|---:|---:|---:|---|
| Base | 3138.688 (6907) | 3132.753 (1081) | -0.189 % | Pass |
| Edge 0.375 in, e/D 1.5 | 2995.747 (658) | 2991.093 (947) | -0.155 % | Pass |
| Edge 0.75 in, e/D 3.0 | 3140.091 (1137) | 3148.557 (5875) | +0.270 % | Pass |
| 2024-T3 plate, steel pin | 2362.659 (893) | 2376.502 (5475) | +0.586 % | **Fail; excluded** |
| 4340 steel plate, Al pin `E = 10.3e6 psi` | 9593.407 (880) | 9559.941 (1302) | -0.349 % | Pass |
| Interference 0.003 in | 3135.699 (757) | 3132.065 (1120) | -0.116 % | Pass |

At 36 around, 3/4/5/6 layers give 3138.688/3132.753/3084.604/3118.741 lbf. The 3-to-5 difference is 1.72 % and
the sequence is non-monotone. More layers are refused; the cause of this scatter is not established. Around sweep on the
base case: 3/36 3138.688, 3/54 3124.935 (-0.438 %), 3/60 3124.478 (-0.453 %), 4/72 3116.778 (-0.698 %) lbf.
The Converge sequence (3/36, 3/54, 4/72) spans 0.70 %, exceeding the 0.5 % gate. Fine uses 4/72 and is also refused.
The 3/54, 3/60 and 4/72 runs took 1229, 10264 and 3546 s respectively; cost alone does not determine the refusal.

The advisory box is a Graded mesh with 3 to 4 layers and 36 to 48 around; edge distance 1.5 to 3.0 pin diameters;
thickness 0.5 pin diameter; diametral interference 0.0032 to 0.012 pin diameter; friction 0.12; and a plate/pin pair
similar in `E_pin/E_plate` and `flow_plate/E_plate` (within 12 % on both ratios) to steel pin in 7075-T6 or aluminium pin
in 4340 steel. Both Poisson ratios must be 0.29 to 0.33. These ratios define dimensionless similarity, not a measured
cross-product: only the table's individual changes were solved. Intermediate values, 4/48 and cross-combinations remain
advisory, with that limit stated beside every lifted 3D result. The solver uses hole diameter and housing modulus as
reference scales (`bracket::Case::nondimensional`); `lug-solver/tests/edge_scaling.rs` checks 3D solid force scales as
length squared and modulus for a bushed fit. No change to the 0.5 % gate was made.

* **Evidence tables (2026-11-28).** The window's File menu opens "Evidence tables" in the browser: the NACA TN 1503 pin-bearing
  tests (R. L. Moore, Alcoa, 1948; six rolled bars, Ftu, Fty and Fbru at e/D 1.5 and 2.0, psi) as editable working copies
  beside the published values, with a plot and CSV export, served by the same loopback server as the Thread Workbench evidence
  (`thread_evidence.rs`, route `plate-edge`, data `naca-bearing.json`; saved edits share its store). They are reference data:
  nothing feeds the solver, and the validation tests keep their own transcription;
  `lug-solver/tests/validation_naca_tn1503.rs::the_evidence_page_data_equals_the_transcription` fails if the two differ. The
  handbook allowables are already offline (`mechanics-core/src/handbook.rs`, generated from MIL-HDBK-5J), so this is the only
  external table Plate Edge cites that was not in the Evidence tables.

### 3D solve time: element tangent reuse and extrapolated load steps (2026-12-05)

Two changes, neither of which changes the mesh, the tolerances or the number of load steps:

* `fea-core` builds an element tangent once per nonlinear solve when it cannot change: elastic blocks, and small-strain plastic
  elements whose every Gauss point returns the elastic tangent bit for bit. The result is identical to rebuilding it, so this is on
  for every caller (`a_cached_elastic_tangent_changes_nothing`).
* `NlOptions::secant_predictor` (new, off by default) starts each load step from the free displacements extrapolated linearly from
  the last accepted step. The pin is a rigid master moved by the load factor, so the kernel's tangent predictor (prescribed
  displacements only) never ran there and every step started from the previous solution. The bracket sets it for 3D solids; the 2D
  models and every other caller are unchanged (`the_secant_predictor_saves_factorizations_and_moves_no_result`,
  `the_extrapolated_3d_pin_stage_keeps_the_collapse_load`).

**Correction.** The bracket takes `ceil(0.1 D / (0.015 a))` pin-stage load steps, with `a = bore_radius`. For a bushed case that is
the radius of the pin ring's inner core (0.2 D), so every bushed run, including those the sections above quote as "14 pin-stage
steps", took **34** steps (36 reported points). Unbushed runs take 14. The loads quoted above are 34-step loads.

Before (main at `2643db7`) and after, release, base case (7075 plate, steel pin, 0.25 in, e 0.5, t 0.125, 0.0008 in, friction 0.12)
on a shared Apple silicon Mac under other load, so user CPU seconds and counts are the better measure than wall time:

| Mesh (layers / around) | | wall s | user CPU s | pin factorisations (= Newton iterations) | element assembly s | step cuts | collapse lbf |
|---|---|---:|---:|---:|---:|---:|---:|
| 1 / 18 (5472 dof) | before | 15.9 | 48.7 | 241 | 5.6 | 0 | 3254.013 |
| 1 / 18 | after | 7.5 | 13.8 | 163 | 1.3 | 0 | 3254.014 |
| 3 / 36 (34188 dof) | before | 933 | 3110 | 508 | 345 | 1 | 3138.732 |
| 3 / 36 | after | 556 | 1238 | 373 | 69 | 0 | 3138.063 (-0.021 %) |

So 3 / 36 is 1.7x faster in wall time and 2.5x in user CPU: **a 3D run on the advisory box still takes minutes**; the 10x aimed at was
not reached. Of the 545 s pin stage after the change, 381 s is factorisation. Fit-stage factorisations are unchanged (16 and 8). Onset
and peak loads moved by less than 0.001 % and the force balance is the same; penetration on 3 / 36 went from 3.45e-5 to 4.04e-5 hole
diameters (gate 1e-3).

Predictor alone against the cached kernel at 34 steps, 1 layer / 36 around, every corner of the box:

| Case | without predictor, lbf | with, lbf | difference | pin factorisations | step cuts |
|---|---:|---:|---:|---:|---:|
| Base | 3221.850 | 3221.841 | -0.0003 % | 283 to 208 | 0 |
| Edge 0.375 in | 3015.132 | 3015.128 | -0.0001 % | 282 to 221 | 0 |
| Edge 0.75 in | 3241.173 | 3241.116 | -0.0018 % | 322 to 256 | 0 |
| 2024-T3 plate | 2444.322 | 2444.325 | +0.0001 % | 277 to 189 | 0 |
| 4340 plate, Al pin | 9798.111 | 9797.930 | -0.0018 % | 316 to 255 | 0 |
| Interference 0.003 in | 3221.993 | 3221.984 | -0.0003 % | 265 to 199 | 0 |

The predictor is also on for the unbushed 3D solid (rigid pin with friction on a line-to-line hole, 14 pin-stage steps, 36 around),
where it was measured the same way:

| Case | without predictor, lbf | with, lbf | difference | pin factorisations | user CPU s |
|---|---:|---:|---:|---:|---:|
| 1 layer, friction 0 | 2783.187 | 2783.181 | -0.0002 % | 119 to 83 | 14.9 to 10.8 |
| 1 layer, friction 0.12 | 3199.475 | 3199.475 | 0.0000 % | 124 to 88 | 16.0 to 11.9 |
| 1 layer, friction 0.3 | 3591.036 | 3591.036 | 0.0000 % | 123 to 89 | 16.7 to 12.2 |
| 3 layers, friction 0.12 | 3180.754 | 3180.753 | -0.0000 % | 125 to 87 | 120.5 to 87.7 |

No run needed a step cut.

**Measured and rejected.**

* **14 pin-stage steps in 3D** (hole radius instead of core radius), with the predictor. At 1 / 18 the collapse moved -0.086 %
  against 34 steps (87 pin factorisations), but at 1 / 36 the base case moved **-0.113 %**
  (3221.850 to 3218.225 lbf), over the 0.1 % limit set for this change, so the step count stays. At 1 / 18, 14 steps also moved the
  onset load by -0.41 % and the peak by -0.25 %. 10 steps: -0.16 % collapse. The shear reading is first order in the step (above) and
  was not measured: no 3D case run here has a shear path.
* **Quadratic extrapolation:** 168 pin factorisations at 34 steps against 163 for linear; not kept.
* **Parallel factorisation threshold:** on 3 / 36 the 8 fit-stage factorisations take 7.3 to 7.4 s sequential, 4.9 s on 8 threads and
  4.5 s on 4. Every 3D box size is already above the threshold and the best thread count is machine specific: no change.
* **A coarser mesh:** the model already uses quarter symmetry; 2 layers read 1 % high and 3 to 6 layers scatter up to 1.7 % (above),
  so no cheaper mesh stays within 0.1 %.

### 3D pin stage: adaptive load steps, measured and rejected (2026-12-05)

The idea: spend pin-stage steps only where plasticity changes fast. Measured on 1 layer / 18 around, base case, release, with the
extrapolated start, against a 136-step run. The adaptive runs are `NlOptions::ep_step` (largest rise of the peak equivalent plastic
strain per step) under a 14-step cap, set by a temporary probe that is not committed.

| Run | load points | pin factorisations | user CPU s | collapse lbf | against 136 steps |
|---|---:|---:|---:|---:|---:|
| 14 uniform | 16 | 87 | 11.6 | 3251.217 | -0.157 % |
| `ep_step` 0.02 | 23 | 143 | 18.8 | 3253.644 | -0.083 % |
| 34 uniform (shipped) | 36 | 163 | 19.7 | 3254.014 | -0.072 % |
| `ep_step` 0.01 | 41 | 207 | 24.4 | 3255.280 | -0.033 % |
| `ep_step` 0.005 | 78 | 292 | 35.6 | 3255.753 | -0.018 % |
| 136 uniform | 138 | 397 | 47.8 | 3256.344 | 0 |

`ep_step` 0.04 never shortens a step (the 14 uniform run, to the last digit). At an equal factorisation count the adaptive runs land on
the uniform-step curve (interpolated: 143 factorisations of uniform steps give about -0.084 %), so there is no gain.

Why, from the force at equal travel in the same runs:

* After first yield the peak plastic strain grows at a nearly constant rate, so limiting its rise per step gives nearly uniform steps.
  Only the short elastic start differs, and a 14-step cap is already coarse there.
* The force error of a coarse run is largest just after first yield (14 steps: -0.65 % at 0.29 of the travel) and fades to -0.16 % at
  the end. The collapse load therefore depends mostly on the late steps and the onset load on the steps around first yield. A schedule
  that is coarse only between the two would save few steps (inferred from these curves, not run) and would be a hand-picked schedule.

No adaptive rule is added. The error is that of the load-step integration itself, which the next measurement addresses at the material
point.

### 3D pin stage: substepped plastic update, measured and rejected (2026-12-05)

The idea: the step error above is the error of integrating the plastic update over one large strain increment, so integrate it in
substeps at the material point and keep few load steps. Built as an opt-in `NlOptions::strain_substeps` (the strain path of each
Gauss point split into `n` pieces, consistent tangent kept) and wired for the 3D bushed pin stage as 14 steps x 8 substeps against
today's 34 x 1. Release, 1 layer / 36 around:

| Case | collapse today, lbf | 14 x 8, lbf | change | pin factorisations | user CPU s |
|---|---:|---:|---:|---:|---:|
| Base | 3221.841 | 3220.767 | -0.033 % | 208 to 157 | 86.6 to 86.8 |
| Edge 0.375 in | 3015.128 | 3011.764 | **-0.112 %** | 221 to 145 | 115.0 to 89.5 |
| Edge 0.75 in | 3241.116 | 3239.578 | -0.047 % | 256 to 136 | 131.3 to 68.5 |
| 2024-T3 plate | 2444.325 | 2442.227 | -0.086 % | 189 to 113 | 67.7 to 41.6 |
| 4340 plate, Al pin | 9797.930 | 9795.615 | -0.024 % | 255 to 108 | 120.3 to 36.5 |
| Interference 0.003 in | 3221.984 | 3222.200 | +0.007 % | 199 to 102 | 65.6 to 35.7 |

User CPU on the loaded machine is noisy; the counts are the measure. Penetration stayed at 2.3e-5 to 4.6e-5 (gate 1e-3), no step cuts.

The method works on the coarser mesh (1 layer / 18 around, base): the 14-step collapse moves from -0.086 % (plain) to +0.004 %
(8 substeps) against 34 x 1, at 89 factorisations against 163. Finer-around meshes spend more contact iterations, so the gain there is
smaller (above), and the edge 0.375 in case is **-0.112 %**, over the 0.1 % limit set for this change. At equal travel its force
agrees within 0.06 % up to 0.93 of the travel; the whole difference is the last point, whose step took 45 iterations (the 34-step curve
itself steps up 0.06 % at 0.97 of the travel). The limit is the limit, so the substepped path is not wired into Plate Edge and the code
is not merged. A 20-step variant was not run: its predicted gain on the default case is about 1.2x, which does not justify the added
kernel option.

Pre-existing, found on the way, fixed 2026-12-06: in `refine_contact` (`fea-core/src/nonlinear.rs`) every augmented-Lagrangian pass started
`newton` from the previous pass's committed state, so plastic strain was committed at intermediate iterates and integrated on from
them. `StepEvent::before` therefore did not reproduce the step's final state (a read-out off the final yield surface by 1.4e-3 in a
pressed-block test; 2e-15 with `max_outer: 0`, with and without substeps), and the bracket's shear trace uses that read-out. Each pass
now restarts the plastic state from the step's start state; the read-out is 2e-15 again. The collapse load moves with the integration
path, release, 1 layer / 36 around, 34 steps: base 3221.841 to 3223.463 lbf (+0.050 %), edge 0.375 in 3015.128 to 3015.988 lbf
(+0.029 %); peak 3271.048 to 3271.826; penetration 2.30e-5 to 2.15e-5 (gate 1e-3). All debug tests of fea-core, lug-solver,
fastened-joint-solver, eccentric-bushing, bushing-solver, edge-check, fea-problem and pressure-vessel-solver pass unchanged.

### 3D pin stage: iterative linear solve, measured and rejected (2026-12-05)

The idea: at 3 layers / 36 around the pin stage spends most of its time in the sparse factorisation (about 1 s each, 373 of them), so
replace it by an iterative solve. The check before building anything: at factorisation numbers 20, 40, ... of a real run, rebuild the
reduced tangent as a CSR matrix and solve the Newton right-hand side with the existing `fea-core/src/amg.rs` (smoothed aggregation on
the nodal blocks, rigid-body near-null space, default options) under preconditioned conjugate gradients, timing it against the
factorisation that the solver had just done. Temporary probe in the nonlinear driver, not committed. Release, bushed base case,
loaded machine, single-threaded AMG against the solver's own (partly threaded) factorisation.

| Mesh | free dofs | factorisation s | back-substitution s | AMG setup s | AMG-PCG to 1e-2 | AMG-PCG to 1e-6 |
|---|---:|---:|---:|---:|---:|---:|
| 1 layer / 36 around (8 samples) | 12697 | 0.13 to 0.30 | 0.005 to 0.025 | 0.18 to 0.27 | 9 to 19 its, 0.26 to 0.62 s | 31 to 42 its, 0.87 to 1.15 s |
| 3 layers / 36 around (6 samples) | 31797 | 1.11 to 2.22 | 0.04 to 0.29 | 0.76 to 1.49 | 6 to 26 its, 0.90 to 2.15 s | 53 to 70 its, 4.4 to 7.2 s |

Findings:

* Every sampled tangent was positive definite (the solver used Cholesky, never the LDL^T fallback), so the indefinite-contact-tangent
  worry did not decide this. AMG-PCG converged on every sample (31 to 70 iterations to 1e-6).
* An AMG solve to even the loose 1e-2 (setup plus solve, 1.7 to 3.6 s at 3 layers) costs as much as or more than the factorisation
  (1.1 to 2.2 s), and the factorisation then serves every further right-hand side for 0.04 to 0.29 s: Newton's own step and the GMRES
  refinement of the consistent tangent (`refine_consistent`) both reuse it. The iterative route pays its setup
  and a full solve for each of those.
* A Newton step is normally solved to direct-solver accuracy, so the 1e-6 column is the fair one: 4 to 7 s per solve at 3 layers
  (plus setup), three to five times the factorisation. A tenfold gain would need about 0.15 s for setup and solve together at 32k dofs. Reusing one AMG hierarchy across iterations is the chord idea, which is a documented negative here.

No iterative solver is added. Not measured: an AMG tuned for contact (a cycle or smoother that treats the penalty rows specially), a
multithreaded AMG, and the dense-ish coarse level (2 levels at operator complexity 1.02 here); none changes the order of magnitude
needed. The probe patch is not kept in the tree.

## Limits

* The FE models a rigid pin in a clearance or line-to-line hole, or an elastic pin pressed in by interference. In 3D the elastic
  pin runs only inside the advisory box above; 5/6 layers and Converge/Fine fail the 0.5 % scatter gate, while 2024-T3 misses
  the 3/4-layer gate. Any other 3D interference run is refused with its reason, so it is never
  faked. A custom contact pressure has no diametral interference to impose and is not
  modelled by the FE (converting it by Lame would give a pressure 7 % off what was typed).
* Plane strain runs 12 to 36 % above the 3D model at e/D 1.5 to 2.0 and plane stress below it: read the 2D numbers as a bracket.
* The fastener classes are specification ratings (tension and double shear), not allowables of any program; verify them. Pin
  bending and bearing need a pin material or typed strengths.
* The custom contact pressure is charged against the elastic modes; the contact FE has no interference in that case.
* The FE reports a shear path only where the plastic zone reaches the free edge (a ridge spanning at least half the ligament);
  plane stress and the 3D unbushed default give none, and say so. It reads equivalent plastic strain only (no plastic strain
  tensor), at mesh-node resolution.
