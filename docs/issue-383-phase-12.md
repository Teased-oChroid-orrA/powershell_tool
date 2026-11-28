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
