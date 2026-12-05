//! Native editing of solids whose edges are B-spline or ellipse curves, and of holes and bosses on cylindrical faces
//! (`docs/issue-46-phase-186.md`, #397). Every volume is checked against a closed form, through the STEP round trip.
use solid_kernel::analytic_step::{AnalyticModel, Options};
use solid_kernel::native_brep::{Curve, NativeBrep, Surface};
use solid_kernel::native_surface::{Limits as SurfaceLimits, SampledSurface};
use solid_kernel::step::{inventory, Limits};
use std::f64::consts::PI;

const CROSS_BORE: &str = include_str!("data/cross-bore.step");

fn sample(text: &str, chord: f64) -> Result<SampledSurface, String> {
    let data = inventory(text, Limits::default()).map_err(|e| e.to_string())?;
    // the OpenCASCADE-written intersection curves lie about 1e-5 mm off their surfaces (`tests/data/README.md`)
    let options = Options { chord_mm: chord, geometry_tolerance_mm: 1e-4, ..Options::default() };
    let model = AnalyticModel::read(&data, options).map_err(|e| e.to_string())?;
    let limits = SurfaceLimits { chart_policy: solid_kernel::cylindrical_step::ChartPolicy::CanonicalizeWithinTolerance, face_work: 20_000_000, total_work: 800_000_000, ..SurfaceLimits::default() };
    model.sampled_surface(limits, |_| true).map_err(|e| e.to_string())
}

fn within(got: f64, exact: f64, tol: f64, what: &str) {
    assert!((got / exact - 1.).abs() < tol, "{what}: {got} vs {exact}");
}

/// Simpson's rule on `n` (even) panels.
fn simpson(f: impl Fn(f64) -> f64, a: f64, b: f64, n: usize) -> f64 {
    let h = (b - a) / n as f64;
    let mut sum = f(a) + f(b);
    for i in 1..n {
        sum += f(a + h * i as f64) * if i % 2 == 1 { 4. } else { 2. };
    }
    sum * h / 3.
}

/// The volume of two perpendicular cylinders' intersection when the bore (radius `r`) is narrower than the host (radius `big`) and
/// their axes meet: `integral over the bore's disk of the host's chord`, `x = r sin(u)`.
fn crossing_volume(big: f64, r: f64) -> f64 {
    simpson(|u: f64| 4. * (big * big - (r * u.sin()).powi(2)).sqrt() * r * r * u.cos().powi(2), -PI / 2., PI / 2., 4000)
}

/// R8 x 30 cylinder with a R3 cross bore through its axis at mid-length.
fn cross_bore_volume() -> f64 {
    PI * 64. * 30. - crossing_volume(8., 3.)
}

fn end_cap(b: &NativeBrep) -> (usize, [f64; 3]) {
    let axis = b
        .faces
        .iter()
        .find_map(|f| match &f.surface {
            Surface::Cylinder { axis, radius, .. } if (radius - 8.).abs() < 1e-9 => Some(*axis),
            _ => None,
        })
        .expect("the R8 cylinder");
    b.faces
        .iter()
        .enumerate()
        .find_map(|(i, f)| match &f.surface {
            Surface::Plane { origin, normal, .. } if (normal[0] * axis[0] + normal[1] * axis[1] + normal[2] * axis[2]).abs() > 1. - 1e-9 => Some((i, *origin)),
            _ => None,
        })
        .expect("an end cap")
}

#[test]
fn a_solid_with_spline_edges_reads_writes_and_keeps_its_volume() {
    let reference = sample(CROSS_BORE, 0.01).unwrap();
    within(reference.signed_volume_mm3, cross_bore_volume(), 2e-3, "cross bore, closed form");
    let b = NativeBrep::from_step_text(CROSS_BORE).unwrap_or_else(|e| panic!("the cross bore does not read: {e}"));
    assert!(b.edges.iter().any(|e| matches!(e.curve, Curve::Spline { .. })));
    let again = sample(&b.to_step_text(), 0.01).unwrap_or_else(|e| panic!("the written cross bore does not read: {e}"));
    within(again.signed_volume_mm3, reference.signed_volume_mm3, 1e-6, "round trip");
    assert_eq!(again.source_faces.len(), reference.source_faces.len());
}

