//! One adaptive mesh for a set of load cases.
//!
//! Cases of one problem are added, compared and enveloped node by node, so they must share a mesh. Refining each case on its own
//! error estimate would give each its own mesh; instead every case is solved on the same mesh and the mesh is refined where the
//! *envelope* of the error estimates of all cases is large: an element is as fine as the worst case needs.
//!
//! The estimates are made dimensionless before they are enveloped: case `k` has energy scale `s_k = hypot(eta_k, |sigma*|_k)` and
//! contributes `eta_e / s_k` per element, so a case with a hundred times the load does not outvote the others and multiplying
//! every load by a factor changes nothing. The envelope's relative error is then the usual `eta / hypot(eta, |sigma*|)`, which for
//! one case is that case's own relative error. The acceptance rule of a pass is the kernel's (`fea_core::adapt::refine`).

use crate::build::sketch_mesh;
use crate::problem::{AdaptMode, Problem};
use crate::solve::{adapt_options, analysis_mesh, apply_supports, build_loads, finish_solved, info, solve_mesh, solve_mesh_with_solution, Pass, PassInfo, Solved};
use crate::thermal::Study;
use fea_core::adapt::{refine, Pass as _};
use fea_core::recover::ZzEstimate;
use fea_core::{Mesh, Model, Solution};

/// Why a set of cases cannot share one adaptive mesh (so it is solved on one non-adaptive mesh), or `None`. Goal-oriented
/// adaptivity refines for the compliance of one load, and an elastic-plastic problem adapts on its own indicator: neither has an
/// error estimate that envelopes over cases.
pub fn common_adaptive_refusal(p: &Problem) -> Option<String> {
    if p.mesh.adapt_mode == AdaptMode::GoalOriented {
        return Some("goal-oriented adaptivity refines for the compliance of one load, not for a set of cases".into());
    }
    if p.any_plastic() {
        return Some("an elastic-plastic material adapts on its own plastic indicator, which does not envelope over cases".into());
    }
    None
}

/// Every case solved on the common adaptive mesh.
pub(crate) struct AdaptiveCases {
    /// One result (or the reason there is none) per case.
    pub solved: Vec<Result<Solved, String>>,
    /// The common mesh, when at least one case solved on it.
    pub mesh: Option<Mesh>,
    /// What the run did, for the set's notes.
    pub note: String,
}

/// The cases of one adaptive pass: a result per case, and the envelope of their error estimates (what the kernel's driver sees).
struct SetPass {
    mesh: Mesh,
    passes: Vec<Result<Pass, String>>,
    zz: ZzEstimate,
}

impl SetPass {
    /// `failed[k]` is why case `k` did not solve on the first mesh, if it did not.
    fn new(mesh: Mesh, passes: Vec<Result<Pass, String>>, failed: &[Option<String>]) -> Self {
        let zz = envelope_zz(&passes, failed);
        Self { mesh, passes, zz }
    }
}

impl fea_core::adapt::Pass for SetPass {
    fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    fn zz(&self) -> &ZzEstimate {
        &self.zz
    }
}

fn nan_zz() -> ZzEstimate {
    ZzEstimate { eta: Vec::new(), total: f64::NAN, norm: f64::NAN }
}

/// The envelope of the cases' error estimates. A case that solved on the first mesh but not on this one makes it `NaN`, so the
/// driver rejects the pass: a refinement must not lose a case. A case that never solved (`failed`) takes no part.
fn envelope_zz(passes: &[Result<Pass, String>], failed: &[Option<String>]) -> ZzEstimate {
    let mut zzs = Vec::new();
    for (pass, failed) in passes.iter().zip(failed) {
        match (pass, failed) {
            (Ok(pass), _) => zzs.push(pass.zz()),
            (Err(_), None) => return nan_zz(),
            (Err(_), Some(_)) => {}
        }
    }
    envelope(&zzs)
}

