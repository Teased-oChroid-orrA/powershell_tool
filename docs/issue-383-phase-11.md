# Issue 383, Phase 11: data-free route, support-plane defect, thin-sheet data

2026-11-28. Owner instruction: no test data is available; if none can be found online, find a way around. Item 1 (capacity validation) stays closed to physical validation. What changed is the numerical model, which had a defect, and the evidence base.

## Third public data sweep
| Source | Result |
|---|---|
| Wu et al. 2021, Thin-Walled Structures 163:107653 (DOI 10.1016/j.tws.2021.107653; open manuscript on the University of Birmingham repository) | **Digitized** (Tables 3 and 4, plus the Table 1 minimum properties). M8x1.25 holes in 1.5 mm 6082-T6 sheet, four drilling/threading routes, six tests each, 2 mm/min compression stripping, peak load and engagement length per scenario. Gate not met: parent properties are the standard minimum values (proof 250 MPa, tensile 290 MPa), thread profiles are nominal, raw load-deflection curves exist only as a figure, and there is no fracture calibration. |
| Tipton and Daily, Machine Design 2011 (University of Tulsa) | Already digitized as the Tulsa rows; the strength-versus-oversize chart is not in the text. |
| AAMA TIR-A9 (Section 22 tables) | Empirical pull-out tables for cladding screws in aluminium; "verified through limited testing". Not retrieved. |
| LIGO T970244 | Installation torque tests, not pull-out. |
| Birmingham/Bath repositories | No tapped-hole dataset. The Bath data are bone-screw tests. |

Wu Table 3 and 4 values are in the offline Evidence page (`wu-sheet.json`, inch and lbf, editable working copy beside the immutable source). S3 and S4 list engagements (2.39 and 1.91 mm) longer than the 1.5 mm sheet; that is as published and the page says so.

| Row | Process | Engagement, mm | Mean failure load, kN (SD) | Shear area, mm2 | Failure shear stress, MPa |
|---|---|---|---|---|---|
| S1 | friction drilled, formed | 5.83 | 5.20 (0.61) | 108.28 | 48.06 |
| S2 | friction drilled, cut | 5.67 | 4.86 (0.90) | 105.43 | 46.09 |
| S3 | twist drilled, formed | 2.39 | 4.35 (0.65) | 44.43 | 97.89 |
| S4 | twist drilled, cut | 1.91 | 3.86 (0.49) | 35.50 | 108.79 |

## Defect: the support plane pinned the teeth
`mesh()` fixed every node of the parent's top face, from the internal minor radius outward. That also pinned the cross-section of the teeth at the plane the bolt pulls toward, so the teeth could not shear off the body; they were crushed against the plane instead.

Evidence it was wrong (not a taste change): with a nearly ideal-plastic parent (yield 20 ksi, hardening 1 psi) the pinned model reached 1,083 to 1,161 lbf at 0.07 pitch and was still rising. A shear cylinder at the internal minor diameter over the two engaged turns is a kinematic upper bound of tau_y pi D L = (20,000/sqrt 3) pi 0.218 (2/28) = 565 lbf (FED-STD-H28 internal area times the same shear yield gives 567 lbf). A load above an upper bound is impossible for ideal plasticity.

Fix: the support starts at the internal thread root (`female_crest`); nodes of the top face with a smaller radius are free. After it, the ideal-plastic response has a peak and post-peak softening:

| travel (pitch) | reaction, lbf (0.1-pitch edge mesh, 0.0001/28 in radial clearance) |
|---|---|
| 0.07 | 418.2 |
| 0.08 | 446.1 |
| 0.09 | 448.0 |
| 0.10 | 438.1 |
| 0.11 | 416.5 |
| 0.12 | 406.8 |
| 0.14 | 401.5 |

The Wu-matched M8 case is still refused at 0.25 pitch (`inverted element or non-positive stretch`); the 1/4-28 case was not scanned past 0.14 pitch. All values are below the 565 lbf bound. The shape (linear, peak, progressive decline) matches the public thin-sheet curves qualitatively (Wu Figure 8); that is shape only.

Consequences: every elastic and plastic reaction recorded in Phases 1 to 10 belongs to the pinned model. The 1/4-28 two-turn elastic reaction at 0.004 in travel is now 6,221.26 lbf (was 10,376.38 lbf, -40 %); the test baseline was moved with a comment. The Phase 9 speed-up (2x from `drop_stagnant_passes`) and the `< 750` factorisation assertion were measured on the pinned model and were not re-measured; the assertion was dropped with the old test.

## The collapse peak is not mesh-converged
At 0.09 pitch (pilot radial clearance 0.002/28 in), ideal-plastic parent:

