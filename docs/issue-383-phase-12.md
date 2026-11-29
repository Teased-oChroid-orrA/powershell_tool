# Issue 383, Phase 12: short-engagement caution on the analytical screen

2026-11-28. Owner answered "Yes, add warning" to the Phase 11 question about the analytical screen.

## CI
Commit 745acfa (includes 031b146): hosted `Build app-tui Windows executable` run 46180671342 and `Workbench qualification` run 46180674499 both passed.

## Change
- `fastened-joint-solver/src/thread_capability.rs`: `Analysis::warnings`, `SHORT_ENGAGEMENT_PITCHES = 2.0`, `SHORT_ENGAGEMENT_WARNING`. `compute` adds the warning for `Family::Tapped` when `inner.engagement < 2 / tpi` (strict; exactly 2 pitches does not warn). Capacities are untouched.
- `app-tui/src/gpu_viewer/editor/thread_workbench.rs`: the limits card shows `Caution: ...` (warn tone) and the text report prints it, next to the `Needs:` / `Missing:` lines. It follows the changed (damaged / entered) case, so ineffective entry turns that shorten the engagement trigger it.
- App test `short_engagement_caution_follows_the_changed_case_into_the_report`: the default case reports no caution; removing entry turns down to 1 to 2 pitches puts `Caution:` in the report while the baseline stays clean. Full `cargo test --release -p fastened-joint-solver` passed (141, 1 ignored).
- Test `short_parent_engagement_warns_without_changing_capacity`: 1.9 pitch warns, 2.0 does not, 10.5 pitch (baseline) does not, the stripping row equals area x strength exactly, Keensert does not warn.

## Basis and limits
Threshold is the longest engagement the Wu series covers (S3 = 1.9 pitch). It is a range of public data, not a derived limit: Wu sheets are 1.5 mm thin, friction-drilled or formed, helical, with minimum (not measured) parent properties. The caution says so. No knockdown factor is applied (Phase 11: a factor needs more than one series).

## Item 2 probe: does a real hardening curve regularise the collapse peak?
Question from Phase 11: the ideal-plastic peak keeps falling with refinement (strain localisation). Before building a gradient or nonlocal formulation, one cheap measurement: replace the ideal-plastic parent by a realistic hardening curve (`Hardening::true_curve(36 ksi, 42 ksi, 0.08, 1.0)`, 6061-T6-like) and repeat the 0.09 pitch travel, 1/4-28, two turns, 0.002/28 in clearance, 5 meshes (release build, probe file deleted):

| edge fraction | elements | reaction, lbf | change vs previous | parent gauge ep | max ep |
|---|---|---|---|---|---|
| 0.20 | 272 | 1016.21 | | 0.0218 | 0.257 |
| 0.14 | 485 | 1006.63 | -0.9 % | 0.0219 | 0.290 |
| 0.10 | 914 | 946.00 | -6.0 % | 0.0215 | 0.455 |
| 0.07 | 1,778 | 905.74 | -4.3 % | 0.0206 | 0.523 |
| 0.05 | 3,392 | 893.75 | -1.3 % | 0.0200 | 0.612 |

Reading: with ideal plasticity the same refinement gives -8 % then -4.5 % (Phase 11); with hardening the reaction change shrinks to 1.3 % at the finest pair, so hardening does damp the localisation, but the reaction is still falling and the 2 % gate also compares the nonlocal gauge strain. The unchanged gate (`solve_mesh_checked_plastic`, 0.2/0.1/0.07 then 0.05) **refuses** the case: response 2.8 % (the gauge strain 0.0206 to 0.0200), turn load 1.1 %. Nothing was loosened. The coarse reaction (1,016 lbf) sits at the shear-cylinder bound for 36 ksi (1,017 lbf), so the coarse meshes are at the upper bound and refinement removes it.

Consequence for the Item 2 plan: the physical path to a qualified failure measure is the measured hardening curve (a material input the user can supply), not an added regularisation term with a free band width, which would be a fitted parameter without data. A gradient/nonlocal formulation stays unbuilt; it needs matched specimens to fix its length. The collapse peak remains unqualified and no capacity is derived from it.

The 0.035 pitch mesh (5th refinement, roughly 7,000 elements) was started to see the trend and stopped after about 55 minutes without a result: cost grows about 5x per mesh step (2.8 s, 7.7 s, 10.7 s, 30 s, 157 s at 0.2 to 0.05), so it is not a usable gate level.

