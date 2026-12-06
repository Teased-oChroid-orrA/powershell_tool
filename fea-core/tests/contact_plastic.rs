//! Deformable contact combined with plasticity: an interference fit whose hub yields, against the elastic-perfectly-plastic
//! thick-cylinder solution (Hill; plane strain, von Mises: the plastic zone carries `sigma_theta - sigma_r = Y'` with
//! `Y' = 2 sigma_y / sqrt 3`, and a pressure `p` at the bore of a cylinder `a..b` with the elastic-plastic boundary at `c` is
//! `p = Y' [ ln(c / a) + (1 - c^2 / b^2) / 2 ]`; fully plastic `p -> Y' ln(b / a)`).

use fea_core::contact::{ContactSpec, RigidMaster, RigidShape};
use fea_core::delaunay::MeshOptions;
use fea_core::geometry::{Curve, Loop, Region, Segment};
use fea_core::material::J2;
use fea_core::mesh2d::mesh_region;
use fea_core::*;
use mechanics_core::hardening::Hardening;

const E: f64 = 10.0e6;
const NU: f64 = 0.3;
const A: f64 = 1.0;
const B: f64 = 2.0;

struct Fit {
    model: Model,
    bc: Dirichlet,
    shaft_face: Vec<Vec<usize>>,
    hub_face: Vec<Vec<usize>>,
    shaft_blocks: usize,
}

/// Quarter shaft (radius `A + delta`) in a quarter hub (`A..B`), plane strain; the hub (and, with `shaft_yield`, the shaft)
/// is elastic-perfectly-plastic with yield stress `sy` when given.
fn fit(nu: f64, delta: f64, hub_yield: Option<f64>, shaft_yield: Option<f64>) -> Fit {
    fit_with_size(nu, delta, hub_yield, shaft_yield, 0.1, true, [0; 3])
}

/// [`fit`] with the target element size `h` of both bodies. `geometric` builds the interference into the geometry (the shaft
/// starts `delta` inside the hub); otherwise both bodies have the nominal radius `A` and the interference is the contact overlap
/// of the interface (`solve_with_overlap`), as `fea_core::fit` and the bushing model of `fea-problem` do. `ulps` moves the shaft
/// radius, the hub bore and the hub outer radius by that many units of `f64::EPSILON` (relative): the arc nodes sit on a circle, so
/// the last bit of `cos`/`sin` (another libm) decides the diagonals of the Delaunay triangulation, and this reaches those meshes.
fn fit_with_size(nu: f64, delta: f64, hub_yield: Option<f64>, shaft_yield: Option<f64>, h: f64, geometric: bool, ulps: [i64; 3]) -> Fit {
    let mat = Elastic::new(E, nu);
    let ulp = |k: i64| 1.0 + k as f64 * f64::EPSILON;
    let rs = if geometric { A + delta } else { A * ulp(ulps[0]) };
    let (ah, bh) = (A * ulp(ulps[1]), B * ulp(ulps[2]));
    let seg = |curve, name: &str| Segment { curve, name: name.into() };
    let half_pi = std::f64::consts::FRAC_PI_2;
    let shaft = Loop::new(vec![seg(Curve::line([0.0, 0.0], [rs, 0.0]), "xaxis"), seg(Curve::arc([0.0, 0.0], rs, 0.0, half_pi), "iface"), seg(Curve::line([0.0, rs], [0.0, 0.0]), "yaxis")]).unwrap();
    let hub = Loop::new(vec![seg(Curve::line([ah, 0.0], [bh, 0.0]), "xaxis"), seg(Curve::arc([0.0, 0.0], bh, 0.0, half_pi), "outer"), seg(Curve::line([0.0, bh], [0.0, ah]), "yaxis"), seg(Curve::arc([0.0, 0.0], ah, half_pi, 0.0), "iface")]).unwrap();
    let physics = Physics::PlaneStrain { thickness: 1.0 };
    let mut mesh = mesh_region(&Region::new(shaft, vec![], mat).unwrap(), physics, ElementKind::Tri6, &|_| h, MeshOptions::default()).unwrap();
    let m_hub = mesh_region(&Region::new(hub, vec![], mat).unwrap(), physics, ElementKind::Tri6, &|_| h, MeshOptions::default()).unwrap();
    let shaft_blocks = mesh.blocks.len();
    mesh.append(&m_hub, "hub_").unwrap();
    for (b, sy) in (0..mesh.blocks.len()).map(|b| (b, if b < shaft_blocks { shaft_yield } else { hub_yield })) {
        if let Some(sy) = sy {
            mesh.set_plasticity(b, J2::small(Hardening::linear(sy, 0.0, 5.0).unwrap())).unwrap();
        }
    }
    let model = Model::new(mesh).unwrap();
    let mut bc = model.dirichlet();
    for prefix in ["", "hub_"] {
        for &n in model.mesh.node_set(&format!("{prefix}xaxis")).unwrap() {
            bc.fix(n, 1, 0.0);
        }
        for &n in model.mesh.node_set(&format!("{prefix}yaxis")).unwrap() {
            bc.fix(n, 0, 0.0);
        }
    }
    let (shaft_face, hub_face) = (model.mesh.surfaces["iface"].clone(), model.mesh.surfaces["hub_iface"].clone());
    Fit { model, bc, shaft_face, hub_face, shaft_blocks }
}

