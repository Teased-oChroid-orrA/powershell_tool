//! The pin-near-an-edge bracket: the same contact plate solved as 2D plane stress, 2D plane strain and as a 3D solid, so the
//! only difference between the numbers is the idealisation. This is the driver of `tests/edge_3d_bracket.rs` (evidence:
//! `docs/edge-distance-crosscheck.md`, "3D bracket") moved into the library so the Plate Edge Workbench runs it.
//!
//! * the 2D mesh is `FeaLug`'s (Q9, graded about the bore, bushing annulus when there is one);
//! * `Idealisation::Strain` / `Stress` solve that mesh as it is; `Idealisation::Solid` extrudes it into Hex27 layers (one
//!   quarter of the plate: symmetric about the load line `y = 0` and the mid-plane `z = 0`);
//! * the housing is elastic-perfectly-plastic J2 (or a hardening law), the bushing elastic, the pin an analytic rigid circle
//!   / cylinder (uniform through the thickness) driven toward the edge by a prescribed travel;
//! * a bushing is installed first (interference by two-pass frictional contact, plastic if the housing yields), then the pin
//!   is made to fit the post-fit bore, as `edge-check`'s contact FE does;
//! * the load is read at a pin travel of [`D_OVER_D`] of the bore diameter, `edge-check`'s collapse rule.
//!
//! The solve is dimensionless: [`try_run_with`] measures length in hole diameters and stress in the housing's modulus, so
//! the kernel sees a hole of diameter 1 in a plate of modulus 1, and the loads, pressures, lengths and displacements are
//! converted to inches, psi and lbf only on the way out ([`Scale`]). Scaling every length of a case by `s` therefore scales
//! each load by `s^2` and scaling the moduli and strengths by `s` scales each load by `s` (`tests/edge_scaling.rs`).
//!
//! A solid pin pressed into a bare hole is not modelled in 3D (only a bushing's interference is; the bushed 3D pin stage did
//! not converge in trials, `docs/edge-distance-crosscheck.md`).

use crate::fea::FeaLug;
pub use edge_check::scale::Scale;
use crate::{BushingSpec, Hardening, LugGeometry, Material, MeshSpec, PlaneMode};
use fea_core::contact::{ContactRule, ContactSpec, RigidMaster, RigidShape};
use fea_core::fit::{interference_contacts, start_after_fit, Tuning};
use fea_core::material::J2;
use fea_core::nonlinear::{Interrupt, NlOptions, NlState, StepObserver};
use fea_core::sweep::extrude;
use fea_core::{Loads, Mesh, Model};
use crate::shear_path::{self, ShearPath, Step};
use std::sync::{atomic::AtomicBool, Arc, Mutex};
use std::time::Instant;

/// Penalties (in `E / bore radius`) the pin stage tries in turn when Newton stalls. Plane stress with an interference fit is
/// nearly a mechanism once the wall yields, and before the pin stage held the master face (`stick_slip_guard`) which penalty
/// converged was not monotone (0.0008 in stalled at 10 and converged at 5 and 3; 0.003 in stalled at 10 and 3 and converged at
/// 5). With the guard every measured case converges on the first rung; the ladder stays as a fallback for cases not measured.
const PENALTY_LADDER: [f64; 4] = [10.0, 5.0, 3.0, 30.0];

/// Step cuts a rung other than the last may spend before it is declared stalled. Measured (`docs/plate-edge-workbench.md`):
/// the converging rungs of six cases needed at most 5 cuts (most 0), a stalled one burned 200 cuts of 25 Newton iterations
/// (~300 s) before giving up. The last rung keeps the solver default, so a hard case still gets its full budget once.
const RUNG_CUTS: usize = 10;

/// The collapse load is read at this pin travel from first touch, in hole diameters.
pub const D_OVER_D: f64 = edge_check::contact::COLLAPSE_D_OVER_D;

#[derive(Clone, Copy, Debug)]
pub struct Housing {
    pub e: f64,
    pub nu: f64,
    /// Perfectly plastic flow stress, psi.
    pub flow: f64,
    /// A hardening law instead (small strain, flat beyond its last point); `None` = perfectly plastic at `flow`.
    pub law: Option<Hardening>,
}

