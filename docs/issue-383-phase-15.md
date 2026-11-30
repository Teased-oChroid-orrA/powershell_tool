# Issue 383, Phase 15: finite-strain J2 update cost

2026-11-29. Phase 13 left the finite-strain J2 element update as about half of the remaining thread-pilot time (element assembly about 35 % of the pilot, factorisation about 48 %). This phase cuts the per-call cost with exact algebraic savings and measures the effect. No tolerance, gate or capacity claim changes.

## Change
- `fea-core/src/material.rs::finite_strain_update`: the tangent `dP/dF` is built in the principal frame of Be (`G = F Cp^-1` hoisted; `W_a = G^T v_a`, `X_b = F^-1 v_b`; `db_ab = v_a[k] W_b[l] + W_a[l] v_b[k]`; `dP = sum v_a (x) y_a - P[:,l] (x) F^-T[k,:]`) instead of the dense fourth-order contraction. `dlog` takes the logarithms already computed (bit-identical), `Be` is formed once, the Kirchhoff stress is built symmetric. At an elastic point (`pr.d == 0`) `Cp^-1` keeps the old state bits (skips three `exp` and four products).
- `finite_strain_update_with(.., want_tangent)`: with `false` the tangent is zero and stress and state are bit-identical to the full update (test). `finite_strain_update` is `with(true)`. `nonlinear.rs::plastic_update_at(.., want_tangent)`: `plastic_element` passes `ke.is_some()`, `plastic_stress_at` (every stress read-out) passes `false`.
- `material.rs::sym_eig`: Jacobi on (diagonal, off-diagonal) storage with the Numerical-Recipes update forms, the annihilated entry set to exactly 0, and a fast path for `|theta| > 1e8` (`t = 0.5/theta`, `c = 1`). Reconstruction error <= 9e-16 on 2000 random SPD matrices.
- `nonlinear.rs::accumulate_tangent_generic` loops only the nonzero entries of dH/du (axisymmetric `d = 2` and 3D). Bit-identical to the dense form (test `the_sparse_generic_tangent_accumulation_is_the_dense_contraction`).
- Tests (`material.rs`): `tangent_free_finite_strain_update_has_the_bits_of_the_full_update_stress_and_state`, `an_elastic_finite_strain_point_keeps_its_plastic_history_exactly`; the existing finite-difference tangent tests and the eigen test pass unchanged.

## Harnesses (kept)
- `cargo run --release -p fea-core --example j2_update_bench` (env `J2_DUMP=file` dumps outputs and the random F for a differential run): thread-CPU ns per call for four states (elastic, plastic virgin, plastic yielded, elastic tiny).
- `cargo run --release -p fastened-joint-solver --example thread_j2_bench -- pilot|wu <travel> <edge>` (`NL_PROFILE=1` prints the assembly / contact / factorisation split): the thread case, prints reaction, parent plastic strain, factorisations.
- The machine was shared (load average 17 to 39), so only interleaved A/B ratios and minima count; absolute times below are not comparable between rows.

## Micro-benchmark (thread-CPU ns per call, interleaved, min of 4 rounds x 5 passes)
| state | HEAD | now | ratio |
|---|---|---|---|
| elastic | 2586 | 1410 | 1.83 |
| plastic, virgin | 2634 | 1470 | 1.79 |
| plastic, yielded | 2525 | 1431 | 1.76 |
| elastic, tiny strain | 2421 | 1368 | 1.77 |

Unloaded, the tangent rewrite alone took 1750 to 1200 ns. A `sample` profile of the result: `sym_eig` about 40 % of the update, tangent and rest 35 %, `exp` 4 %, `log` 3 %, the 650-byte `Update` memmove 5 %.

## Thread cases (A/B, release, `NL_PROFILE=1`, min of 2 rounds, HEAD vs this tree)
`pilot` = axisymmetric thread pilot, `wu` = Wu M8 case; arguments `travel edge`.

| case | reaction HEAD (lbf) | reaction now (lbf) | deviation | factorisations | assembly ms | user CPU s |
|---|---|---|---|---|---|---|
| pilot 0.12 0.1 | 413.9412952962 | 413.8527851022 | -0.0214 % | 1067 -> 1052 | 28279 -> 21600 | 37.3 -> 26.3 |
| pilot 0.09 0.2 | 451.4186023776 | 451.4186023812 | +8e-12 | 332 -> 331 | 3821 -> 3730 | 3.8 -> 3.0 |
| pilot 0.09 0.1 | 442.1141123669 | 442.1607949704 | +0.0106 % | 649 -> 668 | 12497 -> 13957 | 20.3 -> 17.6 |
| pilot 0.09 0.07 | 406.6984753586 | 406.6984753646 | +1.5e-11 | 976 -> 974 | 33528 -> 24790 | 57.0 -> 46.1 |
| pilot 0.12 0.14 | 422.5553159224 | 422.6625984407 | +0.0254 % | 870 -> 880 | 16234 -> 13421 | 21.6 -> 17.0 |
| wu 0.12 0.1 | 1339.4730452546 | 1339.4730452543 | -2e-13 | 2048 -> 2047 | 41331 -> 33328 | 60.1 -> 48.3 |
| wu 0.12 0.07 | 1320.0657191604 | 1320.0657191608 | +3e-13 | 1784 -> 1787 | 39791 -> 30826 | 103.0 -> 83.7 |