struct Result {
    /// Physical interface pressure, from the force the two passes transmit.
    pressure: f64,
    /// Largest radius of a yielded Gauss point of the hub (the elastic-plastic boundary, within an element).
    plastic_radius: f64,
    min_gap: f64,
    sol: NlSolution,
}

fn solve(f: &Fit, steps: usize) -> Result {
    let specs: Vec<ContactSpec> = ContactSpec::two_pass("fit", f.shaft_face.clone(), f.hub_face.clone(), 1.0e9).into_iter().map(|s| s.with_margin(0.1)).collect();
    solve_specs(f, specs, steps)
}

fn solve_specs(f: &Fit, specs: Vec<ContactSpec>, steps: usize) -> Result {
    try_solve_specs(f, specs, steps).unwrap()
}

fn try_solve_specs(f: &Fit, specs: Vec<ContactSpec>, steps: usize) -> core::result::Result<Result, String> {
    let sol = f.model.solve_nonlinear_contact(&Loads::default(), &f.bc, specs, &NlOptions { steps, ..NlOptions::default() })?;
    if !sol.complete() {
        return Err(format!("{:?} after {} steps, {} elements", sol.stop, sol.steps.len(), f.model.mesh.blocks.iter().map(|b| b.n_elems()).sum::<usize>()));
    }
    // The physical interface force is the sum of the two passes' (each pass carries a share); the quarter arc of radius A
    // transmits `p A` in x and in y. The unweighted mean of the Gauss-point pressures is not that force once the pressure is
    // not uniform (it read 12 % high in a yielded fit while the stress field matched Hill's).
    let mf = &sol.contact.as_ref().unwrap().master_force;
    let pressure = ((mf[0][0].abs() + mf[1][0].abs()) + (mf[0][1].abs() + mf[1][1].abs())) / (2.0 * A);
    let plastic_radius = sol.state.gauss_ep(&f.model.mesh).iter().filter(|(_, ep)| *ep > 1e-12).map(|(x, _)| x[0].hypot(x[1])).fold(0.0, f64::max);
    let min_gap = sol.contact.as_ref().unwrap().min_gap;
    Ok(Result { pressure, plastic_radius, min_gap, sol })
}

/// [`solve`] for a fit whose interference is the contact overlap `overlap` (nominal geometry): the surfaces touch at the start and
/// the penalty pushes them through `overlap`, so no Newton iterate sees a penetration of the size of an element. The overlap is
/// ramped with the load factor: this fit is driven to the perfectly plastic collapse of the hub, where the radial stiffness
/// vanishes, and putting all of the interference into the first step made Newton cross the collapse in one jump (a step of 0.6 for a
/// body of radius 2) on some meshes.
fn solve_with_overlap(f: &Fit, steps: usize, overlap: f64) -> Result {
    try_solve_with_overlap(f, steps, overlap).unwrap()
}

fn try_solve_with_overlap(f: &Fit, steps: usize, overlap: f64) -> core::result::Result<Result, String> {
    let specs: Vec<ContactSpec> = fea_core::fit::interference_contacts("fit", f.shaft_face.clone(), f.hub_face.clone(), 1.0e9, 0.0, overlap, 0.1).map(ContactSpec::with_overlap_ramp).into();
    try_solve_specs(f, specs, steps)
}

