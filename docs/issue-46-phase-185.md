# Phase 185: closed spline bands are scale-free (#396)

Date 2026-11-30. Issue #396 ("seam-cut band chart for closed spline surfaces") and the "accepted loss" line of ADR-023 about `ctc_02 ap203` were already delivered by Phase 184 (PR #320): `seam_unseamed_spline_bands` cuts a B-spline band that closes in one parameter along its exact iso-curve, and the chart is unwrapped. Native import reads 33 of 33 NIST PMI files (`ctc_02 ap203`: volume 47165580.175 against 47155247.400 for the `rc` and 47159446.582 for the `ap242-e2` export of the same part, 0.02 percent; OpenCASCADE's own value for that file was never recorded in the Phase 165 table). The issue text was stale; this phase adds what Phase 184 lacked, a committed fixture, and fixes what the fixture's scale test found.

## Fixture and closed-form checks

`solid-kernel/tests/closed_spline_band.rs` generates a cylinder (radius 5, height 8) whose side is a closed rational quadratic B-spline band (nine control points round, two rows, the weights of an exact circle) between two planar caps; each rim is one circle edge, there is no seam edge, so the face has two winding bounds. Both parameter orders are covered (closed in u, closed in v) and the rim vertex is rotated round the circle. The imported shell is checked against `pi r^2 h` and `2 pi r h`: `chord_mm` is a deflection, so the inscribed polygon loses a fraction in `[0, 4 s / (3 r)]` of the circle's area (the bound used, `s` the chord), the same fraction for the caps, the side and the volume.

## Defect found: absolute millimetre constants in `SplineSurface`

The same model scaled by `k` (every length, the chord and the geometry tolerance times `k`) must give the same triangulation with volume `k^3` and area `k^2`. An analytic cylinder does so bit for bit (212 triangles, volume 625.951519255959 k^3 for k = 1e-3, 0.02 and 1). The spline band did not: k = 1e-3 refused ("chart boundary mismatch: 1360 used / 1363 vertices") and k = 0.02 differed by 5.3e-8 in volume. Cause: millimetre constants in `curved_surface.rs` that are not relative to the surface: the nearest-point retry thresholds `MINIMA_MM` (1e-4) and `CELLS_MM` (5e-3), the cell-search bound and its leaf size (1e-3, 1e-7), the equal-distance window of `candidates` and `chart_loop` (1e-3), and the closed-band detection tolerance (1e-3). On a 0.1 mm part 1e-3 mm is one percent of the radius.

Fix: `SplineSurface` keeps the diagonal of the box around its search grid; `mm(x)` returns `x * min(diagonal / 100 mm, 1)`. A surface of 100 mm or more keeps the constants exactly as before (no tolerance is loosened and every large model behaves as it did); a smaller one gets them scaled down, so it behaves as a scaled copy of a larger one.

Result: the scaling test passes at k = 1e-3, 0.02, 1, 37, 1e3 and 1e5 with identical triangle counts and volume and area ratios within 1e-9.

## Limits

- The NIST corpus is a local download, not in the repository, and was not available on the machine of this phase: the end-to-end evidence for `ctc_02 ap203` is Phase 184's. The committed fixture is the regression test that runs in CI.
- Only bands with exactly two winding bounds are cut (unchanged).
