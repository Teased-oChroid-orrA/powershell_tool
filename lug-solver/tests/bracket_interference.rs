//! The bracket's elastic pin pressed in by interference (Plate Edge workbench, `docs/plate-edge-workbench.md`): the pin is a
//! ring of the pin's `E`, `nu` around a rigid core of 0.4 of the hole radius (as `edge-check`'s contact FE has it), installed
//! by two-pass frictional contact and then pushed toward the free edge.
//!
//! Default suite: the fit pressure against Lame's and against `edge-check`'s own contact FE; the zero-interference limit
//! equals the rigid line-to-line pin; collapse barely moves with interference. `#[ignore]`: the plane-stress fit converges on the first penalty.
//! Case: 7075 plate, pin 0.25 in, edge 0.5 in, plate 0.125 in thick, friction 0.12, 36 elements around the bore.

use edge_check::models::contact_model::flow_stress;
use edge_check::modes::{fit_pressure, PinSpec};
use edge_check::types::Strengths;
use lug_solver::bracket::*;

const PIN_E: f64 = 29.0e6;
const PIN_NU: f64 = 0.32;
const CORE: f64 = 0.4;
const EDGE: f64 = 0.5;

fn plate() -> Strengths {
    Strengths::from_material(mechanics_core::materials::get_material("al7075"))
}

/// The pin `delta` oversize (0 = a line-to-line rigid pin, no bushing).
fn case(delta: f64) -> Case {
    let s = plate();
    let d = 0.25 - delta;
    let reach = (3.0 * EDGE).max(5.0 * d);
    let bush = (delta > 0.0).then_some(Bush { inner_dia: CORE * d, e: PIN_E, nu: PIN_NU, interference_dia: delta, mu: 0.12 });
    Case { dia: d, pin_clearance: 0.0, pin_mu: 0.12, ed: EDGE / d, td: 0.125 / d, width: 2.0 * reach, length: reach, around: 36, housing: Housing { e: s.e, nu: s.nu, flow: flow_stress(&s), law: None }, bush }
}

fn collapse(delta: f64, ideal: Idealisation) -> f64 {
    try_run(case(delta), ideal, None).unwrap().at_limit()
}

fn pct(a: f64, b: f64) -> f64 {
    100.0 * (a / b - 1.0)
}

/// The FE ring is more compliant than the solid pin of Lame's formula (its core is rigid, its ring thin), so its fit
/// pressure sits below Lame's: measured -7 % at 0.0008 in. `edge-check`'s contact FE builds the same ring.
#[test]
fn the_fit_pressure_is_the_rings_not_a_solid_pins_and_equals_edge_checks() {
    let delta = 0.0008;
    let fe = try_run(case(delta), Idealisation::Strain, None).unwrap().fit_pressure.unwrap();
    let s = plate();
    let solid = PinSpec { dia: 0.25, e: PIN_E, nu: PIN_NU, ftu: 0.0, fsu: 0.0, fty: None, fbru: None, planes: 2, span: 0.25 };
    let lame = fit_pressure(0.25 - delta, delta, &s, &solid);
    eprintln!("fit pressure: bracket {fe:.0} psi, Lame solid pin {lame:.0} psi ({:+.1} %)", pct(fe, lame));
    assert!(fe < lame && (fe / lame - 1.0).abs() < 0.12, "the ring is within 12 % below the solid pin: {fe} vs {lame}");

    use edge_check::contact::ContactMesh;
    use edge_check::fem::MeshSpec;
    use edge_check::types::{BushingSpec, Geometry};
    let d = 0.25 - delta;
    let reach = (3.0 * EDGE).max(5.0 * d);
    let geom = Geometry { bore_radius: 0.5 * d, edge: EDGE, thickness: 0.125, plate_far: reach, plate_half_height: reach, plane_angle_deg: 40.0 };
    let ring = BushingSpec { inner_radius: CORE * 0.5 * d, interference: 0.5 * delta, e: PIN_E, nu: PIN_NU, friction: 0.12 };
    let mesh = ContactMesh::build(&geom, &ring, s.e, s.nu, MeshSpec { n_radial: 10, n_arc: [3, 4, 10], grade: 2.0 }, 3, true).unwrap();
    let theirs = mesh.fit_only(0.5 * delta).unwrap().0;
    eprintln!("fit pressure: bracket {fe:.0} psi, edge-check contact FE {theirs:.0} psi ({:+.2} %)", pct(fe, theirs));
    assert!((fe / theirs - 1.0).abs() < 0.05, "bracket {fe} vs edge-check {theirs}");
}

