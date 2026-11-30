//! A B-spline band that closes on itself in one parameter and is bounded by two loops that each wind once around it (no seam
//! edge): the shape of NIST `ctc_02 ap203` faces #1167 and #1473 (ADR-023, #396, `docs/issue-46-phase-184.md`). The kernel cuts
//! it along an iso-curve (`seam_unseamed_spline_bands`) and charts it unwrapped.
//!
//! The fixture is generated (a closed rational quadratic spline cylinder, nine control points round, two rows, the weights of an
//! exact circle, between two planar caps; both rims are single-edge circle loops) so the model scale is a parameter: every
//! length, the chord and the tolerance scale with `k`, so lengths, areas and volumes must scale as k, k^2 and k^3.

use solid_kernel::analytic_step::{AnalyticModel, Options};
use solid_kernel::cylindrical_step::ChartPolicy;
use solid_kernel::native_surface::{Limits as SurfaceLimits, SampledSurface};
use solid_kernel::step::{inventory, Limits};

const RADIUS: f64 = 5.;
const HEIGHT: f64 = 8.;

/// A cylinder of radius `RADIUS * k` and height `HEIGHT * k`, its side a closed spline band. `band_u` puts the closed parameter
/// first (nine rows of two points); otherwise the closed parameter is second (two rows of nine points), so the cut runs along
/// the other coordinate. `reverse_rims` swaps which rim is described first, `rim_start` rotates the vertex round the circle.
fn band(k: f64, band_u: bool, rim_start: f64) -> String {
    let (r, h) = (RADIUS * k, HEIGHT * k);
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let ring = [(r, 0.), (r, r), (0., r), (-r, r), (-r, 0.), (-r, -r), (0., -r), (r, -r), (r, 0.)];
    let weights = [1., w, 1., w, 1., w, 1., w, 1.];
    let mut points = String::new();
    // control point ids 200 + 2 i (bottom) and 201 + 2 i (top)
    for (i, (x, y)) in ring.iter().enumerate() {
        points += &format!("#{} = CARTESIAN_POINT('',({x:.15e},{y:.15e},0.));\n#{} = CARTESIAN_POINT('',({x:.15e},{y:.15e},{h:.15e}));\n", 200 + 2 * i, 201 + 2 * i);
    }
    let (net, nets, ku, kv, mu, mv, du, dv) = if band_u {
        // STEP's net is a list of u rows, each a list over v
        let rows: Vec<String> = (0..9).map(|i| format!("(#{},#{})", 200 + 2 * i, 201 + 2 * i)).collect();
        let ws: Vec<String> = weights.iter().map(|w| format!("({w:.15},{w:.15})")).collect();
        (rows.join(","), ws.join(","), "(0.,0.25,0.5,0.75,1.)", "(0.,1.)", "(3,2,2,2,3)", "(2,2)", 2, 1)
    } else {
        let bottom: Vec<String> = (0..9).map(|i| format!("#{}", 200 + 2 * i)).collect();
        let top: Vec<String> = (0..9).map(|i| format!("#{}", 201 + 2 * i)).collect();
        let ws: Vec<String> = weights.iter().map(|w| format!("{w:.15}")).collect();
        (
            format!("({}),({})", bottom.join(","), top.join(",")),
            format!("({0}),({0})", ws.join(",")),
            "(0.,1.)",
            "(0.,0.25,0.5,0.75,1.)",
            "(2,2)",
            "(3,2,2,2,3)",
            1,
            2,
        )
    };
    let (sx, sy) = (r * rim_start.cos(), r * rim_start.sin());
    // du x dv points outward when the closed parameter is u, inward when it is v
    let side = if band_u { ".T." } else { ".F." };
    let body = format!(
        "#1 = APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#2);
#2 = APPLICATION_CONTEXT('core data for automotive mechanical design processes');
#3 = SHAPE_DEFINITION_REPRESENTATION(#4,#10);
#4 = PRODUCT_DEFINITION_SHAPE('','',#5);
#5 = PRODUCT_DEFINITION('design','',#6,#9);
#6 = PRODUCT_DEFINITION_FORMATION('','',#7);
#7 = PRODUCT('band','band','',(#8));
#8 = PRODUCT_CONTEXT('',#2,'mechanical');
#9 = PRODUCT_DEFINITION_CONTEXT('part definition',#2,'design');
#10 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#11,#15),#113);
#11 = AXIS2_PLACEMENT_3D('',#12,#13,#14);
#12 = CARTESIAN_POINT('',(0.,0.,0.));
#13 = DIRECTION('',(0.,0.,1.));
#14 = DIRECTION('',(1.,0.,0.));
#15 = MANIFOLD_SOLID_BREP('',#16);
#16 = CLOSED_SHELL('',(#17,#27,#37));
#17 = ADVANCED_FACE('',(#18),#300,.F.);
#18 = FACE_BOUND('',#19,.T.);
#19 = EDGE_LOOP('',(#20));
#20 = ORIENTED_EDGE('',*,*,#50,.F.);
#27 = ADVANCED_FACE('',(#28),#301,.T.);
#28 = FACE_BOUND('',#29,.T.);
#29 = EDGE_LOOP('',(#30));
#30 = ORIENTED_EDGE('',*,*,#60,.T.);
#37 = ADVANCED_FACE('',(#38,#41),#282,{side});
#38 = FACE_BOUND('',#39,.T.);
#39 = EDGE_LOOP('',(#40));
#40 = ORIENTED_EDGE('',*,*,#50,.T.);
#41 = FACE_BOUND('',#42,.T.);
#42 = EDGE_LOOP('',(#43));
#43 = ORIENTED_EDGE('',*,*,#60,.F.);
#50 = EDGE_CURVE('',#51,#51,#53,.T.);
#51 = VERTEX_POINT('',#52);
#52 = CARTESIAN_POINT('',({sx:.15e},{sy:.15e},0.));
#53 = CIRCLE('',#54,{r:.15e});
#54 = AXIS2_PLACEMENT_3D('',#55,#13,#14);
#55 = CARTESIAN_POINT('',(0.,0.,0.));
#60 = EDGE_CURVE('',#61,#61,#63,.T.);
#61 = VERTEX_POINT('',#62);
#62 = CARTESIAN_POINT('',({sx:.15e},{sy:.15e},{h:.15e}));
#63 = CIRCLE('',#64,{r:.15e});
#64 = AXIS2_PLACEMENT_3D('',#65,#13,#14);
#65 = CARTESIAN_POINT('',(0.,0.,{h:.15e}));
#300 = PLANE('',#302);
#302 = AXIS2_PLACEMENT_3D('',#55,#13,#14);
#301 = PLANE('',#304);
#304 = AXIS2_PLACEMENT_3D('',#65,#13,#14);
#282 = ( BOUNDED_SURFACE() B_SPLINE_SURFACE({du},{dv},({net}),.UNSPECIFIED.,.F.,.F.,.F.) B_SPLINE_SURFACE_WITH_KNOTS({mu},{mv},{ku},{kv},.UNSPECIFIED.) GEOMETRIC_REPRESENTATION_ITEM() RATIONAL_B_SPLINE_SURFACE(({nets})) REPRESENTATION_ITEM('') SURFACE() );
{points}#113 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#117)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#114,#115,#116)) REPRESENTATION_CONTEXT('Context #1','3D Context with UNIT and UNCERTAINTY') );
#114 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );
#115 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );
#116 = ( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() );
#117 = UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-07),#114,'distance_accuracy_value','confusion accuracy');
"
    );
    format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('closed spline band'),'2;1');\nFILE_NAME('band','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n{body}ENDSEC;\nEND-ISO-10303-21;\n")
}