#[derive(Clone, Copy, Debug)]
pub struct Bush {
    pub inner_dia: f64,
    pub e: f64,
    pub nu: f64,
    /// Diametral interference.
    pub interference_dia: f64,
    pub mu: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// Hole (bore) diameter, in.
    pub dia: f64,
    /// Diametral clearance of an unbushed pin (its diameter is `dia - pin_clearance`; the NACA tests used 0.0004 in on a 0.5 in hole).
    pub pin_clearance: f64,
    /// Coulomb friction of the rigid pin on the bore of an unbushed hole (0 = frictionless; a bushed case uses the bushing's `mu` for its fit and keeps its pin frictionless).
    pub pin_mu: f64,
    /// Edge distance over hole diameter.
    pub ed: f64,
    /// Thickness over hole diameter.
    pub td: f64,
    /// Plate width (y extent) and the distance from the hole centre to the clamped far end.
    pub width: f64,
    pub length: f64,
    /// Elements around the full bore circle of the 2D mesh.
    pub around: usize,
    pub housing: Housing,
    pub bush: Option<Bush>,
}

#[derive(Clone, Copy, Debug)]
pub enum Idealisation {
    Stress,
    Strain,
    /// `layers` Hex27 layers over half the thickness; `lock_z` pins `uz = 0` everywhere (plane strain in 3D).
    Solid { layers: usize, lock_z: bool },
}

impl Case {
    pub fn thickness(&self) -> f64 {
        self.td * self.dia
    }

    pub fn geometry(&self) -> LugGeometry {
        LugGeometry { hole_dia: self.dia, width: self.width, edge: self.ed * self.dia, length: self.length, thickness: self.thickness(), head_corner_radius: 0.0, far_corner_radius: 0.0 }
    }

    pub fn lug(&self, mode: PlaneMode) -> FeaLug {
        let bushing = self.bush.map(|b| BushingSpec { inner_dia: b.inner_dia, material: Material { e_psi: b.e, nu: b.nu }, interference_dia: b.interference_dia, friction: b.mu });
        let spec = MeshSpec { elements_around: self.around, ..MeshSpec::default() };
        FeaLug::build_bushed(&self.geometry(), Material { e_psi: self.housing.e, nu: self.housing.nu }, spec, true, mode, bushing).unwrap()
    }
}

impl Case {
    /// The same case in units of its hole diameter and its housing modulus (hole diameter 1, housing modulus 1), with the
    /// scales to convert a result back. Ratios (`ed`, `td`, Poisson ratios, friction) are untouched.
    pub fn nondimensional(&self) -> Result<(Case, Scale), String> {
        let sc = Scale::new(self.dia, self.housing.e).map_err(|_| "the hole diameter and the housing modulus must be finite and positive".to_string())?;
        let housing = Housing { e: 1.0, flow: self.housing.flow / sc.stress, law: self.housing.law.map(|l| l.per_stress(sc.stress)).transpose()?, ..self.housing };
        let bush = self.bush.map(|b| Bush { inner_dia: b.inner_dia / sc.len, e: b.e / sc.stress, interference_dia: b.interference_dia / sc.len, ..b });
        let unit = Case { dia: 1.0, pin_clearance: self.pin_clearance / sc.len, width: self.width / sc.len, length: self.length / sc.len, housing, bush, ..*self };
        Ok((unit, sc))
    }
}

/// Result of one run.
pub struct Out {
    /// `(travel / D, load lbf)` after every step.
    pub pts: Vec<(f64, f64)>,
    /// Mean bushing/housing fit pressure, psi (bushed cases).
    pub fit_pressure: Option<f64>,
    pub secs: f64,
    /// Penalty (in `E / bore radius`) of the rung of `PENALTY_LADDER` the pin stage converged on.
    pub pin_penalty: f64,
    pub dofs: usize,
    /// The solved model at the collapse travel, for a picture (`None` for a curve built by hand).
    pub fields: Option<Fields>,
    /// The shear path read from the solved field and its mean shear at every step, or why there is none
    /// (`crate::shear_path`).
    pub shear: Result<ShearPath, String>,
    /// How well the final state balances and respects the contact (`Accounting`).
    pub accounting: Accounting,
}

/// What a finished run owes to its own equations, as ratios (the same on every unit system): the force the pin applies
/// against the force the clamped far end reacts, and how far the pin has sunk into the wall against the hole diameter. A mesh
/// whose accounting is off is not a result, whatever its load.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Accounting {
    /// `| |sum of the clamp's x reactions| / |pin force| - 1 |` at the end of the travel.
    pub balance: f64,
    /// Deepest penetration of the pin into the wall over the hole diameter (zero if the contact never penetrates).
    pub penetration: f64,
}

