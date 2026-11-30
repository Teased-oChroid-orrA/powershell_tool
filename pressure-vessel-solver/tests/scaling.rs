//! Scale invariance of the cylinder calculators: the same vessel with every length x `k` and every pressure, modulus and
//! strength x `s` gives the same margins, stresses / `s`, wall / `k`. The Lame and thermal floors used to be lengths of 1 in
//! the caller's units (`1e-12`, `1e-15`), so a vessel of 1e-7 was wrong.
use mechanics_core::materials::{get_material, Material};
use pressure_vessel_solver::criterion_thickness::{solve_per_criterion, CriterionOutcome, CriterionRequirement, PerCriterionInputs, ThicknessCriterion};
use pressure_vessel_solver::failure::evaluate_failure_modes;
use pressure_vessel_solver::geometry::CylinderGeometry;
use pressure_vessel_solver::junction::{solve_junction, HeadShape, JunctionInput};
use pressure_vessel_solver::pressure::{EndCondition, PressureLoading};
use pressure_vessel_solver::stress::stress_at_inner_surface_with_thermal;
use pressure_vessel_solver::thermal::ThermalLoading;
use pressure_vessel_solver::thickness::{solve_minimum_thickness, ThicknessSolverInputs, ThicknessSolverOutcome};

fn material(s: f64) -> Material {
    let m = get_material("al7075");
    Material { e_ksi: m.e_ksi * s, sy_ksi: m.sy_ksi * s, fbru_ksi: m.fbru_ksi * s, fsu_ksi: m.fsu_ksi * s, ftu_ksi: m.ftu_ksi * s, ..*m }
}

/// Every number a vessel of size `k` and strength `s` reports, divided back by its scale.
fn numbers(k: f64, s: f64) -> Vec<(String, f64)> {
    let mat = material(s);
    let g = CylinderGeometry::new(1.0 * k, 1.2 * k).unwrap();
    let p = PressureLoading::new(3000.0 * s, 100.0 * s, EndCondition::Closed).unwrap();
    let mut v = Vec::new();
    for m in evaluate_failure_modes(&g, &p, &mat) {
        v.push((format!("margin {}", m.name), m.margin));
        v.push((format!("applied {}", m.name), m.applied / s));
    }
    let th = ThermalLoading { delta_t: 40.0, alpha_per_f: 12.8e-6, e_psi: mat.e_ksi * 1000.0, nu: 0.33 };
    let st = stress_at_inner_surface_with_thermal(&g, &p, Some(&th));
    v.extend([("thermal radial".to_string(), st.radial / s), ("thermal hoop".to_string(), st.hoop / s), ("thermal axial".to_string(), st.axial / s)]);
    let inputs = ThicknessSolverInputs { inner_radius: 1.0 * k, pressure: p, material: mat, required_minimum_ms: 0.25 };
    match solve_minimum_thickness(&inputs, 200, 1e-12) {
        ThicknessSolverOutcome::Converged(sol) => v.push(("minimum wall".into(), sol.wall_thickness / k)),
        other => panic!("{other:?}"),
    }
    let per = PerCriterionInputs { inner_radius: 1.0 * k, pressure: p, material: mat, unsupported_length: None, requirements: vec![CriterionRequirement { criterion: ThicknessCriterion::VonMisesYield, factor: 1.5, required_ms: 0.2, label: "vm".into() }] };
    match solve_per_criterion(&per, 200, 1e-12).unwrap().rows[0].outcome {
        CriterionOutcome::Converged { wall_thickness, .. } => v.push(("criterion wall".into(), wall_thickness / k)),
        ref other => panic!("{other:?}"),
    }
    let j = solve_junction(JunctionInput { inside_radius: 20.0 * k, thickness: 0.3 * k, head: HeadShape::Hemispherical, pressure: 100.0 * s, youngs_modulus: 29.0e6 * s, poisson: 0.3, refinement: 2 }).unwrap();
    v.push(("junction peak bending".into(), j.peak_bending_meridional().0 / s));
    v.push(("junction displacement".into(), j.junction_radial_displacement / k));
    v.push(("junction dofs".into(), j.n_dofs as f64));
    v
}

#[test]
fn a_vessel_of_any_size_and_strength_reports_the_same_numbers() {
    let base = numbers(1.0, 1.0);
    for (k, s) in [(2.0, 3.0), (0.0254, 1.0 / 6.894757), (1.0e-3, 1.0), (1.0e3, 0.01), (1.0e-5, 7.0), (1.0e-7, 1.0)] {
        let other = numbers(k, s);
        for ((name, a), (_, b)) in base.iter().zip(&other) {
            // The FE has a handful of round-off digits less than the closed forms.
            let tol = if name.starts_with("junction") { 1e-8 } else { 1e-9 };
            let top = base.iter().map(|(_, v)| v.abs()).fold(0.0, f64::max);
            assert!((a - b).abs() <= tol * a.abs().max(b.abs()) + 1e-12 * top, "{name} at ({k}, {s}): {a:e} against {b:e}");
        }
    }
}