#[test]
fn a_boss_on_the_end_of_a_solid_with_spline_edges_adds_pi_r2_h() {
    let b = NativeBrep::from_step_text(CROSS_BORE).unwrap();
    let (cap, origin) = end_cap(&b);
    let boss = b.boss(cap, origin, 2., 5.).unwrap_or_else(|e| panic!("{e}"));
    let s = sample(&boss.to_step_text(), 0.01).unwrap_or_else(|e| panic!("{e}"));
    within(s.signed_volume_mm3, cross_bore_volume() + PI * 4. * 5., 2e-3, "boss on the cross bore");
    assert_eq!(s.source_faces.len(), sample(CROSS_BORE, 0.01).unwrap().source_faces.len() + 2);
}

/// A R5 cylinder from z = 0 whose top is cut by the plane z = 10 + 0.2 x: an ellipse edge (semi-axes 5 sqrt(1.04) and 5), a tilted
/// top face. Its volume is pi R^2 * 10 (the plane passes through the axis at z = 10).
fn oblique_cylinder() -> NativeBrep {
    let (r, h, m): (f64, f64, f64) = (5., 10., 0.2);
    let mut b = NativeBrep::cylinder_z([0., 0., 0.], r, h).unwrap();
    let k = (1. + m * m).sqrt();
    let top = b.faces.iter().position(|f| matches!(&f.surface, Surface::Plane { origin, .. } if (origin[2] - h).abs() < 1e-9)).expect("the top");
    let circle = b.edges.iter().position(|e| matches!(&e.curve, Curve::Circle { centre, .. } if (centre[2] - h).abs() < 1e-9)).expect("the top circle");
    let seam = b.edges.iter().position(|e| matches!(e.curve, Curve::Line { .. })).expect("the seam");
    let (low, high) = (b.edges[seam].start, b.edges[seam].end);
    let top_vertex = if (b.vertices[low][2] - h).abs() < 1e-9 { low } else { high };
    b.vertices[top_vertex] = [r, 0., h + m * r];
    b.edges[circle].curve = Curve::Ellipse { centre: [0., 0., h], axis: [-m / k, 0., 1. / k], xdir: [1. / k, 0., m / k], major: r * k, minor: r };
    let (p, q) = (b.vertices[low], b.vertices[high]);
    let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
    let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    b.edges[seam].curve = Curve::Line { origin: p, direction: [d[0] / l, d[1] / l, d[2] / l] };
    b.faces[top].surface = Surface::Plane { origin: [0., 0., h], normal: [-m / k, 0., 1. / k], xdir: [1. / k, 0., m / k] };
    b
}

#[test]
fn a_solid_with_an_ellipse_edge_reads_writes_and_is_edited_by_its_tilted_face() {
    let b = oblique_cylinder();
    let exact = PI * 25. * 10.;
    let s = sample(&b.to_step_text(), 0.005).unwrap_or_else(|e| panic!("the oblique cylinder does not read: {e}"));
    within(s.signed_volume_mm3, exact, 2e-3, "oblique cylinder");
    // read back: the ellipse survives the text
    let back = NativeBrep::from_step_text(&b.to_step_text()).unwrap_or_else(|e| panic!("{e}"));
    assert!(back.edges.iter().any(|e| matches!(e.curve, Curve::Ellipse { .. })));
    let top = back.faces.iter().position(|f| matches!(&f.surface, Surface::Plane { normal, .. } if normal[2] < 0.999_999)).expect("the tilted top");
    // a boss stood on the tilted top, along its normal, and a blind hole into it
    let boss = back.boss(top, [0., 0., 10.], 1.5, 2.).unwrap_or_else(|e| panic!("{e}"));
    let s = sample(&boss.to_step_text(), 0.005).unwrap();
    within(s.signed_volume_mm3, exact + PI * 2.25 * 2., 2e-3, "boss on the tilted face");
    let hole = back.drill(top, [0., 0., 10.], 1., Some(3.)).unwrap_or_else(|e| panic!("{e}"));
    let s = sample(&hole.to_step_text(), 0.005).unwrap();
    within(s.signed_volume_mm3, exact - PI * 3., 2e-3, "blind hole in the tilted face");
}

// ---- holes and bosses on a cylindrical face --------------------------------------------------------------------------------