/// The largest accounting error a mesh may have and still be read: measured over 36 to 90 elements around, plane strain,
/// plane stress and an elastic-pin fit, the balance is at most 5e-5 and the penetration 3.6e-5 D (`docs/plate-edge-workbench.md`),
/// so these leave a margin of 20 and 28. A mesh beyond them is refused, not averaged in.
pub const BALANCE_LIMIT: f64 = 1e-3;
pub const PENETRATION_LIMIT: f64 = 1e-3;

impl Accounting {
    /// Why this mesh's result is not to be trusted, if it is not.
    pub fn refusal(&self) -> Option<String> {
        (self.balance.is_nan() || self.balance > BALANCE_LIMIT || self.penetration.is_nan() || self.penetration > PENETRATION_LIMIT).then(|| {
            format!("the solution fails its own accounting (clamp reaction differs from the pin force by {:.2e}, pin sunk {:.2e} D into the wall; limits {BALANCE_LIMIT:.0e} and {PENETRATION_LIMIT:.0e})", self.balance, self.penetration)
        })
    }
}

/// The deformed model of a finished run: the mesh, the displacement of every node and the equivalent plastic strain
/// averaged to the nodes (where the housing has yielded).
pub struct Fields {
    pub mesh: Mesh,
    pub u: Vec<f64>,
    pub plastic: Vec<f64>,
}

/// Equivalent plastic strain of the Gauss points, averaged over each element and then over the elements at a node.
fn nodal_plastic_strain(mesh: &Mesh, state: &fea_core::nonlinear::NlState) -> Vec<f64> {
    let mut sum = vec![0.0; mesh.nodes.len()];
    let mut count = vec![0u32; mesh.nodes.len()];
    for (b, block) in mesh.blocks.iter().enumerate() {
        let Some(gp) = state.gp.get(b).filter(|g| !g.is_empty()) else { continue };
        let (ngp, nn) = (block.kind.table().ngp, block.kind.n_nodes());
        for e in 0..block.n_elems() {
            let mean = (0..ngp).map(|g| gp[e * ngp + g][6]).sum::<f64>() / ngp as f64;
            for &n in &block.conn[e * nn..(e + 1) * nn] {
                sum[n] += mean;
                count[n] += 1;
            }
        }
    }
    sum.iter().zip(&count).map(|(s, c)| if *c > 0 { s / *c as f64 } else { 0.0 }).collect()
}

impl Out {
    /// A dimensionless result in inches, psi and lbf.
    fn dimensional(mut self, sc: Scale) -> Out {
        for p in &mut self.pts {
            p.1 *= sc.force();
        }
        self.fit_pressure = self.fit_pressure.map(|p| p * sc.stress);
        if let Some(f) = &mut self.fields {
            for n in &mut f.mesh.nodes {
                *n = n.map(|x| x * sc.len);
            }
            for u in &mut f.u {
                *u *= sc.len;
            }
        }
        self.shear = self.shear.map(|s| s.dimensional(sc.len, sc.stress));
        self
    }

    /// Load at the collapse travel (the run ends there).
    pub fn at_limit(&self) -> f64 {
        let (t, p) = *self.pts.last().unwrap();
        assert!((t - D_OVER_D).abs() < 1e-9, "the curve ends at {t} D, not {D_OVER_D} D");
        p
    }

    pub fn peak(&self) -> f64 {
        self.pts.iter().fold(0.0, |m, p| m.max(p.1))
    }

    /// Initial stiffness: the largest secant `P / travel` of the curve (the first step can sit in the contact's settling).
    fn stiffness(&self) -> Option<f64> {
        self.pts.iter().filter(|(t, p)| *t > 0.0 && *p > 0.0).map(|(t, p)| p / t).max_by(|a, b| a.total_cmp(b))
    }

    /// The load at which the curve crosses the line of its initial stiffness shifted right by `frac` of the bore diameter
    /// of pin travel: the bearing-yield definition (MIL-HDBK-5 uses `frac = 0.02`). `None` if the curve ends before it
    /// crosses. Linear interpolation between the two steps that straddle it. With a perfectly plastic housing the curve
    /// is flat by about 0.05 D, so this lands within a few percent of the collapse load: the housing law has no hardening.
    pub fn offset_load(&self, frac: f64) -> Option<f64> {
        let k = self.stiffness()?;
        let gap = |&(t, p): &(f64, f64)| p - k * (t - frac);
        let mut prev = (0.0, 0.0);
        for cur in &self.pts {
            if gap(cur) <= 0.0 && gap(&prev) > 0.0 {
                let w = gap(&prev) / (gap(&prev) - gap(cur));
                return Some(prev.1 + w * (cur.1 - prev.1));
            }
            prev = *cur;
        }
        None
    }