## Phase 9 speed-up re-measured on the corrected model
`NlOptions::drop_stagnant_passes` on versus off, release build, 1/4-28, two turns, 0.09 pitch ideal-plastic (20 ksi), same machine, same session, probe file deleted:

| case | factorisations on / off | reaction on / off |
|---|---|---|
| plastic, edge 0.2 | 688 / 688 | 451.72 / 451.72 |
| plastic, edge 0.1 | 1,379 / 1,379 | 442.16 / 442.16 |
| plastic, edge 0.07 | 1,918 / 1,918 | 406.75 / 406.75 |
| elastic, 0.004 in travel, edge 0.1 | 67 / 82 | 6343.82 / 6343.82 |

On the corrected (teeth free) model the plastic path has no stagnant multiplier passes, so the flag changes nothing there (identical factorisations and reaction; the wall times differ only by machine noise). The "about 2x" of Phase 9 belonged to the pinned model and no longer holds. The elastic path still saves 18 % of factorisations (about 1.4x in time, one run). The flag stays: results are bit-identical and it cannot hurt; the Phase 9 claim that it halves the cost is withdrawn for the plastic path. Also: the 1/4-28 elastic reaction at 0.004 in travel with `edge 0.1` is 6,343.82 lbf (the Phase 11 figure 6,221.26 lbf is the mesh-gated value at its own mesh).

## Open (unchanged)
Item 2 (peak not mesh-converged: now 2.8 % with hardening, 4 % with ideal plasticity), items 3 and 4 (matched physical specimens, held-out data). The Phase 9 speed-up was not re-measured on the corrected model (see below).

## Load-step finding: 8 steps was too few (Items 1 and 4)
Peer request 2026-11-28 (owner: "do all still-doable items, activate disabled code, label as guideline"). Tracing the 0.14-pitch NoConvergence (1/4-28, two turns, 0.002/28 clearance, ideal 20 ksi parent, edge 0.14, 485 elements):
- `NL_TRACE`: the residual sits at 5.51e-3 on two adjacent flank nodes (axial component) while `|dx|` halves every iteration (the line search accepts alpha = 0.5 each time). That is a residual jump: Newton bisects toward a discontinuity. Cause class: contact-state change inside one load step.
- Differential 1: `ContactSpec::two_pass` converges that mesh (518.8 lbf) but moves other meshes by +7 % (428.5 against 401 at edge 0.1) and costs 6x the factorisations. Not adopted; it supports the discontinuity diagnosis only.
- Differential 2 (the fix): the load step count. `thread_contact` used 8 steps. At 16 and 32 steps (release, ideal parent):

| case | 8 steps | 16 steps | 32 steps |
|---|---|---|---|
| 0.14 pitch, edge 0.14 | NoConvergence (5.51e-3, 420 s) | 417.97 lbf, 2,627 fact | 417.95 lbf |
| 0.12 pitch, edge 0.14 | NoConvergence (5.51e-3) | 420.13 lbf | |
| 0.12 pitch, edge 0.1 | 398.02 lbf, 6,459 fact | 414.57 lbf, 2,171 fact | 414.61 lbf, 2,273 fact |
| 0.12 pitch, edge 0.07 | 395.33 lbf, 3,077 fact | 395.34 lbf, 3,201 fact | |
| 0.09 pitch, edges 0.2 / 0.1 / 0.07 | 451.72 / 442.16 / 406.75 | 451.71 / 442.21 / 406.71 | 451.71 / 442.21 / 406.72 |
| 0.12 pitch, edge 0.2 (load steps 8 to 64) | 497.08 | 497.04 | 497.02 (64) |

So 8 steps could converge silently to another path (398.0 against 414.6 lbf, a 4 % difference with no error) or stall; 16 and 32 agree to 0.01 %. `thread_contact` now uses 16 steps on the plastic path: it also cut the 0.12-pitch edge-0.1 cost 3x (6,459 to 2,171 factorisations) and removed the stall. Chord iterations (`TC_CHORD` experiment) gave no gain beyond that. The 0.09-pitch meshes did not change, so the Phase 11 peak drift stands (452, 445, 442, 407, 389, 375 lbf over 272 to 6,691 elements).
- Not fixed: the Wu hardening-to-290-MPa case at edge 0.07 still fails (`NoConvergence`, residual 8.1e-6, with 8 and 16 steps). That is a separate stall on a different mesh; unresolved.

