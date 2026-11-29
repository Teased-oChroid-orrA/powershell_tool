# Issue 383, Phase 13: pilot runtime (Item 5) and the collapse-peak mesh dependence (Item 2)

2026-11-29. Offline tapped-hole pilot only. No capacity claim: the analytical screen stays authoritative and the FE results stay "Guideline: no physical test data". `fea-core` was not touched.

## Item 5: what drives the factorisation count

Profile (`NL_PROFILE=1`, `NL_DEBUG=1`, release; 1/4-28, two turns, 0.002/28 in clearance, ideal parent 20 ksi, 0.09 pitch travel, edge 0.1, 914 elements, old settings):
- 1,419 factorisations, 78 load steps against the 16 requested. The first 9 are elastic (one evaluation each). From the 10th (first yield) every step is shortened by the plastic-increment control `NlOptions::ep_step` = 0.01: it is the **peak** equivalent plastic strain per step, and the peak sits in the localising root element (0.31 at 272 elements, 0.54 at 914, 0.93 at 6,691). So the step count grows with refinement, which is why the cost grew about 5x per mesh.
- Per step about 7 Newton iterations, then about 3.3 augmented-Lagrangian passes of about 5.3 evaluations each: 225 passes and 1,194 of 1,676 residual evaluations (71 %) are multiplier passes. Multiplier change per pass falls by about 0.06 (1e-2, 6e-4, 1e-4 against `outer_tol` 1e-4), so a third pass is often triggered by 1.04e-4 against 1e-4.
- Time at that point (load average about 20, so absolute times are noisy): element assembly 54 of 73 s, factorisation 11.8 s. Once the load was lower (34 s total) assembly was 19 s and factorisation 11 s. Factorisation is not the main cost; evaluations are, and both fall with the evaluation count. Nothing was done to the element update itself.
- No contact chatter, no step cuts (`cut:` count 0), one `indefinite_tangent` event. The stagnant-pass option is inert here (Phase 12).

## Change

`thread_contact.rs`, plastic path only (the elastic path is unchanged and was not re-measured):
1. `ep_step` 0.01 to 0.02.
2. Contact penalty 20 to 60 times `E_min / h` on the plastic path. The augmented-Lagrangian passes remove the penalty error; a stiffer flank contracts the multiplier change faster, so fewer passes.

Both are fixed values chosen from the sweeps below, not adaptive logic: the optimum is flat (penalty 60 to 200), and `ep_step` is itself the adaptive step control.

## Measurements (release, same binary and machine, factorisations are the reliable column)

Cases: pilot 0.09 pitch edges 0.2 / 0.1 / 0.07; pilot 0.12 pitch edges 0.14 / 0.1; Wu M8 (M8x1.25, two turns, E 69 GPa, 5 mm wall, 0.003 pitch clearance, ideal 250 MPa) 0.12 pitch edges 0.1 / 0.07. `ref` is `ep_step` 0.005 with the old penalty.

Factorisations and reaction change against the old settings (`ep_step` 0.01, penalty 20):