fn read(source: &str, k: f64) -> Result<SampledSurface, String> {
    let data = inventory(source, Limits::default()).map_err(|e| e.to_string())?;
    AnalyticModel::read(&data, Options { chord_mm: 0.02 * k, geometry_tolerance_mm: 1e-6 * k, ..Options::default() })
        .and_then(|m| {
            m.sampled_surface(
                SurfaceLimits { chart_policy: ChartPolicy::CanonicalizeWithinTolerance, face_work: 20_000_000, total_work: 800_000_000, ..SurfaceLimits::default() },
                |_| true,
            )
        })
        .map_err(|e| e.to_string())
}

fn area(s: &SampledSurface, face: usize) -> f64 {
    let v = &s.mesh.vertices;
    s.mesh
        .triangles
        .iter()
        .zip(&s.mesh.face)
        .filter(|(_, f)| **f == face)
        .map(|(t, _)| {
            let (a, b, c) = (v[t[0]], v[t[1]], v[t[2]]);
            let (u, w) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [c[0] - a[0], c[1] - a[1], c[2] - a[2]]);
            let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
            0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
        })
        .sum()
}

/// Closed-form checks of one read: three faces, the cylinder's volume and side area to the chord's own bound.
fn check(s: &SampledSurface, k: f64, what: &str) {
    let pi = std::f64::consts::PI;
    let (r, h) = (RADIUS * k, HEIGHT * k);
    assert_eq!(s.source_faces.len(), 3, "{what}");
    let tagged: std::collections::BTreeSet<usize> = s.mesh.face.iter().copied().collect();
    assert_eq!(tagged.len(), 3, "{what}: every face is meshed");
    // The chart is an inscribed polygon whose sagitta is at most the chord (`Options::chord_mm` is a deflection): it loses a
    // fraction of at most 4 s / (3 r) of the circle's area, so of the volume, of the caps and of the side.
    let bound = 4. * 0.02 * k / (3. * r) * 1.01;
    let volume = pi * r * r * h;
    assert!(s.signed_volume_mm3 > 0., "{what}: outward shell");
    let deficit = 1. - s.signed_volume_mm3 / volume;
    assert!((0. ..=bound).contains(&deficit), "{what}: volume {} against {volume}, deficit {deficit} (bound {bound})", s.signed_volume_mm3);
    let side: f64 = (0..3).map(|f| area(s, f)).sum::<f64>() - 2. * pi * r * r * (1. - deficit);
    let deficit = 1. - side / (2. * pi * r * h);
    assert!((0. ..=bound).contains(&deficit), "{what}: side area {side}, deficit {deficit} (bound {bound})");
}