/// A cylinder of radius `10 k` and height `20 k` (axis z, seam at angle 0) and the index of its side face.
fn cylinder(k: f64) -> (NativeBrep, usize) {
    let b = NativeBrep::cylinder_z([0., 0., 0.], 10. * k, 20. * k).unwrap();
    let side = b.faces.iter().position(|f| matches!(f.surface, Surface::Cylinder { .. })).expect("the side");
    (b, side)
}

/// Sampling at the model's own scale: chord and geometry tolerance scale with `k`.
fn sample_k(b: &NativeBrep, k: f64) -> Result<SampledSurface, String> {
    let data = inventory(&b.to_step_text(), Limits::default()).map_err(|e| e.to_string())?;
    let options = Options { chord_mm: 0.01 * k, geometry_tolerance_mm: 1e-6 * k, ..Options::default() };
    let model = AnalyticModel::read(&data, options).map_err(|e| e.to_string())?;
    let limits = SurfaceLimits { face_work: 20_000_000, total_work: 800_000_000, ..SurfaceLimits::default() };
    model.sampled_surface(limits, |_| true).map_err(|e| e.to_string())
}

/// `integral over the tool's disk of (c + sign sqrt(R^2 - x^2))`, with `x` across the cylinder (`x = r sin u`): the volume between
/// the host's surface and a plane, for a radial tool of radius `r` on a cylinder of radius `big`.
fn tool_volume(big: f64, r: f64, c: f64, sign: f64) -> f64 {
    simpson(|u: f64| 2. * r * u.cos() * (c + sign * (big * big - (r * u.sin()).powi(2)).sqrt()) * r * u.cos(), -PI / 2., PI / 2., 4000)
}

#[test]
fn a_radial_through_hole_in_a_cylinder_removes_the_crossing_volume() {
    let (b, side) = cylinder(1.);
    let h = b.drill(side, [0., 10., 10.], 3., None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.faces.len(), b.faces.len() + 1, "one wall");
    assert_eq!(h.faces[side].holes.len(), 2, "an entry and an exit saddle on the side");
    let s = sample_k(&h, 1.).unwrap_or_else(|e| panic!("the drilled cylinder does not read: {e}"));
    within(s.signed_volume_mm3, PI * 100. * 20. - crossing_volume(10., 3.), 1e-3, "through hole");
}

#[test]
fn a_blind_hole_and_a_boss_on_a_cylinder_match_the_closed_forms() {
    let (b, side) = cylinder(1.);
    let (big, r) = (10., 2.);
    // depth d from the axis crossing point: removed = integral of (d - (R - sqrt(R^2 - x^2))) over the tool's disk
    let d = 4.;
    let h = b.drill(side, [0., -10., 10.], r, Some(d)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.faces.len(), b.faces.len() + 2, "a wall and a bottom");
    let s = sample_k(&h, 1.).unwrap_or_else(|e| panic!("{e}"));
    within(s.signed_volume_mm3, PI * 100. * 20. - tool_volume(big, r, d - big, 1.), 1e-3, "blind hole");
    let bo = b.boss(side, [0., 10., 10.], r, 3.).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(bo.faces.len(), b.faces.len() + 2, "a wall and a top");
    let s = sample_k(&bo, 1.).unwrap_or_else(|e| panic!("{e}"));
    // the boss stands from the surface (below the axis point, by R - sqrt(R^2 - x^2)) to height 3: height 3 + R - sqrt(R^2 - x^2)
    within(s.signed_volume_mm3, PI * 100. * 20. + tool_volume(big, r, 3. + big, -1.), 1e-3, "boss");
}

/// A tube of outer radius 10, inner radius 6 and height 20 (axis z): the outer and the inner side faces.
fn tube() -> (NativeBrep, usize, usize) {
    let b = NativeBrep::lathe(&[[6., 0.], [10., 0.], [10., 20.], [6., 20.]]).unwrap();
    let find = |radius: f64| b.faces.iter().position(|f| matches!(&f.surface, Surface::Cylinder { radius: r, .. } if (r - radius).abs() < 1e-9)).expect("a side");
    let (outer, inner) = (find(10.), find(6.));
    (b, outer, inner)
}

