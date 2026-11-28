# Issue 383, Phase 9: stagnant multiplier passes

2026-11-28. Item 2 remains open. This is a runtime change to the offline tapped-hole pilot; no capacity claim, tolerance or acceptance gate changes.

**Profile.** `NL_PROFILE=1` on the 0.0616-pitch synthetic case (1/4-28, two turns, parent yield 20 ksi) at the finest mesh (3,392 elements, 0.05 pitch): 46.2 s total, 25.4 s evaluation (22.5 s element assembly), 17.6 s factorisation, 814 factorisations, 561 Newton iterations over 27 steps. Per-step residual histories showed the cost was the augmented-Lagrangian multiplier passes (`refine_contact`): 14 passes ended `OuterNotConverged` after the full 25 iterations, with the residual cycling between two values (about 1.8e-4 and 1.4e-5) from the second or third iteration on, i.e. contact-patch chatter, not slow convergence. `refine_contact` discards a failed pass and keeps the last converged one, so those iterations bought nothing.

**Change.** New `fea_core::NlOptions::drop_stagnant_passes` (default off). With it, a multiplier pass whose Newton solve has made no 3 % gain of its best residual in 8 iterations (the existing `STAGNATION_ITERATIONS`) fails at once with the same `OuterNotConverged` outcome instead of running to `max_iter`. The first Newton solve of a step is untouched, so step acceptance and the `tol` of every accepted solve are unchanged. `thread_contact` enables it. No other caller does.

**Measured, same machine, release.**

| case | before | after |
|---|---|---|
| 0.0616 pitch, finest solve | 46.2-47.3 s, 814 factorisations | 23.1 s, 617 factorisations |
| 0.0616 pitch, whole adaptive check | 59 s | 37 s |
| 0.07 pitch, whole adaptive check | about 330 s (Phase 8) | 117.5 s, 2,158 factorisations at the finest level |

Coarser three meshes are bit-identical before and after. At the finest 0.0616-pitch mesh: reaction 900.581 to 900.563 lbf (0.002 %), parent gauge strain 0.0022772 to 0.0022774 (0.009 %), per-turn loads within 0.003 %. At 0.07 pitch the adaptive gate reports 0.571 % maximum change (0.569 % before), finest reaction 1,075.17 lbf (1,075.19), gauge strain 0.01177 (same). The 2 % gate and force-balance/penetration checks are unchanged and pass.

**Limits.** A pass that would have converged after more than 8 stagnant iterations is now cut; the measured differences above bound that effect for these two cases only. Element assembly is still half the remaining time at the finest mesh and factorisation about half the rest; the earlier chord-reuse trial (Phase 7/#0197) does not help here. Full 0.112-pitch travel still fails on an inverted element. This is a synthetic numerical response, not a pull-out capacity.