/// The envelope of dimensionless error estimates: element `e` has `max_k eta_k[e] / s_k` with `s_k = hypot(total_k, norm_k)`, the
/// total is their root sum of squares and the norm the smallest `norm_k / s_k`. A case with no energy (no loads) takes no part.
fn envelope(zzs: &[&ZzEstimate]) -> ZzEstimate {
    let mut eta: Vec<f64> = Vec::new();
    let mut norm = f64::INFINITY;
    let n_elems = zzs.first().map_or(0, |z| z.eta.len());
    for z in zzs {
        let s = z.total.hypot(z.norm);
        if !s.is_finite() || z.relative().is_nan() {
            return nan_zz();
        }
        if s == 0.0 {
            continue;
        }
        if eta.is_empty() {
            eta = vec![0.0; z.eta.len()];
        }
        if eta.len() != z.eta.len() {
            return nan_zz();
        }
        for (a, b) in eta.iter_mut().zip(&z.eta) {
            *a = a.max(b / s);
        }
        norm = norm.min(z.norm / s);
    }
    if eta.is_empty() {
        // no case carries any energy: nothing to refine for
        return ZzEstimate { eta: vec![0.0; n_elems], total: 0.0, norm: 0.0 };
    }
    let total = eta.iter().map(|e| e * e).sum::<f64>().sqrt();
    ZzEstimate { eta, total, norm }
}

/// Reuse one direct factorization only when every case has the same constraints and a linear structural model. Any refusal
/// returns to the usual independent path, which preserves each case's own error and solver fallback.
fn batch_solutions(cases: &[Problem], mesh: &Mesh) -> Option<Vec<Solution>> {
    // A 3D Auto solve may choose PCG/AMG, so do not replace that strategy with direct factorization.
    if mesh.dim() != 2 || cases.is_empty() || cases.iter().any(|q| q.study != Study::Structural || q.any_plastic() || !q.bushings.is_empty() || !q.contacts.is_empty() || !q.fasteners.is_empty() || !q.ties.is_empty()) {
        return None;
    }
    let mut common = None;
    let mut loads = Vec::with_capacity(cases.len());
    for q in cases {
        let bc = apply_supports(mesh, &q.supports).ok()?;
        match &common {
            None => common = Some(bc),
            Some(first) if first.fixed == bc.fixed && first.value == bc.value => {}
            Some(_) => return None,
        }
        let mut m = mesh.clone();
        loads.push(build_loads(&mut m, q).ok()?);
    }
    Model::new(mesh.clone()).ok()?.solve_static_many(&loads, &common?).ok()
}