| case | old fact | ep 0.02 | ep 0.04 | ep 0.02, pen 60 (adopted) | pen 60 reaction vs old | vs ref |
|---|---|---|---|---|---|---|
| pilot 0.09, 0.2 (272) | 671 | 409 (61 %) | 295 (44 %) | 332 (49 %) | -0.065 % | -0.098 % |
| pilot 0.09, 0.1 (914) | 1,419 | 777 (55 %) | 512 (36 %) | 649 (46 %) | -0.021 % | -0.032 % |
| pilot 0.09, 0.07 (1,778) | 1,865 | 1,243 (67 %) | 734 (39 %) | 976 (52 %) | -0.003 % | -0.024 % |
| pilot 0.12, 0.14 (485) | 1,912 | 1,114 (58 %) | 797 (42 %) | 870 (46 %) | +0.577 % | -0.023 % |
| pilot 0.12, 0.1 (914) | 2,180 | 1,271 (58 %) | 814 (37 %) | 1,067 (49 %) | -0.151 % | -0.240 % |
| Wu 0.12, 0.1 (952) | 4,460 | 2,680 (60 %) | 1,520 (34 %) | 2,034 (46 %) | -0.034 % | -0.056 % |
| Wu 0.12, 0.07 (1,874) | 4,173 | 2,496 (60 %) | 1,497 (36 %) | 1,780 (43 %) | -0.034 % | -0.051 % |
| Wu hardening 250-290 MPa, bolt E 30.46 Msi, 0.07 (the #383 stall case) | 4,336 | | | 1,855 (43 %) | -0.036 % (1523.879 to 1523.330 lbf) | |
| same, bolt E 29 Msi, 0.07 | 4,324 | | | 1,853 (43 %) | -0.031 % (1523.488 to 1523.010) | |
| same, bolt E 30.46 Msi, 0.1 | 4,431 | | | 1,963 (44 %) | -0.036 % (1540.695 to 1540.140) | |

Stated tolerance: every reaction within 0.25 % of the `ref` run, the 2 % mesh gate untouched. The adopted setting: worst reaction deviation from `ref` 0.24 % (pilot 0.12, edge 0.1); per-turn loads within 0.12 % of the old run (0.58 % at the 0.14 mesh, where the old run is the outlier); parent gauge strain within 0.15 % of the old run (0.42 % at that mesh). `ep_step` 0.04 fails it (reaction -0.50 % at pilot 0.12, edge 0.1; +0.58 % at the 0.14 mesh). Penalty 6 needed 55 to 60 % more factorisations than 20, penalty 200 matched 60 (684 / 1,166 against 649 / 1,067 at pilot 0.09 / 0.12, edge 0.1).

The pilot 0.12 pitch, edge 0.14 row is the one where the old settings are the outlier: the old reaction (420.13 lbf) is 0.60 % below `ref` (422.65), the adopted setting is 0.02 % from it (422.56). That mesh is the one that stalled at 8 load steps (Phase 12): its path is sensitive to the step, and the cheaper setting is closer to the fine-step result, not further.

Wall time, same machine, pilot 0.09 pitch edge 0.1, one run each at moderate load: 34.4 s to 14.1 s (649 factorisations, evaluation 21.2 to 8.3 s). The ignored test `growing_parent_yield_uses_a_fourth_mesh_only_when_needed` (fourth mesh, 6,691 elements) passed in 317 s against 1,990 s in Phase 12 (loads differ; the factorisation ratio is 0.43 to 0.52). The finest 0.035 pitch mesh at 0.09 travel now solves in 420 s and 3,347 factorisations (it did not finish in 55 minutes in Phase 12).

Unit tests: all 14 `thread_contact` tests pass in release (300 s), including the refusal `near_contact_onset_plastic_response_is_refused_not_masked` and the yielding-parent gate (refused at 2.1 % response). Not retried because measured negative before (Phases 7 to 12): chord reuse, smaller contact margin, nested-dissection ordering, two-pass contact, `J2::small`.

Limits: seven plus three cases, one geometry family (1/4-28 and M8 rings); 0.08 to 0.14 pitch travel. The elastic path and the 8-step scale of other callers are unchanged. Element assembly is still half the time; a faster finite-strain J2 element update would be the next lever and is not attempted.

## Item 2: collapse-peak mesh dependence, one parameter-free route evaluated: negative

Peak at 0.09 pitch with the adopted settings, six meshes (edge 0.2, 0.14, 0.1, 0.07, 0.05, 0.035; 272 to 6,691 elements): 451.42, 444.00, 442.11, 406.70, 388.44, 374.50 lbf (Phase 11 had 451.7, 444.7, 442.2, 406.8, 388.6, 374.6; the new values agree within 0.2 %). Successive changes: -1.64, -0.42, -8.01, -4.49, -3.59 %.

Route evaluated: **Richardson extrapolation of the peak with an order check** (no fitted parameter; uses only the six measured values; mesh ratio about sqrt 2). The check fails:

| triple (edges) | difference ratio | observed order | Aitken limit |
|---|---|---|---|
| 0.2, 0.14, 0.1 | 3.94 | 3.96 | 441.5 |
| 0.14, 0.1, 0.07 | 0.05 | -8.5 | 444.1 |
| 0.1, 0.07, 0.05 | 1.94 | 1.91 | 369.0 |
| 0.07, 0.05, 0.035 | 1.31 | 0.78 | 329.6 |

The observed order is not constant (4, negative, 1.9, 0.8 and falling toward zero), i.e. the sequence is not in an asymptotic range; the extrapolated limit drifts from 369 to 330 lbf, and fixed first and second order extrapolations from the finest pairs give 342 to 369 lbf (8 % apart). Cause: ideal plasticity localises strain into one element row, so the peak keeps following the element size (peak equivalent plastic strain 0.31 to 0.93 over the six meshes). An extrapolation of a sequence that has no order is not a measurement; it is not kept.

Not built, and why (recorded, not retried): an **element-size-tied nonlocal average** with the length of `RootGauge` (0.3 pitch) would need an integral or gradient plasticity formulation inside the `fea-core` material update (neighbour coupling in the stress update and the matrix pattern, `nonlinear.rs`), which is a kernel change, and the length would still be a chosen number: 0.3 pitch is a gauge width picked for the rupture-onset measure, not derived from a material. It is the free band width of Phase 11 under another name, and a regulariser without matched specimens fixes only the mesh independence, not the value. A **plateau measure** exists already (Phase 12: 0.12 pitch plateau 497.04, 420.13, 414.57, 395.34, 393.96 lbf, last pair 0.35 %), and with the adopted settings the 0.12 pitch values at edges 0.14 / 0.1 are 422.56 / 413.94 lbf (within 0.25 % of the step-converged references). The peak stays unconverged and refused by the gate; the plateau stays the Item 2 failure measure. This is a numerical measure of the FE model, not a capacity.

## Open
Items 3 and 4 (matched physical specimens, held-out data) and a calibrated hardening curve are still needed for any capacity statement. The Wu bracket remains one thin-sheet series with minimum properties. Element-update cost is the next runtime lever.