| edge fraction | elements | reaction, lbf | first / second turn, lbf |
|---|---|---|---|
| 0.20 | 272 | 451.72 | 181.0 / 270.7 |
| 0.14 | 485 | 444.66 | 176.3 / 268.3 |
| 0.10 | 914 | 442.16 | 169.9 / 272.3 |
| 0.07 | 1,778 | 406.75 | 148.9 / 257.8 |
| 0.05 | 3,392 | 388.56 | 136.3 / 252.3 |

The reaction keeps falling with refinement (-8 % then -4.5 %), the signature of strain localisation in an ideal-plastic shear band. There is no asymptote in hand, so the peak load is not a result. The mesh gate refuses it, correctly: 2.5 to 4.2 % response change between 0.07 and 0.05 pitch for travel 0.058 to 0.10. It also refuses 0.058 to 0.066 near contact onset (2.7 to 4.1 %); the new test `near_contact_onset_plastic_response_is_refused_not_masked` pins that. The post-peak 0.12-pitch case passes (1.74 %, meshes 914/1,778/3,392, 8,753 factorisations, several minutes), so the fourth-mesh test now uses that travel and is `#[ignore]`. Nothing was loosened.

### Addendum: finer mesh and the post-peak plateau
A sixth mesh (edge 0.035, 6,691 elements, 647 s) gave 374.59 lbf at 0.09 pitch, another -3.6 % after the 3,392-element 388.56 lbf. Five consecutive refinements keep lowering the peak; still no asymptote.

The post-peak plateau does converge. At 0.14 pitch (pilot clearance, ideal-plastic parent):

| edge fraction | elements | reaction, lbf |
|---|---|---|
| 0.20 | 272 | 505.72 |
| 0.14 | 485 | no convergence (residual 5.5e-3) |
| 0.10 | 914 | 401.40 |
| 0.07 | 1,778 | 395.30 |
| 0.05 | 3,392 | 399.44 |
| 0.035 | 6,691 | no convergence (residual 98.3) |

The three meshes that converge agree within 1.5 %. So the residual (post-strip) strength of an ideal-plastic parent, about 397 lbf, is mesh-stable, and the peak is not. This is what the 0.12-pitch gate pass (1.74 %) already hinted. The 0.2-pitch mesh is too coarse to show softening at all. Two meshes (0.14 and 0.035) stopped at 25 Newton iterations at this travel: a robustness gap in the contact solve, not a tolerance to loosen.

## Public-data comparison (screening, not validation)
FE inputs matched to Wu S3/S4 as far as the paper allows: M8x1.25 (major 8 mm, external minor 6.466 mm, internal minor 6.647 mm), two turns (2.5 mm engagement against 2.39 and 1.91 mm measured), E = 69 GPa, nu = 0.33, ideal plastic at the 250 MPa minimum proof stress, 5 mm radial wall, 0.003 pitch radial clearance, 0.1-pitch mesh only. Reaction plateau 5.95 to 6.12 kN for travel 0.07 to 0.20 pitch. Hardening to 290 MPa was not run to completion.

| Quantity | S3 | S4 |
|---|---|---|
| Measured mean failure load, kN | 4.35 | 3.86 |
| H28 area x (250 MPa / sqrt 3), kN | 6.41 | 5.12 |
| measured / that | 0.68 | 0.75 |
| H28 area x 0.6 x 290 MPa, kN | 7.73 | 6.18 |
| measured / that | 0.56 | 0.62 |
| Coarse-mesh FE plateau (2 turns), kN | about 6.0 | about 6.0 |

Reading it with the limits stated: the handbook area times a shear strength overstates the measured peak of 1.5 to 1.9 pitch thin-sheet stripping by 1.3 to 1.8 times. The coarse FE plateau lands near the handbook-area figure, not near the measurement, and the 1/4-28 mesh sequence above says a coarse plateau is high by 10 % or more. The test is thin sheet, friction-drilled or formed, helical, with minimum (not measured) properties; the model is axisymmetric rings with no sheet bending. So this is a bracket, not a calibration: it says the analytical screen can be unconservative for engagements near two pitches in thin sections. The screen was not changed (that is a product decision: an engagement-length knockdown or applicability warning needs more than one series).

## Status of the open items
- Item 1: no test data exists and none is public at the gate. The route around it is a bracket: closed-form limit analysis (the cylinder bound, now a regression test) plus the public thin-sheet series as an order-of-magnitude check on the analytical screen. The analytical screen stays authoritative; no pull-out capacity is claimed from FE.
- Item 2: collapse is now reachable (peak and softening at about 0.09 to 0.14 pitch), but the peak is not mesh-converged, so the failure measure is still unqualified. A regularised (gradient or nonlocal plastic) formulation or a calibrated band width would be the next step; neither is qualified here.
- Items 3 and 4: still need matched physical specimens (3D helical reference, held-out data).
- Zhang 2026 table inconsistency: source-internal, unchanged.