## Item 2: which measure converges
The collapse peak (0.09 pitch) does not converge (see above and Phase 11); a regulariser with a free band width would be a fitted parameter. The post-peak plateau does converge. Step-converged 0.12-pitch sequence, ideal parent: 497.04 (0.2), 420.13 (0.14), 414.57 (0.1), 395.34 (0.07), 393.96 lbf (0.05): -4.6 % then -0.35 % at the finest pair. The plateau is 0.70 of the 565 lbf shear-cylinder bound. Kept as the Item 2 failure measure: "post-peak plateau reaction at 0.12 pitch travel", never the peak. This is a numerical measure of the FE model, not a capacity; no physical calibration exists.

## Wu 2021 M8 bracket (guideline, not validation)
Matched inputs as in Phase 11 (M8x1.25, two turns, E 69 GPa, 5 mm wall, 0.003 pitch clearance, steel bolt, 0.12 pitch travel; `tmp` probe deleted). Ideal 250 MPa parent, runs at the old 8 steps: 7.019 kN (272 elements), 5.958 (952), 5.875 (1,874), 5.870 (3,553): the last pair changes 0.1 %. Against Wu's mean peaks S3 4.35 kN and S4 3.86 kN the FE plateau is 1.35 and 1.52 times higher, the same direction as the handbook screen (Phase 11: 1.3 to 1.8 times). Hardening to 290 MPa: 7.953 kN (0.2) and 6.832 kN (0.1); the 0.07 mesh stalls (above). A re-run at 16 steps on the 0.1 mesh gives 5.957 kN (same as 5.958 at 8 steps); the 0.07 and 0.05 meshes were not re-run at 16 steps. Reading: one thin-sheet series, minimum properties, axisymmetric rings without sheet bending; a bracket only.

## Item 5: 3D helical reference
No helical thread solid generator exists in the repo (`solid-kernel` and `fea-core::tetmesh` mesh given solids; the thread geometry would have to be built, meshed at flank scale and solved with contact and plasticity, millions of degrees of freedom). A code-to-code check is not feasible in a session and no physical specimen exists. Documented limit; items 3 and 4 of #383 stay open.

## Labelled guidelines (what was activated)
`thread_capability::Analysis::guidelines` (`GUIDELINE_LABEL` = "Guideline: no physical test data"), shown on the new Workbench card "Guidelines (no physical test data)" and in the text report. Only two cases produce one:
- tapped parent engagement under 2 pitches: "Thin-section parent stripping range", the stripping screen x 0.56 to 0.75 (Wu ratio, one series);
- an assembly with missing paths (coil without a rating, Keensert without key/body/assembly rating): "Incomplete-assembly upper bound", the lowest numeric path (advisory gross bounds included). Missing paths can only lower it. It is never governing: `governing` stays `None`.
The card also states the offline FE pilot facts (1/4-28, peak 452 to 375 lbf and falling, bound 565 lbf). Nothing was invented: no coil or Keensert key/body rating is assumed, no nut fracture parameter is transferred, and the FE pilot is not run live (it takes minutes per case and is unqualified). The analytical screen stays the authoritative number. Tests: `incomplete_assembly_gets_a_labelled_upper_bound_never_a_governing_capacity`, `guideline_card_is_labelled_and_never_replaces_the_screen`.


## Finished probes and the slow test (2026-11-28, after c933e46)
All run in release on the c933e46 code (16 plastic load steps).
- Ignored test `growing_parent_yield_uses_a_fourth_mesh_only_when_needed` (`cargo test --release -p fastened-joint-solver -- --ignored`): passes at 16 steps with its expectations unchanged, 1,990 s. Its old "about 8,750 factorisations" figure was an 8-step count and was removed; the factorisation count at 16 steps was not logged.
- 1/4-28 ideal parent, 0.14 pitch, finest edge 0.035 (6,691 elements, 16 steps): `NoConvergence` after 4,492 s (201 step cuts against the budget of 200; last failure `inverted element or non-positive stretch`). The 0.14-pitch travel is above the 0.084-pitch refusal threshold already recorded for parent yield, so this is the known element-inversion limit and not a load-step problem. Not masked, no budget raised. The 0.12-pitch plateau sequence (497.04, 420.13, 414.57, 395.34, 393.96 lbf) stands as the Item 2 measure.
- Wu M8 ideal 250 MPa at 16 steps: edge 0.1, 0.12 pitch: 5.957 kN (4,139 factorisations, 952 elements, 721 s; same as the 8-step 5.958). Edge 0.1 at 0.2 pitch: 6.124 kN (7,733 factorisations, 1,260 s). Edge 0.07, 0.12 pitch: `NoConvergence` (residual 1.792e-5, 2,126 s) at 16 steps, although the 8-step run gave 5.875 kN. So the 0.07 Wu mesh stalls at 16 steps where it did not at 8; this is the same class as the unresolved hardening-to-290-MPa stall (edge 0.07). The 5.875 / 5.870 kN values (8 steps) are retained as measured but are not step-converged. Unresolved; no retry recorded as worthwhile (two-pass and chord iterations were already tried and rejected above).
- Hosted CI for c933e46: Windows app-tui build and Workbench qualification both succeeded.

