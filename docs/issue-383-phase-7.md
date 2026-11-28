# Issue 383, Phase 7: bounded initial yielding

2026-11-28. Item 2 remains open. The offline 2D axisymmetric pilot now has a numerically accepted **initial parent-yielding diagnostic** for one synthetic 1/4-28, two-turn case. This is not a pull-out capacity, plastic-collapse limit, or physical validation.

## Mesh measures

The reported yielded fraction used to count Gauss points. Graded elements give smaller physical regions more Gauss points, so that count is mesh-density dependent. The pilot now weights each point by its undeformed axisymmetric integration volume, proportional to radius times Jacobian determinant times quadrature weight. The shared full-revolution factor cancels in a fraction. An independent analytic integration of the revolved piecewise-linear bolt and parent profiles agrees with both summed quadrature volumes; a synthetic all-parent-yielded state gives parent fraction 1 and bolt fraction 0.

Plastic gauge strain approaches zero at first yield, where a relative difference divided by gauge strain is ill-conditioned. The 2% three-mesh gate now divides each gauge difference by the larger of the two gauge values and that material's elastic yield strain, initial yield stress divided by elastic modulus. The yield-strain reference is dimensionless. Force, turn-load, travel, gap, and yielded-volume gates retain their limits.

With a synthetic parent law of 20,000 psi initial yield and 1,000 psi hardening slope, the 0.056-pitch travel case has nonzero parent plastic strain and passes all three mesh levels. At 0.1 versus 0.07 pitch edge size, reaction is 446.63 versus 452.69 lbf (1.34%); first-turn load is 331.78 versus 337.78 lbf (1.32% of fine reaction). Parent root-gauge strain is 0.00008085 versus 0.00008836; its difference is about 0.38% of the material's 0.002 elastic yield strain. Yielded reference-volume fraction is 0.00522 versus 0.00538. The regression asserts nonzero parent yield, zero bolt yield, no rupture onset, and mesh change below 2%.

At 0.0616-pitch travel, the parent gauge is 0.00220 versus 0.00230 and still differs 4.4%; the three-mesh gate refuses that result. At 0.07-pitch travel, the 0.1/0.07-pitch mesh reaction differs about 5.6%, and the peak point strain rises from 0.397 to 0.690. The severe 0.112-pitch travel case still fails to reach its target. This evidence bounds the numerical initial-yield diagnostic only. It cannot establish a residual-distortion criterion or plastic-collapse load. Measured constitutive curves, root geometry, and independent failure evidence remain missing.

Qualification: 138 `fastened-joint-solver` tests and the local `app-tui` bins/lib/tests check passed. The original 2% gate remains in force; the changed near-zero normalization and volume weighting are covered by the analytic volume and three-mesh initial-yield regressions.
