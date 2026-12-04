//! The bracket solves in dimensionless form (hole diameter, housing modulus) and converts at the end, so a change of units
//! must not move a result: scaling every length of a case by `s` scales each load by `s^2`, each pressure and travel ratio
//! by 1, and each length by `s`; scaling the moduli and strengths by `s` scales each load and pressure by `s`.
//! These are the proofs that no inch-valued constant leaks into the solve.

use lug_solver::bracket::{try_run, Bush, Case, Housing, Idealisation, Out};
use lug_solver::Hardening;

const TOL: f64 = 1e-9;

fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs().max(f64::MIN_POSITIVE)
}

/// A 7075-like plate, 0.5 in hole, coarse mesh (36 elements around), pin 0.0004 in under the hole.
fn plain() -> Case {
    Case { dia: 0.5, pin_clearance: 0.0004, pin_mu: 0.0, ed: 1.5, td: 0.5, width: 2.0, length: 5.0, around: 36, housing: Housing { e: 10.4e6, nu: 0.33, flow: 64_000.0, law: None }, bush: None }
}

fn bushed() -> Case {
    Case { pin_clearance: 0.0, pin_mu: 0.0, width: 3.75, length: 3.75, housing: Housing { e: 10.4e6, nu: 0.33, flow: 64_000.0, law: None }, bush: Some(Bush { inner_dia: 0.375, e: 17.0e6, nu: 0.33, interference_dia: 0.0015, mu: 0.15 }), ..plain() }
}

fn hardened() -> Case {
    Case { housing: Housing { law: Some(Hardening::ramberg_osgood(79_800.0, 87_900.0, 0.08).unwrap()), ..plain().housing }, pin_mu: 0.12, ..plain() }
}

/// Every length of the case times `s`.
fn lengths(c: &Case, s: f64) -> Case {
    Case { dia: c.dia * s, pin_clearance: c.pin_clearance * s, width: c.width * s, length: c.length * s, bush: c.bush.map(|b| Bush { inner_dia: b.inner_dia * s, interference_dia: b.interference_dia * s, ..b }), ..*c }
}

/// Every modulus and strength of the case times `s`.
fn stiffness(c: &Case, s: f64) -> Case {
    let law = c.housing.law.map(|l| Hardening::table(&l.points().iter().map(|&(ep, sy)| (ep, sy * s)).collect::<Vec<_>>()).unwrap());
    Case { housing: Housing { e: c.housing.e * s, flow: c.housing.flow * s, law, ..c.housing }, bush: c.bush.map(|b| Bush { e: b.e * s, ..b }), ..*c }
}

fn same_shape(a: &Out, b: &Out) {
    assert_eq!(a.pts.len(), b.pts.len(), "the same steps were taken");
    assert_eq!(a.dofs, b.dofs, "the same mesh");
    for (p, q) in a.pts.iter().zip(&b.pts) {
        assert!(rel(p.0, q.0) < TOL, "travel / D is dimensionless: {} vs {}", p.0, q.0);
    }
    // The accounting is two ratios: a unit change does not move them (absolute: both are 1e-5 and smaller).
    assert!((a.accounting.balance - b.accounting.balance).abs() < 1e-9 && (a.accounting.penetration - b.accounting.penetration).abs() < 1e-9, "{:?} vs {:?}", a.accounting, b.accounting);
}

/// Unscaled-case reference and the scaled run, both through the public driver.
fn pair(c: Case, d: Case, ideal: Idealisation) -> (Out, Out) {
    (try_run(c, ideal, None).expect("the reference case runs"), try_run(d, ideal, None).expect("the scaled case runs"))
}

fn check_lengths(c: Case, ideal: Idealisation) {
    let s = 2.0;
    let (a, b) = pair(c, lengths(&c, s), ideal);
    same_shape(&a, &b);
    for (p, q) in a.pts.iter().zip(&b.pts) {
        assert!(rel(q.1, s * s * p.1) < TOL, "all lengths x{s}: load {} should be {} x {}", q.1, s * s, p.1);
    }
    match (a.fit_pressure, b.fit_pressure) {
        (Some(p), Some(q)) => assert!(rel(q, p) < TOL, "a pressure does not change with the lengths: {p} vs {q}"),
        (None, None) => {}
        other => panic!("the fit stage differs: {other:?}"),
    }
    if let (Ok(p), Ok(q)) = (&a.shear, &b.shear) {
        assert!(rel(q.length, s * p.length) < TOL && (q.start_deg - p.start_deg).abs() < 1e-7 && (q.incline_deg - p.incline_deg).abs() < 1e-7);
        for (x, y) in p.curve.iter().zip(&q.curve) {
            assert!(rel(y.0, s * s * x.0) < TOL && rel(y.1, x.1) < TOL, "shear curve: {x:?} vs {y:?}");
        }
    }
    let (fa, fb) = (a.fields.as_ref().unwrap(), b.fields.as_ref().unwrap());
    for (p, q) in fa.mesh.nodes.iter().zip(&fb.mesh.nodes) {
        assert!((0..3).all(|k| (q[k] - s * p[k]).abs() < TOL * s * 0.5), "the converted mesh is s x the original");
    }
    for (p, q) in fa.plastic.iter().zip(&fb.plastic) {
        assert!((p - q).abs() < 1e-9, "plastic strain is dimensionless");
    }
}