/// Plane-strain Lame pressure of the elastic fit.
fn lame(nu: f64, delta: f64) -> f64 {
    delta * E / ((1.0 + nu) * A * (((1.0 - 2.0 * nu) * A * A + B * B) / (B * B - A * A) + (1.0 - 2.0 * nu)))
}

fn hill(y: f64, c: f64) -> f64 {
    y * ((c / A).ln() + 0.5 * (1.0 - c * c / (B * B)))
}

/// A yield stress far above any stress: the plastic path must reproduce the elastic contact solution.
#[test]
fn an_elastic_limit_plastic_fit_reproduces_the_elastic_contact_solution() {
    let delta = 0.002;
    let elastic = solve(&fit(NU, delta, None, None), 2);
    let plastic = solve(&fit(NU, delta, Some(1.0e12), Some(1.0e12)), 2);
    eprintln!("elastic {:.3} plastic-path {:.3} Lame {:.3}", elastic.pressure, plastic.pressure, lame(NU, delta));
    assert_eq!(plastic.sol.state.max_ep(), 0.0);
    assert!((plastic.pressure / elastic.pressure - 1.0).abs() < 1e-6, "{} vs {}", plastic.pressure, elastic.pressure);
    assert!((plastic.pressure / lame(NU, delta) - 1.0).abs() < 0.02);
    let du: f64 = elastic.sol.u.iter().zip(&plastic.sol.u).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(du < 1e-8 * delta.max(1.0), "max displacement difference {du:e}");
}

/// The hub yields from the bore outwards; the interface pressure of the converged fit matches Hill's relation at the plastic
/// radius the finite elements show, stays below the elastic Lame pressure of the same interference, and the shaft (under near
/// hydrostatic pressure) stays elastic.
#[test]
fn a_hub_yielding_past_the_elastic_limit_follows_the_thick_cylinder_solution() {
    // Pressure at first yield of the bore: Y' (1 - a^2 / b^2) / 2. Choose the yield so that the elastic Lame pressure of this
    // interference is 2x that, i.e. the plastic zone reaches well into the wall.
    let delta = 0.004;
    let sy = lame(NU, delta) / 2.0 / ((1.0 - A * A / (B * B)) / 2.0) * 3.0f64.sqrt() / 2.0;
    let y = 2.0 * sy / 3.0f64.sqrt();
    let r = solve(&fit(NU, delta, Some(sy), None), 8);
    let c = r.plastic_radius;
    eprintln!("hub yield: p {:.1} (Lame {:.1}), plastic radius {c:.3}, Hill p(c) {:.1}, max ep {:.2e}, min gap {:.1e}", r.pressure, lame(NU, delta), hill(y, c), r.sol.state.max_ep(), r.min_gap);
    assert!(r.sol.state.max_ep() > 0.0 && c > 1.15 * A && c < 0.95 * B, "plastic radius {c}");
    assert!(r.pressure < 0.9 * lame(NU, delta), "yielding must relieve the pressure: {} vs elastic {}", r.pressure, lame(NU, delta));
    // c is a Gauss-point radius, resolved to about one element (0.1): the relation is steep in c only mildly (dp/dc ~ Y'/c).
    let (lo, hi) = (hill(y, c - 0.1), hill(y, c + 0.1));
    assert!(r.pressure > lo * 0.97 && r.pressure < hi * 1.03, "p {} vs Hill {lo:.1}..{hi:.1} at c = {c}", r.pressure);
    assert!(r.min_gap > -1e-2 * delta, "penetration must be removed: {}", r.min_gap);
}

/// A very large interference drives the hub fully plastic: the pressure approaches the limit `Y' ln(b / a)` from below.
#[test]
fn a_large_interference_approaches_the_fully_plastic_limit() {
    let sy = 1.0e4;
    let y = 2.0 * sy / 3.0f64.sqrt();
    let limit = y * (B / A).ln();
    let r = solve_with_overlap(&fit_with_size(NU, 0.05, Some(sy), None, 0.1, false, [0; 3]), 8, 0.05);
    eprintln!("limit {limit:.1}: p {:.1}, plastic radius {:.3}", r.pressure, r.plastic_radius);
    assert!(r.pressure < 1.03 * limit && r.pressure > 0.93 * limit, "{} vs {limit}", r.pressure);
}

