# Phase 187: fillets on the rim between a flat face and a cylinder (#397, second part)

Date 2026-11-30. ADR-023 accepted that native fillets act on convex polyhedra only. This phase adds the circular edge between a flat face and a cylinder coaxial and perpendicular to it (every rim of a turned part: the ends of a rod, a bore's mouth, the foot of a boss, a shoulder).

## What changed

- `solid-kernel/src/native_brep_rim.rs`: `NativeBrep::fillet_rim(edge, radius)` rolls a ball along the rim. The ball's centre circle lies `rho` into the material (a convex edge) or the void (a concave one) from the plane and `rho` off the cylinder (`R_ball = R + delta rho`, outside it when the void is outside): the fillet is the torus of major radius `R_ball` and minor `rho`. The old rim circle moves onto the cylinder (the seam shortens), the flat face takes the circle of radius `R_ball`, and the torus is bounded by the two and a meridian arc. All four cases (outer rim, bore mouth, boss foot, bore floor) share the code; `same_sense` follows the edge's convexity.
- `NativeBrep::fillet_all(radius)`: all-flat faces use `fillet_all_convex` (unchanged), anything else rounds every non-seam edge in turn by `fillet_rim` (a stepped shaft: the big rim convex, the shoulder concave). `fea-problem::native_solid::apply_op_native` calls it.
- Refusals, each naming the edge and its faces (the editor renames `face N` to the cache's `faceN`): the radius too big for the cylinder (`R_ball <= rho`), for the flat face's other boundaries (a bore close by), for the cylinder's length (two fillets would meet); an edge between two flat faces of a body that is not a convex polyhedron; an ellipse edge (plane tilted to the axis), with the reason; a straight edge is rounded by `fillet_line` (below).

## Evidence (debug build)

`solid-kernel/tests/native_brep_rim.rs`:
- R10 x 20 rod, rho 1.5: one rim and both rims remove `2 pi [rho^2 (R - rho/2) - (pi rho^2/4)(R - rho + 4 rho/(3 pi))]` each (Pappus), within 1e-3 (the inscribed polygon).
- The recorded OpenCascade `tests/data/cylinder-filleted-top.step` (R5 x 10, top rim 1.5): the native solid has the same face count and the same volume within 2e-4.
- A R6 bore's mouth in a 40 x 40 x 10 plate removes `2 pi [rho^2 (r + rho/2) - (pi rho^2/4)(r + rho - 4 rho/(3 pi))]`; the foot of a R3 x 6 boss on a slab adds that corner (chord 0.0005: a concave fillet's chords lie on its void side, so the tessellated solid is slightly large, measured 1 % of the corner at chord 0.005).
- Scale 1e-2 .. 1e2: volumes `k^3` to 1e-4.
- Refusals named (radius, a short cylinder, a flat-flat edge, an ellipse edge, a negative radius). Editor: `fea-problem/tests/native_solid.rs::the_editor_rounds_the_rims_of_a_cylinder`.

## The straight edge (`fillet_line`, `fillet_edge`)

The edge between a plane parallel to the cylinder's axis and the cylinder (a D cut, a flat on a shaft) is rounded by a cylinder of radius `rho` about the line of the ball's centres (`n . c = d + eps rho`, `|c| = R + delta rho`, the root on the edge's side). Each end of the edge must be cut by one face (a flat cap): the cap's line and arc at that corner are shortened to the tangent points and a new arc of radius `rho` joins them; the fillet face is the cylinder bounded by the two edges and the two arcs. `fillet_edge` dispatches circles to `fillet_rim` and lines to `fillet_line`; `fillet_all` uses it. Evidence: `the_straight_edges_between_a_plane_and_a_cylinder_round_by_the_corner_area` (R10 rod cut by x = 6, rho 3, two edges): the volume each fillet removes equals the corner area (a polygon built from independent geometry, 200 000 points per arc) times the length within 3e-3 of that volume, scale 1e-2 .. 1e2 within 1e-4. Refused by name: a cap that is not bounded by a line and a circle at the corner, a face count other than one at an end, a radius that reaches the cap's other edges.

## Not built (stated)

- A plane tilted to the axis (an ellipse edge): the fillet surface is a pipe along the ellipse, a rational spline surface of two parameters; refused by name.
- Fillets between two curved faces (the OpenCascade `cross-bore-filleted`: degree 2 x 13 rational surfaces along an intersection curve) and any fillet at a corner where three or more faces meet other than a flat cap: refused by name.
- Fillets on a single selected edge are `NativeBrep::fillet_edge`; the editor rounds every edge (`SolidOp::Fillet`) as before.

## Addendum: holes and bosses across a cylinder (`drill_along`, `boss_along`)

Phase 186's hole and boss on a cylinder are radial. `NativeBrep::drill_along(face, point, Some(direction), radius, depth)` and `boss_along` take the tool's axis as the line through `point` along `direction` on a cylinder face: a chordal hole across a rod off its own axis, or one tilted to it. The start is where that line enters (hole) or leaves (boss) the material; the section is the same saddle, and the flat bottom or top must lie beyond the surface's curve across the tool. A line parallel to the cylinder's axis, one that misses it, and one that never enters (leaves) the material are refused by name; on a flat face the direction must be its normal (a tilted tool cuts an ellipse there, named as not built).

Evidence (`solid-kernel/tests/native_brep_curved.rs::a_chordal_hole_across_a_rod_off_its_axis_removes_the_chord_volume`): a R2 hole along -x through y = 4 on a R10 x 20 rod removes `integral of 2 sqrt(R^2 - y^2) . 2 sqrt(r^2 - (y - 4)^2) dy` within 1e-3; the boss along the same line stands where the line leaves the rod. The editor places radial tools only.