## Wu M8 edge-0.07 stall: cause found (2026-11-28, manager request)
The probe source was deleted with `fastened-joint-solver/examples/`, so it was rebuilt from the Phase 11 inputs (M8x1.25, two turns, major 8 mm, bolt minor 6.466 mm, female minor 6.647 mm, E 69 GPa, nu 0.33, 5 mm wall, 0.003 pitch clearance, bolt E 29 Msi, 0.12 pitch travel, edge 0.07, 16 steps). That rebuild converged on every ideal and hardening variant with these inputs: ideal 5.874 kN (4,144 factorisations, 110 s); hardening 250 to 290 MPa 6.776 kN; ideal with bolt E 30.46 Msi 5.875 kN; hardening table end strain 0.02 / 0.1 / 0.2: 6.787 / 6.765 / 6.723 kN. So the original ideal-parent stall (residual 1.792e-5) could not be reproduced; its inputs are lost and are not claimed here.

One variant does stall and was traced: hardening 250 to 290 MPa (table end strain 0.05) with bolt E 30.46 Msi, edge 0.07, 0.12 pitch: `NoConvergence` (residual 2.9e-5 at lambda 0.2868 in one run, 0.2883 in another; the exact lambda varies between identical runs, so the path is round-off sensitive). `NL_TRACE=full` at the failing step:
- The Newton residual alternates between about 3e-11 and 2.9e-5 (equal and opposite axial residual of 1.7e-5 on the same two flank nodes, at (3.052, 0.320) and (2.991, 0.285) in pitch units) while `|dx|` stays near 2.5e-6: a two-state cycle, not a slow or diverging solve.
- The trace's "points off their committed master face" count flips 0 and 1 in step with the residual sign. Active-set size stays 26. The cycle is a master-face ownership flip of one slave point (`active ... 83`, p about 2e-3) at an element edge of the master surface, where the two faces' normals differ (C0 surface). `contact.rs` already keeps the committed face while the point is within `STICKY_TOL` of it; here the committed face's equilibrium moves the point out of that zone, the minimum-gap rule picks the neighbour, and its equilibrium moves it back. Class: contact chatter at a master-surface kink, not step control (the step is cut repeatedly and the cycle persists at shorter steps) and not the active set (it does not change size).
- Verified: the residual sign and the face-flip count agree on every traced iteration. Not verified: that the edge is a profile corner (it could also be an ordinary mesh vertex); I did not instrument `contact.rs`.
- Not done: any change. The remedy lives in `fea-core/src/contact.rs` (corner handling: a stickiness zone that both faces share, or two active faces at a kink). That changes shared contact behaviour for the lug, Plate Edge and bushing solvers and needs its own differential testing. The existing escape, `NlOptions::stall_tol`, would accept the lowest iterate at about 4e-4 of the force scale; that is a tolerance loosening and was not used. Tested negative before: two-pass contact, chord iterations, `J2::small`, backtracking.
- Practical consequence: the mesh-checked sequence refuses such a mesh rather than reporting it; the Wu 0.07 and 0.05 meshes may be refused for a particular bolt modulus or hardening law. That is the correct behaviour.

## Contact fix: corner ownership (2026-11-29)
Cause and trace: "Wu M8 edge-0.07 stall" above; an instrumented run showed slave point 43 inside master face 23 (xi 0.9944) while neighbour face 24's 10 % extension had a gap smaller by about 1e-8, so minimum |gap| flipped the owner between 23 (penetrating) and 24 (open): the 3e-11 / 2.9e-5 cycle. Fix in `fea-core/src/contact.rs` (`FacePick`, `CORNER_TOL` = 0.02, `TIE_TOL` = 1e-5 of the margin): when the closest face reaches the point only by extension, that extension is within 1 % of the face's end, and the adjacent face whose domain holds the projection has a gap within `TIE_TOL` x margin of it, that face owns the point; otherwise the nearest line wins as before. The gap differences at the flips seen were 1e-9 to 3e-6 (margin 2.0 in these meshes) in both the Wu case and `plastic_response_requires_three_meshes`, except one loaded point (6.6e-6 against 4.1e-4); the zone alone moved that one and broke the three-mesh test (K not positive definite at lambda 0.77, passes on HEAD), so the tie width separates them (7x above the largest Wu difference, 20x below the outlier). Unit tests: `a_face_that_holds_the_point_beats_a_neighbours_extension_with_a_smaller_gap` (fails on the old rule), `face_pick_keeps_the_nearest_line_away_from_a_corner_and_at_ties_and_ends`.