/// The solve must not depend on which side of a mesh-topology change the element size falls: a target size 1e-12 below 0.1 gave a
/// different (finer) mesh whose first Newton steps left the matrix pattern, while the same fit at 0.1 or coarser converged, so the
/// result hung on a cliff that a different libm (CI on ubuntu) could cross. The pressure must stay at the fully plastic limit.
#[test]
fn a_large_interference_does_not_depend_on_the_mesh_size_cliff() {
    let sy = 1.0e4;
    let limit = 2.0 * sy / 3.0f64.sqrt() * (B / A).ln();
    let mut report = Vec::new();
    for eps in [-1e-2, 0.0, 1e-2] {
        let f = fit_with_size(NU, 0.05, Some(sy), None, 0.1 * (1.0 + eps), false, [0; 3]);
        let nodes = f.model.mesh.nodes.len();
        match try_solve_with_overlap(&f, 8, 0.05) {
            Ok(r) => {
                report.push(format!("eps {eps:e}: {nodes} nodes, p {:.1} (limit {limit:.1})", r.pressure));
                assert!(r.pressure < 1.03 * limit && r.pressure > 0.93 * limit, "{}", report.join("; "));
            }
            Err(e) => panic!("{}; eps {eps:e}: {nodes} nodes: {e}", report.join("; ")),
        }
    }
    eprintln!("{}", report.join("\n"));
}

/// Meshes found by perturbing the arc radii by a few ulps (the Delaunay diagonals of cocircular points depend on the last bit of
/// `cos`/`sin`, so CI on ubuntu builds meshes other than a laptop does): without the overlap ramp these three failed in the first
/// Newton iteration of the first step (node pairs outside the matrix pattern, as the ubuntu run of the sweep did on its
/// 2126-node mesh); with it they converge to the fully plastic pressure.
#[test]
fn a_large_interference_converges_on_meshes_that_broke_the_unramped_fit() {
    let sy = 1.0e4;
    let limit = 2.0 * sy / 3.0f64.sqrt() * (B / A).ln();
    for ulps in [[0, 5, -4], [-2, 5, -4], [-5, 5, -4]] {
        let f = fit_with_size(NU, 0.05, Some(sy), None, 0.1 * (1.0 - 1e-2), false, ulps);
        let r = try_solve_with_overlap(&f, 8, 0.05).unwrap_or_else(|e| panic!("ulps {ulps:?}: {} nodes: {e}", f.model.mesh.nodes.len()));
        assert!(r.pressure < 1.03 * limit && r.pressure > 0.93 * limit, "ulps {ulps:?}: {} vs {limit}", r.pressure);
    }
}

/// The old setup of `a_large_interference_approaches_the_fully_plastic_limit`: the interference built into the geometry, the shaft
/// half an element (0.05 of `h` 0.1) inside the hub. From there the closest-point projection is not unique and the solve sits on a
/// cliff (pitfall 6), so the solver must say so at the start instead of failing (or passing) silently: a `Warning` event that names
/// the cause (geometric penetration) and the remedy (`with_overlap` on nominal geometry), and the same text in the error when the
/// solve fails. The same fit modelled as contact overlap on nominal geometry carries no such warning.
#[test]
fn geometric_overlap_of_half_an_element_is_reported_with_cause_and_remedy() {
    let sy = 1.0e4;
    let specs = |f: &Fit| -> Vec<ContactSpec> { ContactSpec::two_pass("fit", f.shaft_face.clone(), f.hub_face.clone(), 1.0e9).into_iter().map(|s| s.with_margin(0.1)).collect() };
    let opt = NlOptions { steps: 8, ..NlOptions::default() };
    let f = fit_with_size(NU, 0.05, Some(sy), None, 0.1, true, [0; 3]);
    let text = match f.model.solve_nonlinear_contact(&Loads::default(), &f.bc, specs(&f), &opt) {
        Ok(sol) => sol.events.iter().filter(|e| e.kind == EventKind::Warning).map(|e| e.detail.clone()).collect::<Vec<_>>().join("; "),
        Err(e) => e,
    };
    assert!(text.contains("initial penetration") && text.contains("with_overlap"), "no diagnostic: {text:?}");

    let nominal = fit_with_size(NU, 0.05, Some(sy), None, 0.1, false, [0; 3]);
    let set = fea_core::fit::interference_contacts("fit", nominal.shaft_face.clone(), nominal.hub_face.clone(), 1.0e9, 0.0, 0.05, 0.1).map(ContactSpec::with_overlap_ramp).to_vec();
    let sol = nominal.model.solve_nonlinear_contact(&Loads::default(), &nominal.bc, set, &opt).unwrap();
    assert!(sol.events.iter().all(|e| e.kind != EventKind::Warning), "{:?}", sol.events);
}