/// A pin an interference of 1e-5 in oversize is the line-to-line rigid pin: the collapse loads agree (measured 0.02 % in
/// plane strain, 0.15 % in plane stress).
#[test]
fn a_vanishing_interference_reproduces_the_rigid_line_to_line_pin() {
    for (name, ideal) in [("plane strain", Idealisation::Strain), ("plane stress", Idealisation::Stress)] {
        let rigid = collapse(0.0, ideal);
        let tiny = collapse(1e-5, ideal);
        eprintln!("{name}: rigid {rigid:.0} lbf, 1e-5 interference {tiny:.0} lbf ({:+.2} %)", pct(tiny, rigid));
        assert!((tiny / rigid - 1.0).abs() < 0.005, "{name}: {tiny} vs {rigid}");
    }
}

/// Collapse is a limit load: the elastic fit does not change it much (measured 4128 line to line, 4127 / 4132 / 4146 lbf at
/// 1e-5 / 0.0008 / 0.003 in), and the fit pressure grows with the interference until the housing yields (Lame's 79 ksi at
/// 0.003 in against the FE's 64 ksi).
#[test]
fn collapse_barely_moves_with_interference_while_the_fit_pressure_grows() {
    let rigid = collapse(0.0, Idealisation::Strain);
    let mut last_fit = 0.0;
    for delta in [1e-5, 0.0008, 0.003] {
        let o = try_run(case(delta), Idealisation::Strain, None).unwrap();
        let (load, fit) = (o.at_limit(), o.fit_pressure.unwrap());
        eprintln!("delta {delta}: collapse {load:.0} lbf ({:+.2} % vs rigid), fit {fit:.0} psi", pct(load, rigid));
        assert!((load / rigid - 1.0).abs() < 0.01, "delta {delta}: {load} vs {rigid}");
        assert!(fit > last_fit, "the fit pressure grows with the interference");
        last_fit = fit;
    }
}

/// Plane stress of a yielded wall is nearly a mechanism. Newton used to stall at the first penalty of the ladder on both
/// interferences: a slave point just past the end of its master face flipped faces during the line search and the residual
/// jumped there. The pin stage now holds the master face (`stick_slip_guard`), so both converge on the first penalty with no
/// step cuts (measured, release: 0.0008 in 17 s at 2691.8 lbf, 0.003 in at 2685.6 lbf, against the rigid line-to-line
/// 2690.5 lbf; before, 0.0008 in needed the second penalty and 72 s).
#[test]
#[ignore = "about 40 s in release"]
fn a_plane_stress_pin_run_converges_on_the_first_penalty() {
    let rigid = collapse(0.0, Idealisation::Stress);
    for delta in [0.0008, 0.003] {
        let o = try_run(case(delta), Idealisation::Stress, None).unwrap();
        eprintln!("plane stress, {delta} in: {:.0} lbf (rigid {rigid:.0}), {:.1} s, penalty {}", o.at_limit(), o.secs, o.pin_penalty);
        assert!((o.at_limit() / rigid - 1.0).abs() < 0.01, "delta {delta}: {} vs {rigid}", o.at_limit());
        assert_eq!(o.pin_penalty, 10.0, "delta {delta}: the first penalty of the ladder converges");
    }
}