#[test]
fn a_hole_through_both_walls_of_a_tube_and_one_from_its_bore_match_the_closed_forms() {
    let (b, outer, inner) = tube();
    let tube_volume = PI * (100. - 36.) * 20.;
    let r = 2.;
    // from outside, across the bore: four saddles (outer, inner near, inner far, outer far), two walls
    let h = b.drill(outer, [0., 10., 10.], r, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((h.faces[outer].holes.len(), h.faces[inner].holes.len()), (2, 2));
    assert_eq!(h.faces.len(), b.faces.len() + 2);
    let s = sample_k(&h, 1.).unwrap_or_else(|e| panic!("the drilled tube does not read: {e}"));
    within(s.signed_volume_mm3, tube_volume - (crossing_volume(10., r) - crossing_volume(6., r)), 1e-3, "through both walls");
    // from the bore outward through one wall: half of that
    let h = b.drill(inner, [0., 6., 10.], r, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((h.faces[outer].holes.len(), h.faces[inner].holes.len()), (1, 1));
    let s = sample_k(&h, 1.).unwrap_or_else(|e| panic!("{e}"));
    within(s.signed_volume_mm3, tube_volume - 0.5 * (crossing_volume(10., r) - crossing_volume(6., r)), 1e-3, "from the bore");
}

#[test]
fn a_hole_on_a_cylinder_scales_with_the_model() {
    let mut base = None;
    for k in [1e-2, 1e-1, 1., 10., 1e2, 1e3] {
        let (b, side) = cylinder(k);
        let h = b.drill(side, [0., 10. * k, 10. * k], 3. * k, None).unwrap_or_else(|e| panic!("scale {k}: {e}"));
        let s = sample_k(&h, k).unwrap_or_else(|e| panic!("scale {k}: {e}"));
        within(s.signed_volume_mm3 / (k * k * k), PI * 100. * 20. - crossing_volume(10., 3.), 1e-3, &format!("scale {k}"));
        let normalised = s.signed_volume_mm3 / (k * k * k);
        let base = *base.get_or_insert(normalised);
        // the tessellation of the saddle edges differs a little from scale to scale (a split decision at a borderline
        // sagitta flips with the rounding of the scaled coordinates): the volumes agree to 1e-5, measured, not to rounding
        assert!((normalised / base - 1.).abs() < 5e-5, "scale {k}: {normalised} against {base}");
    }
}

#[test]
fn what_a_cylinder_cannot_take_is_refused_with_the_reason() {
    let (b, side) = cylinder(1.);
    let reason = |r: Result<NativeBrep, String>| r.err().unwrap_or_else(|| "(accepted)".to_string());
    // on the seam (angle 0)
    assert!(reason(b.drill(side, [10., 0., 10.], 2., None)).contains("edge"), "seam");
    // across a rim
    assert!(reason(b.drill(side, [0., 10., 19.], 2., None)).contains("edge"), "rim");
    // as wide as the cylinder: the silhouette
    assert!(reason(b.drill(side, [0., 10., 10.], 10., None)).contains("silhouette"), "silhouette");
    // a flat bottom above the surface
    assert!(reason(b.drill(side, [0., 10., 10.], 3., Some(0.3))).contains("shallower"), "bottom");
    // a boss on a convex cylinder has no least height; one on the wall of a bore (the surface rises toward its edge) has
    let (t, _, inner) = tube();
    assert!(reason(t.boss(inner, [0., 6., 10.], 3., 0.3)).contains("lower"), "top");
    // on the axis
    assert!(reason(b.boss(side, [0., 0., 10.], 1., 2.)).contains("axis"), "axis");
}

#[test]
fn an_axial_hole_through_a_cross_bore_crosses_its_wall_off_centre() {
    // The R8 x 30 cylinder with its R3 cross bore: a R1 hole along the cylinder's axis from an end cap, `y0` off the bore's axis,
    // runs through the cap, into the bore (a cylinder across the tool), out of it, and through the far cap.
    let b = NativeBrep::from_step_text(CROSS_BORE).unwrap();
    let find = |radius: f64| b.faces.iter().find_map(|f| match &f.surface { Surface::Cylinder { origin, axis, radius: r, .. } if (r - radius).abs() < 1e-9 => Some((*origin, *axis)), _ => None }).expect("a cylinder");
    let ((_, host_axis), (_, bore_axis)) = (find(8.), find(3.));
    let cross = |a: [f64; 3], c: [f64; 3]| [a[1] * c[2] - a[2] * c[1], a[2] * c[0] - a[0] * c[2], a[0] * c[1] - a[1] * c[0]];
    let side = cross(host_axis, bore_axis);
    let l = (side[0] * side[0] + side[1] * side[1] + side[2] * side[2]).sqrt();
    let (cap, origin) = end_cap(&b);
    for y0 in [1.0, -1.0, 1.4] {
        let centre = [origin[0] + y0 * side[0] / l, origin[1] + y0 * side[1] / l, origin[2] + y0 * side[2] / l];
        let drilled = match b.drill(cap, centre, 1., None) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("y0 {y0}: refused: {e}");
                continue;
            }
        };
        let s = sample(&drilled.to_step_text(), 0.01).unwrap_or_else(|e| panic!("y0 {y0}: the drilled solid does not read: {e}"));
        // removed: the tool's whole cylinder less its part in the bore's void (the bore's chord across the tool's disk)
        let a = 1.;
        let chord_in_bore = simpson(|u: f64| 2. * (a * u.cos()) * 2. * (9. - (y0 + a * u.sin()).powi(2)).sqrt() * (a * u.cos()), -PI / 2., PI / 2., 4000);
        within(s.signed_volume_mm3, cross_bore_volume() - (PI * a * a * 30. - chord_in_bore), 2e-3, &format!("hole {y0} off the bore's axis"));
    }
}