    /// The load at which the secant stiffness first falls `drop` (a fraction, 0.05) below the initial stiffness: where the
    /// curve leaves the elastic line, the onset of yielding in the load-travel response. `None` if it never does.
    pub fn departure_load(&self, drop: f64) -> Option<f64> {
        let k = self.stiffness()?;
        let sec = |&(t, p): &(f64, f64)| p / t;
        let i = self.pts.iter().position(|q| q.0 > 0.0 && sec(q) < (1.0 - drop) * k && q.1 > 0.0 && self.pts.iter().take_while(|r| r.0 <= q.0).any(|r| sec(r) >= k))?;
        let (a, b) = if i == 0 { ((0.0, 0.0), self.pts[0]) } else { (self.pts[i - 1], self.pts[i]) };
        let target = (1.0 - drop) * k;
        let (fa, fb) = (if a.0 > 0.0 { sec(&a) - target } else { k - target }, sec(&b) - target);
        let w = if fa == fb { 1.0 } else { fa / (fa - fb) };
        Some(a.1 + w * (b.1 - a.1))
    }
}

/// Bearing yield is read at this offset, in bore diameters (the handbook's 2 % of the hole diameter).
pub const OFFSET_FRACTION: f64 = 0.02;
/// The onset of yielding is the load where the secant stiffness has lost this fraction.
pub const DEPARTURE_DROP: f64 = 0.05;

