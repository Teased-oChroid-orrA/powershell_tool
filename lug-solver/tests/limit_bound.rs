//! Limit analysis as a regression check on the bracket FE (Plate Edge workbench, `docs/plate-edge-workbench.md`).
//!
//! A rigid pin pushed toward the free edge of an elastic-perfectly-plastic plate cannot carry more than any kinematically
//! admissible mechanism allows (the upper-bound theorem). The block of plate in front of a pin that advances without
//! friction must contain every wall point the pin moves into, so the admissible shear-out mechanism has its two planes
//! tangent to the hole (`y = +-a`, length `e`), sliding at the pure-shear yield `tau_y = sigma_flow / sqrt 3` of the von
//! Mises law: `P <= 2 tau_y t e`. The FE collapse load at 0.1 D of travel (same flow stress, `pin_mu = 0`) must stay below it
//! in plane strain and plane stress, and a plate whose edge distance grows must not carry less (within 1 %: plane stress is
//! flat from e 0.375 to 0.75 in, where bearing crush, not the ligament, sets the load).
//!
//! Measured (7075, D 0.25 in, t 0.125 in, 36 elements around, release), FE collapse as a share of the bound: plane strain
//! 79 / 73 / 60 % at e 0.375 / 0.5 / 0.75 in (3142 / 3854 / 4807 lbf of 3978 / 5304 / 7957); plane stress 58 / 43 / 29 %
//! (2313 / 2307 / 2305 lbf). The FE sits well below the bound because the pin crushes the wall before the whole
//! ligament shears (bearing governs, as the window reports). The bound is an inequality of the theory, not a fit: a
//! violation means the FE or the scaling is wrong.

use edge_check::models::contact_model::flow_stress;
use edge_check::types::Strengths;
use lug_solver::bracket::*;

const D: f64 = 0.25;
const T: f64 = 0.125;

fn case(edge: f64) -> (Case, f64) {
    let s = Strengths::from_material(mechanics_core::materials::get_material("al7075"));
    let flow = flow_stress(&s);
    let reach = (3.0 * edge).max(5.0 * D);
    (Case { dia: D, pin_clearance: 0.0, pin_mu: 0.0, ed: edge / D, td: T / D, width: 2.0 * reach, length: reach, around: 36, housing: Housing { e: s.e, nu: s.nu, flow, law: None }, bush: None }, flow)
}

#[test]
fn the_fe_collapse_stays_below_the_rigid_plastic_shear_out_bound() {
    for (name, ideal) in [("plane strain", Idealisation::Strain), ("plane stress", Idealisation::Stress)] {
        let mut last = 0.0;
        for edge in [0.375, 0.5, 0.75] {
            let (c, flow) = case(edge);
            let bound = 2.0 * flow / 3.0f64.sqrt() * T * edge;
            let load = try_run(c, ideal, None).unwrap().at_limit();
            eprintln!("{name}, e {edge} in: FE collapse {load:.0} lbf, upper bound {bound:.0} lbf ({:.0} % of it)", 100.0 * load / bound);
            assert!(load < bound, "{name}, e {edge}: the FE carries {load} lbf, above the kinematic bound {bound} lbf");
            assert!(load > 0.99 * last, "{name}: more edge distance must not carry less ({load} after {last})");
            last = load;
        }
    }
}