/// Both bodies plastic with different yield stresses: the weaker one yields first (the right law goes to the right body).
#[test]
fn per_body_yield_stress_selects_the_body_that_yields() {
    let delta = 0.004;
    let weak_hub = solve(&fit(NU, delta, Some(2.0e3), Some(1.0e12)), 8);
    let weak_shaft = solve(&fit(NU, delta, Some(1.0e12), Some(2.0e3)), 8);
    // largest plastic strain in the shaft's blocks and in the hub's
    let split = |r: &Result, f: &Fit| -> (f64, f64) {
        let peak = |range: std::ops::Range<usize>| range.map(|b| r.sol.state.gp[b].iter().map(|g| g[6]).fold(0.0, f64::max)).fold(0.0, f64::max);
        (peak(0..f.shaft_blocks), peak(f.shaft_blocks..f.model.mesh.blocks.len()))
    };
    let f1 = fit(NU, delta, Some(2.0e3), Some(1.0e12));
    let f2 = fit(NU, delta, Some(1.0e12), Some(2.0e3));
    let (s1, h1) = split(&weak_hub, &f1);
    let (s2, h2) = split(&weak_shaft, &f2);
    eprintln!("weak hub: shaft ep {s1:.2e} hub ep {h1:.2e}; weak shaft: shaft ep {s2:.2e} hub ep {h2:.2e}");
    assert!(h1 > 1e-4 && s1 == 0.0);
    assert!(s2 > 1e-4 && h2 == 0.0);
}

/// A plastic law that never yields takes the cap-sized steps under `NlOptions::ep_step` (not the fixed 8) and lands on the
/// fixed-step solution; a fit that does yield is shortened where it yields and keeps Hill's pressure.
#[test]
fn the_plastic_increment_control_takes_long_steps_while_the_fit_stays_elastic() {
    let delta = 0.002;
    let f = fit(NU, delta, Some(1.0e12), Some(1.0e12));
    let specs = || -> Vec<ContactSpec> { ContactSpec::two_pass("fit", f.shaft_face.clone(), f.hub_face.clone(), 1.0e9).into_iter().map(|s| s.with_margin(0.1)).collect() };
    let fixed = f.model.solve_nonlinear_contact(&Loads::default(), &f.bc, specs(), &NlOptions { steps: 8, ..NlOptions::default() }).unwrap();
    let adaptive = f.model.solve_nonlinear_contact(&Loads::default(), &f.bc, specs(), &NlOptions { steps: 2, ep_step: 1e-3, ..NlOptions::default() }).unwrap();
    assert!(fixed.complete() && adaptive.complete());
    assert_eq!(fixed.steps.len(), 8);
    assert_eq!(adaptive.steps.len(), 2, "no plastic strain: the steps stay at the cap");
    let du: f64 = fixed.u.iter().zip(&adaptive.u).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(du < 1e-3 * delta, "max displacement difference {du:e}");
}