fn check_stiffness(c: Case, ideal: Idealisation) {
    let s = 2.0;
    let (a, b) = pair(c, stiffness(&c, s), ideal);
    same_shape(&a, &b);
    for (p, q) in a.pts.iter().zip(&b.pts) {
        assert!(rel(q.1, s * p.1) < TOL, "moduli and strengths x{s}: load {} should be {} x {}", q.1, s, p.1);
    }
    if let (Some(p), Some(q)) = (a.fit_pressure, b.fit_pressure) {
        assert!(rel(q, s * p) < TOL, "the fit pressure follows the moduli: {p} vs {q}");
    }
    if let (Ok(p), Ok(q)) = (&a.shear, &b.shear) {
        for (x, y) in p.curve.iter().zip(&q.curve) {
            assert!(rel(y.0, s * x.0) < TOL && rel(y.1, s * x.1) < TOL, "shear curve: {x:?} vs {y:?}");
        }
    }
}

#[test]
fn all_lengths_times_two_gives_force_times_four_in_plane_strain() {
    check_lengths(plain(), Idealisation::Strain);
}

#[test]
fn all_lengths_times_two_gives_force_times_four_in_plane_stress() {
    check_lengths(plain(), Idealisation::Stress);
}

#[test]
fn all_lengths_times_two_gives_force_times_four_with_a_bushing_fit_and_friction() {
    check_lengths(bushed(), Idealisation::Strain);
}

#[test]
fn moduli_and_strengths_times_two_give_force_times_two_for_a_hardening_law_with_friction() {
    check_stiffness(hardened(), Idealisation::Strain);
}

#[test]
fn moduli_and_strengths_times_two_give_force_times_two_with_a_bushing_fit() {
    check_stiffness(bushed(), Idealisation::Strain);
}

/// The 3D solid runs in the same dimensionless form (reference length the hole diameter, stress the housing modulus; the layer
/// levels, the clamp stiffness that holds the bushing, the pin cylinder and the contact margins are all built from the scaled
/// case): scaling lengths and moduli moves nothing but the units, with a bushing fit and friction, on a coarse solid (one
/// layer, 18 around) so it runs in the default suite.
fn solid() -> Idealisation {
    Idealisation::Solid { layers: 1, lock_z: false }
}

fn coarse_solid_bushed() -> Case {
    Case { around: 18, ..bushed() }
}

#[test]
fn all_lengths_times_two_gives_force_times_four_in_a_3d_solid_with_a_bushing_fit() {
    check_lengths(coarse_solid_bushed(), solid());
}

#[test]
fn moduli_and_strengths_times_two_give_force_times_two_in_a_3d_solid_with_a_bushing_fit() {
    check_stiffness(coarse_solid_bushed(), solid());
}

/// A unit conversion is both at once (inches to millimetres: lengths x25.4, stresses x6.894757e-3 as MPa); the result in
/// the new units is the old one converted.
#[test]
fn a_change_of_units_converts_the_result_and_nothing_else() {
    let c = plain();
    let (len, stress) = (25.4, 6.894757293168361e-3);
    let si = stiffness(&lengths(&c, len), stress);
    let (a, b) = pair(c, si, Idealisation::Strain);
    same_shape(&a, &b);
    let force = len * len * stress;
    for (p, q) in a.pts.iter().zip(&b.pts) {
        assert!(rel(q.1, force * p.1) < TOL, "N from lbf: {} vs {}", q.1, force * p.1);
    }
}

#[test]
fn a_case_with_no_scale_is_refused_not_solved() {
    for bad in [Case { dia: 0.0, ..plain() }, Case { dia: f64::NAN, ..plain() }, Case { housing: Housing { e: 0.0, ..plain().housing }, ..plain() }] {
        assert!(try_run(bad, Idealisation::Strain, None).is_err());
    }
}

/// The mesh gate reads ratios only: the same case in other units takes the same meshes, makes the same changes between them and
/// reaches the same decision.
#[test]
fn the_mesh_gate_decides_the_same_in_other_units() {
    use lug_solver::bracket::{converge, Idealisation::Strain};
    let run = |c: Case| converge(c, Strain, 0.005, 3, None, &mut |_| {}).expect("the gate runs");
    let (a, b) = (run(plain()), run(lengths(&plain(), 25.4)));
    assert_eq!((a.steps.len(), a.converged), (b.steps.len(), b.converged));
    for (p, q) in a.steps.iter().zip(&b.steps) {
        assert!(rel(q.collapse, 25.4 * 25.4 * p.collapse) < TOL);
        assert!(p.collapse_change.zip(q.collapse_change).is_none_or(|(x, y)| (x - y).abs() < 1e-9));
        assert!((p.accounting.balance - q.accounting.balance).abs() < 1e-9 && (p.accounting.penetration - q.accounting.penetration).abs() < 1e-9);
    }
}
