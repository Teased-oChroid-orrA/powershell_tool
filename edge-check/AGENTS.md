# edge-check

> TL;DR: Independent cross-checks of the bushing edge-distance requirement (stress superposition / tabulated allowables / bushing-and-housing contact FE; the plane-stress FE is kept for validation tests) behind one `EdgeModel` trait. Pure function of an `EdgeInput`; zero dependency on `bushing-solver`; zero external crates (the plane-stress FE check depends on the workspace's `fea-core`). Full write-up: `docs/edge-distance-crosscheck.md`.

## Purpose
Owns: the edge-distance models, the runner (margins, minimum edge distance, Monte Carlo, report), the small FE and least-squares solvers they need.
Does not own: the legacy `Fbru + 0.8 p` check (stays in `bushing-solver/src/solve.rs`, untouched) or any UI (`app-tui/src/toolboxes/bushing/edge_check.rs` adapts the bushing model to `EdgeInput` and renders the report).

## Code Map
| Looking for... | Go to |
|---|---|
| The trait every model implements (`EdgeModel` -> `Response`) | `src/model.rs` |
| Registry (add/remove a model here) | `src/models/mod.rs::default_models` |
| Elastic analytic field (complex potentials + collocation) | `src/analytic.rs` |
| Plane-stress FE check on the general kernel (`fea-core`): same O-grid and unit load cases, point stress by the kernel locator | `src/kfem.rs` (model: `src/models/fem_model.rs`) |
| FE solver (Q9, banded Cholesky, point stress recovery): kept for the contact and plastic collapse solvers, which reuse its factorisation, and as the differential reference of `kfem.rs` | `src/fem.rs`, `src/linalg.rs` |
| Failure modes from any stress field (shear-out / splitting / first yield) | `src/field.rs` |
| Tabulated allowables | `src/models/allowable.rs` |
| Bushing + housing contact FE (penalty contact, friction, fit-then-pin, J2 housing) and its edge-distance/fit table | `src/contact.rs`, `src/models/contact_model.rs` |
| Elastic-plastic limit load (J2, plane strain, displacement control, Anderson-accelerated initial stress) and its parallel edge-distance profile | `src/plastic.rs`, `src/models/plastic_model.rs` |
| Run, min-edge search, Monte Carlo, report types | `src/runner.rs`, `src/mc.rs` |
| The shared estimate every workbench calls (`EstimateInput` -> `EdgeEstimate`; bare pin / bushing; advisory or governing) | `src/estimate.rs` (`tests/estimate.rs`) |
| Plate with a hole near an edge under an axial load (finite strip, net-section and first-yield criteria; other models unavailable with reasons) | `src/plate.rs` |
| Model-by-target matrix with roles (best estimate / governing / comparison) for a UI | `src/matrix.rs` (`tests/matrix.rs`) |
| Dimensionless scale (`Scale{len, stress}`, `force() = stress len^2`; the modes solve in units of the hole diameter and the plate modulus and convert at the end) | `src/scale.rs` |
| Shear-out plane of least capacity from the elastic field (start angle 10..90 deg, inclination -20..+40 deg up to the planes meeting at the load line; `ShearScan{best, classical 40 deg, tangent}`) | `src/shear.rs` |
| Load allowables by failure mode for a pin near a free edge (bearing onset / ultimate, shear-out, tear-out, pin shear / bearing / bending, solid-pin fit pressure) for the Plate Edge workbench; per-mode capacities from `runner::mode_capacities` | `src/modes.rs` (`tests/modes.rs`) |
| Proof the models are right | `tests/verification.rs`, unit tests in `analytic.rs`/`fem.rs` |

## Contracts
- Free edge is `x = 0`, bore centre `(edge, 0)`, load acts along `-x`; stresses in psi, lengths in inches, per-unit-thickness loads divide by `thickness`.
- `FieldResponse` caches unit-load stress tensors at fixed probe points; `margins(loads, strength_scale)` must stay a cheap linear recombination (Monte Carlo calls it thousands of times).
- Every model must charge the fit pressure at 100% against the edge-failure modes (allowables: `P + p D t` in shear-out; bearing is deliberately not reduced). `TargetResult::capacity_lbf` (bisection on pin load, model-agnostic) is the load a check can carry; keep it consistent with `margin` (`margin >= 0` iff `capacity >= load`). Audit table in `docs/edge-distance-crosscheck.md`.
- **`modes::analyse` is dimensionless** (`scale.rs`): validate, `Scale::new(bore dia, plate E)`, solve in `analyse_unit` (reference load `1e-3 E D^2`), convert with `dimensional`. Scaling tests at 1e-9 in `tests/modes.rs` (lengths x2 -> forces x4; moduli and strengths x2 -> forces x2; in -> mm/MPa). The load search in `runner::capacity` floors relative to the start load, not at an inch-valued 1e-6. The contact FE always uses the case's own pin `E`, `nu` as a ring around the rigid core `PIN_CORE` (it once took the validation steel in a line-to-line hole).
- The shear-out row's elastic column is the best plane of `shear::scan` (parallel or converging, minimum on the family boundary: reported), not the tangent planes (`FieldResponse`'s ShearOut stays for the legacy Bushing-window check). The handbook column keeps the 40 deg closed form.
- Shear-out is the mean tangent-plane shear (a limit load assuming full redistribution), not an elastic peak. Do not add an elastic-peak bound at the bearing-limit load: it is dominated by the bearing stress and fails at every edge distance (tried).
- A model that cannot evaluate a case returns `Err`; the runner reports it and the rest still run. Never silently drop a model.

