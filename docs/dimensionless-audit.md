# Dimensionless-solve audit (2026-11-29)

Owner requirement: the **workbench solvers and calculators** (Thread, Plate Edge, Bushing, Eccentric Bushing, Pressure Vessel,
Preload, Lug, FEA Workbench / `fea-problem`, Members, Material Lookup math) solve **non-dimensionally** and convert only at the
output / display boundary. The reason (owner, 2026-11-29): a unit-free solve is more efficient than a dimensioned one (better
conditioning, scale-free penalties and tolerances, fewer iterations and step cuts, scale-invariant mesh gates), so each row
below carries an **efficiency** note next to the correctness classification.

**Out of scope (no conversion):** `solid-kernel` geometry and its STEP tolerances (CAD geometry is absolute millimetres by
definition; tolerances stay model-relative as they are), `search-core` / `native-search` (no solver), and UI formatting in
`app-tui` (display boundary: it formats results and parses inputs; it is where the conversion happens, not something to convert).
Reference patterns already merged: `fastened-joint-solver/src/thread_contact.rs::solve_scaled` (length by pitch, stress by the
parent modulus), the Plate Edge path (`edge-check/src/scale.rs`, `edge-check/src/modes.rs`, `lug-solver/src/bracket.rs`: length =
hole diameter, stress = housing modulus, force `stress * len^2`, reference load `1e-3 E D^2`), and `eccentric-bushing/src/scaling.rs`
(length = bore radius, stress = housing modulus, force `E r^2`).

This is the STEP 1 record: classification and plan, no code change. Method: each crate's `AGENTS.md`, CodeGraph / source reading,
grep for `1e-N`, `.max(1.0)`, `25.4`, `* 1000.0`, `psi`, `ksi`, `inch`, then a **scaling probe** where one was cheap: the same
case with all lengths x `k`, all stresses (moduli, strengths, pressures) x `s`, forces x `k^2 s`, torques x `k^3 s`, displacements
x `k`; the outputs divided back must equal the base case. Probe sources are kept in the session notes folder, not committed
(each conversion PR commits its own as a regression test).

## Status (2026-11-30)

| Crate / area | State | PR |
|---|---|---|
| `bushing-solver::compute` | converted (wrapper, unit problem, relative floors) | #400 |
| `mechanics-core` shared `Scale` | added; `lame` floors relative | #400, #405 |
| `fastened-joint-solver` preload torque root | converted (relative bracket and tolerance) | #402 |
| `fea-core` contact tangent FD step | converted (3-10x fewer factorisations at small scale) | #403 |
| `pressure-vessel-solver` (+ `lame`, thermal, bisection tolerances) | converted | #405 |
| `eccentric-bushing` | was done; stress-scaling test added | #408 |
| `edge-check` legacy estimate path | probed scale-exact, test added, no conversion needed | #409 |
| `fea-problem` Members planarity, outline corners; units test helper | fixed (two small-scale defects) / test helper corrected | #410, #407 |
| `lug-solver`, Plate Edge files | queued (3D-evidence session) | not started |
| `fea-problem` solve paths beyond the above, native editor | queued (load-cases session / owner approval) | not started |
| `solid-kernel` | out of scope (curved-CAD session) | n/a |
| `fea-core` kernel floors (`nonlinear.rs:1428`, `dynamics.rs:508,646`, `contact.rs:555`, ...) | **reviewed, left**: each is an acceptance floor that only adds a tiny absolute escape beside a relative test (`rn < 1e-14 max(scale, 1)` next to `rn <= tol * scale`; `1e-12 max(|a_j|, 1)` next to a relative breakdown test), so it cannot change a result that is not already converged to 1e-14 of its scale; the one floor that did change cost (the contact FD step) is fixed | n/a |

## Classes used below

| Class | Meaning |
|---|---|
| **A, done** | solves dimensionless, converts at the end, scaling test at 1e-9 exists |
| **B, unit-free in form, absolute floors** | the algebra is homogeneous, but absolute literals (a `1e-6` in, a `.max(1.0)`) break scale invariance below / above some size |
| **C, dimensional internals** | inch / psi / lbf constants inside the solve, or an empirical correlation in fixed units |
| **D, boundary** | a unit conversion that belongs at the input / output edge (kept, but should be one shared helper) |

## Probe results (measured)

| Crate | Probe | Result |
|---|---|---|
| `bushing-solver::solve::compute` | tolerance bands, thermal, end constraint, load, 19 outputs; (k, s) = (2, 3), (0.0254, 1/6.895), (1e-3, 1), (1e3, 1), (1e-4, 7) | **exact to 1e-13** for k from 1e-3 to 1e3 (2.3e-16 at (2, 3)); **fails at k = 1e-4**: `d_equivalent` off by 5.7 (relative), because `area_housing = (...).max(1e-6)` (`solve.rs:616`) is a floor in in^2. The other absolute floors (below) did not bind in the probe case. |
| `pressure-vessel-solver` (failure margins, thermal inner-surface hoop, minimum wall by bisection, junction FE peak bending / displacement / reaction) | same (k, s) set (5 pairs, `k` down to 1e-5) | **scale-exact to 9e-11** at every pair (k down to 1e-5): worst 8.9e-11 at the junction peak bending (FE round-off; same 3078 dofs at every scale, the mesh is relative to `t`); `reaction / thrust` 1e-12 at every scale. The lame floors (`1e-12` in length^2) bind only below k ~ 1e-6, so they are untested here |
| `fastened-joint-solver::solve::compute` (torque and preload modes, service load, slip, thread shear, embedment) | same set | **scale-exact to 1e-15** in torque and preload mode at every pair (k down to 1e-5, k up to 1e3). The absolute torque floor (`1.0.max(applied_torque)`, tolerance `1e-9 * hi.max(1)`) does not change the answer, but it changes the **cost** (efficiency table below) |
| `edge-check::modes::analyse`, `lug-solver::bracket` | existing tests (`edge-check/tests/modes.rs`, `lug-solver/tests/edge_scaling.rs`) at 1e-9 | pass (merged) |
| `eccentric-bushing` | `tests/verification.rs::a_geometrically_similar_bushing_has_the_same_margin_and_pressures` (length x2, 1e-9) | pass (merged); stress scaling by a modulus change is **not** pinned there |
| `fea-problem` through `fea-core` | `tests/problems.rs::the_solution_does_not_depend_on_the_units` (in/psi -> mm/MPa and (1e-3, 1e6)) | agrees to **1e-2 / 2e-2 only**: the Delaunay / hybrid mesh ends differently in other units (9992 against 10171 nodes), so this proves "unit-blind", not "scale-exact" |
| `fea-problem::members` | `tiny_and_huge_unit_systems_solve_with_the_same_relative_accuracy` (SI vs mm/MPa) | 1e-9 (frame and truss only) |

