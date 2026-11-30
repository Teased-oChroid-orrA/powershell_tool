//! Native fillet of the circular edge between a flat face and a cylinder (`docs/issue-46-phase-187.md`, #397), against Pappus's
//! closed forms, a recorded OpenCascade solid, and the scale of the model.
use solid_kernel::analytic_step::{AnalyticModel, Options};
use solid_kernel::cad::{Loop, Profile};
use solid_kernel::native_brep::{Curve, NativeBrep, Surface};
use solid_kernel::native_surface::{Limits as SurfaceLimits, SampledSurface};
use solid_kernel::step::{inventory, Limits};
use std::f64::consts::PI;

fn sample(b: &NativeBrep, k: f64) -> Result<SampledSurface, String> {
    sample_with(b, k, 0.005)
}
/// `chord` is a deflection (a fraction of the model size `k`): a concave fillet's chords lie on its void side, so the tessellated
/// solid is a little too big, by about the chord's sliver of area times the circumference.
fn sample_with(b: &NativeBrep, k: f64, chord: f64) -> Result<SampledSurface, String> {
    let data = inventory(&b.to_step_text(), Limits::default()).map_err(|e| e.to_string())?;
    let options = Options { chord_mm: chord * k, geometry_tolerance_mm: 1e-6 * k, ..Options::default() };
    let model = AnalyticModel::read(&data, options).map_err(|e| e.to_string())?;
    model.sampled_surface(SurfaceLimits::default(), |_| true).map_err(|e| e.to_string())
}
fn within(got: f64, exact: f64, tol: f64, what: &str) {
    assert!((got / exact - 1.).abs() < tol, "{what}: {got} vs {exact}");
}

/// Volume turned out of the corner of a convex rim at radius `r` by a fillet of radius `rho` (Pappus: the square less the quarter
/// disc, about the axis).
fn convex_corner(r: f64, rho: f64) -> f64 {
    2. * PI * (rho * rho * (r - rho / 2.) - PI * rho * rho / 4. * (r - rho + 4. * rho / (3. * PI)))
}
/// Volume turned out of (or added to) the corner of a rim whose material lies beyond radius `r` (a bore's rim) or whose void does (the
/// foot of a boss: material added): the square on the outside of `r` less the quarter disc.
fn outer_corner(r: f64, rho: f64) -> f64 {
    2. * PI * (rho * rho * (r + rho / 2.) - PI * rho * rho / 4. * (r + rho - 4. * rho / (3. * PI)))
}

fn rim_of(b: &NativeBrep, radius: f64, z: f64) -> usize {
    b.edges.iter().position(|e| matches!(&e.curve, Curve::Circle { centre, radius: r, .. } if (r - radius).abs() < 1e-9 && (centre[2] - z).abs() < 1e-9)).expect("the rim")
}

#[test]
fn the_rims_of_a_cylinder_round_by_pappus() {
    let (r, h, rho) = (10., 20., 1.5);
    let b = NativeBrep::cylinder_z([0., 0., 0.], r, h).unwrap();
    let top = b.fillet_rim(rim_of(&b, r, h), rho).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(top.faces.len(), b.faces.len() + 1);
    let s = sample(&top, 1.).unwrap_or_else(|e| panic!("the filleted cylinder does not read: {e}"));
    within(s.signed_volume_mm3, PI * r * r * h - convex_corner(r, rho), 1e-3, "one rim");
    let both = b.fillet_all(rho).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(both.faces.len(), b.faces.len() + 2);
    let s = sample(&both, 1.).unwrap_or_else(|e| panic!("{e}"));
    within(s.signed_volume_mm3, PI * r * r * h - 2. * convex_corner(r, rho), 1e-3, "both rims");
}

/// The recorded OpenCascade solid: a R5 x 10 cylinder with its top edge rounded by 1.5.
#[test]
fn the_native_rim_fillet_matches_the_opencascade_solid() {
    let reference = {
        let data = inventory(include_str!("data/cylinder-filleted-top.step"), Limits::default()).unwrap();
        let model = AnalyticModel::read(&data, Options { chord_mm: 0.005, ..Options::default() }).unwrap();
        model.sampled_surface(SurfaceLimits::default(), |_| true).unwrap()
    };
    let b = NativeBrep::cylinder_z([0., 0., 0.], 5., 10.).unwrap();
    let f = b.fillet_rim(rim_of(&b, 5., 10.), 1.5).unwrap_or_else(|e| panic!("{e}"));
    let native = sample(&f, 1.).unwrap_or_else(|e| panic!("{e}"));
    within(native.signed_volume_mm3, reference.signed_volume_mm3, 2e-4, "against the OpenCascade fillet");
    assert_eq!(native.source_faces.len(), reference.source_faces.len());
}

