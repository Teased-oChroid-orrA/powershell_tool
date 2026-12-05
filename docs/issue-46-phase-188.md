# Phase 188: what #397 leaves, with the measured reasons

Date 2026-11-30. Phases 186 and 187 delivered the native editor's hole and boss on a cylinder face (radial, chordal, tilted; far walls and bores crossed), edits of solids with spline and ellipse edges, and fillets between a flat face and a cylinder (rim and straight edge). Two items of the issue's acceptance are not met; neither is a small increment.

## Holes and bosses on a cone, sphere or torus

Measured: the tool section on a cone is the same quadratic as on a cylinder (`A s^2 + 2 B s + C` with `A = 1 - (d.a)^2 (1 + k^2)`, `k = tan` of the semi-angle). A trial generalisation of `native_brep_cylinder::Host` to cones built a valid B-rep (a boundary of the hole's section on the cone, a wall, a flat bottom), and its STEP text was refused by the native reader: `STEP Geometry at byte 0: holes and unseamed bands on cones and tori are not implemented` (`curved_surface.rs`, `sampled_periodic_trims`: a cone or torus face is read from one boundary loop only; a hole would need the developed chart of the cone with several loops, the apex and the periodic seam handled for each, as `CylindricalTrims::loops` does for cylinders). The trial was reverted rather than kept as code nothing can read back. The editor and the kernel now refuse a hole or boss on a conical, spherical or toroidal face naming that reader limit (`a_hole_or_boss_on_a_cone_is_refused_naming_the_reader`). Next increment: hole loops in `periodic_trims_toward`, then the generalisation of `Host`.

## Fillets between two curved faces, and along an elliptic edge

A rolling ball between two curved faces (two cylinders at a cross bore, a plane tilted to a cylinder's axis) sweeps a pipe surface along the offset-surface intersection curve; OpenCascade writes it as a rational B-spline surface of degrees 2 x 13 (`tests/data/cross-bore-filleted.step`). `NativeBrep` has no spline surface (`Surface` is plane, cylinder, cone, sphere, torus), no offset-surface intersection and no way to write a spline surface; the importer reads such faces (Phase 105) but the editor cannot make them. Refused by name in `fillet_rim` (`an ellipse ... the fillet is a pipe surface along it`) and `fillet_edge`. This needs a surface kind in `NativeBrep`, its STEP writer, and the intersection of two offset surfaces with a verified fit: a design of its own.

## Also recorded

- Correction to Phase 186's limits: a boss on a concave cylinder wall (a pin standing on a bore) is built (the section is the same saddle; the top must lie beyond the surface's rise across the boss, refused as `lower` otherwise, `what_a_cylinder_cannot_take_is_refused_with_the_reason`); only a hole into a cone, sphere or torus is not.
- A footprint may not meet the seam of a cylinder face; rotating the seam (re-cutting the face) is not built.