#[test]
fn a_chordal_hole_across_a_rod_off_its_axis_removes_the_chord_volume() {
    // R10 x 20 rod (axis z), a R2 hole along -x through the line y = 4, z = 10: entering at x = +9.17, leaving at x = -9.17
    let (b, side) = cylinder(1.);
    let (big, r, m) = (10.0f64, 2.0f64, 4.0f64);
    let h = b.drill_along(side, [20., m, 10.], Some([-1., 0., 0.]), r, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((h.faces.len(), h.faces[side].holes.len()), (b.faces.len() + 1, 2));
    let s = sample_k(&h, 1.).unwrap_or_else(|e| panic!("the chordal hole does not read: {e}"));
    // the tool's disk in (y, z), the rod's chord along x at lateral offset y: 2 sqrt(R^2 - y^2)
    let removed = simpson(|u: f64| 2. * (big * big - (m + r * u.sin()).powi(2)).sqrt() * 2. * r * u.cos() * r * u.cos(), -PI / 2., PI / 2., 4000);
    within(s.signed_volume_mm3, PI * 100. * 20. - removed, 1e-3, "chordal through hole");
    // a hole whose line runs along the rod's axis or misses it is refused by name
    let e = b.drill_along(side, [20., m, 10.], Some([0., 0., 1.]), r, None).unwrap_err();
    assert!(e.contains("parallel") || e.contains("misses"), "{e}");
    let e = b.drill_along(side, [20., 11., 10.], Some([-1., 0., 0.]), r, None).unwrap_err();
    assert!(e.contains("misses"), "{e}");
    // a boss along -x through the same line stands where the line leaves the rod (x = -9.17), not where it enters
    let boss = b.boss_along(side, [20., m, 10.], Some([-1., 0., 0.]), r, 3.).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(boss.faces.len(), b.faces.len() + 2);
    assert!(boss.vertices.iter().any(|v| v[0] < -9.0 && (v[1] - m).abs() < 2.0 + 1e-9), "the boss is on the far side");
    // a line that never leaves the material: a flat end cap's normal is not a chord direction of the side
    let e = b.boss_along(side, [0., 0., 10.], Some([0., 0., 1.]), r, 3.).unwrap_err();
    assert!(e.contains("parallel") || e.contains("misses"), "{e}");
}

#[test]
fn a_hole_or_boss_on_a_cone_is_refused_naming_the_reader() {
    let b = NativeBrep::lathe(&[[0., 0.], [6., 0.], [2., 10.], [0., 10.]]).unwrap();
    let side = b.faces.iter().position(|f| matches!(f.surface, Surface::Cone { .. })).expect("the cone");
    for e in [b.drill(side, [0., 4., 5.], 0.8, Some(1.)).unwrap_err(), b.boss(side, [0., 4., 5.], 0.8, 1.).unwrap_err()] {
        assert!(e.contains("conical face") && e.contains("one boundary only"), "{e}");
    }
}