- Every case is within the stated tolerance of 0.05 % of the HEAD run (largest 0.0254 %). Parent plastic strain agrees to the printed digits in five cases and moves 0.8294747 -> 0.8297162, 0.5395394 -> 0.5395114, 0.7167707 -> 0.7173646 in the three that flip. Every run completed with the same outcome class as HEAD (the harness prints no refusal for either binary).
- User CPU falls 13 to 30 % in every case (median 20 %). Assembly wall time falls 17 to 26 % in five cases; `pilot 0.09 0.2` (3.8 s, too short to read through the load) shows 2 %; `pilot 0.09 0.1` reads +12 % wall but -13 % user CPU and runs 19 more factorisations on its other branch, so its wall time is load noise plus extra work, not a slower update. Earlier unloaded A/B on `pilot 0.12 0.1`: assembly 4446 -> 3078 ms (-31 %), user CPU 27.6 -> 20.2 s.
- The whole-program gain is bounded: factorisation is about 48 % of a pilot run and is untouched.

## Why three cases move by 0.01 to 0.03 %: a step-control branch flip, not lost accuracy
The thread problem has two discrete step-control branches (load-step cuts and augmented-Lagrangian passes are decided by thresholds), so any independent ~1e-15 relative change of the constitutive output selects the second branch. Evidence on `pilot 0.12 0.1` (HEAD 413.9412952962 lbf, 1067 factorisations):
| variant | reaction (lbf) | factorisations |
|---|---|---|
| K-only roundoff change (assembly order) | 413.9412952953 | not recorded (reaction on the HEAD branch) |
| old eigensolver + elastic skip | 413.9412952968 | not recorded (HEAD branch) |
| symmetrised Be input | 413.9412952968 | not recorded (HEAD branch) |
| transposed Be input | 413.9412952971 | not recorded (HEAD branch) |
| **old eigensolver + 1e-15 relative noise on the eigenvalues** | **413.8527851025** | **1052** |
| this tree | 413.8527851022 | 1052 |
The pure noise variant lands on the same branch as the new code (parent plastic strain 0.8297162407 in both). The tolerance statement therefore reads: the new tree is within 0.0254 % of HEAD over seven cases; HEAD itself sits on one of two branches that differ by that much, and Phase 13 stated 0.25 % to the step-converged reference.

## Element-level differential (old vs new `finite_strain_update`, 20000 random F per amplitude 1e-6 .. 1, axisymmetric-structured F included)
State <= 2e-15 (1.8e-12 at amplitude 1); tangent <= 1.7e-12 scaled; stress <= 1e-12 for amplitude >= 1e-3 and about 1e-15 / amplitude below. The below-1e-3 growth is the conditioning of the Be-based stress (`Be - I` cancels): against a 60-digit Decimal reference at `F = I + 1e-7` HEAD has relative error 2e-8 and the new code 2.7e-8, so the new code is no worse. (Same floor as the tiny-strain pitfall in `fea-core/AGENTS.md`.)

## Verification
Dependents in debug as CI runs them (`cargo test --locked --no-fail-fast` over `fea-core`, `fastened-joint-solver`, `lug-solver`, `eccentric-bushing`, `fea-problem`, `bushing-solver`, `edge-check`, `pressure-vessel-solver`): 157 test binaries, 1586 passed, 0 failed, 96 ignored (ignored tests stay ignored). `cargo test --release -p fea-core --lib material`: 12 pass, including the finite-difference tangent tests.

## Open
- `sym_eig` is still about 40 % of an update (Jacobi rotations are latency bound); `Update` (650 bytes) is copied several times; `hs`/`ms` are computed for both orders. Each is bounded by the 35 % assembly share, so the remaining possible whole-program gain is a few percent each; not pursued.
- Factorisation (about 48 % of a pilot run) is the dominant cost; the phase 13 negative results (nested parallelism, chord reuse, margin reduction, nested-dissection ordering) stand.
- Pilot reactions are branch-sensitive at the 0.02 % level to roundoff-scale changes; do not read a shift of that size after a material change as an accuracy change before checking the factorisation count.
