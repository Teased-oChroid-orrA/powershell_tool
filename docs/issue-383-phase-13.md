# Issue 383, Phase 13: initial-overlap diagnostic

2026-11-29. The one item left open after #388 and #389 (Phase 12, `fea-core/AGENTS.md` pitfalls 6 and 7): a contact problem built with the shaft partly inside the hub sits on a cliff, and the solver said nothing.

## Change
- `fea-core/src/contact.rs`: `ContactSet::initial_overlap(mesh, u)` returns, per interface with a deformable master, the deepest geometric penetration of its slave points (closest master face by minimum |gap|, projected gap < 0; `ContactSpec::overlap` is not part of it) with the size of that master face (largest node distance) and the ratio. `initial_overlap_note` turns a ratio above `OVERLAP_WARN_RATIO` (0.15) into the message. Rigid masters have an analytic gap and are skipped.
- `fea-core/src/nonlinear.rs` (`solve_nonlinear_contact_once`): the note is computed once from the starting displacements (`Start::u` or zero), pushed as an `EventKind::Warning` at the start load factor, and appended to an `Err` or a `Stop::NoConvergence` of that solve. The margin-retry wrapper still matches "outside the matrix pattern" (the note is appended, not substituted). Nothing in the solve reads it.
- Test `fea-core/tests/contact_plastic.rs::geometric_overlap_of_half_an_element_is_reported_with_cause_and_remedy`: the old `a_large_interference_approaches_the_fully_plastic_limit` geometry (shaft 0.05 inside the hub, h 0.1) must carry the diagnostic, with the cause ("initial penetration") and the remedy (`with_overlap`); the same fit as `fit::interference_contacts` + `with_overlap_ramp` on nominal geometry carries no warning. It failed before the change (no diagnostic).

## Threshold
Ratio = penetration depth / largest node distance of the closest master face, so a rescaled model gives the same number.
- Callers: all eight dependents' suites in debug with the ratio logged (899 interface evaluations, one per interface per solve): 62 read above 5e-4, 4 between 1e-4 and 5e-4, 833 below 1e-4 (round-off); the largest working start is 0.081 (`contact_sweep`, 4e-3 on 2087 nodes; the 1e-3 and 2e-3 cases read 0.02 to 0.04).
- Cliff: the old geometric fit, four mesh sizes `0.1 (1 + eps)`, eps = -1e-2, -1e-12, 0, +1e-2: depth 0.005 (ratio 0.10) 4 of 4 converge (p 7970 to 7974); 0.0125 (0.25) eps -1e-2 fails ("pairs outside the matrix pattern"); 0.025 (0.5) 4 of 4 converge; 0.05 (1.0) eps -1e-2 and -1e-12 fail. The failures are mesh-chaotic, not monotone, so no depth is safe above the largest working start.
- 0.15 sits about twice above the largest working start and below the first failure. It is a warning, not an error: a start above it can converge by luck, and refusing it would break callers the evidence does not show to be wrong (none exist today).

## Verification
Dependents' suites in debug as CI runs them (`--no-fail-fast`: fea-core, lug-solver, fastened-joint-solver, eccentric-bushing, bushing-solver, edge-check, fea-problem, pressure-vessel-solver): see the PR. No tolerance was changed and no solver result moves: the diagnostic reads the start only.

## Limits
- It cannot see a penetration that appears later (a body driven into another by loads): that is the Newton path, not the start.
- A start with contact overlap on nominal geometry and no ramp (`with_overlap` alone) reads ratio 0 and warns about nothing; pitfall 6 records that this can still fail for a body driven to its plastic limit, which is why `with_overlap_ramp` exists.