- `fem::{shape1, shape_q9, GAUSS3, element_stiffness}` and `linalg::BandedSpd` are `pub` because **`lug-solver` builds on them**: changing their conventions (local node order `3*b + a`, per-unit-thickness stiffness, lower-triangle band storage) breaks that crate. The bearing-allowable rule `Fbru(e/D)` lives in `mechanics_core::materials::fbru_at_edge_ratio` (shared with Lug Analysis).

- **Roles are the owner's decision, not a property of the numbers** (`matrix.rs`): the legacy solver check is *governing*, the contact FE (`BEST_ESTIMATE_MODEL`) is the *best estimate*, the rest are comparison. `EdgeMatrix::build` only reads a report and the legacy numbers it is given; it must never feed a verdict, and nothing here may be promoted to governing until the evidence in `docs/edge-distance-crosscheck.md` exists (test-data correlation and a 3D bracket of plane strain). `matrix::VALIDATION` quotes the NACA numbers; a test keeps it equal to the doc.

- **One estimate API for every workbench** (`estimate.rs`): add a workbench by building an `EstimateInput`, not by calling the models. The bare-pin configuration (`pin_spec`) must stay the one the NACA validation runs (`tests/estimate.rs` compares them); a workbench with no legacy check passes `legacy: None` and must present the result as advisory.

- **The plate case (`plate.rs`) never produces a number a model cannot honestly compute**: only the plane-stress FE has cells; the others carry `MatrixRow::unavailable` (a reason, not an error), and the inclined end load (angle 0 to 90, `arm` >= width; axial + parabolic shear + a far end reacting shear and moment, both transverse directions solved, the worse reported) is solved on a mirrored full mesh, the axial-only case on the symmetric half. A uniform end traction on a free-edge strip needs no strip length (exact uniform state); a long strip made the mesh degenerate. Keep the minimum edge search from e/D 0.75: a thinner ligament is a mesh sliver and the locator misses its points. Its tests are limiting cases (open-hole Kt 3, published finite-width Kt, section equilibrium), not test data.

