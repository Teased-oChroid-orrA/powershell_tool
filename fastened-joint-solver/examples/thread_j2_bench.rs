//! Timing and identity harness for the finite-strain J2 element update (issue #383, `docs/issue-383-phase-15.md`).
//!
//! `cargo run --release -p fastened-joint-solver --example thread_j2_bench -- pilot 0.12 0.1` (or `wu 0.12 0.1`): solve one plastic
//! thread-contact case and print the reaction to ten digits, the factorisation count and the time split, so two builds can be
//! compared for identical results and for speed. `NL_PROFILE=1` adds the kernel's own breakdown.
use fastened_joint_solver::thread_contact::*;
use mechanics_core::hardening::Hardening;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (case, travel, edge): (&str, f64, f64) =
        (&a[1], a[2].parse().unwrap(), a[3].parse().unwrap());
    let contact = if case == "wu" {
        let mm = 1.0 / 25.4;
        ContactInputs {
            major_in: 8.0 * mm,
            bolt_minor_in: 6.466 * mm,
            female_minor_in: 6.647 * mm,
            radial_clearance_in: 0.003 * 1.25 * mm,
            tpi: 25.4 / 1.25,
            turns: 2,
            radial_wall_in: 5.0 * mm,
            bolt_e_psi: 29e6,
            bolt_nu: 0.29,
            parent_e_psi: 69e9 * 145.0377e-6,
            parent_nu: 0.33,
            travel_in: travel * 1.25 * mm,
            edge_fraction: edge,
        }
    } else {
        ContactInputs {
            major_in: 0.25,
            bolt_minor_in: 0.205,
            female_minor_in: 0.218,
            radial_clearance_in: 0.002 / 28.0,
            tpi: 28.0,
            turns: 2,
            radial_wall_in: 0.125,
            bolt_e_psi: 29e6,
            bolt_nu: 0.29,
            parent_e_psi: 10e6,
            parent_nu: 0.33,
            travel_in: travel / 28.0,
            edge_fraction: edge,
        }
    };
    let parent = if case == "wu" {
        Hardening::linear(250.0 * 145.0377, 1.0, 1.0).unwrap()
    } else {
        Hardening::linear(20_000.0, 1.0, 1.0).unwrap()
    };
    let t = std::time::Instant::now();
    let r = solve_plastic(PlasticInputs {
        contact,
        bolt_law_psi: Hardening::linear(1.0e12, 0.0, 1.0).unwrap(),
        parent_law_psi: parent,
        bolt_rupture_ep: 1.0,
        parent_rupture_ep: 1.0,
    });
    match r {
        Ok(r) => println!("{case} travel {travel} edge {edge}: reaction {:.10} lbf, parent ep {:.10}, {} factorisations, {} elements, {:.2} s total, {:.2} s assembly", r.contact.axial_reaction_lbf, r.parent_max_ep, r.contact.factorisations, r.contact.mesh_elements, t.elapsed().as_secs_f64(), r.contact.profile.assembly_ms / 1e3),
        Err(e) => println!("{case} travel {travel} edge {edge}: ERR {e}"),
    }
}