Two wider versions failed and are recorded as negative results. (1) An inside face always beats an extension match: stall case converged, but `contact_plastic` `a_large_interference_approaches_the_fully_plastic_limit` returned `NoConvergence` (pairs outside the matrix pattern). (2) Same, only against an adjacent face: same failure. Instrumentation showed why: at the first Newton step 12 ordinary points (extension 4-7 % past a vertex, gap difference 1e-7) changed owner, the third iterate blew up (`max|u|` 0.062 then 2.34) and its pairs left `pattern_pairs`. The old rule passes that test by path, not by margin: the test sat on a cliff that #388 removed (nominal geometry, then `ContactSpec::with_overlap_ramp`; `fea-core/AGENTS.md` pitfall 6), so the fix keeps the old choice wherever the corner is not within 1 % and the gaps do not tie.

| case (release, edge 0.07, 0.12 pitch, 16 steps) | before | after |
|---|---|---|
| hardening 250-290 MPa, bolt E 30.46 Msi | NoConvergence (residual 2.9e-5, lambda about 0.287) | 1523.879 lbf, 4,299 factorisations |
| hardening 250-290 MPa, bolt E 29 Msi | 1523.3 lbf, 4,695 factorisations | 1523.488 lbf, 4,314 |
| ideal 250 MPa | 1320.5 lbf, 4,144 | 1320.510 lbf, 4,159 |
| dependents' tests (fea-core, lug-solver, eccentric-bushing, bushing-solver, edge-check, fea-problem, fastened-joint-solver; release, `--no-fail-fast`) | | 150 suites, 1,423 passed, 0 failed, 95 ignored (release, before #388); re-landed on main after #388, debug profile as CI runs it, with pressure-vessel-solver added: 157 suites, 1,582 passed, 0 failed, 96 ignored; Wu stall case 1523.879 lbf again |

3D Plate Edge interference fit with an elastic pin (second stall, `lug-solver` bracket driver, 7075 plate, pin 0.25 in, edge 0.5 in, diametral interference 0.0008 in, 2 Hex27 layers, 36 around, 24,420 dof; repro from the Plate Edge session): before, the 10th pin-stage step stalled at residual 1.756e-6 with 3 to 5 fit-interface points "off their face" and the run did not finish in 25 min; with this fix it finishes (`OK`, 313 s, collapse 3,176.7 lbf, fit stage 4.8 s / 9 factorisations). The trace still shows a residual hovering near 1.3e-6 with 1 to 4 points off their face on the way, so not every step is clean; the solve now completes through step cuts instead of stalling.

The two unchanged cases differ by 0.01-0.02 % (the old values were single runs; the path shifts where a corner point changes owner). Relation to the Plate Edge two-cycle hold (`nonlinear.rs`, not in any PR; diff in the session notes): it holds the active set on a residual period-2 cycle with contact active, in the last four iterations before the step would fail, whatever the cause. Measured by that session on the wider (pre-corner-zone) version of this fix: its plane-stress plus elastic-ring interference-fit stall converges with the contact fix alone (5.4-5.6 s) and with the hold alone, so the cause there is the ownership flip and the hold is not needed; on the Wu stall case the hold alone converges 1523.708 lbf (4,034 factorisations), the contact fix alone converges (above). A hold is not bit-inert where a step would otherwise fail (Wu hardening, bolt E 29 Msi: 1523.284 to 1523.485 lbf, +0.013 %, because the baseline only passed through step cuts). Decision: land the contact fix, add no hold unless a case still cycles after it. The Plate Edge case was not re-run with the narrowed `CORNER_TOL` rule; that session re-measures it after this lands.

## Item 2 (collapse peak) status
No new run. The free-band-width regulariser stays rejected (a fitted parameter, Phase 11) and the converged measure remains the post-peak plateau at 0.12 pitch (Phase 12 above). No nonlocal measure was tried that would converge without a fitted width, so this is recorded as a negative result, not an open attempt.