#[test]
fn a_spline_band_closed_in_u_with_two_winding_rims_imports_as_the_cylinder_it_is() {
    let s = read(&band(1., true, 0.), 1.).unwrap_or_else(|e| panic!("closed in u: {e}"));
    check(&s, 1., "closed in u");
}

#[test]
fn a_spline_band_closed_in_v_with_two_winding_rims_imports_as_the_cylinder_it_is() {
    let s = read(&band(1., false, 0.), 1.).unwrap_or_else(|e| panic!("closed in v: {e}"));
    check(&s, 1., "closed in v");
}

#[test]
fn the_band_does_not_depend_on_where_the_rims_start() {
    let reference = read(&band(1., true, 0.), 1.).unwrap();
    for start in [0.3, 1.0, 2.5, 4.0, 6.0] {
        let s = read(&band(1., true, start), 1.).unwrap_or_else(|e| panic!("rim start {start}: {e}"));
        check(&s, 1., &format!("rim start {start}"));
        assert!((s.signed_volume_mm3 / reference.signed_volume_mm3 - 1.).abs() < 1e-3, "rim start {start}");
    }
}

#[test]
fn the_band_scales_with_the_model() {
    let base = read(&band(1., true, 0.7), 1.).unwrap();
    for k in [1e-3, 0.02, 1., 37., 1e3, 1e5] {
        let s = read(&band(k, true, 0.7), k).unwrap_or_else(|e| panic!("scale {k}: {e}"));
        check(&s, k, &format!("scale {k}"));
        // the same triangulation, scaled: volume k^3, side area k^2
        assert_eq!(s.mesh.triangles.len(), base.mesh.triangles.len(), "scale {k}: the chart does not depend on the unit");
        let rel = s.signed_volume_mm3 / (base.signed_volume_mm3 * k * k * k) - 1.;
        assert!(rel.abs() < 1e-9, "scale {k}: volume ratio off by {rel}");
        let rel = area(&s, 2) / (area(&base, 2) * k * k) - 1.;
        assert!(rel.abs() < 1e-9, "scale {k}: area ratio off by {rel}");
    }
}