/// A rigid cylinder pressed 0.02 into a yielding plane-strain block, or with `lifted` the block pushed up into a standing one
/// (a non-zero prescribed displacement).
fn pressed_block(secant_predictor: bool, lifted: bool) -> NlSolution {
    let (rad, travel) = (1.0, 0.02);
    let region = Region::new(Loop::rectangle(0.0, -1.0, 1.0, 0.0).unwrap(), vec![], Elastic::new(E, NU)).unwrap();
    let size = |x: [f64; 2]| (0.03 + 0.3 * x[0].hypot(x[1])).min(0.25);
    let mut mesh = mesh_region(&region, Physics::PlaneStrain { thickness: 1.0 }, ElementKind::Tri6, &size, MeshOptions::default()).unwrap();
    mesh.set_plasticity(0, J2::small(Hardening::linear(2.0e4, 0.0, 5.0).unwrap())).unwrap();
    let model = Model::new(mesh).unwrap();
    let mut bc = model.dirichlet();
    for &n in model.mesh.node_set("left").unwrap() {
        bc.fix(n, 0, 0.0);
    }
    for &n in model.mesh.node_set("bottom").unwrap() {
        bc.fix(n, 0, 0.0);
        bc.fix(n, 1, if lifted { travel } else { 0.0 });
    }
    let master = RigidMaster::new(RigidShape::Circle { c: [0.0, rad], r: rad }).with_travel([0.0, if lifted { 0.0 } else { -travel }, 0.0]);
    let spec = ContactSpec::rigid("pin", model.mesh.surfaces["top"].clone(), master, 1.0e9);
    let sol = model.solve_nonlinear_contact(&Loads::default(), &bc, vec![spec], &NlOptions { steps: 10, secant_predictor, ..NlOptions::default() }).unwrap();
    assert!(sol.complete(), "{:?}", sol.stop);
    sol
}

/// `NlOptions::secant_predictor` moves the starting point of each step only: the same steps converge to the same displacements
/// and pin force, in fewer factorizations. With a non-zero prescribed displacement it does nothing at all.
#[test]
fn the_secant_predictor_saves_factorizations_and_moves_no_result() {
    let (plain, predicted) = (pressed_block(false, false), pressed_block(true, false));
    let force = |s: &NlSolution| s.contact.as_ref().unwrap().master_force[0][1];
    let du: f64 = plain.u.iter().zip(&predicted.u).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    eprintln!("factorizations {} plain, {} predicted; force {:.6} / {:.6}; max du {du:.2e}", plain.factorisations, predicted.factorisations, force(&plain), force(&predicted));
    assert!(plain.state.max_ep() > 0.0, "the block must yield");
    assert_eq!(plain.steps.len(), predicted.steps.len());
    assert!((force(&predicted) / force(&plain) - 1.0).abs() < 1e-6);
    assert!(du < 1e-6 * 0.02, "max displacement difference {du:e}");
    assert!(predicted.factorisations < plain.factorisations);

    let (off, on) = (pressed_block(false, true), pressed_block(true, true));
    assert_eq!((off.factorisations, off.u), (on.factorisations, on.u), "the tangent predictor owns prescribed displacements");
}

/// The state a load step returns is the one its start state and final displacements reproduce: the plastic strain is integrated
/// once along the step, not committed at the unconverged iterates of the augmented-Lagrangian passes and integrated on from them
/// (the read-out `Model::nl_gauss_stresses(u, prev_state)` then sat off the final yield surface by 1e-3 of the flow stress).
#[test]
fn a_load_step_returns_the_state_its_start_and_displacements_reproduce() {
    let sol = pressed_block(false, false);
    assert!(sol.state.max_ep() > 0.0, "the block must yield");
    let region = Region::new(Loop::rectangle(0.0, -1.0, 1.0, 0.0).unwrap(), vec![], Elastic::new(E, NU)).unwrap();
    let size = |x: [f64; 2]| (0.03 + 0.3 * x[0].hypot(x[1])).min(0.25);
    let mut mesh = mesh_region(&region, Physics::PlaneStrain { thickness: 1.0 }, ElementKind::Tri6, &size, MeshOptions::default()).unwrap();
    mesh.set_plasticity(0, J2::small(Hardening::linear(2.0e4, 0.0, 5.0).unwrap())).unwrap();
    let model = Model::new(mesh).unwrap();
    let from_start = model.nl_gauss_stresses(&sol.u, sol.prev_state.as_ref().unwrap()).unwrap();
    let from_end = model.nl_gauss_stresses(&sol.u, &sol.state).unwrap();
    let (mut worst, mut scale) = (0.0f64, 0.0f64);
    for (a, b) in from_start[0].iter().zip(&from_end[0]) {
        for k in 0..6 {
            worst = worst.max((a.1[k] - b.1[k]).abs());
            scale = scale.max(a.1[k].abs());
        }
    }
    eprintln!("stress read-out from the step start vs from its end: worst difference {worst:.3e} of {scale:.3e} ({:.2e} relative)", worst / scale);
    assert!(worst < 1e-6 * scale, "relative difference {:.2e}", worst / scale);
}