/// Solve `n_cases` load cases of `base` (case `k` is `base` with `active_case = k`) on one mesh, refined on the envelope of
/// their error estimates for up to `base.mesh.adapt_passes` passes. `step(k, total, name)` is called before each solve and may
/// stop the run; `observe` is the stage observer. A case that cannot be solved keeps its reason and the others still solve.
/// `import_text` is the content of an imported mesh.
pub(crate) fn solve_cases_adaptive(
    base: &Problem,
    n_cases: usize,
    total: usize,
    import_text: Option<&str>,
    step: &dyn Fn(usize, usize, &str) -> Result<(), String>,
    observe: &dyn Fn(&'static str) -> Result<(), String>,
) -> Result<AdaptiveCases, String> {
    let qs: Vec<Problem> = (0..n_cases)
        .map(|k| {
            let mut q = base.clone();
            q.active_case = k;
            q
        })
        .collect();
    let resolved: Vec<Problem> = qs.iter().map(Problem::resolved).collect();
    let names: Vec<String> = (0..n_cases).map(|k| base.cases.get(k).map_or_else(|| base.name.clone(), |c| c.name.clone())).collect();
    let failures = |why: &dyn Fn(usize) -> String| AdaptiveCases { solved: (0..n_cases).map(|k| Err(why(k))).collect(), mesh: None, note: String::new() };

    let valid: Vec<Result<(), String>> = resolved.iter().map(Problem::validate).collect();
    let Some(lead) = valid.iter().position(Result::is_ok) else {
        // every case is invalid: each says why
        for k in 0..n_cases {
            step(k, total, &names[k])?;
        }
        return Ok(failures(&|k| valid[k].clone().err().unwrap_or_default()));
    };
    observe("Generating analysis mesh")?;
    let mut mesh_notes = Vec::new();
    let first_mesh = match analysis_mesh(&resolved[lead], import_text, &mut mesh_notes) {
        Ok(m) => m,
        Err(why) => return Ok(failures(&|_| why.clone())),
    };

    // first pass: every valid case on the first mesh
    observe("Assembling and solving equilibrium")?;
    let mut batch = valid.iter().all(Result::is_ok).then(|| batch_solutions(&resolved, &first_mesh)).flatten().map(Vec::into_iter);
    let mut first = Vec::with_capacity(n_cases);
    for k in 0..n_cases {
        step(k, total, &names[k])?;
        first.push(match &valid[k] {
            Err(why) => Err(why.clone()),
            Ok(()) => {
                observe("Assembling and solving equilibrium")?;
                solve_mesh_with_solution(&resolved[k], first_mesh.clone(), batch.as_mut().and_then(Iterator::next))
            }
        });
    }
    // a case that cannot solve on the first mesh stays out of the refinement with its reason
    let failed: Vec<Option<String>> = first.iter().map(|r| r.as_ref().err().cloned()).collect();
    if failed.iter().all(Option::is_some) {
        return Ok(failures(&|k| failed[k].clone().unwrap_or_default()));
    }

    let mut histories: Vec<Vec<PassInfo>> = vec![Vec::new(); n_cases];
    let opt = adapt_options(&resolved[lead]);
    let best = refine(
        SetPass::new(first_mesh, first, &failed),
        base.mesh.adapt_passes as usize,
        base.mesh.element.is_quad(),
        &opt,
        |field| {
            let mesh = sketch_mesh(&resolved[lead], Some(field))?;
            observe("Assembling and solving equilibrium")?;
            let mut batch = failed.iter().all(Option::is_none).then(|| batch_solutions(&resolved, &mesh)).flatten().map(Vec::into_iter);
            let mut passes = Vec::with_capacity(n_cases);
            for k in 0..n_cases {
                passes.push(match &failed[k] {
                    Some(why) => Err(why.clone()),
                    None => {
                        step(k, total, &format!("{}, refinement", names[k]))?;
                        observe("Assembling and solving equilibrium")?;
                        solve_mesh_with_solution(&resolved[k], mesh.clone(), batch.as_mut().and_then(Iterator::next))
                    }
                });
            }
            Ok(SetPass::new(mesh, passes, &failed))
        },
        |set| {
            for (k, pass) in set.passes.iter().enumerate() {
                if let Ok(pass) = pass {
                    histories[k].push(info(pass));
                }
            }
        },
    )?;

    let mesh = best.mesh().clone();
    let (nodes, passes) = (mesh.nodes.len(), histories.iter().map(Vec::len).max().unwrap_or(1).saturating_sub(1));
    let solved = best
        .passes
        .into_iter()
        .zip(&qs)
        .zip(&resolved)
        .zip(histories)
        .map(|(((pass, q), r), history)| {
            pass.map(|pass| {
                let mut s = finish_solved(r, pass, history, mesh_notes.clone());
                s.problem = q.clone();
                s
            })
        })
        .collect();
    let note = if base.mesh.adapt_passes == 0 { String::new() } else { format!("Adaptive refinement follows the envelope of the error estimates of all {n_cases} cases: one common mesh of {nodes} nodes after {passes} refinement passes.") };
    Ok(AdaptiveCases { solved, mesh: Some(mesh), note })
}

/// Solve `q` (a problem with cases, `q.active_case` the one to solve) on `mesh` without refining: how a combination that cannot be
/// superposed (contact, ...) is solved on the common mesh of the set.
pub fn solve_on_mesh(q: &Problem, mesh: &Mesh) -> Result<Solved, String> {
    let r = q.resolved();
    r.validate()?;
    let pass = solve_mesh(&r, mesh.clone())?;
    let history = vec![info(&pass)];
    let mut s = finish_solved(&r, pass, history, Vec::new());
    s.problem = q.clone();
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zz(eta: &[f64], norm: f64) -> ZzEstimate {
        ZzEstimate { eta: eta.to_vec(), total: eta.iter().map(|e| e * e).sum::<f64>().sqrt(), norm }
    }

    fn scaled(z: &ZzEstimate, k: f64) -> ZzEstimate {
        ZzEstimate { eta: z.eta.iter().map(|e| e * k).collect(), total: z.total * k, norm: z.norm * k }
    }

    fn same(a: &ZzEstimate, b: &ZzEstimate) {
        assert_eq!(a.eta.len(), b.eta.len());
        for (x, y) in a.eta.iter().zip(&b.eta) {
            assert!((x - y).abs() <= 1e-12 * x.abs().max(y.abs()), "{x} against {y}");
        }
        assert!((a.relative() - b.relative()).abs() <= 1e-12);
    }

    #[test]
    fn one_case_is_its_own_relative_error() {
        let z = zz(&[0.3, 0.1, 0.7], 5.0);
        let env = envelope(&[&z]);
        assert!((env.relative() - z.relative()).abs() < 1e-14, "{} against {}", env.relative(), z.relative());
    }

    #[test]
    fn the_size_of_a_load_changes_nothing() {
        let (a, b) = (zz(&[0.3, 0.1, 0.7], 5.0), zz(&[0.9, 0.2, 0.1], 7.0));
        let want = envelope(&[&a, &b]);
        // a case a hundred times heavier, every load times 1e6, the cases scaled differently
        same(&want, &envelope(&[&scaled(&a, 100.0), &b]));
        same(&want, &envelope(&[&scaled(&a, 1e6), &scaled(&b, 1e6)]));
        same(&want, &envelope(&[&scaled(&a, 1e-6), &scaled(&b, 1e-3)]));
    }

    #[test]
    fn each_element_takes_the_worst_case_and_a_case_without_energy_takes_no_part() {
        let (a, b, none) = (zz(&[1.0, 0.0], 3.0), zz(&[0.0, 1.0], 3.0), zz(&[0.0, 0.0], 0.0));
        let env = envelope(&[&a, &none, &b]);
        let (sa, sb) = (a.total.hypot(a.norm), b.total.hypot(b.norm));
        assert_eq!(env.eta, vec![1.0 / sa, 1.0 / sb]);
        same(&envelope(&[&a, &b]), &env);
        // no energy at all: nothing to refine for
        let zero = envelope(&[&none]);
        assert_eq!((zero.eta.as_slice(), zero.total, zero.relative()), (&[0.0, 0.0][..], 0.0, 0.0));
    }

    #[test]
    fn a_refinement_where_every_case_fails_still_has_a_mesh_to_reject() {
        let mesh = Mesh::new(fea_core::Physics::PlaneStress { thickness: 1.0 });
        let pass = SetPass::new(mesh, vec![Err("candidate failed".into())], &[None]);
        assert_eq!(pass.mesh().n_dofs(), 0);
        assert!(pass.zz().relative().is_nan());
    }

    #[test]
    fn linear_cases_share_one_factorization() {
        let mut p = crate::templates::templates().remove(0).1;
        p.add_case("Second");
        let cases: Vec<_> = (0..p.cases.len()).map(|k| { let mut q = p.clone(); q.active_case = k; q.resolved() }).collect();
        let mesh = analysis_mesh(&cases[0], None, &mut Vec::new()).unwrap();
        let solved = batch_solutions(&cases, &mesh).unwrap();
        assert_eq!(solved.len(), 2);
        assert!(solved[0].timings.factor_ms > 0.0);
        assert_eq!(solved[1].timings.factor_ms, 0.0);
        p.cases[1].set_support(0, false);
        let changed: Vec<_> = (0..p.cases.len()).map(|k| { let mut q = p.clone(); q.active_case = k; q.resolved() }).collect();
        assert!(batch_solutions(&changed, &mesh).is_none());
    }

    #[test]
    fn nonfinite_case_estimate_cannot_disappear_from_the_envelope() {
        let finite = zz(&[0.1, 0.2], 1.0);
        let nonfinite = zz(&[f64::NAN, 0.0], 1.0);
        assert!(envelope(&[&finite, &nonfinite]).relative().is_nan());
    }
}