## Pitfalls
- **The legacy estimate path is scale-free in practice** (`tests/estimate_scaling.rs`, 1e-6 asserted, 1e-9 measured, k 1e-5..1e3, s 0.01..7; the deep contact FE varies the length only because the bare pin is steel, `PIN_E`). `modes::analyse` is dimensionless by construction (above); do not add an absolute length, stress or load to a floor or tolerance in either path.
- Recommended edge distances (`runner::search_levels`) share `margin_sample` with the Monte-Carlo pass: any new random factor goes there once. Tests that need a deterministic result must set `strength_cv: 0.0, model_error: false` (and a collapsed fit band). `EdgeModel::model_cv` must come from validation or be flagged as judgement where it is set.
- The contact FE is validated against NACA TN 1503 pin-bearing tests (`tests/validation_naca_tn1503.rs`, runs in the default suite, ~10 s): keep `contact_model::flow_stress` and the solver changes inside its -20 % / +8 % / 10 % bands; the transcribed test values are the report's, not ours to adjust. `cargo test -p edge-check --test validation_naca_tn1503 -- --ignored --nocapture` prints the comparison table.
- 3D bracket and second test set (2026-11-22, `docs/edge-distance-crosscheck.md` last section): `lug-solver/tests/edge_3d_bracket.rs` shows plane strain 12-14 % above 3D at e/D 1.5 and 35-36 % above at e/D 2.0 (t/D 0.5), plane stress below, so the contact FE's agreement with tests is partly compensation; `tests/validation_naca_tn1502.rs` (24 points, t/D 0.256 and 0.5) reads -18.9 % mean, none high. The legacy check stays governing; promotion criteria are in the doc.
- Contact FE (`contact.rs`): keep the penalty at ~100 E/a (1000 E/a makes the Newton iteration cycle between contact sets and the factorisation ill-conditioned); keep the constraint penalty only ~1e4x the largest stiffness (1e9x loses digits); the far-face reaction is a follower load of the (stiff) pin contact, so its derivative must stay in the iteration matrix (Sherman-Morrison) or the iteration cannot converge; the pin only exists after the fit step (before it the closing bore would press on it). Friction slip limits lag one load step. Reuse a factorisation across steps while at most `REUSE_DIFF` contact points changed. The collapse load is the load at a fixed pin displacement (`COLLAPSE_D_OVER_D` x D), NOT a detected plateau: the load never plateaus (the contact arc keeps growing) and a plateau rule scattered it +-3 % between edge distances, which made a recommended edge distance move when applied. The profile table in `contact_model.rs` must not depend on the edge being checked (fixed reference edge for the interference levels) and is read through a monotone cubic; `the_recommended_edge_distance_is_a_fixed_point_of_applying_it` guards both.
- Plastic collapse under *load* control is ambiguous (no equilibrium past the limit looks like slow convergence): `plastic.rs` prescribes the loaded-point displacement and watches the load plateau. Its limit load varies ~1-2 % with the convergence tolerances; do not tighten asserts below that.
- The plastic model is plane strain on purpose (plane-stress bearing crush masks the edge); raising the flow stress in a "bearing zone" was tried and rejected (result tracked the zone size).
- Q9 midside nodes must sit at element midpoints; a graded (quarter-point-like) midside node makes the Jacobian vanish at the bore and the stress there is garbage (found the hard way: `fem.rs` grades element *boundaries* only).
- Compare FE and analytic on a half-plane-sized plate with a mesh fine enough for that plate; on a huge plate with the default mesh the FE is under-resolved and the gap is discretisation, not physics.
- The half-cosine pin load has a slope kink at +-90 degrees: the analytic fit converges only algebraically for it (~0.5 % of peak stress at the default `FitSpec`); fit and full-cosine cases are exact to machine precision.
- Build the crate optimised even in dev (`[profile.dev.package.edge-check]` in the root `Cargo.toml`): the TUI runs it synchronously on a key press.

## Navigation
Consumer: `app-tui/src/toolboxes/bushing/AGENTS.md`. History/validation: `docs/edge-distance-crosscheck.md`.
