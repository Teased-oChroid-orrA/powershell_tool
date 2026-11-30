# Phase 186: holes and bosses on cylinders; native edits of solids with spline and ellipse edges (#397, first part)

Date 2026-11-30. ADR-023 accepted three losses: native holes and bosses on flat faces only, fillets on convex polyhedra only, no edits of solids with ellipse or spline edge curves. This phase closes the first and the third; Phase 187 the fillets.

## What changed

- `native_brep::Curve` gains `Ellipse` and `Spline` (degree, knots, poles, weights, and the parameter range of the edge). `native_brep_read` reads `ELLIPSE` and `B_SPLINE_CURVE_WITH_KNOTS` edges (also behind `SURFACE_CURVE`); a spline edge's vertices are an end of the curve or found on it by `analytic_step::spline_vertex_parameter` (a curve that passes a vertex twice, an edge across a closed curve's seam: refused by name). `native_brep_step` writes both back (a complex rational B-spline entity). `polyline`, `extent_box` and `loop_extent` sample or bound them. A solid such as `tests/data/cross-bore.step` (degree-6 OpenCascade intersection curves) is now read, edited and written.
- `native_brep_cylinder.rs`: `drill` and `boss` take a cylinder face as start face. The tool's cylinder meets the host in a saddle curve, solved exactly per angle from a quadratic in the height along the tool axis (module doc); the edge is a C1 cubic Hermite spline through 512 exact points with exact tangents and is measured against the exact curve before it is built (refused when worse than 1e-8 of the model size; the measured error is about 1e-10 of the radius). The same machinery crosses any other cylinder whose axis is not the tool's (the far wall of a solid cylinder, both walls of a tube, the wall of a bore across the tool, offset from its axis). The footprint must lie wholly inside the face (angle and height developed, loops unwrapped, a copy one turn either way): it may not meet a rim, the seam or another hole, and the reason is named. A flat bottom or a boss top must lie beyond the surface's curve across the tool.
- `NativeBrep::faces_carrying` and `cylinder_face_spot`; `fea-problem::native_solid::apply_op_native` finds the cylinder face of the cache's face by where its vertices lie and puts the hole or boss at the middle of the face (a quarter turn from the seam for a face that goes once round, so a through hole leaves the part a half turn further round, again away from the seam). A curved face that is not a cylinder is refused naming its kind. The Solid editor's `pick a flat face first` now says `flat or cylindrical`.
- `tool_may_touch`: a tool strictly inside a convex cylinder cannot reach its wall (it used to refuse every tilted tool for the bounding box).

## Evidence (closed form or recorded reference, debug build)

`solid-kernel/tests/native_brep_curved.rs` (volumes through the STEP text and the native reader):
- `cross-bore.step` (OpenCascade, R8 x 30 with a R3 cross bore): reads, writes and re-reads at 1e-6 of its volume; its closed form `pi R^2 L - integral` agrees to 2e-3; a boss on its end adds `pi r^2 h`.
- an ellipse edge (a R5 cylinder cut by the plane z = 10 + 0.2 x): volume `pi R^2 10`; a boss on the tilted face and a blind hole into it match `pi r^2 h`.
- radial through hole in a cylinder R10 x 20, r = 3: `pi R^2 H - V_cross(R, r)`; blind hole depth 4 (r = 2) and boss height 3 (r = 2): the integrals of the tool's disk over the surface's drop `R - sqrt(R^2 - x^2)`; all within 1e-3 (the inscribed polygon).
- a tube (R 10 / 6): a hole through both walls (four saddles, two walls) and one from the bore outward (half the crossing volume difference).
- an axial hole r = 1 through the cross bore's wall, 1.4 off its axis, through both caps: `V0 - (pi a^2 L - integral of the bore's chord over the tool's disk)` within 2e-3. Offsets 1.0 and -1.0 put the footprint across the bore face's seam and are refused naming it.
- scale 1e-2 .. 1e3: normalised volumes agree to 5e-5 (the tessellation of a saddle edge differs a little between scales: a split decision at a borderline sagitta flips with rounding; measured 1.6e-6 to 1e-5); the model itself is unit-free.
- refusals named: the seam, a rim, a hole as wide as the cylinder (silhouette), a flat bottom or boss top below the surface, a point on the axis.
- `fea-problem/tests/native_solid.rs::the_editor_drills_and_builds_on_a_cylinder_face`: the editor's Hole and Boss on a cylinder face, closed forms within 3e-3.

## Limits

- The footprint must not meet a boundary of the face; the seam is a boundary (the editor's spot avoids it, an explicit point may not). A hole whose axis is tilted to the face's normal is not offered (the tool is always normal to the face at its start); the crossing code handles any cylinder across the tool.
- Boss on a concave cylinder (a pin on a bore wall) and a hole into a cone, sphere or torus are not built (named).
- A spline edge that covers part of a closed curve across its seam is refused; the degree-one two-point spline path of the importer is unchanged.