#[test]
fn a_bore_rim_and_the_foot_of_a_boss_round_by_pappus() {
    // a plate 40 x 40 x 10 with a R6 bore: the bore's top rim is a convex edge on a concave cylinder
    let plate = Profile { outer: Loop::Polygon(vec![[-20., -20.], [20., -20.], [20., 20.], [-20., 20.]]), holes: vec![Loop::Circle { centre: [0., 0.], radius: 6. }] };
    let b = NativeBrep::extrude(&plate, 0., 10.).unwrap();
    let rho = 1.;
    let bore = b.fillet_rim(rim_of(&b, 6., 10.), rho).unwrap_or_else(|e| panic!("{e}"));
    let s = sample(&bore, 1.).unwrap_or_else(|e| panic!("the filleted bore does not read: {e}"));
    within(s.signed_volume_mm3, 40. * 40. * 10. - PI * 36. * 10. - outer_corner(6., rho), 1e-3, "bore rim");
    // a boss R3 x 6 on a 16 x 16 x 4 plate: its foot is a concave edge, the fillet adds material (a bigger corner than the
    // plate bore's, so the difference of the two volumes stands out of the tessellation's noise)
    let small = Profile { outer: Loop::Polygon(vec![[-8., -8.], [8., -8.], [8., 8.], [-8., 8.]]), holes: vec![] };
    let slab = NativeBrep::extrude(&small, 0., 4.).unwrap();
    let top = slab.faces.iter().position(|f| matches!(&f.surface, Surface::Plane { origin, .. } if (origin[2] - 4.).abs() < 1e-9)).unwrap();
    let boss = slab.boss(top, [0., 0., 4.], 3., 6.).unwrap();
    let rho = 2.;
    let filleted = boss.fillet_rim(rim_of(&boss, 3., 4.), rho).unwrap_or_else(|e| panic!("{e}"));
    let before = sample_with(&boss, 1., 0.0005).unwrap().signed_volume_mm3;
    within(before, 16. * 16. * 4. + PI * 9. * 6., 1e-3, "the boss");
    let after = sample_with(&filleted, 1., 0.0005).unwrap_or_else(|e| panic!("the filleted boss does not read: {e}")).signed_volume_mm3;
    within(after - before, outer_corner(3., rho), 5e-3, "the foot adds the corner");
}

#[test]
fn rim_fillets_scale_with_the_model() {
    let mut base = None;
    for k in [1e-2, 1., 1e2] {
        let b = NativeBrep::cylinder_z([0., 0., 0.], 10. * k, 20. * k).unwrap();
        let f = b.fillet_all(1.5 * k).unwrap_or_else(|e| panic!("scale {k}: {e}"));
        let v = sample(&f, k).unwrap_or_else(|e| panic!("scale {k}: {e}")).signed_volume_mm3 / (k * k * k);
        within(v, PI * 100. * 20. - 2. * convex_corner(10., 1.5), 1e-3, &format!("scale {k}"));
        let base = *base.get_or_insert(v);
        assert!((v / base - 1.).abs() < 1e-4, "scale {k}: {v} against {base}");
    }
}

#[test]
fn what_a_rim_fillet_cannot_do_is_refused_with_the_reason() {
    let b = NativeBrep::cylinder_z([0., 0., 0.], 10., 20.).unwrap();
    let top = rim_of(&b, 10., 20.);
    let reason = |r: Result<NativeBrep, String>| r.err().unwrap_or_else(|| "(accepted)".into());
    assert!(reason(b.fillet_rim(top, 10.)).contains("too big"), "as large as the radius");
    assert!(reason(b.fillet_rim(top, 25.)).contains("too big"));
    let short = NativeBrep::cylinder_z([0., 0., 0.], 10., 2.).unwrap();
    assert!(reason(short.fillet_all(1.5)).contains("too big"), "the two fillets would meet");
    assert!(reason(b.fillet_rim(top, -1.)).contains("positive"));
    // an edge between two flat faces is not a rim
    let cube = NativeBrep::box_from_corners([0., 0., 0.], [1., 1., 1.]).unwrap();
    assert!(reason(cube.fillet_rim(0, 0.1)).contains("(flat) and face") && reason(cube.fillet_rim(0, 0.1)).contains("convex polyhedron"), "{}", reason(cube.fillet_rim(0, 0.1)));
}

#[test]
fn a_straight_or_an_elliptic_edge_between_a_plane_and_a_cylinder_is_refused_by_name() {
    // a R5 cylinder cut by a vertical plane x = 3 (a D section): its flat meets the cylinder along straight lines
    let d = Profile { outer: Loop::Polygon(vec![[-1., 0.], [3., 0.], [3., 2.], [-1., 2.]]), holes: vec![] };
    let prism = NativeBrep::extrude(&d, 0., 4.).unwrap();
    let e = prism.fillet_rim(0, 0.2).unwrap_err();
    assert!(e.contains("convex polyhedron") || e.contains("not supported"), "{e}");
    // a cylinder cut obliquely: an ellipse edge
    let (mut b, h) = (NativeBrep::cylinder_z([0., 0., 0.], 5., 10.).unwrap(), 10.);
    let circle = rim_of(&b, 5., h);
    b.edges[circle].curve = Curve::Ellipse { centre: [0., 0., h], axis: [0., 0., 1.], xdir: [1., 0., 0.], major: 5., minor: 5. };
    let e = b.fillet_rim(circle, 0.5).unwrap_err();
    assert!(e.contains("ellipse") && e.contains("pipe surface"), "{e}");
}