/// One mesh of a convergence run.
#[derive(Debug, Clone, PartialEq)]
pub struct Refinement {
    /// Elements around the full bore circle and Hex27 layers over half the thickness (1 for 2D).
    pub around: usize,
    pub layers: usize,
    /// Load at the collapse travel, lbf.
    pub collapse: f64,
    /// Bearing yield (2 % offset), lbf, if the curve reaches it.
    pub onset: Option<f64>,
    /// Onset of yielding (5 % stiffness loss), lbf.
    pub departure: Option<f64>,
    pub secs: f64,
    pub dofs: usize,
    /// Relative change of the collapse load and of the onset load against the previous mesh.
    pub collapse_change: Option<f64>,
    pub onset_change: Option<f64>,
    /// The load-travel curve of this mesh: `(pin travel / D, load lbf)` after every step.
    pub curve: Vec<(f64, f64)>,
    /// The shear path of this mesh (`Out::shear`).
    pub shear: Result<ShearPath, String>,
    /// Force balance and penetration of this mesh (`Out::accounting`); a mesh over the limits is refused, never listed.
    pub accounting: Accounting,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Converged {
    pub steps: Vec<Refinement>,
    /// The last two meshes agree within the tolerance on every load that exists.
    pub converged: bool,
}

impl Converged {
    pub fn last(&self) -> &Refinement {
        self.steps.last().expect("a convergence run has at least one mesh")
    }
}

/// The meshes of a convergence run, coarse to fine. The bore ring is refined first (each step adds 18 elements around, the
/// step the bracket's own convergence study used), then a 3D solid also gets one more layer: layers moved the 3D answer
/// by 0.08 % from 2 to 4, the ring by 0.25 %, and a layer costs far more than a ring element.
fn schedule(case: &Case, ideal: Idealisation, max: usize) -> Vec<(usize, usize)> {
    let layers0 = match ideal {
        Idealisation::Solid { layers, .. } => layers,
        _ => 1,
    };
    let solid = matches!(ideal, Idealisation::Solid { .. });
    (0..max).map(|k| (case.around + 18 * k, if solid && k >= 2 { layers0 + 1 } else { layers0 })).collect()
}

/// Solves on a sequence of finer meshes until the collapse load (and the bearing yield, where the curve has one) changes by
/// less than `tol` (a fraction, e.g. 0.005) between two meshes, or `max_meshes` have been run. `progress` is called after
/// every mesh. The elastic-plastic contact stage is not remeshed adaptively (the kernel's contact AMR is 2D only and was
/// not exposed); this refines the graded mesh by a fixed rule and stops on the measured change, not on a count.
pub fn converge(case: Case, ideal: Idealisation, tol: f64, max_meshes: usize, cancel: Option<Arc<AtomicBool>>, progress: &mut dyn FnMut(&Refinement)) -> Result<Converged, String> {
    converge_with(case, ideal, tol, max_meshes, cancel, &mut |r, _| progress(r))
}

/// [`converge`] that also hands each mesh's deformed model to `progress` (for a picture of the result so far).
pub fn converge_with(case: Case, ideal: Idealisation, tol: f64, max_meshes: usize, cancel: Option<Arc<AtomicBool>>, progress: &mut dyn FnMut(&Refinement, Option<Fields>)) -> Result<Converged, String> {
    let mut steps: Vec<Refinement> = Vec::new();
    for (around, layers) in schedule(&case, ideal, max_meshes.max(1)) {
        let ideal_k = match ideal {
            Idealisation::Solid { lock_z, .. } => Idealisation::Solid { layers, lock_z },
            other => other,
        };
        let mut out = try_run(Case { around, ..case }, ideal_k, cancel.clone())?;
        if let Some(why) = out.accounting.refusal() {
            return Err(format!("{around} elements around: {why}"));
        }
        let (collapse, onset) = (out.at_limit(), out.offset_load(OFFSET_FRACTION));
        let rel = |a: f64, b: f64| ((a - b) / b).abs();
        let prev = steps.last();
        let r = Refinement { around, layers, collapse, onset, departure: out.departure_load(DEPARTURE_DROP), secs: out.secs, dofs: out.dofs, collapse_change: prev.map(|p| rel(collapse, p.collapse)), onset_change: prev.and_then(|p| Some(rel(onset?, p.onset?))), curve: std::mem::take(&mut out.pts), shear: std::mem::replace(&mut out.shear, Err(String::new())), accounting: out.accounting };
        progress(&r, out.fields.take());
        let done = r.collapse_change.is_some_and(|c| c < tol) && r.onset_change.is_none_or(|c| c < tol);
        steps.push(r);
        if done {
            return Ok(Converged { steps, converged: true });
        }
    }
    Ok(Converged { steps, converged: false })
}

pub fn plasticity(h: &Housing) -> J2 {
    J2::small(h.law.unwrap_or_else(|| Hardening::linear(h.flow, 0.0, 1.0).unwrap()))
}

/// Runs the case; `cancel` set from another thread stops it at the next Newton step with an error. Blocking: a 3D case
/// takes minutes.
pub fn try_run(case: Case, ideal: Idealisation, cancel: Option<Arc<AtomicBool>>) -> Result<Out, String> {
    try_run_with(case, ideal, Interrupt { deadline: None, cancel })
}

/// [`try_run`] with a cost cap: `interrupt.deadline` ends the run with an error at the next step once it has passed (a case
/// whose cost is not known, such as an interference fit in 3D, is probed this way).
pub fn try_run_with(case: Case, ideal: Idealisation, interrupt: Interrupt) -> Result<Out, String> {
    let (unit, sc) = case.nondimensional()?;
    solve_unit(unit, ideal, interrupt).map(|out| out.dimensional(sc))
}

/// The solve of [`try_run_with`] on a dimensionless case ([`Case::nondimensional`]): every number in and out is in units of
/// the hole diameter and the housing modulus.
fn solve_unit(case: Case, ideal: Idealisation, interrupt: Interrupt) -> Result<Out, String> {
    solve_unit_along(case, ideal, interrupt, None)
}

/// [`solve_unit`] that measures the shear along `path` instead of the plastic ridge when one is given (the proof of
/// `shear_path::trace` against equilibrium reads a plane it chooses).
fn solve_unit_along(case: Case, ideal: Idealisation, interrupt: Interrupt, path: Option<shear_path::Ridge>) -> Result<Out, String> {
    let t0 = Instant::now();
    let fe = case.lug(if matches!(ideal, Idealisation::Stress) { PlaneMode::Stress } else { PlaneMode::Strain });
    let mut mesh2 = fe.model.mesh.clone();
    let bushed = case.bush.is_some();
    if bushed {
        mesh2.surfaces.insert("fit_lug".into(), fe.iface.iter().map(|(_, l)| l.clone()).collect());
        mesh2.surfaces.insert("fit_bush".into(), fe.iface.iter().map(|(b, _)| b.clone()).collect());
    }
    let solid = matches!(ideal, Idealisation::Solid { .. });
    let mut mesh: Mesh = match ideal {
        Idealisation::Solid { layers, .. } => {
            let half_t = 0.5 * case.thickness();
            let levels: Vec<f64> = (0..=layers).map(|i| half_t * i as f64 / layers as f64).collect();
            extrude(&mesh2, &levels)?
        }
        _ => mesh2,
    };
    mesh.set_plasticity(0, plasticity(&case.housing)).map_err(|e| e.to_string())?;
    let dim = mesh.dim();
    let lock_z = matches!(ideal, Idealisation::Solid { lock_z: true, .. });
    let model = Model::new(mesh).map_err(|e| e.to_string())?;
    let mut bc = model.dirichlet();
    for &n in model.mesh.node_set("far").unwrap() {
        bc.fix(n, 0, 0.0);
        bc.fix(n, 1, 0.0);
    }
    for (i, p) in model.mesh.nodes.iter().enumerate() {
        if p[1].abs() < 1e-12 {
            bc.fix(i, 1, 0.0);
        }
        if solid && (lock_z || p[2].abs() < 1e-12) {
            bc.fix(i, 2, 0.0);
        }
    }
    // The bushing touches the housing only through the interface: hold it weakly (it leaks `k u` of force).
    let mut ground = Vec::new();
    if let Some(b) = case.bush {
        let k = 1e-9 * b.e * case.thickness() / if solid { 4.0 } else { 1.0 };
        let mut seen = vec![false; model.mesh.nodes.len()];
        for &n in &model.mesh.blocks[1].conn {
            seen[n] = true;
        }
        for n in (0..seen.len()).filter(|&n| seen[n]) {
            for c in 0..dim {
                ground.push((dim * n + c, k));
            }
        }
    }
    let loads = Loads { ground, ..Default::default() };
    let a_contact = fe.bore_radius;
    let trace = std::env::var_os("BRACKET_TRACE").is_some();
    if trace {
        eprintln!("[{:.1}s] model built: {} nodes, {} dof", t0.elapsed().as_secs_f64(), model.mesh.nodes.len(), model.mesh.n_dofs());
    }

    // Stage 1: the interference fit.
    let overlap = case.bush.map_or(0.0, |b| 0.5 * b.interference_dia);
    let fit_specs = |eps_n: f64| -> Vec<ContactSpec> {
        let Some(b) = case.bush else { return Vec::new() };
        let fl = model.mesh.surfaces["fit_lug"].clone();
        let fb = model.mesh.surfaces["fit_bush"].clone();
        let face = fl
            .iter()
            .map(|f| {
                let mut m = 0.0f64;
                for &p in f {
                    for &q in f {
                        let (u, v) = (model.mesh.nodes[p], model.mesh.nodes[q]);
                        m = m.max((u[0] - v[0]).hypot(u[1] - v[1]));
                    }
                }
                m
            })
            .fold(0.0f64, f64::max);
        let margin = if solid { 2.0 * face } else { 6.0 * face };
        interference_contacts("fit", fl, fb, eps_n, b.mu, overlap, margin).to_vec()
    };
    let (mut fit_nl, mut fit_pressure) = (None, None);
    if bushed {
        let tune = Tuning::friction();
        let specs = fit_specs(tune.eps_n(case.housing.e, a_contact));
        let nl = model.solve_nonlinear_contact(&loads, &bc, specs, &NlOptions { interrupt: interrupt.clone(), ..tune.options(1) }).map_err(|e| e.to_string())?;
        if !nl.complete() {
            return Err(format!("the interference fit stopped early: {:?}", nl.stop));
        }
        // The two passes (each body the slave of the other) carry about half of the physical pressure each: it is their sum.
        fit_pressure = Some((0..2).map(|k| {
            let (pf, wt) = nl.state.contact[k].iter().zip(&nl.contact_weights[k]).fold((0.0, 0.0), |(a, b), (s, w)| (a + s.p * w, b + w));
            pf / wt
        }).sum());
        if trace {
            eprintln!("[{:.1}s] fit done: pressure {:.4e} E, {} factorisations", t0.elapsed().as_secs_f64(), fit_pressure.unwrap(), nl.factorisations);
        }
        fit_nl = Some(nl);
    }

    // The pin: an unbushed one is `dia - pin_clearance`; a bushed one is made to fit the post-fit bore (zero gap on the
    // loaded side; `edge-check` conforms it everywhere).
    let bore_nodes: Vec<usize> = {
        let mut v: Vec<usize> = model.mesh.surfaces["bore"].iter().flatten().copied().collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    let (r_pin, r_left) = match &fit_nl {
        Some(nl) => {
            let r = |n: usize| (model.mesh.nodes[n][0] + nl.u[dim * n]).hypot(model.mesh.nodes[n][1] + nl.u[dim * n + 1]);
            let r_min = bore_nodes.iter().map(|&n| r(n)).fold(f64::MAX, f64::min);
            (r_min, r_min)
        }
        None => (0.5 * (case.dia - case.pin_clearance), a_contact),
    };
    let cap = D_OVER_D * case.dia;
    let shape = if solid { RigidShape::Cylinder { p: [0.0; 3], a: [0.0, 0.0, 1.0], r: r_pin } } else { RigidShape::Circle { c: [0.0; 2], r: r_pin } };
    let master = RigidMaster { shift: [-(r_left - r_pin), 0.0, 0.0], ..RigidMaster::new(shape).with_travel([-cap, 0.0, 0.0]) };
    let steps = ((cap / (Tuning::collapse().step_fraction * a_contact)).ceil() as usize).clamp(6, 80);
    let start = fit_nl.as_ref().map(|nl| start_after_fit(nl, 1));
    // The pin stage. Newton on a plastic contact problem that is nearly a mechanism (plane stress, a yielded wall) converges
    // or stalls depending on the penalty, not on the physics (the same case converged at one penalty and stalled at its
    // neighbour in trials, with the loads of the penalties that did converge within 0.3 %): a stall retries on the next
    // penalty of the ladder, and only a stall on all of them is an error. An interruption is never retried.
    let mut stalls = Vec::new();
    let mut solved = None;
    for (rung, factor) in PENALTY_LADDER.into_iter().enumerate() {
        let last = rung + 1 == PENALTY_LADDER.len();
        let mut tune = Tuning::collapse();
        tune.penalty_factor = factor;
        // Hold the master face of a slave point that sits just past the end of the face it started on. Without it the point
        // flips to the neighbouring face during the line search, the residual jumps there (different master weights and
        // normal) and Newton ends on a fixed point it cannot leave (`docs/plate-edge-workbench.md`, pin-stage stall).
        tune.stick_slip_guard = true;
        let eps_n = tune.eps_n(case.housing.e, a_contact);
        let mut pin_spec = ContactSpec::rigid("pin", model.mesh.surfaces["bore"].clone(), master, eps_n).with_rule(ContactRule::Reduced);
        if case.pin_mu > 0.0 && !bushed {
            pin_spec = pin_spec.with_friction(case.pin_mu, fea_core::fit::EPS_T_RATIO * eps_n);
        }
        let mut specs = vec![pin_spec];
        specs.extend(fit_specs(eps_n));
        // Every converged step hands its displacements and starting material state over: the shear path's mean shear is read
        // from them after the solve (the state is a few MB in 3D, kept for the length of the run only).
        let history: Arc<Mutex<Vec<(Vec<f64>, NlState)>>> = Arc::default();
        let sink = history.clone();
        let observer = StepObserver(Arc::new(move |e| sink.lock().expect("the step history is only pushed to").push((e.u.to_vec(), e.before.clone()))));
        let nl = model.solve_nonlinear_contact_from(&loads, &bc, specs, &NlOptions { interrupt: interrupt.clone(), observer: Some(observer), max_cuts_total: if last { NlOptions::default().max_cuts_total } else { RUNG_CUTS }, ..tune.options(steps) }, start.as_ref()).map_err(|e| e.to_string())?;
        if trace { eprintln!("[{:.1}s] penalty {factor}: stop {:?}, cuts {}", t0.elapsed().as_secs_f64(), nl.stop, nl.steps.iter().map(|s| s.cuts).sum::<usize>()); }
        if nl.complete() {
            solved = Some((nl, std::mem::take(&mut *history.lock().expect("the step history is only pushed to")), factor));
            break;
        }
        if matches!(nl.stop, fea_core::nonlinear::Stop::NoConvergence(_)) {
            stalls.push(format!("penalty {factor} E/a: {:?}", nl.stop));
            if trace {
                eprintln!("[{:.1}s] pin run stalled at penalty {factor}: {:?}", t0.elapsed().as_secs_f64(), nl.stop);
            }
            continue;
        }
        return Err(format!("the pin run stopped early: {:?}", nl.stop));
    }
    let Some((nl, hist, pin_penalty)) = solved else { return Err(format!("the pin run stopped early on every penalty tried ({})", stalls.join("; "))) };
    // Whole-plate force: x2 for the load-line symmetry, x2 again for the mid-plane in 3D.
    let share = if solid { 4.0 } else { 2.0 };
    let pts: Vec<(f64, f64)> = nl.steps.iter().map(|s| (s.lambda * cap / case.dia, share * s.master_force[0][0])).collect();
    let plastic = nodal_plastic_strain(&model.mesh, &nl.state);
    let shear = if hist.len() == pts.len() {
        path.map_or_else(|| shear_path::ridge(&model.mesh, &plastic, 0.5 * case.dia, case.ed * case.dia), Ok).and_then(|r| {
            let steps: Vec<Step> = hist.into_iter().zip(&pts).map(|((u, before), p)| Step { u, before, load: p.1 }).collect();
            shear_path::trace(&model, &steps, &r, solid.then(|| 0.5 * case.thickness()))
        })
    } else {
        Err(format!("the solver reported {} steps for {} load points", hist.len(), pts.len()))
    };
    let pin_force = nl.steps.last().map_or(0.0, |s| s.master_force[0][0]);
    let clamp_force: f64 = nl.reactions.iter().enumerate().filter(|(i, _)| i % dim == 0).map(|(_, r)| r).sum();
    let accounting = Accounting {
        balance: if pin_force != 0.0 { (clamp_force.abs() / pin_force.abs() - 1.0).abs() } else { 0.0 },
        penetration: nl.contact.as_ref().map_or(0.0, |c| (-c.min_gap).max(0.0)) / case.dia,
    };
    Ok(Out { pts, fit_pressure, secs: t0.elapsed().as_secs_f64(), pin_penalty, dofs: model.mesh.n_dofs(), fields: Some(Fields { u: nl.u.clone(), plastic, mesh: model.mesh.clone() }), shear, accounting })
}

#[cfg(test)]
mod tests {
    use super::*;
    use edge_check::models::contact_model::flow_stress;
    use edge_check::types::Strengths;

    /// 7075 plate, 0.25 in pin in a line-to-line hole, edge 0.5 in, friction 0.12 (the Plate Edge default).
    fn plate_edge_case() -> Case {
        let s = Strengths::from_material(mechanics_core::materials::get_material("al7075"));
        let (d, edge): (f64, f64) = (0.25, 0.5);
        let reach = (3.0 * edge).max(5.0 * d);
        Case { dia: d, pin_clearance: 0.0, pin_mu: 0.12, ed: edge / d, td: 0.125 / d, width: 2.0 * reach, length: reach, around: 36, housing: Housing { e: s.e, nu: s.nu, flow: flow_stress(&s), law: None }, bush: None }
    }

    /// Equilibrium of the part of the half plate under the tangent plane `y = a` (hole wall at the top of the hole to the free
    /// edge): the pin's whole x force on it, the half of the pin load, is carried across that plane as shear, because the load
    /// line (symmetry) carries none and the free edge is free. So the mean shear `trace` reads along it must be
    /// `P / (2 e t)` at every step. Measured: within 0.04 % while the plate is elastic (travel to 0.01 D), then the deviation
    /// grows with the plastic zone to 4.8 % at 0.1 D (the stress is read at the reference position by the return map from the
    /// nearest Gauss point, the plane does not move with the plate): the read-off is good to about 5 % at the collapse travel.
    #[test]
    fn the_measured_shear_along_the_tangent_plane_carries_half_the_pin_load() {
        let (unit, _) = plate_edge_case().nondimensional().unwrap();
        let (a, edge) = (0.5, unit.ed);
        let path = shear_path::Ridge { start_deg: 90.0, incline_deg: 0.0, wall: [0.0, a], edge_pt: [-edge, a], peak: 0.0 };
        let out = solve_unit_along(unit, Idealisation::Strain, Interrupt::default(), Some(path)).unwrap();
        let p = out.shear.unwrap();
        assert_eq!(p.curve.len(), out.pts.len());
        let dev = |c: &(f64, f64), l: &(f64, f64)| (c.1 * edge * unit.td / (0.5 * l.1) - 1.0).abs();
        let elastic = p.curve.iter().zip(&out.pts).filter(|(_, l)| l.0 <= 0.01 && l.1 > 0.0).map(|(c, l)| dev(c, l)).fold(0.0f64, f64::max);
        let worst = p.curve.iter().zip(&out.pts).filter(|(_, l)| l.1 > 0.0).map(|(c, l)| dev(c, l)).fold(0.0f64, f64::max);
        eprintln!("traced mean shear against P / (2 e t): elastic steps {:.3} %, worst {:.2} %", 100.0 * elastic, 100.0 * worst);
        assert!(elastic < 0.001, "elastic {elastic}");
        assert!(worst < 0.06, "worst {worst}");
    }

    /// A mesh whose clamp does not carry the pin's force, or whose pin sinks into the wall, is refused (the limits are ~20 times
    /// the worst measured value, so a healthy mesh never trips them).
    #[test]
    fn a_mesh_that_fails_its_accounting_is_refused() {
        assert!(Accounting { balance: 5e-5, penetration: 3.6e-5 }.refusal().is_none());
        assert!(Accounting { balance: 2e-3, penetration: 0.0 }.refusal().is_some_and(|w| w.contains("accounting")));
        assert!(Accounting { balance: 0.0, penetration: 2e-3 }.refusal().is_some());
        assert!(Accounting { balance: f64::NAN, penetration: 0.0 }.refusal().is_some());
    }
}