Not probed (reason): `lug-solver` condensed solvers and `FeaLug` (owned by the Plate Edge 3D session), `fea-problem` solid /
assembly paths (load-cases session): classified by reading only. `fea-core` has no direct
scale-exactness probe; the kernel evidence is indirect (above) and the floors are listed.

## Efficiency probes (measured 2026-11-29)

Same case in different unit systems; counts first. Caveats: the machine ran at load 30-40, so wall / `solve_ms` are noisy
(single run, **debug** build); `fea-problem` does not expose iteration or factorisation counts in `Summary`, so those rows give
time and mesh size only (a counts probe over `fea-core::NlSolution` is part of the `fea-problem` wave).

| Workbench solve | Case | Inch / lbf-like base | Other unit systems | Finding |
|---|---|---|---|---|
| Preload torque-controlled root (`fastened-joint-solver/src/solve.rs:~435-441`, Brent on the preload, bracket `hi = max(1, torque)`, tolerance `1e-9 * hi.max(1)`) | bolt case of the unit tests, torque `40 000 k^3 s` | base (N mm): 0 doublings, 1 Brent iteration (`hi` = 4e4) | in / psi (k = 1/25.4): **3 doublings, 2 iterations**; k = 1e-3: 2 iterations (`hi` floored to 1); k = 1e-5: **31 iterations** (true root ~4e-11 against `hi = 1`); k = 1e3, k = 2: 1 iteration | iteration count depends on the unit system through the absolute torque floor; the answer is unchanged (1e-15). Cost is trivial per solve but the Uncertainty and Monte Carlo engines call it thousands of times |
| Bushing (`bushing-solver`) | closed form | no iteration | no iteration | efficiency n/a; benefit is correctness at small scale only |
| Pressure Vessel Lame, margins, thickness bisection, junction FE | `tests/junction.rs`-like case | thickness bisection brackets are relative; junction: one linear solve, 3078 dofs | identical dofs at every scale | no unit dependence measured |
| FEA Workbench "Plate with a hole" (`fea-problem::solve`, adaptive hybrid mesh) | template | 1487 nodes, 94 ms, peak von Mises 3.198e4 psi | **withdrawn:** the rescaled variants of this row moved geometry but not the point support at (0, 2) (probe defect, see "Mesh dependence on units: corrected") | not a unit dependence |
| FEA Workbench "Thick cylinder (axisymmetric)" | template | 96 nodes, 5 ms | identical node counts and peak stress to 1e-6 | scale-exact in practice |
| FEA Workbench "Pin-loaded lug" | template | 1832 nodes, 24 ms | 1851 / 1824 / 1832 nodes | mesh differs by 1 %; cost the same |
| FEA Workbench "Lug with an eccentric bushing" (contact fit, 3 adaptive passes; **root cause found and fixed in `fea-core/src/contact.rs`: the contact tangent's finite-difference step was `1e-6 (1 + |x|)`; counts below are before the fix**) | template | 3511 nodes, solve **14.3 s** | mm / MPa 13.0 s; **(1e-3, 1e6): 103.4 s (7.2x)**; dimensionless 23.2 s; equilibrium 1.9e-5 at every scale; peak von Mises within 0.07 % | the contact solve costs **7x more** in a metre / kPa-like system with the same mesh size (3511 nodes) and the same answer, so something in the bushed path is unit-dependent (hypothesis, not proven: an absolute literal in `fea-problem/src/solve.rs` such as the weak ground spring `1e-9 * E * (thickness or 1.0)` at `:796,:938`, or a Newton / outer tolerance reading an absolute quantity; find it with `NlSolution` factorisation counts before changing anything). The dimensionless variant was not faster in this single noisy run: do not claim a speed-up from it |
| Eccentric bushing | already dimensionless | 782 s against 736 s for the verification suite when scaled (`eccentric-bushing/AGENTS.md`) | | scaling removed the one absolute constant that mattered (a 0.5 lbf floor) and did not change speed |
| Plate Edge, Thread contact | already dimensionless | | | done; see their docs |

**Priority by measured benefit** (replaces "crate order alone"; the `bushing-solver` PR stays first as agreed with the manager
because it is small, closes the only proven correctness failure and unblocks the adaptive-passes session):

1. `fea-problem` bushed / contact solves (7x unit-dependent cost): **done** in `fea-core` (#403, contact finite-difference step);
   the mesh "dependence" first reported here was a probe defect (see "Mesh dependence on units: corrected").
2. `fastened-joint-solver` preload root (iteration count 1 / 2 / 31 across unit systems, called thousands of times by the
   uncertainty engines): small, no solver risk.
3. `bushing-solver` (proven wrong results between k = 1e-3 (exact) and k = 1e-4 (fails); no iterations to save).
4. `edge-check` legacy runner and contact FE (floors `max(1.0)` in inches; Bushing window `c` / `C`): measure counts first.
5. `pressure-vessel-solver`, `mechanics-core::lame`, `eccentric-bushing` stress test: correctness hygiene, no measured cost.
6. `fea-core` kernel floors: no kernel scale probe yet; do after item 1 tells which floor matters.

## Per crate

### `bushing-solver` (STEP 2 PR 1: `compute` converted, merged as b579ead; see `bushing-solver/AGENTS.md`)

Measured result: scale-exact to 1e-9 for k = 1e-4..1e3 (the old solve was wrong by 5.7x at k = 1e-4); differential against the unscaled solve equal over every output field to 1e-9 on straight, countersunk / flanged / assembly-assisted and enforced cases; 165 `app-tui` Bushing tests pass.

Status: `compute` is now a wrapper (scale = bore diameter and housing modulus, `compute_core` on the unit problem, `dimensional` back); floors `1e-6` -> `FLOOR` bore diameters; the capability note multiplies by the length unit. Not converted yet (inches, own floors, called directly by `app-tui`): `geometry`, `countersink`, `tolerance` (`EPS`), `stackup`. The table below is the pre-conversion state.

| Entry point | Where units enter | Internal solve unit-free? | Hard-coded dimensional constants / absolute tolerances | Scaling test | Boundary | Risk / size |
|---|---|---|---|---|---|---|
| `solve::compute` (Lame press fit, hoop stresses, margins, install force, edge-distance sequencing / strength) | `BushingInputs` in in / lbf / degF; `Material` in ksi (`e_ksi` etc.), `* 1000.0` at `solve.rs:414-415, 542-547, 682-683`, `fbru_eff = fbru*1000 + 0.8 p` | homogeneous in form (probe 1e-13), **but** absolute floors | `solve.rs:391` bore band `min_floor: 1e-6` in; `:616` `area_housing.max(1e-6)` in^2 (**proven to bind at k = 1e-4**); `:641` `(4 wall).max(1e-6)`; `:704` `> 1e-9`; `tolerance.rs:6` `EPS = 1e-9` in (used `:117,121,195,199,213`, `countersink.rs:54`); `tolerance.rs:209` `.max(1e-6)`; `geometry.rs:84-85` `.max(1e-6)`, `:149,158,176` `1e-9`, `:181` `l.max(1.0) * 1e-6`; `bearing.rs:41` `< 1e-6`; `countersink.rs:43,46,181` `1e-9`, `:152` `1e-12`; default `load = 1000 lbf` (`solve.rs:~702`) and default `friction 0.15`. Dimensionless and fine: `sin_theta.max(1e-6)` (angle), `0.8`, `1e-6` thermal strain, angles `1e-3..179.999` deg. | none (golden values in `tests/differential*.rs`, absolute 1e-6 psi) | wrap `compute`: scale lengths by `bore_dia`, stresses by `mat_housing.e`, solve unit case, convert `BushingOutput` (lengths, pressures, stresses, forces; margins and ratios untouched); floors become relative to the reference length (`1e-6` -> `1e-6 D`-equivalent only where proven equal or tighter) | low risk, small (one `compute`, one output struct with ~60 fields; many are ranges). `stackup.rs` (Precision Studio, 1121 lines, lengths only, `1e-12` / `1e-11` round-off checks) is geometry in inches: scale by the common bore, size medium, defer to the same PR only if the diff stays small |
| `solve::delta_dependent_chain`, `tolerance.rs`, `countersink.rs`, `geometry.rs`, `bearing.rs`, `stackup.rs` | lengths in in | geometry is homogeneous | as above | none | scaled together with `compute` | as above |
| `reamers.rs`, `drills.rs`, `friction.rs` | catalog data in in | n/a (data) | data tables (inch) | n/a | stays data; selection happens at the input boundary | none |

### `mechanics-core`, `engineering-math` (STEP 2 PR 6)

| Entry point | Units enter | Unit-free? | Dimensional constants | Test | Boundary | Risk |
|---|---|---|---|---|---|---|
| `lame::*` (`lame_constants`, `lame_stress_at_radius`, `diametral_interference_compliance`, `sample_lame_field`, `closed_end_axial_stress`) | none (any consistent units) | yes in form | `lame.rs:87` `(b2 - a2).max(1e-12)` and `:98` `r^2.max(1e-12)`: floors in length^2, break below ~1e-6 length | none direct | floors to relative (`1e-12 * outer^2`) | low, 2 lines + a test |
| `materials.rs`, `handbook.rs` | **data in ksi, in, microstrain/degF** (`e_ksi`, `sy_ksi`, ..., `alpha_u_f`) | data | `* 1000.0` ksi -> psi is repeated at least 20 times (`bushing-solver`, `pressure-vessel-solver/{failure,buckling,criterion_thickness}.rs`, `edge-check/src/types.rs:62`, `app-tui/.../lug_analysis/model.rs:124`, `thread_workbench.rs`, ...) | none | one accessor (`Material::{e,sy,..}_psi()` or a `Stresses` view) so the conversion is written once at the boundary; solvers then divide by `E` | low, mechanical |
| `hardening.rs` | stress in any unit | yes (`per_stress` added for Plate Edge; `e0 = 1e-5` is a strain) | none | `per_stress` test | none | done |
| `fracture.rs` | strains (dimensionless) | yes | none | n/a | none | none |
| `engineering-math::units`, `precision` | the conversion tables (`25.4`, `1000.0` ksi) | n/a | n/a | has its own | **candidate home of the shared conversion helper**; only `pressure-vessel-solver` and `app-tui` depend on it | see "shared `Scale`" below |

### `pressure-vessel-solver` (STEP 2 PR 2)

Status (2026-11-30): floors in `mechanics-core::lame` and `thermal.rs` are fractions of the outer radius squared, the bisection tolerances are fractions of the radius, `tests/scaling.rs` pins margins, thermal stress, minimum wall (both bisections) and the junction FE to 1e-9 / 1e-8 for k from 1e-7 to 1e3 (the old floors failed at 1e-7: margin 3.4 against 2414). `line_run` was already relative. The table below is the pre-conversion state.

| Entry point | Units enter | Unit-free? | Dimensional constants / absolute tolerances | Test | Boundary | Risk |
|---|---|---|---|---|---|---|
| `stress::*`, `failure::evaluate_failure_modes*` (Lame, von Mises / Tresca, margins) | `CylinderGeometry` any length, pressures psi, `Material` ksi (`failure.rs:170-171`, `criterion_thickness.rs:146-147` `* 1000.0`) | homogeneous; relies on `mechanics-core::lame` floors | inherited `lame.rs:87,98` | none | scale by inner radius and `E` | low |
| `thermal::*` | `delta_t` degF, `alpha_per_f`, `e_psi` psi | form yes | `thermal.rs:115` `|r - a| < 1e-15`, `:155-156` `.max(1e-12)` (length^2 floors) | none | relative floors | low |
| `thickness::solve_minimum_thickness`, `criterion_thickness` | `radius_tolerance` is an **absolute length argument** of the caller | bracket factors are relative (`1.000001`, `1.01`, `MAX_RADIUS_RATIO`, `WALL_FLOOR_FRACTION = 1e-4`) | `radius_tolerance` (caller) | none | accept a relative tolerance, or convert the caller's absolute one at the boundary | low |
| `heads::*` (UG-27), `buckling::*` | any consistent units (E, S psi) | yes (`MIN_VALID_DIAMETER_TO_THICKNESS`, `MAX_CROWN_TO_KNUCKLE` are ratios) | `buckling.rs:223` ksi -> psi | none | none needed beyond ksi | trivial |
| `junction::solve_junction` (FE on `fea-core`) | `inside_radius`, `thickness`, `pressure`, `E` consistent | tolerances relative to `t` (`junction.rs:288` `1e7 / t`, `:324` `1e-9 t`), kernel floors apply | none absolute | `tests/junction.rs` (R_i / t 50..400 with `t = 1`, i.e. already a unit-wall case) | scale by `t` and `E`, convert stations | low |
| `line_run::*`, `line_beam.rs` | "Units are the caller's, consistent" (`line_run/mod.rs:16`) | yes; `BALANCE_LIMIT 1e-9`, `1e-9 * len`, `1e-10` pivots are relative | `line_beam.rs:206,279` `.max(1e-300)` (underflow guard) | `tests/members_cross_check.rs` | none required; document as already class A in form | trivial (add a scaling test) |

### `fastened-joint-solver` (STEP 2 PR 3; preload and capability, not `thread_contact`)

Status (2026-11-30): the preload torque root is converted (`preload_root`, bracket `T / d`, relative tolerance; iterations now 1-2 in every unit system, were 1 / 2 / 31; tests `the_torque_root_costs_the_same_in_any_units`, `a_joint_in_other_units_has_the_same_solution`). The compliance floors below stay (did not bind in the probe); no full wrapper built. The table below is the pre-conversion state.

| Entry point | Units enter | Unit-free? | Dimensional constants / absolute tolerances | Test | Boundary | Risk |
|---|---|---|---|---|---|---|
| `solve::compute` (torque-preload Brent, bearing / thread torque, compliance, stress, service load, slip, uncertainty, Monte Carlo) | all inputs consistent (in the crate's own tests N, mm, MPa; the app passes in / lbf / psi) | form yes | `solve.rs:~433` start `1.0.max(applied_torque)` and `:441, 554` Brent tolerance `1e-9 * hi.max(1.0)`: **absolute torque floor of 1** (torque unit); `compliance.rs:95` `.max(1e-15)`, `:127` `1e-9`, `:160` `total - 1e-9`, `:166` `.max(1e-12)` (area, length floors); `solve.rs:257` `< 1e-15`; `thread_load_distribution.rs:96` `1e-300` | in-crate tests are dimensional (`residual < 1.0`) | scale by the nominal diameter `d` and the member (or bolt) `E`; torque `E d^3` | medium: ~1000-line `compute`, many output structs; floors `1.0` need care so the tolerance never loosens |
| `fatigue.rs` | VDI 2230 correlation `0.85 (150/d + 45)` MPa with `d` in mm (`MM_PER_IN`, `PSI_PER_MPA`) | **C by nature** (an empirical formula in fixed units) | the two conversion constants | existing unit tests | keep the conversion **inside the correlation only**: pass the diameter in as `d / mm`, return stress / `E` | low |
| `thread_capability.rs` | inch catalogs (STI, Keensert), FED-STD-H28 areas | catalogs are data; areas homogeneous | `hc68_pullout_estimate`: `parent_fsu / 1000` ksi, `12_000` lbf cap, `100` lbf floor (chart digitisation, **dimensional by nature**) | none | keep dimensional; the chart is read at the boundary | do not convert: record as a deliberate exception |
| `thread_hybrid.rs`, `thread_load_distribution.rs`, `thread_shear.rs` | consistent units | form yes | `thread_hybrid.rs:48` `remainder < 1e-9` (a fraction), `:79` `1e-8` (relative) | none | scale by pitch (as `thread_contact`) | low |
| `thread_contact.rs` | **done** (`solve_scaled`) | A | scale-invariant mesh gates | yes | n/a | n/a |

### `eccentric-bushing`

Class **A, done** (`scaling.rs`: length = bore radius, stress = housing modulus, force `E r^2`, every public entry point). Status
(2026-11-30): the stress-scaling test now exists (`a_bushing_of_stiffer_material_under_proportionally_larger_load_has_the_same_margin`,
moduli and load x s with lengths x 0.5..2; margin, fit pressure and capacity 1e-9; the pointwise peak is an open question, below); the
private `Scale` stays (its constructor is infallible after input validation, the shared one refuses unusable scales: not worth the risk
for a three-line struct). Left open: (1) was: a scaling test for stresses;
(2) it keeps its own private `Scale`, a third copy of the idea (see "shared `Scale`"); (3) the absolute pieces below it are
`fea-core` floors. Size: small (one test, one dedupe).

### `edge-check` (STEP 2 PR 5, "remaining")

Status (2026-11-30): **probed, no conversion needed.** `tests/estimate_scaling.rs` runs the shared estimate (`runner::run`, `estimate`, `matrix`, the stress, allowable, analytic, plane-stress FE models, and with `deep` the contact FE of a bare pin) with lengths x k and stresses / load x s and finds every margin, capacity and minimum edge distance scale-exact to 1e-9 (9e-8 at k = 1e-5, the bisection tolerance of the edge search) for k from 1e-5 to 1e3 and s from 0.01 to 7 (the deep run varies the length only: the bare pin's steel is a material constant). The `max(1.0)` floors listed below never bound at k = 1e-5. The table below is the reading-only classification.

| Entry point | Units enter | Unit-free? | Dimensional constants / absolute tolerances | Test | Boundary | Risk |
|---|---|---|---|---|---|---|
| `modes::analyse` (Plate Edge) | in / psi | **A, done** (`Scale{bore_dia, plate E}`, reference load `1e-3 E D^2`) | none left in the path | `tests/modes.rs` (1e-9) | done | none |
| `runner::run`, `capacity`, `search_levels`, `mc` (Bushing window `c` / `C`, estimates) | `EdgeInput` in in / psi / lbf | form mostly | `runner.rs:359` `fin` replaces non-finite by `1e6` (a load in lbf); `:397,450` `1e-12` edge match; `matrix.rs:72` relative; `estimate.rs:16-19` `PIN_E = 29e6` psi steel and `PIN_CORE` as **default constants of a bare pin** | none (only the modes path has them) | wrap `estimate` / `runner::run` in `Scale{edge-case bore, plate E}` | medium: many types (`EdgeInput`, `Response`, `TargetResult`, `Report`) |
| `contact.rs` (bushing + housing contact FE) | in / psi | form yes; penalty relative (`1e2 E / a`, `1e4 * max_diag`) | `:317` `far_x.abs().max(1.0)` (absolute 1 in), `:28` `BIG = 1e30`, `:239` `1e-12 * e` (relative), `:343` relative, `:746` `1e-9 * bore_radius` (relative), `:869,881,884` equilibrate tolerance `1e-6` (relative to force scale: check) | NACA validation (dimensional) | scale inside `contact` | medium |
| `fem.rs`, `kfem.rs`, `plastic.rs`, `plate.rs`, `field.rs`, `analytic.rs`, `shear.rs` | in / psi | form yes | `fem.rs:331`, `kfem.rs:54` `far_x.abs().max(1.0)`; `fem.rs:352` `1e9 * max_diag` (relative); `field.rs:67` `dx < 1e-15` (length); `analytic.rs:257` `1e-13`; `plate.rs:117,172` `1e-9 h`, `1e-12`; `plastic.rs:193,322` `1e-30` (underflow) | none | as above | low each, one PR |
| `types.rs:62` `Elastic::from(Material)` | ksi -> psi `* 1000` | D | duplicate of the library conversion | | shared accessor | trivial |

### `fea-core` (kernel; STEP 2 not scheduled, proposed PR after `edge-check`)

The kernel is documented "unit-free" (`fea-core/AGENTS.md`: units are free, inch / psi / lbf by convention) and its tunings are
relative (`Tuning`: penalty `E / a`, tolerances relative to force scale). Evidence is indirect (the `fea-problem` unit test at
1e-2, the translation test `a_contact_solution_does_not_depend_on_where_the_model_sits`, Plate Edge / Eccentric which run on the
kernel at unit scale). **Absolute literals found (non-test code)**:

| File:line | Literal | Dimension | Verdict |
|---|---|---|---|
| `nonlinear.rs:1428` | `rn < 1e-14 * scale.max(1.0)` | force | floor of 1 force unit: dimensional; make relative to `f_ext` or the elastic force norm |
| `nonlinear.rs:232`, `analysis.rs:590` | `r > 1e-12` / `1e-12 (1 + |x|)` | length (axisymmetric radius) | `1 +` is dimensional; relative to model extent |
| `nonlinear.rs:821` | `1e-14 * m.abs().max(1.0)` | stiffness | symmetry check, floor 1 |
| `dynamics.rs:508,646` | `1e-12 * a_j.abs().max(1.0)` | eigenvalue (stiffness / mass) | floor of 1 in eigenvalue units |
| `contact.rs:555` | `diam.max(1e-12)` | length | relative to the model extent |
| `generate.rs:232,271` | `|param - target| < 1e-12` | length | relative to the model extent |
| `element.rs:269,545` | `r < 1e-14`, `dx < 1e-15` | length | guards at a point; relative to element size |
| `tetmesh.rs:908` | `moved < 1e-12` | length | relative to local size |
| `locate.rs:132` | `cell = 1.0` when no elements | length | harmless fallback |
| `strategy.rs:357` | `residual_tol.max(1e-9)` | dimensionless | fine |
| `contact.rs:648-665` `STICKY_TOL`, `CORNER_TOL`, `TIE_TOL`, `OVERLAP_WARN_RATIO` | | ratios | fine |
| `fit.rs:34` `EPS_T_RATIO`, `Tuning` fields | | ratios | fine |

Size: medium; touches the shared kernel (every crate depends on it), so each change needs the full dependents run and a
before / after differential. Propose a kernel scale-exactness probe first (a dimensional plane-stress plate with a hole and a
contact pin, lengths x k, moduli x s) so each floor can be shown to matter or not.

### `fea-problem` (QUEUED: load-cases session owns it)

| Entry point | Units enter | Unit-free? | Constants / floors | Test | Boundary | Risk |
|---|---|---|---|---|---|---|
| `solve::solve` and the plane / axisymmetric / solid paths, `thermal.rs`, `dynamics.rs`, `members.rs`, `joint.rs` | `Problem::units` (`units::UnitSystem` InchPsi / MmMpa / MeterPa) and `convert_units` (`units.rs`, `conversion.rs`) | "unit-blind" (kernel) with unit-dependent **meshers** | `solve.rs:796,938` weak ground spring `1e-9 * E * thickness-or-1.0` (the `1.0` is a length in the problem's own units); `solve.rs:895` `.max(1e-12)` extent; `members.rs:252` `reach.max(1.0)` (`1e-9 reach` becomes absolute for a model smaller than 1); `joint.rs:87` `net.abs() > 1e-6` (unit bearing loads, so a ratio: fine); `joint.rs:142` `.max(1e-12)`; `advice.rs:409` `.max(1.0)` (area); `diagnose.rs:441-447` unit sniffing by modulus range (**by design**: a boundary diagnostic) | `tests/problems.rs` 1e-2; `members.rs` 1e-9 | `convert_units` is the conversion boundary and is correct; the solve itself would scale by the sketch extent and `E` | medium-high (mesher grids tied to units, Delaunay ties) |
| STEP boundary (`native_solid.rs:16`, `native_tessellated.rs:94`, `assembly_mesh.rs:19`, `assembly_advice.rs:165`) | STEP files carry mm | D | `DEFAULT_CHORD = 0.05 mm`, `GRID = 1e-5 mm`, `LINK_TOL_MM = 0.005`: absolute millimetres on purpose (CAD geometry) | none | keep; tie chord to the part diagonal where it is not (`diag * 1e-3` already is) | do not convert |
| `fastener.rs` | size tables in mm, `STEEL_E_PA`; `mm = 1e-3 / length_m` | D, correct | none | `tests/ties.rs` | already converts at the input | none |

### `lug-solver` (QUEUED: 3D-evidence session owns it)

| Entry point | Units enter | Unit-free? | Constants / floors | Test | Boundary | Risk |
|---|---|---|---|---|---|---|
| `bracket.rs` (Plate Edge) | in / psi | **A, done** | `BALANCE_LIMIT`, `PENETRATION_LIMIT` ratios | `tests/edge_scaling.rs` | done | none |
| `fea.rs`, `fea_solve.rs`, `fea_limit.rs` (`FeaLug`, the Lug Analysis default) | in / psi / lbf | form yes (kernel) | `fea.rs:161,524,527` symmetry-plane node pick `|y| < 1e-12` (length, in); `mesh.rs:232` `.max(1e-9)` first layer; `fea_limit.rs:81`, `solve.rs:599` default sweep `load_lbf: 1000.0`; `fea_solve.rs` relative | none | wrap in `Scale{bore diameter, housing E}` like the bracket | medium |
| `solve.rs`, `finite.rs`, `contact.rs`, `plastic.rs`, `pin.rs`, `fe.rs`, `sparse.rs` (condensed legacy solvers, comparison only) | in / psi / lbf | form yes | `fe.rs:188`, `pin.rs:148`, `finite.rs:643` stiffness diagonal `.max(1.0)` (psi in); `fe.rs:44` `BUSHING_GROUND 1e-9`, `pin.rs:26` `GROUND 1e-9` (check: relative to diagonal?); `contact.rs:442`, `finite.rs:606` `f_scale = (E a 1e-6).max(1e-12)`; `solve.rs:724` relative; `finite.rs:854` `1e-4 a` relative | none | wrap each public solve | medium; legacy: consider **retiring** the condensed solvers instead of converting |
| `thickness.rs`, `affdl.rs`, `stress.rs` (handbook / allowable math) | lbf, in, psi | handbook curves are dimensional by nature (AFFDL tables) | `affdl.rs:229` `N = 1.6`, `1e-12` | | keep | none |

### `solid-kernel` (OUT OF SCOPE)

Not a workbench solver: CAD geometry in **millimetres** by construction (STEP import normalises with the file's unit
declaration, `step_units.rs`), tolerances absolute mm on purpose (`geometry_tolerance_mm = chord_mm / 10`, strict `1e-7 mm`,
`floor_mm = 0.1`, `heal_limit_mm`) and tied to the model through `diag * 1e-3` chords where the solver mesh is built. These stay
model-relative as they are; the volume mesher's floors in `fea-core` are in the kernel table above. No probe.

### `app-tui` (toolboxes and windows; OUT OF SCOPE for conversion, listed as the display boundary)

Inputs are parsed and results formatted in **in / lbf / psi / ksi** at the window boundary, which is exactly where the
conversion belongs: the UI needs no change when a solver converts internally. No solver is given a scaled problem from the UI. The conversion is hand-written at each site (`* 1000.0` / `/ 1000.0` counts: `thread_workbench.rs` 30,
`lug_analysis/model.rs` 14 + 17 ksi formats, `bushing` 3, `pressure_vessel` 6, `preload_analysis` 4, `fea_workbench` 3,
`material_lookup` 3; `ksi` mentions: `plate_edge` 49, `pressure_vessel` 58, `lug` 26, `material_lookup` 26, `bushing` 17+16).

| Window / toolbox | Solver called | Where units enter | Boundary | Risk |
|---|---|---|---|---|
| Bushing (`editor/bushing`, `toolboxes/bushing`) | `bushing-solver`, `edge-check` | inputs in; `Material` ksi | follows the `bushing-solver` and `edge-check` PRs (no UI change if the crates convert internally) | none beyond the crates |
| Eccentric (`editor/eccentric`, `toolboxes/eccentric_bushing`) | `eccentric-bushing` | in / lbf | already internal | none |
| Preload (`editor/preload`, `toolboxes/preload_analysis`) | `fastened-joint-solver` | `model.rs` bridges UI to `JointInputs` | follows PR 3 | none beyond the crate |
| Pressure Vessel (`editor/vessel`, `toolboxes/pressure_vessel`) | `pressure-vessel-solver` | ksi parse, formats | follows PR 2 | none |
| Plate Edge (`editor/plate_edge`) | `edge-check::modes`, `lug-solver::bracket` | in / ksi | done (queued with the 3D session) | none |
| Lug (`editor/lug`, `toolboxes/lug_analysis`) | `lug-solver` (`FeaLug`) | in / psi (`model.rs:124` `e_ksi * 1000`) | queued with `lug-solver` | |
| Thread Workbench (`editor/thread_workbench.rs`) | `fastened-joint-solver::{thread_capability,thread_hybrid,thread_contact}` | strengths ksi <-> psi (`:116-118, 161-163, 315-316`) | contact already scaled; capability follows PR 3 | |
| FEA Workbench (`editor/solid`, `toolboxes/fea_workbench`) | `fea-problem` | `Problem::units` | queued with `fea-problem` | |
| Material Lookup | none (data) | ksi display | none | none |
| Search, Fastener Hole (terminal) | `search-core`, none | out of scope | | |

## Cross-cutting findings

1. **Three private copies of the same scale object**: `edge-check::scale::Scale{len, stress}` (public, re-exported by
   `lug-solver::bracket`), `eccentric-bushing::scaling::Scale{l, e}` (crate-private), and the length-by-pitch /
   stress-by-parent-E pair inside `thread_contact::solve_scaled`. Proposal (first thing PR 1 does if the owner agrees): one
   `mechanics-core::scale::Scale` (`len`, `stress`; `force`, `torque`, `moment`, `compliance`; `new` refusing non-finite /
   non-positive scales) used by every crate; `edge-check` and `eccentric-bushing` re-point to it with their existing tests as
   the differential proof. `mechanics-core` is already a dependency of every solver crate; `engineering-math` is not.
2. **Absolute floors are the whole defect class**, not the algebra: every probed crate is homogeneous in form. The proven
   failure is a `1e-6` in^2 area floor (bushing, k = 1e-4). Fix rule for all PRs: a floor becomes `1e-N * (reference length)^p`
   with the reference length being the crate's named scale, **never** a larger number than the old one at inch scale (proof:
   the differential test at k = 1, which must reproduce the old outputs to round-off).
3. **ksi -> psi `* 1000.0` appears 20+ times**; one accessor on `Material` removes the duplication and gives the dimensionless
   path its `E` (see `mechanics-core` row).
4. **Dimensional-by-nature items stay dimensional** and convert only inside the formula: VDI 2230 fatigue endurance (MPa, mm),
   HC68-2 pull-out charts (ksi, lbf), STI / Keensert installation tables (in), AFFDL lug curves, NACA validation data,
   STEP geometry tolerances (mm). These are boundary data, not solver state.
5. **Gate and tolerance constants that are ratios (`BALANCE_LIMIT`, `STICKY_TOL`, `OVERLAP_WARN_RATIO`, `EPS_T_RATIO`) need no
   change.**

## Plan (one PR per crate; `bushing-solver` first, then by measured benefit as ranked above; the list below is the brief's order and is reordered by the ranking)

1. `bushing-solver`: shared `Scale` (if agreed) or crate-local; internal unit case; relative floors; scaling tests (lengths x k,
   stresses x s, forces x k^2 s, thermal and thin-wall cases at k = 1e-4 that fail today); differential test old vs new over
   `tests/differential*.rs` and the unit-test cases (1e-9 relative). Then tell the manager it merged (starts the
   bushing-adaptive-passes session).
2. `pressure-vessel-solver` (with the `mechanics-core::lame` floors, which both crates need).
3. `fastened-joint-solver` preload and capability (`solve::compute`, `compliance`, `thread_hybrid`, `thread_load_distribution`;
   fatigue and HC68 keep their dimensional correlations).
4. `eccentric-bushing`: the stress-scaling test and the `Scale` dedupe.
5. `edge-check` remaining paths (`estimate` / `runner` / `contact` / `fem` / `kfem`).
6. `mechanics-core` / `engineering-math`: `Material` psi accessor, `lame` floors (if not done in 2), the shared `Scale` home.
7. Proposed, not in the original order: `fea-core` kernel floors (table above) after a kernel scale probe.

**Next wave (queued, wait for the manager): `lug-solver` and Plate Edge files (3D-evidence session), `fea-problem` and the native
editor (load-cases session). `solid-kernel` is out of scope (see above).**


## Measured follow-up: the bushed lug (2026-11-30)

Factorisations per adaptive pass (fit / loaded), same case, `fea-core` before and after the relative finite-difference step:

| Scale | before | after |
|---|---|---|
| inch / psi | 29, 23, 22 / 40, 45, 44 | 22, 17, 18 / 39, 45, 43 |
| lengths x 1e-3 | 121, 118, 130 / 191, 279, 533 (one pass needed 20 steps and 2 cuts) | 22, 17, 19 / 38, 46, 49 |
| lengths x 1e3 | 19, 15, 16 / 38, 42, 49 | not rerun |
| dimensionless (lengths / extent, moduli / E) | 51, 45, 45 / 58, 78, 72 | 22, 17, 18 / 39, 45, 43 (identical to inch / psi) |
| moduli x 1e6, x 1e-6 | identical to inch / psi | not rerun |

So the cost depended on the **length** scale only, through an absolute `1` in the finite-difference step; the peak von Mises agrees to 2e-6 after the fix (it is a convergence aid, not part of the answer). The earlier hypothesis (the weak ground spring `1e-9 E t`) was wrong: that spring is dimensionally consistent for plane problems.


## Scope extension (owner clarification 2026-11-30): every workbench computation

Rule as relayed: every workbench's computations are dimensionless internally and convert only at the output boundary, **including**
geometry and meshing where they belong to a workbench's computation. Pure CAD file import and B-rep topology tolerances stay
model-relative as they are unless a probe shows a unit dependence. Rows added:

| Area | Entry points | Unit-free? | Dimensional constants / absolute floors | Scaling test / probe | Efficiency / finding | Risk, size |
|---|---|---|---|---|---|---|
| Native Solid / FEA editor: 2D sketch to mesh | `fea-problem/src/build.rs`, `problem.rs` (sketch, outlines), `fea-core::{geometry, delaunay, meshing::{hybrid, partition, predictor}}` | **Yes: bit-identical under power-of-two scaling, both strategies** (measured, below); other scales differ by round-off sensitivity of discrete decisions | `problem.rs:164` spline knot `.max(1e-12)`; `fea-core/src/generate.rs:232,271` `|param - target| < 1e-12`; `meshing/boundary_repair.rs:257` `EPS = 1e-9` and `smooth.rs:57` `< 1e-12` (lengths); the rest of the mesher is relative (`1e-9 diag`, `1e-6 h`, `1e-8 diag` snaps); `delaunay.rs:704` and `hybrid.rs:272` take `ceil()` / `round()` of length ratios that are exact integers in some unit systems | `fea-problem/tests/problems.rs::the_solution_does_not_depend_on_the_units` (1e-2 only) | mesh counts differ by round-off between unit systems, results agree to 4e-4 at a 0.5 % target (below) | no change proposed |
| Members (truss, frame) | `fea-problem/src/members.rs`, `fea-core::structural` | yes | `members.rs:252` `reach.max(1.0)` (the planarity tolerance `1e-9 reach` becomes absolute below a model of size 1); `RESIDUAL_LIMIT 1e-8`, `BALANCE_LIMIT 1e-6` are ratios | `members.rs::tiny_and_huge_unit_systems_solve_with_the_same_relative_accuracy` (SI against mm / MPa, 1e-9) | no iteration (linear) | trivial: the floor is a planarity check |
| Thermal studies (steady heat + thermal stress) | `fea-problem/src/thermal.rs`, `fea-core/src/thermal.rs` | yes in form (`solve_heat_steady(.., 1e-10)` is relative; residual and balance errors divide by flow scales) | none absolute found; temperatures are a separate dimension (absolute F / C conversion is in `units.rs`, correct) | `units.rs::thermal_units_convert_absolute_temperatures_and_heat_dimensions` | not probed | none expected |
| Load cases, combinations, envelopes (#401) | `fea-problem/src/cases.rs`, `solve.rs` case sets, `tests/case_set.rs` | yes: factors are dimensionless; superposition is linear | none | `tests/case_set.rs` (existing) | not probed | none |
| Material Lookup | `app-tui/src/toolboxes/material_lookup`, `mechanics-core::{materials, handbook}` | data and display: ksi / in / microstrain per degF library; `fbru_at_edge_ratio` is a ratio | `ksi -> psi` factors at display and input | n/a | n/a | the shared `Material` psi accessor (cross-cutting finding 3) is the only change |
| Search | `search-core`, `native-search` | n/a (no physical computation) | | | | out of scope |

### Mesh dependence on units: corrected (2026-11-30)

**Retraction.** The earlier claims in this document that the Hybrid mesher is not scale-covariant, that the plate's mesh and peak
stress "depend on the units" by up to 2.9 %, and that an absolute constant hides in `fea-core/src/meshing/*`, came from a defect
of the probe: the test helper `rescaled` in `fea-problem/tests/problems.rs` scaled the geometry, loads and moduli but **not the
coordinates of point supports and point loads**. The plate template has a point support at (0, 2); in a rescaled problem it stayed
at (0, 2) and moved the refinement box (`feature_points`), so the mesh really did change. With the helper fixed (scaled `Point`
coordinates and prescribed displacements, `Load::Point` forces), measured on `Plate with a hole`, single mesh, no adaptive pass:

| Scale | inch / psi | L x 2^10 | L x 2^-10 | mm / MPa | L x 1e-3 |
|---|---|---|---|---|---|
| Hybrid nodes | 2011 | 2011 | 2011 | 2361 | 2312 |
| same, `hole_factor 1` | 992 | 992 | 992 | 1375 | 1232 |
| Unstructured nodes | 10171 | 10171 | 10171 | not run | 9991 at L x 1.0000001 |

Powers of two (exact in floating point) give the identical mesh: the meshers contain **no absolute constant**. Other scales give a
different mesh because discrete decisions (Delaunay ties, cell merges, `ceil` / `round` of length ratios) break differently under
round-off; the peak stress on the single mesh stays within 0.1 %, and at a 0.5 % ZZ target the answers agree to 4e-4 (von Mises)
over the plate, the thick cylinder and the bushed lug in `the_solution_does_not_depend_on_the_units` (tolerance tightened from
1e-2 / 2e-2 to 2e-3). At the default 2 % target the plate's peak differs by 3 % between unit systems because it sits at the point
support, a singularity whose value follows the mesh: that is discretisation, not units.

Tried and not kept: a `1e-9` relative tolerance on the `ceil` / `round` of integer length ratios (`delaunay.rs:704`,
`predictor.rs:85`, `hybrid.rs:272`) and on the line-merge tie (`partition.rs::merge_lines`): each moves the mesh counts (mm: 2361 to
1991, L x 1e-3: 2312 to 2161) without making the unit systems agree, so the meshing stays as it is (round-off sensitivity of discrete
decisions is inherent to Delaunay refinement; a deterministic tie-break would need a symmetric-geometry canonicalisation, not
a tolerance). The earlier row of the editor-pipeline table that says the Hybrid path is not scale-covariant is withdrawn.

### Fixes from the scope extension (2026-11-30)

- `fea-problem/src/members.rs`: the planarity check compared with `1e-9 * max(1, extent)`; a node 5e-4 of the model size out of the plane was
  accepted for a model 1e-6 across. Now relative to the extent (`the_planarity_check_is_relative_to_the_size_of_the_model`, fails on the
  old code at size 1e-6).
- `fea-problem/src/advice.rs::outline_corners`: the reflex-corner test `turn * area2 < -1e-12 * max(1, |area2|)` mixed length^4 with length^2
  and a length of 1, so an outline 1e-6 across had **no reflex corners** (no feature advice). Now `turn * area2 < -1e-12 * area2 |area2|`
  (`the_reflex_corners_of_an_outline_do_not_depend_on_its_size`, sizes 1e-6..1e6; the old expression returns no corner at 1e-6).
- Open, not changed (no failing case): the 3D weak ground springs `1e-9 * E * 1.0` (`fea-problem/src/solve.rs:796,938`): the `1.0` is a length in the
  model's units (plane problems use the thickness, which is consistent), so a 3D model of size 1e-3 gets a spring 1000x stiffer relative to
  its elements than intended; it only holds the bushing body in place and is checked against `ground_leak`, so the effect is expected at
  round-off, but it should be a model length (the mesh bounding-box diagonal) once a 3D scaling probe exists.

### Open question: the pointwise contact peak under a change of the stress scale (eccentric bushing, 2026-11-30)

`a_bushing_of_stiffer_material_under_proportionally_larger_load_has_the_same_margin` first asserted the pin's peak pressure at 1e-9 and
failed on ubuntu CI at (k, s) = (2, 0.145) (the size of the miss was not logged). Sweep, macOS, relative difference from the base case
(`offset 0.03`, load 1500 lbf, mesh 0.07; margin, fit pressure, capacity, friction torque, net force):

| Scaling | margin | fit pressure | **pin peak pressure** | capacity | friction torque |
|---|---|---|---|---|---|
| repeat of the base case | 0 | 0 | 0 | 0 | 0 |
| powers of two: (2,1), (1,2), (2,2), (1,8), (1/2,1/2), (32,1/32), (2,1/8) | 0 | 0 | 0 | 0 | 0 |
| length alone, not a power of two: k = 1.7, 0.0254 | 0 | 0 | 0 | <= 2e-16 | 0 |
| stress alone, s = 3 | 0 | 1e-16 | 0 | 0 | 0 |
| s = 0.145 (any k), s = 1/6.894757 | 8e-12 | 2e-16 | **1.0e-10** | 7e-12 | 3e-12 |

- Length alone never breaks it and powers of two (exact arithmetic) reproduce bit for bit, so there is no absolute length, mesh floor or
  penalty tied to the units. What differs is round-off: dividing by an `E` that is not a power of two changes the last bits of the
  unit problem, and the Newton iteration, which stops at its tolerance (not at the exact solution), lands on a slightly different iterate.
- The integrals (margin, capacity, fit pressure, torque) stay at 1e-11 or better; the pointwise peak, a Gauss-point value of a contact
  traction (`eccentric-bushing/AGENTS.md`: "pointwise values scatter"), moves by 1e-10 on macOS and by more than 1e-9 on ubuntu.
- The ubuntu magnitude is unknown (the first run did not print it). The test therefore no longer asserts the peak: it asserts the
  integrals at 1e-9 (they passed on all three CI platforms) and writes the peak ratio so a CI log records it. Correction (2026-12-05):
  until then it used `eprintln!`, which libtest captures from a passing test, so no CI log held the line; it now writes to
  `std::io::stderr()` directly. To close the question: read that line in the ubuntu log of that change or any later run; if it is below the loaded stage's Newton tolerance (`Tuning::friction`, `newton_tol` 1e-4) it is the
  convergence tolerance and a bound of 10x that is justified; if it is larger, look for a real dependence (an iteration-count flip that
  holds or releases an active set).

### `fea-problem` through the real unit conversion (2026-11-30)

`Problem::convert_units` (the boundary) to mm / MPa and metre / Pa, then solve, for every template, modal, buckling and a thermal study
(probes kept in the session notes, not committed). Peak von Mises / stress scale, peak displacement / length scale, relative to the
inch / psi solve:

| Case | von Mises | displacement | note |
|---|---|---|---|
| Cantilever beam | 6e-12 / 4e-11 | 3e-12 / 3e-11 | exact |
| Thick cylinder (axisymmetric) | 3e-14 / 8e-15 | 3e-14 / 1e-14 | exact |
| Pin-loaded lug | 9e-6 / 1e-5 | 1e-4 / 1e-4 | mesh 1851 / 1847 against 1832 nodes |
| Lug with an eccentric bushing | 2e-4 / 2e-4 | 8e-6 / 4e-5 | contact; equilibrium 1.9e-5 at all |
| Extruded plate with a hole (3D) | 1e-4 / 8e-5 | 3e-5 / 3e-5 | |
| Plate with a hole | 3.1e-2 / 2.7e-2 | 1e-6 / 4e-6 | peak sits at the point support (singularity); displacement agrees |
| L-bracket (adaptive mesh) | -1.1e-1 / +7.6e-2 | 2e-4 | peak at the re-entrant corner (singularity); mesh 1291 against 1142 nodes |
| Modal (4 frequencies, cantilever) and buckling factor | identical to 6 decimals in all three systems | | frequency is unit-invariant |
| Thermal bar (conduction + convection, absolute F -> C) | temperatures converted exactly (100 F = 37.7778 C) | | |

Reading: everything with a smooth answer is exact or within the discretisation of a mesh whose node count differs by round-off
(chaotic Delaunay ties; power-of-two scaling is bit-identical, see above). The two peak-stress differences are at singularities, whose
value follows the mesh by definition; displacements, frequencies, temperatures and buckling factors, which are not singular,
agree to 1e-4 or better. No absolute constant was found, so no further `fea-problem` conversion is proposed beyond the fixes already
merged (#403 contact tangent, #407 test helper, #410 Members / outline floors). Open and unproven: the 3D weak ground springs (see above).

### Mesher tie rule: tried and rejected (2026-12-05)

Idea: make the 2D meshers decide integer and half length ratios, and the grid-line merge tie, with a `1e-9` relative margin
(`delaunay.rs` boundary segment count, `predictor.rs`, `hybrid.rs` cell counts: `ceil(r (1 - 1e-9))` / `round(r (1 + 1e-9))`;
`partition.rs::merge_lines`: merge at `eps (1 + 1e-9)`), so that a ratio of exactly 16 in one unit system is not 16.000000000000004 in
another. Node counts, uniform size 0.4 k, k = 1, 1.0000001, 3, 25.4, 1e-3, 0.0254, 1e3:

| Case | before | after |
|---|---|---|
| plate with hole, hybrid | 1902, 1734, 1658, 1474, 1606, 1730, 1406 | 1398, 1406, 1394, 1394, 1398, 1402, 1406 |
| L-bracket, hybrid | 608, 640, 531, 640, 620, 513, 612 | 608, 616, 608, 608, 620, 616, 612 |
| plate, unstructured | 1962, 1924, 1956, 1910, 1922, 1996, 1948 | unchanged |
| plate, graded size, hybrid | 6036, 5772, 5768, 5936, 5836, 6140, 5788 | unchanged |

It looked good on uniform sizes and was **rejected**: on the workbench's actual path (adaptive passes) it made the units test fail.
`the_solution_does_not_depend_on_the_units`, plate with a hole in mm / MPa at the 0.5 % target: without the change 2361 nodes against
2011 in inch, von Mises +6.7e-5; with it 2744 nodes, von Mises -4.3e-3 (tolerance 2e-3, not loosened). The other debug suites passed
with the change (`fea-core`, `lug-solver`, `eccentric-bushing`, `edge-check`, `pressure-vessel-solver`, `fastened-joint-solver`,
`app-tui` 1419; the one failure was this test). Graded sizes, which the adaptive passes use, flip on thresholds of continuous values,
so removing integer-ratio ties does not make adaptive meshes agree, and it moves the inch mesh as well. No meshing file is changed.
A unit-independent adaptive mesh would need the meshers to run on coordinates normalised before any decision, and even then inputs
that differ in the last bit would still differ: treat the mesh difference as discretisation, and hold results (not node counts) to
a tolerance, as the units test does.

