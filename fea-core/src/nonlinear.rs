//! Nonlinear static analysis: J2 plasticity in small or finite strain (`material.rs`), Newton
//! iterations with the consistent tangent, load or displacement control with automatic step cutting,
//! optional post-hoc line search, and Crisfield cylindrical arc-length control for limit points.
//!
//! The internal force and tangent of an element come from one displacement-gradient formulation
//! for every analysis type: `H_mJ = sum_a u_{a,m} dN_a/dX_J` (plus the hoop entry `u_r / r` for
//! axisymmetry), a material update `S(H)`, `f_{a,i} = int S_iJ dN_a/dX_J` and
//! `K_{(a,i),(b,k)} = int (dH/du_ai) : dS/dH : (dH/du_bk)`; `S` is the Cauchy stress (small strain)
//! or the first Piola-Kirchhoff stress (finite strain, total Lagrangian on the reference mesh).
//! Elastic blocks of a nonlinear model reuse the optimised linear element kernels.
//!
//! Loads are conservative ("dead"): point forces, tractions, pressure and body forces keep their
//! reference-configuration values; `Control::Load` scales loads *and* prescribed displacements
//! together with the load factor `lambda`.

#![allow(clippy::needless_range_loop)] // index-parallel numeric kernels read clearer as loops

use crate::analysis::Model;
use crate::assembly::{debug_assert_colouring, with_scratch, BlockMatrix, Pattern, Scratch, Shared, NO_BLOCK};
use crate::contact::{ContactSet, ContactSpec, ContactStats, CpState, ExtraOut, Master};
use crate::element::MAX_NODES;
use crate::kernel::{self, Work};
use crate::linear::{Dirichlet, Ordering, Reduced};
use crate::loads::{self, Loads};
use crate::material::*;
use crate::mesh::{Block, Mesh, Physics};
use rayon::prelude::*;
use crate::report::{EventKind, Profile, SolveEvent};
use std::cell::{Cell, RefCell};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

/// Material state of every Gauss point (empty for elastic blocks).
#[derive(Clone, Debug)]
pub struct NlState {
    /// Per mesh block, `element * ngp + g`.
    pub gp: Vec<Vec<GpState>>,
    /// Per contact interface, per slave Gauss point (empty without contact).
    pub contact: Vec<Vec<CpState>>,
    /// Free rigid-body translations (the extra unknowns of force-controlled rigid masters).
    pub rigid_q: Vec<f64>,
}

impl NlState {
    /// Virgin state: no plastic strain.
    pub fn new(mesh: &Mesh) -> Self {
        Self { gp: mesh.blocks.iter().map(|b| b.plasticity.map_or(Vec::new(), |j| vec![j.initial_state(); b.n_elems() * b.kind.table().ngp])).collect(), contact: Vec::new(), rigid_q: Vec::new() }
    }

    /// Largest equivalent plastic strain anywhere.
    pub fn max_ep(&self) -> f64 {
        self.gp.iter().flatten().fold(0.0f64, |m, s| m.max(s[6]))
    }

    /// Fraction of the plastic blocks' Gauss points with any plastic strain.
    pub fn plastic_fraction(&self) -> f64 {
        let (mut n, mut yielded) = (0usize, 0usize);
        for g in self.gp.iter().flatten() {
            n += 1;
            yielded += usize::from(g[6] > 0.0);
        }
        if n == 0 { 0.0 } else { yielded as f64 / n as f64 }
    }

    /// Equivalent plastic strain at every Gauss point of every plastic block with its reference position.
    pub fn gauss_ep(&self, mesh: &Mesh) -> Vec<([f64; 3], f64)> {
        let mut out = Vec::new();
        for (b, blk) in mesh.blocks.iter().enumerate() {
            if self.gp[b].is_empty() {
                continue;
            }
            let t = blk.kind.table();
            for e in 0..blk.n_elems() {
                for g in 0..t.ngp {
                    let n = t.n_at(g);
                    let mut x = [0.0; 3];
                    for (a, &nd) in blk.elem(e).iter().enumerate() {
                        for i in 0..3 {
                            x[i] += n[a] * mesh.nodes[nd][i];
                        }
                    }
                    out.push((x, self.gp[b][e * t.ngp + g][6]));
                }
            }
        }
        out
    }
}

/// `K += w * sum_gp (dH/du_a)^T A (dH/du_b)` for any dimension (and the axisymmetric hoop entry): `A` is the
/// 9 x 9 `dS/dH` tangent, `dH/du` a 9-vector per dof. A dof `(a, i)` moves only the entries `H_ij`, `j < d`, of row `i` (and the
/// hoop entry `H_22` for the radial dof of an axisymmetric element): at most `d` or `d + 1` of the 9 entries, so the products
/// run over those columns and rows only. The skipped terms are exact zeros, so the sums are those of the full 9-term form in
/// the same order.
#[allow(clippy::too_many_arguments)]
fn accumulate_tangent_generic(k: &mut [f64], nn: usize, d: usize, nd: usize, gr: &[f64], nsh: &[f64], radius: f64, axisym: bool, tangent: &[[f64; 9]; 9], w: f64) {
    // The nonzero entries of dH/du of every dof, ascending in the entry index: (entry, value), at most d + 1 of them.
    let mut nz = [[(0usize, 0.0f64); 4]; 3 * MAX_NODES];
    let mut cnt = [0usize; 3 * MAX_NODES];
    for a in 0..nn {
        for i in 0..d {
            let dof = a * d + i;
            for jj in 0..d {
                nz[dof][cnt[dof]] = (3 * i + jj, gr[a * d + jj]);
                cnt[dof] += 1;
            }
            if axisym && i == 0 {
                nz[dof][cnt[dof]] = (8, nsh[a] / radius);
                cnt[dof] += 1;
            }
        }
    }
    // The rows of A any dof reads: the union of the entry sets (for d = 2: 0, 1, 3, 4 and the hoop entry 8).
    let mut rows = [false; 9];
    for i in 0..d {
        for jj in 0..d {
            rows[3 * i + jj] = true;
        }
    }
    rows[8] |= axisym;
    let mut ab = [[0.0f64; 9]; 3 * MAX_NODES];
    for b in 0..nd {
        for r in (0..9).filter(|&r| rows[r]) {
            ab[b][r] = nz[b][..cnt[b]].iter().map(|&(c, v)| tangent[r][c] * v).sum();
        }
    }
    for a in 0..nd {
        for b in 0..nd {
            k[a * nd + b] += w * nz[a][..cnt[a]].iter().map(|&(r, v)| v * ab[b][r]).sum::<f64>();
        }
    }
}

/// The same for a 2D non-axisymmetric element, using that only `H_ij` with `i, j < 2` matter and that dof
/// `(a, i)` moves only row `i` of `H` (about 5 times fewer operations than the generic form):
/// `K[(a,i),(b,k)] += w * sum_{j,l} g_a[j] A[(i,j),(k,l)] g_b[l]`.
fn accumulate_tangent_2d(k: &mut [f64], nn: usize, gr: &[f64], tangent: &[[f64; 9]; 9], w: f64) {
    let nd = 2 * nn;
    // t[a][i][kk][l] = sum_j g_a[j] A[(i,j),(kk,l)]
    let mut t = [[[[0.0f64; 2]; 2]; 2]; MAX_NODES];
    for a in 0..nn {
        let (g0, g1) = (gr[a * 2], gr[a * 2 + 1]);
        for i in 0..2 {
            for kk in 0..2 {
                for l in 0..2 {
                    t[a][i][kk][l] = g0 * tangent[3 * i][3 * kk + l] + g1 * tangent[3 * i + 1][3 * kk + l];
                }
            }
        }
    }
    for a in 0..nn {
        for b in 0..nn {
            let (g0, g1) = (gr[b * 2], gr[b * 2 + 1]);
            for i in 0..2 {
                for kk in 0..2 {
                    k[(a * 2 + i) * nd + b * 2 + kk] += w * (t[a][i][kk][0] * g0 + t[a][i][kk][1] * g1);
                }
            }
        }
    }
}

/// The constitutive update of one plastic Gauss point from its displacement gradient `h` (the hoop entry already set for
/// axisymmetry) and its state at the start of the step: the single authoritative path of the element kernel and of every
/// stress read-out of a nonlinear state.
fn plastic_update_at(blk: &Block, j2: &J2, mo: Moduli, plane_stress: bool, h: &M3, old: &GpState, want_tangent: bool) -> Result<Update, String> {
    Ok(if j2.large_strain {
        let mut f = *h;
        for (i, row) in f.iter_mut().enumerate() {
            row[i] += 1.0;
        }
        if j2.neo_hookean {
            neo_hookean_update(mo, h, old)
        } else if plane_stress {
            finite_strain_plane_stress(mo, &j2.law, &f, old, 1.0 - blk.material.nu / (1.0 - blk.material.nu) * (h[0][0] + h[1][1])).map(|r| r.0)
        } else {
            finite_strain_update_with(mo, &j2.law, &f, old, want_tangent)
        }
        .ok_or_else(|| "material state failed (inverted element or non-positive stretch)".to_string())?
    } else {
        let eps: M3 = std::array::from_fn(|i| std::array::from_fn(|j| 0.5 * (h[i][j] + h[j][i])));
        match (&blk.material.aniso, plane_stress) {
            (Some(an), true) => small_strain_plane_stress_aniso(&an.d, &j2.law, &eps, old).0,
            (Some(an), false) => small_strain_update_aniso(&an.d, &j2.law, &eps, old),
            (None, true) => small_strain_plane_stress(mo, &j2.law, &eps, old).0,
            (None, false) => small_strain_update(mo, &j2.law, &eps, old),
        }
    })
}


/// Stress (library order `xx, yy, zz, xy, yz, zx`) of a small-strain plastic point at natural coordinates `xi` of an element, from
/// the element displacements `ue` and the material state `old` at the start of the step. The return map is evaluated at `xi`
/// with that state (for a point that is not a Gauss point the state is the caller's choice, e.g. the nearest Gauss point's).
pub(crate) fn plastic_stress_at(blk: &Block, physics: Physics, xyz: &[[f64; 3]], ue: &[f64], xi: [f64; 3], old: &GpState) -> Result<([f64; 6], GpState), String> {
    let j2 = blk.plasticity.ok_or("not a plastic block")?;
    if j2.large_strain {
        return Err("the stress read-out of a finite-strain state is the first Piola-Kirchhoff stress, which this read-out does not provide".into());
    }
    let kind = blk.kind;
    let (nn, d) = (kind.n_nodes(), kind.dim());
    let (n, dn) = kind.shape(xi);
    let mut jac = [[0.0f64; 3]; 3];
    for a in 0..nn {
        for i in 0..d {
            for k in 0..d {
                jac[i][k] += xyz[a][i] * dn[a][k];
            }
        }
    }
    let inv = crate::material::inverse(&{
        let mut m = jac;
        for (i, row) in m.iter_mut().enumerate().skip(d) {
            row[i] = 1.0;
        }
        m
    })
    .ok_or("degenerate element in the stress read-out")?;
    // grad_i = sum_k inv[k][i] dN/dxi_k
    let mut h = [[0.0f64; 3]; 3];
    for a in 0..nn {
        for i in 0..d {
            for k in 0..d {
                let g: f64 = (0..d).map(|m| inv[m][k] * dn[a][m]).sum();
                h[i][k] += ue[a * d + i] * g;
            }
        }
    }
    if matches!(physics, Physics::Axisymmetric) {
        let r: f64 = (0..nn).map(|a| n[a] * xyz[a][0]).sum();
        let ur: f64 = (0..nn).map(|a| n[a] * ue[a * 2]).sum();
        h[2][2] = if r > 1e-12 { ur / r } else { h[0][0] };
    }
    let mo = Moduli::new(blk.material.e, blk.material.nu);
    let up = plastic_update_at(blk, &j2, mo, matches!(physics, Physics::PlaneStress { .. }), &h, old, false)?;
    let s = &up.stress;
    Ok(([s[0][0], s[1][1], s[2][2], s[0][1], s[1][2], s[2][0]], up.state))
}

/// The element tangents of one solve that do not change with the displacements: those of a small-strain elastic block and those of a
/// small-strain plastic element whose every Gauss point is elastic (its tangent is the elastic matrix, the same bit for bit at every
/// Gauss point and every load level). Built lazily, element by element, the first time one is needed, and only for the length of one
/// solve (the mesh is fixed meanwhile). Reusing one is what recomputing it would give, so a solve with the cache equals one without it
/// to the last bit; `a_cached_elastic_tangent_changes_nothing` proves it.
pub(crate) struct ElasticCache {
    slots: Vec<Vec<OnceLock<Box<[f64]>>>>,
}

impl ElasticCache {
    pub(crate) fn new(mesh: &Mesh) -> Self {
        Self { slots: mesh.blocks.iter().map(|b| (0..b.n_elems()).map(|_| OnceLock::new()).collect()).collect() }
    }

    fn slot(&self, block: usize, elem: usize) -> Option<&OnceLock<Box<[f64]>>> {
        self.slots.get(block).and_then(|b| b.get(elem))
    }
}

/// Element internal force `fe` and tangent `ke` (`(a*d+i, b*d+k)`, row major) of one plastic element.
#[allow(clippy::too_many_arguments)] // a hot kernel: every input is a distinct piece of element data
fn plastic_element(blk: &Block, physics: Physics, xyz: &[[f64; 3]], ue: &[f64], old: &[GpState], new: &mut [GpState], work: &mut Work, ups: &mut Vec<Update>, slot: Option<&OnceLock<Box<[f64]>>>, fe: &mut [f64], ke: Option<&mut [f64]>) -> Result<(), String> {
    let j2 = blk.plasticity.expect("plastic block");
    let kind = blk.kind;
    let t = kind.table();
    let (nn, d, ngp) = (t.nn, t.dim, t.ngp);
    let nd = nn * d;
    kernel::geometry(kind, physics, xyz, work).map_err(|e| e.to_string())?;
    let mo = Moduli::new(blk.material.e, blk.material.nu);
    let axisym = matches!(physics, Physics::Axisymmetric);
    let plane_stress = matches!(physics, Physics::PlaneStress { .. });
    fe[..nd].fill(0.0);
    let mut ke = ke;
    ups.clear();
    // Every Gauss point's tangent equal to the elastic one, bit for bit: the element tangent is then the elastic matrix, which does not
    // depend on the displacements. (The state being unchanged would not do: a point just past yield whose plastic increment rounds
    // to zero keeps its state and has the plastic tangent.)
    let elastic_tangent = match slot.filter(|_| ke.is_some() && !j2.large_strain) {
        Some(_) => Some(plastic_update_at(blk, &j2, mo, plane_stress, &[[0.0; 3]; 3], &j2.initial_state(), true)?.tangent),
        None => None,
    };
    let mut all_elastic = elastic_tangent.is_some();
    for g in 0..ngp {
        let gr = &work.grad[g * nn * d..(g + 1) * nn * d];
        let nsh = t.n_at(g);
        let mut h = [[0.0f64; 3]; 3];
        for a in 0..nn {
            for i in 0..d {
                for k in 0..d {
                    h[i][k] += ue[a * d + i] * gr[a * d + k];
                }
            }
        }
        let radius = work.radius[g];
        if axisym {
            let ur: f64 = (0..nn).map(|a| nsh[a] * ue[a * 2]).sum();
            h[2][2] = ur / radius;
        }
        let up = plastic_update_at(blk, &j2, mo, plane_stress, &h, &old[g], ke.is_some())?;
        new[g] = up.state;
        all_elastic = all_elastic && elastic_tangent.as_ref().is_some_and(|t| *t == up.tangent);
        let (s, w) = (&up.stress, work.wdet[g]);
        for a in 0..nn {
            for i in 0..d {
                let mut fi = 0.0;
                for k in 0..d {
                    fi += s[i][k] * gr[a * d + k];
                }
                if axisym && i == 0 {
                    fi += s[2][2] * nsh[a] / radius;
                }
                fe[a * d + i] += w * fi;
            }
        }
        if ke.is_some() {
            ups.push(up);
        }
    }
    if let Some(k) = ke.as_deref_mut() {
        let slot = slot.filter(|_| all_elastic);
        if let Some(cached) = slot.and_then(|s| s.get()) {
            k[..nd * nd].copy_from_slice(cached);
            return Ok(());
        }
        k[..nd * nd].fill(0.0);
        for (g, up) in ups.iter().enumerate() {
            let gr = &work.grad[g * nn * d..(g + 1) * nn * d];
            let (nsh, radius, w) = (t.n_at(g), work.radius[g], work.wdet[g]);
            if d == 2 && !axisym {
                accumulate_tangent_2d(k, nn, gr, &up.tangent, w);
            } else {
                accumulate_tangent_generic(k, nn, d, nd, gr, nsh, radius, axisym, &up.tangent, w);
            }
        }
        if let Some(slot) = slot {
            let _ = slot.set(k[..nd * nd].to_vec().into_boxed_slice());
        }
    }
    Ok(())
}

/// Assemble the internal force vector (and the tangent if `want_k`) at displacements `u` from the
/// committed state `old`; the updated trial state goes to `new`.
pub(crate) fn assemble_nl(mesh: &Mesh, pat: &Pattern, u: &[f64], old: &NlState, new: &mut NlState, want_k: bool) -> Result<(Vec<f64>, Option<BlockMatrix>), String> {
    assemble_nl_cached(mesh, pat, u, old, new, want_k, None)
}

/// [`assemble_nl`] reusing the element tangents of `cache` that do not change within a solve (`ElasticCache`).
pub(crate) fn assemble_nl_cached(mesh: &Mesh, pat: &Pattern, u: &[f64], old: &NlState, new: &mut NlState, want_k: bool, cache: Option<&ElasticCache>) -> Result<(Vec<f64>, Option<BlockMatrix>), String> {
    let d = pat.d;
    let dd = d * d;
    // The force vector below is indexed with the pattern's block size.
    if pat.d != mesh.dim() {
        return Err(format!("pattern block size {} does not match the {}D mesh", pat.d, mesh.dim()));
    }
    // The element loop below writes `new.gp` through raw pointers: every plastic block's state must span its elements.
    for (bi, blk) in mesh.blocks.iter().enumerate() {
        let need = if blk.plasticity.is_some() { blk.n_elems() * blk.kind.table().ngp } else { 0 };
        if new.gp.get(bi).map_or(0, Vec::len) < need || old.gp.get(bi).map_or(0, Vec::len) < need {
            return Err(format!("block {bi}: Gauss-point state shorter than the {need} points of its elements"));
        }
    }
    debug_assert_colouring(mesh, pat);
    let mut f = vec![0.0; mesh.n_dofs()];
    let mut k = want_k.then(|| BlockMatrix::zeros(pat));
    let kptr = Shared(k.as_mut().map_or(std::ptr::null_mut(), |m| m.vals.as_mut_ptr()));
    let fptr = Shared(f.as_mut_ptr());
    let sptr: Vec<Shared<GpState>> = new.gp.iter_mut().map(|v| Shared(v.as_mut_ptr())).collect();
    let (kptr, fptr, sptr) = (&kptr, &fptr, &sptr);
    for class in &pat.colors {
        class.par_iter().try_for_each(|&(bi, e)| -> Result<(), String> {
            with_scratch(|Scratch { work, xyz, ue, fe, ke, kk, ups, .. }| -> Result<(), String> {
                let blk = &mesh.blocks[bi as usize];
                let nn = blk.kind.n_nodes();
                let nd = nn * d;
                let conn = blk.elem(e as usize);
                for (a, &nd_) in conn.iter().enumerate() {
                    xyz[a] = mesh.nodes[nd_];
                    for i in 0..d {
                        ue[a * d + i] = u[nd_ * d + i];
                    }
                }
                if blk.plasticity.is_some() {
                    let ngp = blk.kind.table().ngp;
                    let base = e as usize * ngp;
                    // SAFETY: elements of a colour touch disjoint state ranges, nodes and blocks.
                    let new_s = unsafe { std::slice::from_raw_parts_mut(sptr[bi as usize].0.add(base), ngp) };
                    plastic_element(blk, mesh.physics, &xyz[..nn], &ue[..nd], &old.gp[bi as usize][base..base + ngp], new_s, work, ups, cache.and_then(|c| c.slot(bi as usize, e as usize)), fe, if want_k { Some(&mut ke[..nd * nd]) } else { None })?;
                } else if let Some(cached) = cache.and_then(|c| c.slot(bi as usize, e as usize)).filter(|_| want_k).and_then(|s| s.get()) {
                    // The tangent of an elastic block does not change: `fe = ke ue`, summed in the order of the loop below.
                    ke[..nd * nd].copy_from_slice(cached);
                    for r in 0..nd {
                        let mut s = 0.0;
                        for c in 0..nd {
                            s += cached[r * nd + c] * ue[c];
                        }
                        fe[r] = s;
                    }
                } else {
                    let layout = kernel::stiffness_fast(blk.kind, mesh.physics, &blk.material, &xyz[..nn], work, kk).map_err(|e| e.to_string())?;
                    for a in 0..nn {
                        for i in 0..d {
                            let mut s = 0.0;
                            for b in 0..nn {
                                for j in 0..d {
                                    let v = kernel::entry(layout, kk, nn, d, a, b, i, j);
                                    s += v * ue[b * d + j];
                                    if want_k {
                                        ke[(a * d + i) * nd + b * d + j] = v;
                                    }
                                }
                            }
                            fe[a * d + i] = s;
                        }
                    }
                    if want_k {
                        if let Some(slot) = cache.and_then(|c| c.slot(bi as usize, e as usize)) {
                            let _ = slot.set(ke[..nd * nd].to_vec().into_boxed_slice());
                        }
                    }
                }
                // SAFETY: colour classes share no node, so the force entries and matrix blocks written are disjoint.
                unsafe {
                    for (a, &nd_) in conn.iter().enumerate() {
                        for i in 0..d {
                            *fptr.0.add(nd_ * d + i) += fe[a * d + i];
                        }
                    }
                    if want_k {
                        let map = &pat.scatter[bi as usize][e as usize * nn * nn..(e as usize + 1) * nn * nn];
                        for a in 0..nn {
                            for b in 0..nn {
                                let pos = map[a * nn + b];
                                if pos == NO_BLOCK {
                                    continue;
                                }
                                let dst = kptr.0.add(pos as usize * dd);
                                for i in 0..d {
                                    for j in 0..d {
                                        *dst.add(i * d + j) += ke[(a * d + i) * nd + b * d + j];
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(())
            })
        })?;
    }
    Ok((f, k))
}

/// Benchmark entry point to the assembly (internal force and tangent at displacements `u`).
#[doc(hidden)]
pub fn assemble_nl_public(mesh: &Mesh, pat: &Pattern, u: &[f64], old: &NlState, new: &mut NlState, want_k: bool) -> Result<(Vec<f64>, Option<BlockMatrix>), String> {
    assemble_nl(mesh, pat, u, old, new, want_k)
}

// ------------------------------------------------------------------ driver

/// How many times a contact solve is repeated with doubled margins after a node pair fell outside the matrix pattern.
const MARGIN_RETRIES: usize = 4;

/// Krylov dimension of the GMRES solve that makes a frictional Newton step consistent (`refine_consistent`).
const REFINE_ITERS: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Control {
    /// Load factor (and prescribed displacements) from 0 to 1 in automatically cut steps.
    Load,
    /// Cylindrical arc-length (Crisfield) with step `ds` in displacement norm, until the load factor
    /// reaches `lambda_max` or `max_steps` steps have converged. Loads only (prescribed displacements
    /// must be zero).
    Arc { ds: f64, lambda_max: f64, max_steps: usize },
}

/// A cooperative stop for a long solve: a wall-clock deadline and/or a flag another thread raises. The solver checks it
/// at every Newton iteration and load step and returns the state it reached with `Stop::Interrupted`.
/// What a converged load step reports to a [`StepObserver`].
#[derive(Debug, Clone, Copy)]
pub struct StepEvent<'a> {
    /// Converged steps of this run so far (including this one).
    pub step: usize,
    pub lambda: f64,
    /// Norm of the force on the first contact master (the pin's pressing force), when there is contact.
    pub master_force: Option<f64>,
    pub factorisations: usize,
    /// The displacements at the end of this step and the material state at its start: with them
    /// [`Model::nl_gauss_stresses`] / [`crate::locate::Locator::nl_stress_at`] give the stresses of this step, so a caller can
    /// follow a stress measure along the load path (clone what it keeps; both are borrowed from the solver).
    pub u: &'a [f64],
    pub before: &'a NlState,
}

/// A callback invoked after every converged load step, on the solving thread (live progress for a long solve).
#[derive(Clone)]
pub struct StepObserver(pub std::sync::Arc<dyn for<'a> Fn(&StepEvent<'a>) + Send + Sync>);

impl std::fmt::Debug for StepObserver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StepObserver")
    }
}

/// A fixed-geometry failure measure evaluated after each converged step.
#[derive(Clone)]
pub struct FailureMonitor(pub std::sync::Arc<dyn Fn(&NlState) -> bool + Send + Sync>);

impl std::fmt::Debug for FailureMonitor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FailureMonitor")
    }
}

/// Newton iterations without a 3 % gain of the best residual after which a contact solve is called stagnated.
const STAGNATION_ITERATIONS: usize = 8;
/// Iterations in a row with less than a tenth of the residual taken off (a creep) before the near-contact stabiliser is dropped.
const CREEP_ITERATIONS: usize = 4;
/// Step cuts a stagnating load step gets under `stick_slip_guard`: halving the step released none of the stick-slip cycles
/// seen (a failing first attempt cost 59 s with all 12 cuts, 13 s with 3), and the caller has other attempts to try.
const STAGNATION_CUTS: usize = 3;
/// Default `NlOptions::max_cuts_total`: far above what a converging analysis needs (the Hill and fit proofs cut a few
/// dozen times), far below the run that cycles cut / short step / cut for hours.
pub const DEFAULT_MAX_CUTS_TOTAL: usize = 200;

/// Shortest step of the plastic-increment control (`NlOptions::ep_step`), as a fraction of the cap.
const EP_STEP_FLOOR: f64 = 64.0;
/// Iterations a solve gets on top of `max_iter` once its active set is held.
const HOLD_EXTRA_ITERATIONS: usize = 15;
/// Prefix of the Newton error of a stagnated solve (`Stop::NoConvergence` carries it).
pub const STAGNATED: &str = "stagnated";
#[derive(Debug, Clone, Default)]
pub struct Interrupt {
    pub deadline: Option<Instant>,
    pub cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl Interrupt {
    /// Why it fired, if it has: a cancel request or the deadline.
    pub fn reason(&self) -> Option<&'static str> {
        if self.cancel.as_ref().is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed)) {
            Some("cancelled")
        } else if self.deadline.is_some_and(|d| Instant::now() >= d) {
            Some("time budget used up")
        } else {
            None
        }
    }

    pub fn triggered(&self) -> bool {
        self.reason().is_some()
    }
}

#[derive(Debug, Clone)]
pub struct NlOptions {
    pub control: Control,
    /// Initial number of load steps to `lambda = 1` (load control).
    pub steps: usize,
    pub max_iter: usize,
    /// Convergence: free-dof residual norm relative to the larger of the external and internal force norms.
    pub tol: f64,
    /// Backtrack when a full Newton step increases the residual.
    pub line_search: bool,
    /// Step halvings allowed before giving up.
    pub max_cuts: usize,
    /// Step halvings allowed over the whole load-controlled analysis (`max_cuts` is per load step and resets after
    /// every accepted step, so a cut / short accepted step / cut cycle near a limit state would never end). Reaching it
    /// ends the run with `Stop::NoConvergence`. Default `DEFAULT_MAX_CUTS_TOTAL`.
    pub max_cuts_total: usize,
    /// Stop the analysis when the equivalent plastic strain anywhere reaches this.
    pub failure_ep: Option<f64>,
    /// Optional caller-defined failure measure on the converged material state.
    pub failure_monitor: Option<FailureMonitor>,
    /// Chord (modified) Newton: reuse one factorization of the tangent for up to this many
    /// iterations while the residual keeps falling by at least a factor of four per iteration
    /// (`0` = full Newton). The factorization dominates a 2D/3D iteration, the tangent assembly
    /// does not (docs/fea-core.md).
    pub chord_iters: usize,
    /// Contact: augmented-Lagrangian multiplier passes per load step (each a Newton solve).
    pub max_outer: usize,
    /// Contact: stop the passes when the multipliers change by less than this (relative to the peak pressure).
    pub outer_tol: f64,
    /// Displacement-driven contact: stop once the first master's force has flattened (flat for two steps
    /// in a row, or under 1.2 % gained over the last two, or falling): the limit load is on the curve.
    pub stop_on_plateau: bool,
    /// Displacement-driven contact: stop once the first master's force has fallen this fraction below its
    /// peak (`0` = off); how a hardening law's limit is read, since its curve never flattens.
    pub stop_on_fall: f64,
    /// Contact analyses: stop once the first master carries at least this force (norm), whatever the load factor.
    /// The stage that presses a body in by prescribed displacement until it carries a target load (`0` = off).
    pub stop_at_force: f64,
    /// Accept an iteration that used up `max_iter` with a residual below this fraction of the force scale
    /// (`0` = never): frictional contact can chatter between stick and slip without reaching the tight
    /// tolerance, and a load-travel curve does not need it.
    pub stall_tol: f64,
    /// Load control: the first step as a fraction of `1 / steps` (`1` = the regular step). A displacement-driven pin
    /// meets its stiffest transition at the first touch, and a step that fails there costs a full set of iterations
    /// before it is halved.
    pub first_step: f64,
    /// Load control: start each step's Newton iterations from the free displacements extrapolated linearly from the last
    /// accepted step (`u + du x ratio of the load-factor lengths`). For loads and rigid masters that move while every
    /// prescribed displacement is zero: nothing else predicts those. Ignored when a prescribed value is non-zero (the
    /// tangent predictor covers that), and the step after a cut starts from the converged displacements. It changes the
    /// starting point only, so a converged step satisfies the same tolerances. Off by default.
    pub secant_predictor: bool,
    /// Load control: largest rise of the peak equivalent plastic strain one step may add (`0` = off). A plastic path is
    /// integrated step by step, so its accuracy follows the plastic increment, not the Newton effort: a step that adds more
    /// is taken again with a shorter one (down to `1/64` of the cap `1 / steps`), and the step does not grow while the
    /// increment is above half of this. With it `steps` is only the cap, and a model that stays elastic (a plastic law whose
    /// yield stress is never reached) goes in cap-sized steps (measured: a 3D fit 62 s instead of 1258 s).
    pub ep_step: f64,
    /// Give up early on a deadline or a cancel request (`Stop::Interrupted`).
    pub interrupt: Interrupt,
    /// Frictional contact that cycles between stick and slip, or contact against a deformable master whose slave points
    /// flip between faces (the residual alternates or plateaus far above `tol`):
    /// (1) a Newton step that had to be backtracked sets the fraction of the next ones, which recovers by doubling;
    /// (2) 8 iterations without a 3 % gain of the best residual end the solve as stagnated: the lowest iterate is
    /// accepted when `stall_tol` allows it (counted in `NlSolution::stalled_solves`), else the solve fails at once
    /// (`STAGNATED`; the load step gets 3 cuts, not `max_cuts`). Off by default: callers that converge slowly
    /// but surely (the lug solver's elastic pin) must not be cut short.
    pub stick_slip_guard: bool,
    /// An augmented-Lagrangian pass whose Newton solve makes no 3 % gain of its best residual in 8 iterations ends there
    /// instead of at `max_iter`. A pass that fails is discarded either way (the step keeps the last converged pass), so
    /// this only spares the iterations a chattering pass would waste. Off by default: it can end a slowly converging pass
    /// that `max_iter` would have let finish.
    pub drop_stagnant_passes: bool,
    /// Called after every converged load step.
    pub observer: Option<StepObserver>,
}

impl NlOptions {
    /// Stop at the failure strain of library material `id` (`mechanics_core::fracture`): the
    /// equivalent plastic strain at which that material is taken to fail in bearing/tension.
    pub fn failure_for_material(mut self, id: &str) -> Result<Self, String> {
        use mechanics_core::fracture::{failure_strain, Basis};
        let f = failure_strain(id).ok_or_else(|| format!("no failure strain for material '{id}'"))?;
        if f.basis == Basis::NotApplicable {
            return Err(format!("the finite-strain failure rule does not apply to '{id}'"));
        }
        self.failure_ep = Some(f.value);
        Ok(self)
    }
}

impl Default for NlOptions {
    fn default() -> Self {
        Self { control: Control::Load, steps: 10, max_iter: 25, tol: 1e-9, line_search: true, max_cuts: 12, max_cuts_total: DEFAULT_MAX_CUTS_TOTAL, failure_ep: None, failure_monitor: None, chord_iters: 0, max_outer: 12, outer_tol: 1e-4, stop_on_plateau: false, stop_on_fall: 0.0, stop_at_force: 0.0, stall_tol: 0.0, first_step: 1.0, secant_predictor: false, ep_step: 0.0, interrupt: Interrupt::default(), stick_slip_guard: false, drop_stagnant_passes: false, observer: None }
    }
}

#[derive(Debug, Clone)]
pub struct StepInfo {
    pub lambda: f64,
    pub iterations: usize,
    /// Residual norm at every iteration of the step.
    pub residuals: Vec<f64>,
    pub max_ep: f64,
    /// Fraction of plastic Gauss points that have yielded at the end of the step.
    pub plastic_fraction: f64,
    /// Step halvings needed before this step converged.
    pub cuts: usize,
    /// The tangent was not positive definite during this (arc-length) step: the equilibrium path is
    /// unstable here (past a limit point or on a collapse mechanism).
    pub indefinite: bool,
    /// Contact analyses: the total force on the master of each interface at the converged step
    /// (the load-travel curve of a displacement-driven rigid pin). Empty otherwise.
    pub master_force: Vec<[f64; 3]>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    /// `lambda = 1` reached (load control) or `lambda_max` (arc-length).
    Completed,
    /// The failure strain was reached.
    FailureStrain,
    /// `max_steps` arc-length steps.
    StepLimit,
    /// Newton could not converge even with the smallest step.
    NoConvergence(String),
    /// The pin load flattened or fell (`NlOptions::stop_on_plateau` / `stop_on_fall`): the limit is on the curve.
    Plateau,
    /// The first master reached `NlOptions::stop_at_force`.
    ForceReached,
    /// `NlOptions::interrupt` fired (deadline or cancel request): the solution is the last converged step, not a result.
    Interrupted,
}

pub struct NlSolution {
    pub u: Vec<f64>,
    pub state: NlState,
    /// Material state at the start of the last accepted load step: with `u` it gives the consistent tangent of the final
    /// state (the return mapping depends on the state it started from). `None` when no step was accepted.
    pub prev_state: Option<NlState>,
    pub lambda: f64,
    pub steps: Vec<StepInfo>,
    /// Internal minus applied force at the fixed dofs.
    pub reactions: Vec<f64>,
    pub stop: Stop,
    pub factorisations: usize,
    /// Newton solves accepted because the residual stalled below `NlOptions::stall_tol` (frictional stick-slip chatter
    /// that does not reach the tolerance), not because it met it. `0` when every solve converged.
    pub stalled_solves: usize,
    /// Newton solves that stagnated and were finished with a held active set (`ContactSet::hold_active_set`).
    pub held_solves: usize,
    pub elapsed_ms: f64,
    /// Contact summary of the final state (`None` without contact).
    pub contact: Option<ContactStats>,
    /// Reference positions of the slave collocation points per interface (order of `state.contact`).
    pub contact_points: Vec<Vec<[f64; 3]>>,
    /// Integration weights of those points: pressure times weight is the force a point carries.
    pub contact_weights: Vec<Vec<f64>>,
    /// Final translation of every rigid master (`shift + lambda travel + free part`), per interface.
    pub rigid_translation: Vec<[f64; 3]>,
    /// Net force the weak grounding springs (`Loads::ground`) carry at the end: the leak of the way a body held only by
    /// contact is kept from floating (compare it with the applied load). `0` without springs.
    pub ground_leak: f64,
    /// Decisions the driver took, in order (`report::SolveEvent`); empty for a plain converging run.
    pub events: Vec<SolveEvent>,
    /// Where the time went.
    pub profile: Profile,
}

impl NlSolution {
    /// The tractions of contact interface `spec` (in the order the interfaces were given): per slave point the
    /// position, normal, pressure, friction traction and weight, a first-class result instead of reading raw point
    /// states. `mu` is the interface's friction coefficient (it only decides which points are `slipping`). Integrals of
    /// these (the transmitted force `sum p w n`, a torque `sum x cross t w`) are the reliable outputs: pointwise values
    /// scatter on non-matching deformable meshes.
    pub fn contact_tractions(&self, spec: usize, mu: f64) -> Vec<crate::contact::ContactTraction> {
        let (Some(states), Some(points), Some(weights)) = (self.state.contact.get(spec), self.contact_points.get(spec), self.contact_weights.get(spec)) else { return Vec::new() };
        states
            .iter()
            .zip(points)
            .zip(weights)
            .map(|((s, x), w)| {
                let friction = if s.active { s.fric } else { [0.0; 3] };
                let fmag = norm(&friction);
                crate::contact::ContactTraction { x: *x, normal: s.n, pressure: if s.active { s.p } else { 0.0 }, friction, weight: *w, active: s.active, slipping: s.active && mu > 0.0 && fmag >= mu * s.p * (1.0 - 1e-3) }
            })
            .collect()
    }

    pub fn complete(&self) -> bool {
        matches!(self.stop, Stop::Completed | Stop::FailureStrain | Stop::StepLimit | Stop::Plateau | Stop::ForceReached)
    }

    /// Peak load factor over the converged steps.
    pub fn peak_lambda(&self) -> f64 {
        self.steps.iter().fold(0.0f64, |m, s| m.max(s.lambda))
    }
}

/// Solve the small dense system `a x = b` (row-major, `n x n`) by Gaussian elimination with partial pivoting.
fn solve_dense(a: &mut [f64], b: &mut [f64], n: usize) -> Result<Vec<f64>, String> {
    let scale = a.iter().fold(0.0f64, |m, v| m.max(v.abs())).max(1e-300);
    for c in 0..n {
        let p = (c..n).max_by(|&i, &j| a[i * n + c].abs().total_cmp(&a[j * n + c].abs())).unwrap();
        if a[p * n + c].abs() < 1e-13 * scale {
            return Err("the rigid-body degrees of freedom are singular (a free pin with no contact)".into());
        }
        if p != c {
            for k in 0..n {
                a.swap(c * n + k, p * n + k);
            }
            b.swap(c, p);
        }
        for i in c + 1..n {
            let f = a[i * n + c] / a[c * n + c];
            for k in c..n {
                a[i * n + k] -= f * a[c * n + k];
            }
            b[i] -= f * b[c];
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        x[i] = (b[i] - (i + 1..n).map(|k| a[i * n + k] * x[k]).sum::<f64>()) / a[i * n + i];
    }
    Ok(x)
}

fn norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

struct Ctx<'a> {
    model: &'a Model,
    pat: Arc<Pattern>,
    contacts: Option<ContactSet>,
    red: Reduced,
    free: Vec<usize>,
    fixed: Vec<usize>,
    f_ext: Vec<f64>,
    displacement_force_scale: Cell<f64>,
    bc: &'a Dirichlet,
    opt: NlOptions,
    factorisations: Cell<usize>,
    /// Newton solves accepted on a stalled residual (`NlOptions::stall_tol`) rather than the tolerance.
    stalled: Cell<usize>,
    /// Newton solves that stagnated and went on with a held active set.
    held: Cell<usize>,
    /// A multiplier pass of `refine_contact` is running its Newton solve (`NlOptions::drop_stagnant_passes`).
    in_pass: Cell<bool>,
    /// Decision log (`NlSolution::events`).
    events: RefCell<Vec<SolveEvent>>,
    start: Option<&'a Start>,
    ground: Vec<(usize, f64)>,
    /// Penalty couplings: see `Loads::couplings`.
    couplings: Vec<crate::loads::Coupling>,
    /// Follower pressures (face nodes, p): see `Loads::followers`.
    followers: Vec<(Vec<usize>, f64)>,
    /// Seconds spent (evaluation, factorisation, solves), reported under `NL_PROFILE`.
    timers: [Cell<f64>; 5],
    /// State at the start of the last accepted step (`NlSolution::prev_state`).
    last_start: RefCell<Option<NlState>>,
    /// Element tangents that stay constant through the solve.
    elastic: ElasticCache,
}

/// A converged state to continue from (load control with contact): the displacements and the
/// contact states of the interfaces that existed before (e.g. an interference fit solved on its own
/// before a pin is added and loaded). `contact[i]` is the state of contact spec `i`, `None` for a new one.
#[derive(Debug, Clone)]
pub struct Start {
    pub u: Vec<f64>,
    pub contact: Vec<Option<Vec<CpState>>>,
    /// Material state of the plastic blocks (per block, empty for elastic ones).
    pub gp: Option<Vec<Vec<GpState>>>,
    /// The load factor the state is in equilibrium at (`0` for a state that carries none of this run's load): the
    /// run goes from here to `1`, so a stage that already applied part of the load is continued, not restarted.
    pub lambda: f64,
}

struct Eval {
    f: Vec<f64>,
    k: Option<BlockMatrix>,
    state: NlState,
    stats: Option<ContactStats>,
    ex: Option<ExtraOut>,
    /// Norm of the element (elastic / plastic) internal force alone: it does not cancel against the contact forces
    /// at equilibrium, so it is the force level a relative tolerance must be measured against.
    f_elem: f64,
    /// Unsymmetric remainder of the follower-load stiffness as `(dofs, row-major matrix)` per face (the symmetric part is
    /// in `k`): the exact tangent is `K + sum E^T D E`, applied by the same refinement as the frictional defect.
    load_defect: Vec<(Vec<usize>, Vec<f64>)>,
}

impl Ctx<'_> {
    fn eval(&self, u: &[f64], q: &[f64], old: &NlState, lambda: f64, want_k: bool) -> Result<Eval, String> {
        let t_eval = Instant::now();
        let mut state = old.clone();
        let (mut f, mut k) = assemble_nl_cached(&self.model.mesh, &self.pat, u, old, &mut state, want_k, Some(&self.elastic))?;
        let mut stats = None;
        let mut ex = None;
        let f_elem = norm(&f);
        self.timers[3].set(self.timers[3].get() + t_eval.elapsed().as_secs_f64());
        let t_contact = Instant::now();
        if let Some(cs) = &self.contacts {
            let m = cs.n_extra();
            let mut out = (m > 0).then(|| ExtraOut::new(self.model.mesh.n_dofs(), m));
            let st = cs.eval(&self.model.mesh, &self.pat, u, q, lambda, &old.contact, &mut state.contact, &mut f, k.as_mut(), out.as_mut())?;
            if !st.missing_pairs.is_empty() {
                return Err(format!("contact reached node pairs outside the matrix pattern (increase the contact margin): {:?}", &st.missing_pairs[..st.missing_pairs.len().min(4)]));
            }
            stats = Some(st);
            ex = out;
        }
        self.timers[4].set(self.timers[4].get() + t_contact.elapsed().as_secs_f64());
        // Follower pressures: the force follows the deformed surface and so does the load stiffness. Its symmetric part joins
        // the tangent, the unsymmetric remainder is kept as a defect (see `refine_consistent`).
        let mut load_defect = Vec::new();
        let d = self.model.mesh.dim();
        for (nodes, p) in &self.followers {
            let (g, jac) = loads::follower_face(&self.model.mesh, nodes, *p, u)?;
            let nd = nodes.len() * d;
            for a in 0..nodes.len() {
                for i in 0..d {
                    f[nodes[a] * d + i] -= lambda * g[a * d + i];
                }
            }
            if let Some(k) = k.as_mut() {
                // r = f_int - lambda (f_ext + g(u)): d r / d u gets -lambda J.
                let mut defect = vec![0.0; nd * nd];
                let mut any = false;
                for ra in 0..nd {
                    for cb in 0..nd {
                        let m = -lambda * jac[ra * nd + cb];
                        let sym = 0.5 * (m - lambda * jac[cb * nd + ra]);
                        defect[ra * nd + cb] = m - sym;
                        any |= (m - sym).abs() > 1e-14 * m.abs().max(1.0);
                        let (a, i, b, j) = (ra / d, ra % d, cb / d, cb % d);
                        if nodes[a] >= nodes[b] {
                            if let Some(pos) = self.pat.find(nodes[a], nodes[b]) {
                                k.vals[pos * d * d + i * d + j] += sym;
                            }
                        }
                    }
                }
                if any {
                    let dofs: Vec<usize> = nodes.iter().flat_map(|&n| (0..d).map(move |c| n * d + c)).collect();
                    load_defect.push((dofs, defect));
                }
            }
        }
        // Weak grounding springs.
        for &(dof, kk) in &self.ground {
            f[dof] += kk * u[dof];
            if let Some(k) = k.as_mut() {
                let d = self.model.mesh.dim();
                let (node, comp) = (dof / d, dof % d);
                let blk = self.pat.find(node, node).expect("diagonal block");
                k.vals[blk * d * d + comp * d + comp] += kk;
            }
        }
        // Penalty couplings: force k c (c.u - offset) on each of their dofs, and the rank-one tangent k c c^T.
        for cp in &self.couplings {
            let d = self.model.mesh.dim();
            let g = cp.terms.iter().map(|&(dof, c)| c * u[dof]).sum::<f64>() - cp.offset;
            for &(dof, c) in &cp.terms {
                f[dof] += cp.k * c * g;
            }
            if let Some(k) = k.as_mut() {
                for &(da, ca) in &cp.terms {
                    for &(db, cb) in &cp.terms {
                        let (na, nb) = (da / d, db / d);
                        if na >= nb {
                            let pos = self.pat.find(na, nb).expect("coupling pair in the pattern");
                            k.vals[pos * d * d + (da % d) * d + db % d] += cp.k * ca * cb;
                        }
                    }
                }
            }
        }
        state.rigid_q = q.to_vec();
        if f.iter().any(|v| !v.is_finite()) {
            return Err("non-finite internal force".into());
        }
        self.timers[0].set(self.timers[0].get() + t_eval.elapsed().as_secs_f64());
        Ok(Eval { f, k, state, stats, ex, f_elem, load_defect })
    }

    /// Residual over the free dofs followed by the residuals of the extra (rigid-body) unknowns at
    /// load factor `lambda`.
    fn residual(&self, ev: &Eval, lambda: f64) -> Vec<f64> {
        let mut r: Vec<f64> = self.free.iter().map(|&i| ev.f[i] - lambda * self.f_ext[i]).collect();
        if let (Some(ex), Some(cs)) = (&ev.ex, &self.contacts) {
            for (j, v) in ex.rq.iter().enumerate() {
                r.push(v - lambda * cs.extra_load(j));
            }
        }
        r
    }

    /// Newton step for the augmented system `[K_uu K_uq; K_qu K_qq] [du; dq] = -[r_u; r_q]` by a Schur
    /// complement on the extra unknowns (a handful) over the existing factorization of `K_uu`.
    fn newton_step(&self, fac: &crate::linear::AnyFactor<'_>, ev: &Eval, r: &[f64]) -> Result<Vec<f64>, String> {
        let nf = self.free.len();
        let m = r.len() - nf;
        let mut a: Vec<f64> = r[..nf].iter().map(|v| -v).collect();
        let b0 = a.clone();
        fac.solve_reduced(&mut a);
        if m == 0 {
            self.refine_consistent(fac, ev, &b0, &mut a);
            return Ok(a);
        }
        let ex = ev.ex.as_ref().expect("extra unknowns");
        let ndm = self.model.mesh.n_dofs();
        let bcol = |j: usize, f: usize| ex.kuq[j * ndm + self.free[f]];
        let mut z: Vec<Vec<f64>> = Vec::with_capacity(m);
        for j in 0..m {
            let mut b: Vec<f64> = (0..nf).map(|f| bcol(j, f)).collect();
            fac.solve_reduced(&mut b);
            z.push(b);
        }
        let mut s = vec![0.0; m * m];
        let mut rhs = vec![0.0; m];
        for i in 0..m {
            for j in 0..m {
                s[i * m + j] = ex.kqq[i * m + j] - (0..nf).map(|f| bcol(i, f) * z[j][f]).sum::<f64>();
            }
            rhs[i] = -r[nf + i] - (0..nf).map(|f| bcol(i, f) * a[f]).sum::<f64>();
        }
        let dq = solve_dense(&mut s, &mut rhs, m)?;
        let mut dx = vec![0.0; nf + m];
        for f in 0..nf {
            dx[f] = a[f] - (0..m).map(|j| z[j][f] * dq[j]).sum::<f64>();
        }
        dx[nf..].copy_from_slice(&dq);
        Ok(dx)
    }

    /// A free-flight, displacement-driven body has zero applied force and zero
    /// internal force, leaving round-off as its entire relative force scale.
    /// Use the elastic force induced by the prescribed displacement only while
    /// every contact point is open. Active contact still needs relative convergence.
    fn abs_tol(&self, ev: &Eval) -> f64 {
        let offsets = self.couplings.iter().map(|c| (c.k * c.offset).powi(2)).sum::<f64>().sqrt();
        let applied = 1e-10 * norm(&self.f_ext).max(offsets);
        if ev.state.contact.iter().flatten().all(|c| !c.active) {
            applied.max(1e-14 * self.displacement_force_scale.get())
        } else {
            applied
        }
    }

    /// Make the Newton step the one the exact frictional tangent gives: the factorised matrix `K` is symmetric and
    /// freezes sliding friction; the exact tangent is `K + D` with `D` the (unsymmetric) defect of the frictional
    /// points (`ContactStats::defect`). Solving `(K + D) x = b` over the
    /// existing factorisation, a few cheap back-substitutions that restore fast convergence where friction slides.
    /// Solved by GMRES preconditioned with the factorisation (plain refinement diverged where most points are at their
    /// friction limit: the 3D partial-slip failures); stops when the residual is down to 1 % of the right-hand side, and
    /// keeps the result only if the true residual fell.
    fn refine_consistent(&self, fac: &crate::linear::AnyFactor<'_>, ev: &Eval, b: &[f64], x: &mut Vec<f64>) {
        let contact_defect: &[(Vec<usize>, Vec<f64>)] = ev.stats.as_ref().map_or(&[], |s| &s.defect);
        if contact_defect.is_empty() && ev.load_defect.is_empty() {
            return;
        }
        let (k, nf, n) = (ev.k.as_ref().expect("tangent"), self.free.len(), self.model.mesh.n_dofs());
        let bn = norm(b).max(1e-300);
        let apply = |x: &[f64]| -> Vec<f64> {
            let mut xf = vec![0.0; n];
            for (j, &i) in self.free.iter().enumerate() {
                xf[i] = x[j];
            }
            let mut y = vec![0.0; n];
            k.matvec_add(&self.pat, &xf, &mut y);
            for (dofs, mat) in contact_defect.iter().chain(ev.load_defect.iter()) {
                let nt = dofs.len();
                for i in 0..nt {
                    let mut s = 0.0;
                    for j in 0..nt {
                        s += mat[i * nt + j] * xf[dofs[j]];
                    }
                    y[dofs[i]] += s;
                }
            }
            (0..nf).map(|j| y[self.free[j]]).collect()
        };
        // Right-preconditioned GMRES on `(K + D) x = b`, preconditioner = the factorisation of `K` (the defect is small
        // when friction sticks, not when most points are at their friction limit: there plain refinement
        // `x += K^-1 (b - (K + D) x)` diverges and the Newton step fell back to the inconsistent symmetric one).
        let r0: Vec<f64> = b.iter().zip(&apply(x)).map(|(bb, aa)| bb - aa).collect();
        let rn0 = norm(&r0);
        if rn0 <= 1e-2 * bn {
            return;
        }
        let m = REFINE_ITERS;
        let mut v: Vec<Vec<f64>> = vec![r0.iter().map(|t| t / rn0).collect()];
        let mut z: Vec<Vec<f64>> = Vec::new();
        let mut h = vec![vec![0.0f64; m]; m + 1];
        let (mut cs, mut sn) = (vec![0.0f64; m], vec![0.0f64; m]);
        let mut g = vec![0.0f64; m + 1];
        g[0] = rn0;
        let mut used = 0;
        for jx in 0..m {
            let mut zj = v[jx].clone();
            fac.solve_reduced(&mut zj);
            let mut w = apply(&zj);
            z.push(zj);
            for i in 0..=jx {
                h[i][jx] = w.iter().zip(&v[i]).map(|(a, c)| a * c).sum();
                for (wv, vv) in w.iter_mut().zip(&v[i]) {
                    *wv -= h[i][jx] * vv;
                }
            }
            h[jx + 1][jx] = norm(&w);
            for i in 0..jx {
                let t = cs[i] * h[i][jx] + sn[i] * h[i + 1][jx];
                h[i + 1][jx] = -sn[i] * h[i][jx] + cs[i] * h[i + 1][jx];
                h[i][jx] = t;
            }
            let denom = (h[jx][jx] * h[jx][jx] + h[jx + 1][jx] * h[jx + 1][jx]).sqrt();
            if denom == 0.0 || !denom.is_finite() {
                break;
            }
            cs[jx] = h[jx][jx] / denom;
            sn[jx] = h[jx + 1][jx] / denom;
            h[jx][jx] = denom;
            g[jx + 1] = -sn[jx] * g[jx];
            g[jx] *= cs[jx];
            used = jx + 1;
            let breakdown = h[jx + 1][jx] < 1e-14 * rn0;
            if g[jx + 1].abs() <= 1e-3 * bn || breakdown {
                break;
            }
            let hn = h[jx + 1][jx];
            v.push(w.iter().map(|t| t / hn).collect());
        }
        // Back-substitute the small triangular system and update x.
        let mut y = vec![0.0f64; used];
        for i in (0..used).rev() {
            let mut sum = g[i];
            for k2 in i + 1..used {
                sum -= h[i][k2] * y[k2];
            }
            y[i] = sum / h[i][i];
        }
        let mut xn = x.clone();
        for (yi, zi) in y.iter().zip(&z) {
            for (xv, zv) in xn.iter_mut().zip(zi) {
                *xv += yi * zv;
            }
        }
        // Keep it only if it really lowered the true residual (a GMRES step cannot raise the preconditioned one, but the
        // defect operator is only as accurate as its finite differences).
        let after = norm(&b.iter().zip(&apply(&xn)).map(|(bb, aa)| bb - aa).collect::<Vec<_>>());
        if after < rn0 {
            *x = xn;
        }
    }

    fn scale(&self, ev: &Eval, lambda: f64) -> f64 {
        norm(&ev.f).max(ev.f_elem).max(lambda * norm(&self.f_ext)).max(1e-300)
    }

    /// Solve `K_ff x = a` and `K_ff y = b` with one factorization of the tangent of `ev` (LDL^T when the
    /// tangent is indefinite, as it is past a limit point); returns whether it was indefinite.
    fn solve2(&self, ev: &Eval, a: &mut [f64], b: &mut [f64]) -> Result<bool, String> {
        let fac = self.red.factor_any(ev.k.as_ref().expect("tangent")).map_err(|e| e.to_string())?;
        let (a0, b0) = (a.to_vec(), b.to_vec());
        fac.solve_reduced(a);
        fac.solve_reduced(b);
        for (rhs, orig) in [(&mut *a, &a0), (&mut *b, &b0)] {
            let mut x = rhs.to_vec();
            self.refine_consistent(&fac, ev, orig, &mut x);
            rhs.copy_from_slice(&x);
        }
        self.factorisations.set(self.factorisations.get() + 1);
        Ok(fac.is_indefinite())
    }

    /// As [`solve`](Self::solve) with LDL^T where the tangent is indefinite (contact with friction).
    fn solve_any(&self, ev: &Eval, rhs: &mut [f64]) -> Result<(), String> {
        let fac = self.red.factor_any(ev.k.as_ref().expect("tangent")).map_err(|e| e.to_string())?;
        fac.solve_reduced(rhs);
        self.factorisations.set(self.factorisations.get() + 1);
        Ok(())
    }

    /// Solve `K_ff x = rhs` with the tangent of `ev`.
    fn solve(&self, ev: &Eval, rhs: &mut [f64]) -> Result<(), String> {
        let fac = self.red.factor(ev.k.as_ref().expect("tangent")).map_err(|e| e.to_string())?;
        fac.solve_reduced(rhs);
        self.factorisations.set(self.factorisations.get() + 1);
        Ok(())
    }
}

impl Model {
    /// Cauchy stresses at the Gauss points of a small-strain nonlinear state: `u` the displacements and `old` the material
    /// state at the start of the last accepted step (`NlSolution::prev_state`, or the virgin state for a single step), the same
    /// path the element kernel takes. Elastic blocks give their linear stress.
    pub fn nl_gauss_stresses(&self, u: &[f64], old: &NlState) -> Result<Vec<Vec<crate::analysis::GaussStress>>, String> {
        let d = self.mesh.dim();
        let elastic = self.gauss_stresses(u, 0.0)?;
        let mut out = Vec::with_capacity(self.mesh.blocks.len());
        for (bi, blk) in self.mesh.blocks.iter().enumerate() {
            if blk.plasticity.is_none() {
                out.push(elastic[bi].clone());
                continue;
            }
            let t = blk.kind.table();
            let (nn, ngp) = (t.nn, t.ngp);
            let mut v = Vec::with_capacity(blk.n_elems() * ngp);
            let mut xyz = vec![[0.0; 3]; nn];
            let mut ue = vec![0.0; nn * d];
            for e in 0..blk.n_elems() {
                for (a, &nd) in blk.elem(e).iter().enumerate() {
                    xyz[a] = self.mesh.nodes[nd];
                    for i in 0..d {
                        ue[a * d + i] = u[nd * d + i];
                    }
                }
                for g in 0..ngp {
                    let n = t.n_at(g);
                    let pos: [f64; 3] = std::array::from_fn(|k| (0..nn).map(|a| n[a] * xyz[a][k]).sum());
                    let (s, _) = plastic_stress_at(blk, self.mesh.physics, &xyz, &ue, t.xi[g], &old.gp[bi][e * ngp + g])?;
                    v.push((pos, s));
                }
            }
            out.push(v);
        }
        Ok(out)
    }

    /// Reject a body that nothing holds: no prescribed displacement, no grounding spring and no contact touching any of
    /// its nodes. It would float (a singular system can still factorise and return an arbitrary rigid motion).
    fn check_not_floating(&self, bc: &Dirichlet, ground: &[(usize, f64)], couplings: &[crate::loads::Coupling], contacts: &[ContactSpec]) -> Result<(), String> {
        let (n, d) = (self.mesh.nodes.len(), self.mesh.dim());
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(p: &mut [usize], mut a: usize) -> usize {
            while p[a] != a {
                p[a] = p[p[a]];
                a = p[a];
            }
            a
        }
        let mut used = vec![false; n];
        let mut block_of = vec![0usize; n];
        for (bi, blk) in self.mesh.blocks.iter().enumerate() {
            for c in blk.conn.chunks_exact(blk.kind.n_nodes()) {
                for &a in c {
                    used[a] = true;
                    block_of[a] = bi;
                    let (ra, rb) = (find(&mut parent, a), find(&mut parent, c[0]));
                    parent[ra] = rb;
                }
            }
        }
        // A coupling joins the bodies of its nodes: one of them held holds the others.
        for cp in couplings {
            if let Some(&(first, _)) = cp.terms.first() {
                for &(dof, _) in &cp.terms {
                    let (ra, rb) = (find(&mut parent, dof / d), find(&mut parent, first / d));
                    parent[ra] = rb;
                }
            }
        }
        let mut anchored = vec![false; n];
        let hold = |node: usize, anchored: &mut Vec<bool>, parent: &mut Vec<usize>| {
            let r = find(parent, node);
            anchored[r] = true;
        };
        for node in (0..n).filter(|&i| used[i]) {
            if (0..d).any(|c| bc.fixed[node * d + c]) {
                hold(node, &mut anchored, &mut parent);
            }
        }
        for &(dof, k) in ground {
            if k > 0.0 && dof / d < n {
                hold(dof / d, &mut anchored, &mut parent);
            }
        }
        // A coupling of one dof is a grounding spring about its offset.
        for cp in couplings.iter().filter(|c| c.k > 0.0 && c.terms.len() == 1) {
            hold(cp.terms[0].0 / d, &mut anchored, &mut parent);
        }
        for spec in contacts {
            for face in spec.slave.iter().chain(match &spec.master {
                crate::contact::Master::Faces(f) => f.iter(),
                crate::contact::Master::Rigid(_) => [].iter(),
            }) {
                for &node in face {
                    if node < n {
                        hold(node, &mut anchored, &mut parent);
                    }
                }
            }
        }
        for node in (0..n).filter(|&i| used[i]) {
            let r = find(&mut parent, node);
            if !anchored[r] {
                let name = &self.mesh.blocks[block_of[node]].name;
                return Err(format!("the body containing block '{name}' has no supports, grounding springs or contacts: it would float"));
            }
        }
        Ok(())
    }

    /// Nonlinear static solution. Blocks with `plasticity` use J2 plasticity (small or finite strain);
    /// other blocks are linear elastic. See the module documentation for the conventions.
    pub fn solve_nonlinear(&self, loads: &Loads, bc: &Dirichlet, opt: &NlOptions) -> Result<NlSolution, String> {
        self.solve_nonlinear_contact(loads, bc, Vec::new(), opt)
    }

    /// Nonlinear solution with contact interfaces (see `contact.rs`). Contact needs load control.
    pub fn solve_nonlinear_contact(&self, loads: &Loads, bc: &Dirichlet, contacts: Vec<ContactSpec>, opt: &NlOptions) -> Result<NlSolution, String> {
        self.solve_nonlinear_contact_from(loads, bc, contacts, opt, None)
    }

    /// As [`solve_nonlinear_contact`](Self::solve_nonlinear_contact), continuing from a converged `start`
    /// (load control only): the load factor runs `0 -> 1` on top of it.
    pub fn solve_nonlinear_contact_from(&self, loads: &Loads, bc: &Dirichlet, contacts: Vec<ContactSpec>, opt: &NlOptions, start: Option<&Start>) -> Result<NlSolution, String> {
        // The matrix pattern is built once from the initial proximity (`margin`); a contact that slides to a node pair
        // outside it fails the step. Rather than make the caller guess a margin, widen every margin and rerun.
        let mut specs = contacts;
        let mut widened = Vec::new();
        for attempt in 0..=MARGIN_RETRIES {
            match self.solve_nonlinear_contact_once(loads, bc, specs.clone(), opt, start) {
                Err(e) if attempt < MARGIN_RETRIES && e.contains("outside the matrix pattern") => {
                    widened.push(SolveEvent { kind: EventKind::MarginWidened, lambda: 0.0, residual: f64::NAN, detail: format!("attempt {} left the matrix pattern; margins doubled", attempt + 1) });
                    specs.iter_mut().for_each(|s| s.margin = Some(2.0 * s.effective_margin(&self.mesh)));
                }
                Ok(mut sol) => {
                    widened.append(&mut sol.events);
                    sol.events = widened;
                    return Ok(sol);
                }
                other => return other,
            }
        }
        unreachable!("the last attempt returns")
    }

    fn solve_nonlinear_contact_once(&self, loads: &Loads, bc: &Dirichlet, contacts: Vec<ContactSpec>, opt: &NlOptions, start: Option<&Start>) -> Result<NlSolution, String> {
        let clock = Instant::now();
        let any_plastic = self.mesh.blocks.iter().any(|b| b.plasticity.is_some());
        if any_plastic && (loads.delta_t != 0.0 || loads.temperature.is_some()) {
            return Err("a temperature change cannot be combined with plasticity yet".into());
        }
        let n = self.mesh.n_dofs();
        if loads.couplings.iter().any(|cp| cp.terms.iter().any(|&(dof, _)| dof >= n)) {
            return Err("a coupling names a dof the mesh does not have".into());
        }
        self.check_not_floating(bc, &loads.ground, &loads.couplings, &contacts)?;
        // Follower pressures are applied by the driver at the deformed configuration, not as dead loads.
        let f_ext = if loads.followers.is_empty() { loads::assemble(&self.mesh, loads)? } else { loads::assemble(&self.mesh, &Loads { followers: Vec::new(), ..loads.clone() })? };
        let contact_set = if contacts.is_empty() { None } else { Some(ContactSet::new(&self.mesh, contacts)?) };
        if contact_set.as_ref().is_some_and(|cs| cs.n_extra() > 0) && !matches!(opt.control, Control::Load) {
            return Err("a rigid master with free translations needs load control (arc-length handles deformable contact only)".into());
        }
        let _ = Master::Faces(Vec::new());
        let d = self.mesh.dim();
        let mut pairs = contact_set.as_ref().map_or_else(Vec::new, |cs| cs.pattern_pairs(&self.mesh));
        for cp in &loads.couplings {
            pairs.extend(cp.terms.iter().flat_map(|&(a, _)| cp.terms.iter().map(move |&(b, _)| (a / d, b / d))).filter(|(a, b)| a != b));
        }
        let pat = if pairs.is_empty() { self.pattern.clone() } else { Arc::new(Pattern::new_with_extra(&self.mesh, &pairs)?) };
        let red = Reduced::with_ordering(&pat, bc, Some(&self.mesh.nodes), Ordering::Auto).map_err(|e| e.to_string())?;
        let free: Vec<usize> = red.free_dofs().iter().map(|&d| d as usize).collect();
        let fixed: Vec<usize> = (0..n).filter(|&i| bc.fixed[i]).collect();
        if let Control::Arc { .. } = opt.control {
            if bc.value.iter().zip(&bc.fixed).any(|(v, f)| *f && *v != 0.0) {
                return Err("arc-length control needs zero prescribed displacements".into());
            }
        }
        let overlap_note = contact_set.as_ref().and_then(|cs| cs.initial_overlap_note(&self.mesh, &start.map_or_else(|| vec![0.0; n], |s| s.u.clone())));
        let mut ctx = Ctx { model: self, pat, contacts: contact_set, red, free, fixed, f_ext, displacement_force_scale: Cell::new(0.0), bc, opt: opt.clone(), factorisations: Cell::new(0), stalled: Cell::new(0), held: Cell::new(0), in_pass: Cell::new(false), events: RefCell::new(Vec::new()), start, ground: loads.ground.clone(), couplings: loads.couplings.clone(), followers: loads.followers.clone(), timers: Default::default(), last_start: RefCell::new(None), elastic: ElasticCache::new(&self.mesh) };
        if let Some(note) = &overlap_note {
            ctx.note(EventKind::Warning, start.map_or(0.0, |s| s.lambda), f64::NAN, note.clone());
        }
        // A solve that fails from such a start names the start as the likely cause.
        let with_note = |e: String| overlap_note.as_ref().map_or(e.clone(), |note| format!("{e}; {note}"));
        let mut sol = match opt.control {
            Control::Load => ctx.run_load_control().map_err(with_note)?,
            Control::Arc { ds, lambda_max, max_steps } => ctx.run_arc_length(ds, lambda_max, max_steps).map_err(with_note)?,
        };
        if let Stop::NoConvergence(why) = &mut sol.stop {
            *why = with_note(std::mem::take(why));
        }
        sol.factorisations = ctx.factorisations.get();
        sol.stalled_solves = ctx.stalled.get();
        sol.held_solves = ctx.held.get();
        sol.elapsed_ms = clock.elapsed().as_secs_f64() * 1e3;
        sol.profile = Profile { evaluation_ms: 1e3 * ctx.timers[0].get(), assembly_ms: 1e3 * ctx.timers[3].get(), contact_ms: 1e3 * ctx.timers[4].get(), factorisation_ms: 1e3 * ctx.timers[1].get(), solve_ms: 1e3 * ctx.timers[2].get() };
        if std::env::var("NL_PROFILE").is_ok() {
            eprintln!("nl profile: {:.0} ms total, evaluation {:.0} ms (element assembly {:.0}, contact {:.0}), factorisation {:.0} ms ({} of them), solves {:.0} ms", sol.elapsed_ms, 1e3 * ctx.timers[0].get(), 1e3 * ctx.timers[3].get(), 1e3 * ctx.timers[4].get(), 1e3 * ctx.timers[1].get(), sol.factorisations, 1e3 * ctx.timers[2].get());
        }
        Ok(sol)
    }
}

/// Has the first master's force flattened (the limit-load rule of the lug)? Over the last 5 % of the travel it
/// gained under 1.2 % of its top, or it fell. Measured on travel, not on the number of steps: step cuts after a
/// convergence trouble leave tiny steps over which any load looks flat.
fn load_flat(steps: &[StepInfo], gain: f64) -> bool {
    let f = |s: &StepInfo| -> f64 { s.master_force.first().map_or(0.0, |v| norm(v)) };
    let Some(last) = steps.last() else { return false };
    if steps.len() < 4 {
        return false;
    }
    let Some(j) = steps.iter().rposition(|s| s.lambda <= last.lambda - 0.05) else { return false };
    let top = steps[j..].iter().map(f).fold(0.0f64, f64::max).max(1e-12);
    f(last) - f(&steps[j]) < gain * top
}

/// Has the first master's force fallen `frac` below its peak?
fn load_fell(steps: &[StepInfo], frac: f64) -> bool {
    let f = |s: &StepInfo| -> f64 { s.master_force.first().map_or(0.0, |v| norm(v)) };
    let peak = steps.iter().map(f).fold(0.0f64, f64::max);
    steps.last().is_some_and(|s| peak > 0.0 && f(s) < (1.0 - frac) * peak)
}

impl Ctx<'_> {
    fn note(&self, kind: EventKind, lambda: f64, residual: f64, detail: impl Into<String>) {
        let detail = detail.into();
        if std::env::var("NL_EVENTS").is_ok() {
            eprintln!("EVENT {} at lambda {lambda:.4}: {detail}", kind.name());
        }
        self.events.borrow_mut().push(SolveEvent { kind, lambda, residual, detail });
    }

    fn finish(&self, u: Vec<f64>, state: NlState, lambda: f64, steps: Vec<StepInfo>, stop: Stop) -> NlSolution {
        let mut reactions = vec![0.0; u.len()];
        let mut contact = None;
        if let Ok(ev) = self.eval(&u, &state.rigid_q, &state, lambda, false) {
            for &i in &self.fixed {
                reactions[i] = ev.f[i] - lambda * self.f_ext[i];
            }
            contact = ev.stats;
        }
        let contact_points = self.contacts.as_ref().map_or(Vec::new(), |cs| (0..cs.specs.len()).map(|i| cs.slave_positions(i)).collect());
        let rigid_translation = self.contacts.as_ref().map_or(Vec::new(), |cs| cs.rigid_translations(lambda, &state.rigid_q));
        let contact_weights = self.contacts.as_ref().map_or(Vec::new(), |cs| (0..cs.specs.len()).map(|i| cs.slave_weights(i)).collect());
        let ground_leak = {
            let d = self.model.mesh.dim();
            let mut net = [0.0f64; 3];
            for &(dof, k) in &self.ground {
                net[dof % d] += k * u[dof];
            }
            norm(&net)
        };
        NlSolution { u, state, prev_state: self.last_start.borrow().clone(), lambda, steps, reactions, stop, factorisations: 0, stalled_solves: 0, held_solves: 0, elapsed_ms: 0.0, contact, contact_points, contact_weights, rigid_translation, ground_leak, events: self.events.borrow().clone(), profile: Profile::default() }
    }

    /// Newton iterations at load factor `lambda` from the converged `(u, state)`.
    fn newton(&self, lambda_prev: f64, lambda: f64, u0: &[f64], state0: &NlState) -> Result<(Vec<f64>, NlState, Vec<f64>), String> {
        let result = self.newton_iterations(lambda_prev, lambda, u0, state0);
        // A held active set, and a dropped stabiliser, belong to the one solve that asked for them.
        if let Some(cs) = &self.contacts {
            cs.release_active_set();
            cs.set_stabilise(true);
        }
        result
    }

    fn newton_iterations(&self, lambda_prev: f64, lambda: f64, u0: &[f64], state0: &NlState) -> Result<(Vec<f64>, NlState, Vec<f64>), String> {
        let nf = self.free.len();
        let mut u = u0.to_vec();
        let mut q = state0.rigid_q.clone();
        let mut jump = vec![0.0; u.len()];
        for &i in &self.fixed {
            jump[i] = lambda * self.bc.value[i] - u0[i];
            u[i] = lambda * self.bc.value[i];
        }
        // Tangent predictor for prescribed displacements: move the free dofs by their linear response
        // to the prescribed increment (K_ff du = -K_fp dup). Without it the first residual sees one
        // badly distorted layer of elements next to the moved boundary and the step often fails.
        if jump.iter().any(|v| *v != 0.0) {
            // (Without the near-point stabiliser: it would couple a body that is only approaching to the one being moved.)
            if let Some(cs) = &self.contacts {
                cs.set_stabilise(false);
            }
            let ev0 = self.eval(u0, &q, state0, lambda_prev, true);
            if let Some(cs) = &self.contacts {
                cs.set_stabilise(true);
            }
            let ev0 = ev0?;
            if self.displacement_force_scale.get() == 0.0 {
                let mut prescribed = vec![0.0; u.len()];
                for &i in &self.fixed {
                    prescribed[i] = self.bc.value[i];
                }
                let mut drive = vec![0.0; u.len()];
                ev0.k.as_ref().expect("tangent").matvec_add(&self.pat, &prescribed, &mut drive);
                let scale = norm(&drive);
                if !scale.is_finite() {
                    return Err("prescribed-displacement force scale overflow".into());
                }
                self.displacement_force_scale.set(scale);
            }
            let mut kd = vec![0.0; u.len()];
            ev0.k.as_ref().expect("tangent").matvec_add(&self.pat, &jump, &mut kd);
            let mut dx: Vec<f64> = self.free.iter().map(|&i| -kd[i]).collect();
            self.solve(&ev0, &mut dx)?;
            for (j, &i) in self.free.iter().enumerate() {
                u[i] += dx[j];
            }
        }
        let mut residuals = Vec::new();
        let mut ev = self.eval(&u, &q, state0, lambda, true)?;
        let mut r = self.residual(&ev, lambda);
        let mut rn = norm(&r);
        residuals.push(rn);
        if std::env::var("NL_TOPRES").is_ok() {
            let mut idx: Vec<usize> = (0..self.free.len()).collect();
            idx.sort_by(|&a, &b| r[b].abs().total_cmp(&r[a].abs()));
            let d = self.model.mesh.dim();
            let top: Vec<String> = idx.iter().take(4).map(|&j| { let dof = self.free[j]; let nd = dof / d; format!("node {nd} comp {} r {:.2e} at {:?} u {:.2e}", dof % d, r[j], &self.model.mesh.nodes[nd][..2], u[dof]) }).collect();
            eprintln!("  lambda {lambda:.4e} initial residual {rn:.3e}: {}", top.join(" | "));
        }
        // (u, q before the step, the step, residual norm before it)
        type Prev = (Vec<f64>, Vec<f64>, Vec<f64>, f64);
        let mut prev: Option<Prev> = None;
        // The factorization of a past tangent (chord Newton) and how many iterations it has served.
        let mut chord: Option<(crate::linear::AnyFactor<'_>, usize)> = None;
        let mut last_rn = f64::INFINITY;
        // Stagnation: the best residual so far and the iterations since it last improved by 3 %. Frictional contact can
        // cycle between stick and slip at a residual far above the tolerance; 8 iterations without progress is that.
        let (mut best_rn, mut since_best) = (f64::INFINITY, 0usize);
        // Iterations in a row that took off less than a tenth of the residual: a creep, which the 3 % rule above misses (a 1 % fall per
        // iteration passes it every third iteration).
        let mut creeping = 0usize;
        // With `stall_tol` the iterate of the lowest residual is kept, to be accepted when the iteration stalls.
        let mut lowest: Option<(f64, Vec<f64>, Vec<f64>, NlState)> = None;
        // Only a contact whose discrete state can chatter needs `NlOptions::stick_slip_guard`: a frictional one (stick and slip) or
        // one against a deformable master (a slave point past the end of its face flips to the neighbour, whose normal and node
        // weights differ, and no consistent branch solution exists: Plate Edge's frictionless interference fit, 6 of 360 cases
        // stalled on the first penalty without it). A frictionless contact against a rigid master has neither.
        let guarded = self.opt.stick_slip_guard && self.contacts.as_ref().is_some_and(|cs| cs.specs.iter().any(|s| s.mu > 0.0 || matches!(s.master, Master::Faces(_))));
        let (mut iteration, mut budget) = (0usize, self.opt.max_iter);
        while iteration <= budget {
            iteration += 1;
            if self.opt.interrupt.triggered() {
                return Err("interrupted".into());
            }
            if rn <= self.opt.tol * self.scale(&ev, lambda) || rn < 1e-14 * self.scale(&ev, lambda).max(1.0) || rn <= self.abs_tol(&ev) {
                let mut st = ev.state;
                st.rigid_q = q;
                return Ok((u, st, residuals));
            }
            if !rn.is_finite() || rn > 1e12 * (1.0 + self.scale(&ev, lambda)) {
                return Err("residual diverged".into());
            }
            if self.opt.stall_tol > 0.0 && lowest.as_ref().is_none_or(|l| rn < l.0) {
                lowest = Some((rn, u.clone(), q.clone(), ev.state.clone()));
            }
            if rn < 0.97 * best_rn {
                (best_rn, since_best) = (rn, 0);
            } else {
                since_best += 1;
            }
            creeping = if rn > 0.9 * last_rn { creeping + 1 } else { 0 };
            // First remedy for a chattering patch edge: hold the active set (points of ~zero pressure entering and leaving
            // the contact were what the residual alternated on) and iterate on with the smooth branch.
            // (Frictional contact only: holding every stagnating contact solve was tried and broke
            // `a_lightly_loaded_stiff_penalty_contact_converges_in_few_factorisations`: a free pin that has not touched yet
            // was held out of contact, and its rigid-body dofs went singular.)
            // A hold freezes the chatter of a patch edge: a few points of ~zero pressure entering and leaving. An iterate that
            // lost half the contact (or all of it) of the step's start is not chattering, it has left the solution: freezing
            // that active set "converged" to a pin carrying none of its load (3D partial-slip GMRES steps exposed it:
            // `eccentric-bushing` seed 77), so the stagnation stands and the step is cut.
            let hold_plausible = state0.contact.iter().zip(&ev.state.contact).all(|(start, now)| 2 * now.iter().filter(|c| c.active).count() >= start.iter().filter(|c| c.active).count());
            if guarded && since_best >= STAGNATION_ITERATIONS && hold_plausible {
                if let Some(cs) = self.contacts.as_ref().filter(|cs| !cs.active_set_held()) {
                    cs.hold_active_set(&ev.state.contact);
                    self.held.set(self.held.get() + 1);
                    self.note(EventKind::ActiveSetHeld, lambda, rn, format!("no 3 % gain of the best residual {best_rn:.3e} in {STAGNATION_ITERATIONS} iterations"));
                    if std::env::var("NL_DEBUG").is_ok() {
                        eprintln!("HELD stagnated at lambda {lambda:.4} (residual {rn:.3e}, best {best_rn:.3e}): holding the active set");
                    }
                    budget += HOLD_EXTRA_ITERATIONS;
                    ev = self.eval(&u, &q, state0, lambda, true)?;
                    r = self.residual(&ev, lambda);
                    rn = norm(&r);
                    residuals.push(rn);
                    (best_rn, since_best) = (rn, 0);
                    lowest = None;
                    prev = None;
                    chord = None;
                    continue;
                }
            }
            if guarded && since_best >= STAGNATION_ITERATIONS && self.opt.stall_tol > 0.0 {
                if let Some((_, lu, lq, mut lst)) = lowest.take().filter(|l| l.0 <= self.opt.stall_tol * self.scale(&ev, lambda)) {
                    lst.rigid_q = lq;
                    self.stalled.set(self.stalled.get() + 1);
                    self.note(EventKind::StallAccepted, lambda, residuals.last().copied().unwrap_or(f64::NAN), "stagnated; lowest iterate accepted under stall_tol");
                    return Ok((lu, lst, residuals));
                }
            }
            // A pair that has released stays near its master: the stabilising stiffness of merely-near points is in the tangent but has
            // no force in the residual, so where the solution keeps points near and open every step is short by k_e / (k_e + k_s) and
            // the residual creeps down by a fixed small factor per iteration (a bolted clamp pair pulled past its separation load:
            // 1 % per iteration, 0 points in contact). Without it the tangent is the exact one of the open state. Tried only after the
            // other remedies, and only for this solve (`newton` switches it back on).
            // Only while no point is in contact: a frictional patch converges linearly by design and its near-open edge points are real
            // (`contact_sweep` lost 0.4 % of its normal force to this remedy), and with free rigid translations the stabiliser keeps the
            // translation block non-singular until the master touches.
            let all_open = ev.state.contact.iter().flatten().all(|c| !c.active);
            if (since_best >= STAGNATION_ITERATIONS || creeping >= CREEP_ITERATIONS) && all_open {
                if let Some(cs) = self.contacts.as_ref().filter(|cs| cs.stabilising() && cs.n_extra() == 0) {
                    cs.set_stabilise(false);
                    self.note(EventKind::StabiliserOff, lambda, rn, format!("no 3 % gain of the best residual {best_rn:.3e} in {STAGNATION_ITERATIONS} iterations: tangent without the near-contact stabiliser"));
                    if std::env::var("NL_DEBUG").is_ok() {
                        eprintln!("STABILISER OFF at lambda {lambda:.4} (residual {rn:.3e}, best {best_rn:.3e})");
                    }
                    budget += HOLD_EXTRA_ITERATIONS;
                    ev = self.eval(&u, &q, state0, lambda, true)?;
                    r = self.residual(&ev, lambda);
                    rn = norm(&r);
                    residuals.push(rn);
                    (best_rn, since_best, creeping) = (rn, 0, 0);
                    lowest = None;
                    prev = None;
                    chord = None;
                    continue;
                }
            }
            if self.opt.drop_stagnant_passes && self.in_pass.get() && since_best >= STAGNATION_ITERATIONS {
                return Err(format!("pass stagnated (residual {rn:.3e}, best {best_rn:.3e})"));
            }
            if guarded && since_best >= STAGNATION_ITERATIONS {
                return Err(format!("{STAGNATED} (residual {rn:.3e}, best {best_rn:.3e})"));
            }
            // Backtrack when the last full step increased the residual.
            if self.opt.line_search {
                if let Some((up, qp, dp, rp)) = prev.take() {
                    if rn > rp {
                        let mut alpha = 0.5;
                        // Contact with a free rigid body can overshoot by orders of magnitude (a
                        // penalty stiffness met after free flight), so backtrack further there.
                        for _ in 0..if self.contacts.is_some() { 24 } else { 6 } {
                            let (mut ut, mut qt) = (up.clone(), qp.clone());
                            for (j, &i) in self.free.iter().enumerate() {
                                ut[i] += alpha * dp[j];
                            }
                            for k in 0..qt.len() {
                                qt[k] += alpha * dp[nf + k];
                            }
                            if let Ok(e2) = self.eval(&ut, &qt, state0, lambda, true) {
                                let r2 = self.residual(&e2, lambda);
                                let n2 = norm(&r2);
                                if n2 <= rp || (alpha < 0.05 && self.contacts.is_none()) {
                                    u = ut;
                                    q = qt;
                                    ev = e2;
                                    r = r2;
                                    rn = n2;
                                    break;
                                }
                            }
                            alpha *= 0.5;
                        }
                        residuals.push(rn);
                    }
                }
            }
            // Refactor unless a recent factor is still contracting fast enough.
            let reuse = self.opt.chord_iters > 0 && chord.as_ref().is_some_and(|(_, age)| *age < self.opt.chord_iters) && rn < 0.25 * last_rn;
            if !reuse {
                // Cholesky; with contact the (symmetrised) frictional tangent can be indefinite, so LDL^T is the fallback there.
                let k = ev.k.as_ref().expect("tangent");
                let t_fac = Instant::now();
                // (Follower loads too: the symmetric part of their load stiffness is indefinite well before the body is.)
                let fac = if self.contacts.is_some() || !self.followers.is_empty() { self.red.factor_any(k) } else { self.red.factor(k).map(crate::linear::AnyFactor::Llt) }.map_err(|e| e.to_string())?;
                self.timers[1].set(self.timers[1].get() + t_fac.elapsed().as_secs_f64());
                if fac.is_indefinite() && !self.events.borrow().iter().any(|e| e.kind == EventKind::IndefiniteTangent) {
                    self.note(EventKind::IndefiniteTangent, lambda, rn, "tangent not positive definite: LDL^T factorisation (first occurrence)");
                }
                self.factorisations.set(self.factorisations.get() + 1);
                chord = Some((fac, 0));
            }
            if std::env::var("NL_FDCHECK").is_ok() {
                self.fd_check(&ev, &u, &q, state0, lambda, &r)?;
            }
            let (fac, age) = chord.as_mut().expect("a factorization");
            let t_sol = Instant::now();
            let dx = self.newton_step(fac, &ev, &r)?;
            self.timers[2].set(self.timers[2].get() + t_sol.elapsed().as_secs_f64());
            *age += 1;
            last_rn = rn;
            let before = (u.clone(), q.clone(), dx.clone(), rn);
            for (j, &i) in self.free.iter().enumerate() {
                u[i] += dx[j];
            }
            for k in 0..q.len() {
                q[k] += dx[nf + k];
            }
            ev = self.eval(&u, &q, state0, lambda, true)?;
            r = self.residual(&ev, lambda);
            rn = norm(&r);
            if let Ok(mode) = std::env::var("NL_TRACE") {
                let dxn = dx.iter().map(|v| v * v).sum::<f64>().sqrt();
                let summary = self.contacts.as_ref().map_or(String::new(), |cs| cs.describe(&ev.state.contact));
                // The two largest residual dofs: a residual that stays put while `dx` shrinks is a discontinuity at them.
                let mut idx: Vec<usize> = (0..self.free.len()).collect();
                idx.sort_by(|&a, &b| r[b].abs().total_cmp(&r[a].abs()));
                let d = self.model.mesh.dim();
                let top: Vec<String> = idx.iter().take(2).map(|&j| {
                    let (dof, node) = (self.free[j], self.free[j] / d);
                    format!("node {node} comp {} r {:.1e} at ({:.3}, {:.3})", dof % d, r[j], self.model.mesh.nodes[node][0], self.model.mesh.nodes[node][1])
                }).collect();
                let gap = ev.stats.as_ref().map_or(0.0, |s| s.min_gap);
                eprintln!("  it rn {rn:.6e} |dx| {dxn:.1e} min gap {gap:.2e} q {q:?} {summary} | {}", top.join(" | "));
                if mode == "full" {
                    let act: Vec<String> = ev.state.contact.first().map_or(vec![], |v| v.iter().enumerate().filter(|(_, c)| c.active).map(|(i, c)| format!("{i}:{:.1e}", c.p)).collect());
                    eprintln!("    active {}", act.join(" "));
                }
            }
            residuals.push(rn);
            prev = Some(before);
        }
        if self.opt.stall_tol > 0.0 && rn.is_finite() {
            if let Some((_, lu, lq, mut lst)) = lowest.take().filter(|l| l.0 <= self.opt.stall_tol * self.scale(&ev, lambda)) {
                lst.rigid_q = lq;
                self.stalled.set(self.stalled.get() + 1);
                self.note(EventKind::StallAccepted, lambda, residuals.last().copied().unwrap_or(f64::NAN), "iteration limit; lowest iterate accepted under stall_tol");
                return Ok((lu, lst, residuals));
            }
        }
        if std::env::var("NL_DEBUG").is_ok() {
            eprintln!("newton lambda {lambda:.3e} failed (force scale {:.3e}, elastic {:.3e}): residuals {:?}", self.scale(&ev, lambda), ev.f_elem, residuals.iter().map(|r| format!("{r:.2e}")).collect::<Vec<_>>());
        }
        Err(format!("no convergence in {} iterations (residual {rn:.3e})", self.opt.max_iter))
    }

    /// Debug aid: compare the analytic tangent with central differences of the residual along a few directions.
    fn fd_check(&self, ev: &Eval, u: &[f64], q: &[f64], state0: &NlState, lambda: f64, r0: &[f64]) -> Result<(), String> {
        let nf = self.free.len();
        let m = r0.len() - nf;
        let k = ev.k.as_ref().expect("tangent");
        for trial in 0..5 {
            // Direction: smooth pseudo-random; trials 3 and 4 move only the mesh / only the rigid body.
            let mut dx: Vec<f64> = (0..nf + m).map(|i| ((i * 7919 + trial * 104729) as f64 * 0.618).sin()).collect();
            if trial == 3 {
                dx[nf..].fill(0.0);
            } else if trial == 4 {
                dx[..nf].fill(0.0);
            }
            let mut du = vec![0.0; u.len()];
            for (j, &i) in self.free.iter().enumerate() {
                du[i] = dx[j];
            }
            let mut kd = vec![0.0; u.len()];
            k.matvec_add(&self.pat, &du, &mut kd);
            let mut jd: Vec<f64> = self.free.iter().map(|&i| kd[i]).collect();
            let dq: Vec<f64> = dx[nf..].to_vec();
            if let Some(ex) = &ev.ex {
                let ndm = self.model.mesh.n_dofs();
                for (f, &dof) in self.free.iter().enumerate() {
                    for j in 0..m {
                        jd[f] += ex.kuq[j * ndm + dof] * dq[j];
                    }
                }
                for i in 0..m {
                    let mut v: f64 = (0..m).map(|j| ex.kqq[i * m + j] * dq[j]).sum();
                    for (f, &dof) in self.free.iter().enumerate() {
                        v += ex.kuq[i * ndm + dof] * dx[f];
                    }
                    jd.push(v);
                }
            }
            let h = std::env::var("NL_FDH").ok().and_then(|v| v.parse().ok()).unwrap_or(1e-7);
            let eval_at = |sgn: f64| -> Result<Vec<f64>, String> {
                let mut ut = u.to_vec();
                for (j, &i) in self.free.iter().enumerate() {
                    ut[i] += sgn * h * dx[j];
                }
                let qt: Vec<f64> = q.iter().zip(&dq).map(|(a, b)| a + sgn * h * b).collect();
                let e = self.eval(&ut, &qt, state0, lambda, false)?;
                Ok(self.residual(&e, lambda))
            };
            let (rp, rm) = (eval_at(1.0)?, eval_at(-1.0)?);
            let fd: Vec<f64> = rp.iter().zip(&rm).map(|(a, b)| (a - b) / (2.0 * h)).collect();
            let err_u = (0..nf).map(|i| (fd[i] - jd[i]).powi(2)).sum::<f64>().sqrt() / norm(&jd[..nf]).max(1e-300);
            let err_q = (nf..nf + m).map(|i| (fd[i] - jd[i]).powi(2)).sum::<f64>().sqrt() / norm(&jd[nf..]).max(1e-300);
            eprintln!("  fdcheck trial {trial}: free-row rel err {err_u:.2e}, extra-row rel err {err_q:.2e}, |Jd_q| {:.3e}", norm(&jd[nf..]));
        }
        let _ = r0;
        Ok(())
    }

    fn initial_state(&self) -> NlState {
        let mut s = NlState::new(&self.model.mesh);
        if let Some(cs) = &self.contacts {
            s.contact = cs.initial_state(&self.model.mesh, &self.pat);
            s.rigid_q = vec![0.0; cs.n_extra()];
        }
        s
    }

    /// The state a run starts from: rest, or the converged `start` (the displacements and contact states of
    /// interfaces that existed before; bodies appended later start at rest).
    fn initial_with_start(&self) -> Result<(Vec<f64>, NlState, f64), String> {
        let n = self.model.mesh.n_dofs();
        let (mut u, mut state) = (vec![0.0; n], self.initial_state());
        if let Some(st) = self.start {
            if st.u.len() > n {
                return Err("the start state does not belong to this model".into());
            }
            u[..st.u.len()].copy_from_slice(&st.u);
            if let Some(gp) = &st.gp {
                if gp.len() == state.gp.len() {
                    state.gp = gp.clone();
                }
            }
            for (i, c) in st.contact.iter().enumerate() {
                if let (Some(c), Some(slot)) = (c, state.contact.get_mut(i)) {
                    if c.len() != slot.len() {
                        return Err("the start state's contact points do not match".into());
                    }
                    slot.copy_from_slice(c);
                }
            }
        }
        Ok((u, state, self.start.map_or(0.0, |s| s.lambda)))
    }

    /// Augmented-Lagrangian passes at a converged load factor: update the multipliers from the converged pressures
    /// and re-solve until they stop changing, then commit the slip history. `residuals` collects the Newton work.
    /// `start` is the state at the start of the step: every pass integrates the plastic strain from it (not from the
    /// previous pass's state, which already holds the plastic strain of an unconverged-multiplier iterate), so the state a step
    /// returns is the one `start` and the final displacements reproduce.
    fn refine_contact(&self, lambda_prev: f64, target: f64, start: &NlState, mut un: Vec<f64>, mut sn: NlState, residuals: &mut Vec<f64>) -> (Vec<f64>, NlState) {
        let Some(cs) = &self.contacts else { return (un, sn) };
        // The multipliers `un` was solved for. The update that ends the passes is not re-solved, and a state that pairs
        // `un` with the updated multipliers is off by that update: reactions and master forces read off it miss the
        // equilibrium by `outer_tol x` the fit pressure, which is large next to a small applied load.
        let mut solved = sn.contact.clone();
        let mut ended = false;
        for pass in 0..self.opt.max_outer {
            solved = sn.contact.clone();
            let chg = cs.update_multipliers(&mut sn.contact);
            if chg < self.opt.outer_tol {
                ended = true;
                break;
            }
            self.in_pass.set(true);
            let from_start = NlState { gp: start.gp.clone(), contact: sn.contact.clone(), rigid_q: sn.rigid_q.clone() };
            let solved_pass = self.newton(lambda_prev, target, &un, &from_start);
            self.in_pass.set(false);
            match solved_pass {
                Ok((u2, s2, r2)) => {
                    if std::env::var("NL_DEBUG").is_ok() {
                        eprintln!("  AL pass at lambda {target:.4}: multiplier change {chg:.2e}, {} residual evaluations", r2.len());
                    }
                    un = u2;
                    sn = s2;
                    residuals.extend(r2);
                }
                Err(e) => {
                    self.note(EventKind::OuterNotConverged, target, f64::NAN, format!("an augmented-Lagrangian pass failed (multiplier change {chg:.2e}): {e}"));
                    ended = true;
                    break;
                }
            }
            if pass + 1 == self.opt.max_outer {
                self.note(EventKind::OuterNotConverged, target, f64::NAN, format!("{} passes left the multiplier change at {chg:.2e} (outer_tol {:.1e})", self.opt.max_outer, self.opt.outer_tol));
            }
        }
        for (pts, old) in sn.contact.iter_mut().zip(&solved) {
            for (p, o) in pts.iter_mut().zip(old) {
                if ended {
                    p.lam_n = o.lam_n;
                }
                // The friction multiplier is the friction of the iterate: committing the slip history zeroes the slip, so
                // the friction a re-evaluation reproduces is exactly the multiplier.
                p.lam_t = if p.active { p.fric } else { [0.0; 3] };
            }
        }
        cs.commit_history(&mut sn.contact);
        (un, sn)
    }

    fn run_load_control(&mut self) -> Result<NlSolution, String> {
        let (mut u, mut state, lambda0) = self.initial_with_start()?;
        let (mut lambda, dl_max) = (lambda0, 1.0 / self.opt.steps.max(1) as f64);
        let mut dl = self.opt.first_step * dl_max;
        let (mut steps, mut cuts_total, mut stagnated_cuts, mut cuts_all) = (Vec::new(), 0usize, 0usize, 0usize);
        // `NlOptions::secant_predictor`: the displacement increment of the last accepted step and its load-factor length.
        // With a non-zero prescribed displacement the tangent predictor of `newton_iterations` starts the step instead.
        let secant = self.opt.secant_predictor && self.fixed.iter().all(|&i| self.bc.value[i] == 0.0);
        let mut last: Option<(Vec<f64>, f64)> = None;
        while lambda < 1.0 - 1e-12 {
            if self.opt.interrupt.triggered() {
                return Ok(self.finish(u, state, lambda, steps, Stop::Interrupted));
            }
            let target = (lambda + dl).min(1.0);
            let lambda_before = lambda;
            let predicted = last.as_ref().map(|(du, length)| {
                let (mut guess, ratio) = (u.clone(), (target - lambda) / length);
                for &i in &self.free {
                    guess[i] += ratio * du[i];
                }
                guess
            });
            match self.newton(lambda, target, predicted.as_deref().unwrap_or(&u), &state) {
                Ok((un, sn, mut residuals)) => {
                    let (mut un, mut sn) = (un, sn);
                    // Step growth follows the Newton effort of the step itself, not of its AL passes.
                    let newton_effort = residuals.len();
                    (un, sn) = self.refine_contact(lambda, target, &state, un, sn, &mut residuals);
                    lambda = target;
                    let iterations = residuals.len();
                    let max_ep = sn.max_ep();
                    let master_force = if self.contacts.is_some() { self.eval(&un, &sn.rigid_q, &sn, lambda, false).ok().and_then(|e| e.stats).map_or(Vec::new(), |st| st.master_force) } else { Vec::new() };
                    if std::env::var("NL_DEBUG").is_ok() {
                        eprintln!("step ok lambda {target:.4} effort {newton_effort} total {} master force {:?}", residuals.len(), master_force.first());
                    }
                    // A step that carries the first master well past the target force is taken again with half the step
                    // (the force rises steeply once a body is in contact, so a uniform step can jump far over the target).
                    if self.opt.stop_at_force > 0.0 && master_force.first().is_some_and(|f| norm(f) > 1.25 * self.opt.stop_at_force) && dl > 1e-9 {
                        lambda = lambda_before;
                        dl *= 0.5;
                        continue;
                    }
                    let dep = if self.opt.ep_step > 0.0 { sn.max_ep() - state.max_ep() } else { 0.0 };
                    if dep > self.opt.ep_step && self.opt.ep_step > 0.0 && dl > dl_max / EP_STEP_FLOOR {
                        lambda = lambda_before;
                        dl = (dl * 0.9 * self.opt.ep_step / dep).max(dl_max / EP_STEP_FLOOR);
                        continue;
                    }
                    if let Some(obs) = &self.opt.observer {
                        (obs.0)(&StepEvent { step: steps.len() + 1, lambda, master_force: master_force.first().map(|f| norm(f)), factorisations: self.factorisations.get(), u: &un, before: &state });
                    }
                    steps.push(StepInfo { lambda, iterations, residuals, max_ep, plastic_fraction: sn.plastic_fraction(), cuts: cuts_total, indefinite: false, master_force });
                    if secant {
                        last = Some((un.iter().zip(&u).map(|(a, b)| a - b).collect(), target - lambda_before));
                    }
                    u = un;
                    *self.last_start.borrow_mut() = Some(state.clone());
                    state = sn;
                    cuts_total = 0;
                    stagnated_cuts = 0; // (per load step, as documented: the budget was cumulative over the whole analysis)
                    // Frictional contact converges linearly (the sliding traction is frozen in the tangent), so
                    // its first pass legitimately takes 10-15 iterations.
                    if newton_effort <= if self.contacts.is_some() { 16 } else { 5 } && (self.opt.ep_step == 0.0 || dep <= 0.5 * self.opt.ep_step) {
                        dl = (dl * 1.5).min(dl_max);
                    }
                    if self.opt.failure_ep.is_some_and(|lim| max_ep >= lim)
                        || self.opt.failure_monitor.as_ref().is_some_and(|monitor| (monitor.0)(&state)) {
                        return Ok(self.finish(u, state, lambda, steps, Stop::FailureStrain));
                    }
                    if self.opt.stop_at_force > 0.0 && steps.last().and_then(|s| s.master_force.first()).is_some_and(|f| norm(f) >= self.opt.stop_at_force) {
                        return Ok(self.finish(u, state, lambda, steps, Stop::ForceReached));
                    }
                    if (self.opt.stop_on_plateau && load_flat(&steps, 0.012)) || (self.opt.stop_on_fall > 0.0 && load_fell(&steps, self.opt.stop_on_fall)) {
                        return Ok(self.finish(u, state, lambda, steps, Stop::Plateau));
                    }
                }
                Err(e) => {
                    if self.opt.interrupt.triggered() {
                        return Ok(self.finish(u, state, lambda, steps, Stop::Interrupted));
                    }
                    if std::env::var("NL_DEBUG").is_ok() {
                        eprintln!("step to lambda {target:.4} cut: {e}");
                    }
                    cuts_total += 1;
                    cuts_all += 1;
                    last = None; // the retry starts from the converged displacements
                    self.note(EventKind::StepCut, target, f64::NAN, e.clone());
                    if self.opt.stick_slip_guard && e.starts_with(STAGNATED) {
                        stagnated_cuts += 1;
                        if stagnated_cuts > STAGNATION_CUTS {
                            return Ok(self.finish(u, state, lambda, steps, Stop::NoConvergence(e)));
                        }
                    }
                    dl *= 0.5;
                    // A displacement-driven pin that cannot be pushed further once its load has all but flattened has
                    // reached its limit state (Newton fails on the singular plateau): not a failure.
                    if self.opt.stop_on_plateau && cuts_total >= 2 && load_flat(&steps, 0.04) {
                        return Ok(self.finish(u, state, lambda, steps, Stop::Plateau));
                    }
                    if cuts_total > self.opt.max_cuts {
                        return Ok(self.finish(u, state, lambda, steps, Stop::NoConvergence(e)));
                    }
                    if cuts_all > self.opt.max_cuts_total {
                        let msg = format!("{} step cuts over the analysis (budget {}) without reaching the full load; last failure: {e}", cuts_all, self.opt.max_cuts_total);
                        return Ok(self.finish(u, state, lambda, steps, Stop::NoConvergence(msg)));
                    }
                }
            }
        }
        Ok(self.finish(u, state, lambda, steps, Stop::Completed))
    }

    fn run_arc_length(&mut self, ds0: f64, lambda_max: f64, max_steps: usize) -> Result<NlSolution, String> {
        let (mut u, mut state, lambda0) = self.initial_with_start()?;
        let (mut lambda, mut ds) = (lambda0, ds0);
        let mut steps: Vec<StepInfo> = Vec::new();
        let mut dir: Option<(Vec<f64>, f64)> = None; // previous converged increment (free dofs, load factor)
        let mut cuts = 0usize;
        let fext_free: Vec<f64> = self.free.iter().map(|&i| self.f_ext[i]).collect();
        while steps.len() < max_steps {
            if self.opt.interrupt.triggered() {
                return Ok(self.finish(u, state, lambda, steps, Stop::Interrupted));
            }
            if lambda >= lambda_max {
                return Ok(self.finish(u, state, lambda, steps, Stop::Completed));
            }
            // Start every step from an equilibrated state: a contact (or friction) state accepted a hair above the
            // tolerance leaves a residual the arc-length constraint cannot remove once the arc gets short. One
            // load-controlled Newton at the current load (the arc-length path itself passes through such states).
            if self.contacts.is_some() && !steps.is_empty() {
                if let Ok((up, sp, _)) = self.newton(lambda, lambda, &u, &state) {
                    u = up;
                    state = sp;
                }
            }
            // Predictor: the first step follows the tangent response to the load; every later step
            // extrapolates the previous converged increment (a secant predictor), which stays on the
            // path through limit points and perfect-plasticity plateaus where the tangent is singular
            // and the sign of K^-1 f is meaningless.
            let (mut du, mut dlam): (Vec<f64>, f64) = match dir.as_ref().filter(|(d, _)| norm(d) > 1e-300) {
                Some((dprev, dlprev)) => {
                    let k = ds / norm(dprev);
                    (dprev.iter().map(|v| v * k).collect(), dlprev * k)
                }
                None => {
                    let ev0 = match self.eval(&u, &state.rigid_q, &state, lambda, true) {
                        Ok(e) => e,
                        Err(e) => return Ok(self.finish(u, state, lambda, steps, Stop::NoConvergence(e))),
                    };
                    let mut duf = fext_free.clone();
                    if let Err(e) = self.solve_any(&ev0, &mut duf) {
                        return Ok(self.finish(u, state, lambda, steps, Stop::NoConvergence(e)));
                    }
                    let k = ds / norm(&duf).max(1e-300);
                    (duf.iter().map(|v| v * k).collect(), k)
                }
            };
            let mut converged = None;
            let mut residuals = Vec::new();
            let mut failed = false;
            let mut reason = String::new();
            let mut indefinite = false;
            for _ in 0..=self.opt.max_iter {
                let mut ut = u.clone();
                for (j, &i) in self.free.iter().enumerate() {
                    ut[i] += du[j];
                }
                let ev = match self.eval(&ut, &state.rigid_q, &state, lambda + dlam, true) {
                    Ok(e) => e,
                    Err(e) => {
                        failed = true;
                        reason = format!("element evaluation failed: {e}");
                        break;
                    }
                };
                let lam = lambda + dlam;
                let r = self.residual(&ev, lam);
                let rn = norm(&r);
                residuals.push(rn);
                if rn <= self.opt.tol * self.scale(&ev, lam) || rn <= self.abs_tol(&ev) {
                    converged = Some((ut, ev.state, lam));
                    break;
                }
                if !rn.is_finite() {
                    failed = true;
                    reason = "non-finite residual".into();
                    break;
                }
                let mut dur: Vec<f64> = r.iter().map(|v| -v).collect();
                let mut duf2 = fext_free.clone();
                match self.solve2(&ev, &mut dur, &mut duf2) {
                    Ok(ind) => indefinite |= ind,
                    Err(e) => {
                        failed = true;
                        reason = format!("tangent solve failed: {e}");
                        break;
                    }
                }
                // |du + dur + dl duf2|^2 = ds^2.
                let base: Vec<f64> = du.iter().zip(&dur).map(|(a, b)| a + b).collect();
                let a: f64 = duf2.iter().map(|v| v * v).sum();
                let b: f64 = duf2.iter().zip(&base).map(|(x, y)| x * y).sum();
                let c: f64 = base.iter().map(|v| v * v).sum::<f64>() - ds * ds;
                let disc = b * b - a * c;
                if disc < 0.0 || a <= 0.0 {
                    failed = true;
                    reason = format!("the arc-length constraint has no real root (discriminant {disc:.3e})");
                    break;
                }
                let (r1, r2) = ((-b + disc.sqrt()) / a, (-b - disc.sqrt()) / a);
                // The root that keeps going the same way as the increment so far.
                let dot = |dl: f64| -> f64 { du.iter().zip(base.iter().zip(&duf2)).map(|(d0, (bb, ff))| d0 * (bb + dl * ff)).sum() };
                let ddl = if dot(r1) >= dot(r2) { r1 } else { r2 };
                for j in 0..du.len() {
                    du[j] = base[j] + ddl * duf2[j];
                }
                dlam += ddl;
            }
            match (converged, failed) {
                (Some((un, sn, lam)), false) => {
                    // The step overshot the target load: land on it exactly with a load-controlled step from the last
                    // converged state (the arc-length path has found the contact; load control finishes it).
                    if lam > lambda_max {
                        return match self.newton(lambda, lambda_max, &u, &state) {
                            Ok((ul, sl, mut res)) => {
                                let (ul, sl) = self.refine_contact(lambda, lambda_max, &state, ul, sl, &mut res);
                                let (max_ep, iterations) = (sl.max_ep(), res.len());
                                steps.push(StepInfo { lambda: lambda_max, iterations, residuals: res, max_ep, plastic_fraction: sl.plastic_fraction(), cuts, indefinite, master_force: Vec::new() });
                                Ok(self.finish(ul, sl, lambda_max, steps, Stop::Completed))
                            }
                            Err(_) => {
                                // Not landing is not fatal: shorten the arc and try again from here.
                                cuts += 1;
                                ds *= 0.5;
                                if cuts > self.opt.max_cuts {
                                    return Ok(self.finish(u, state, lambda, steps, Stop::NoConvergence(format!("could not land on lambda {lambda_max}"))));
                                }
                                continue;
                            }
                        };
                    }
                    let (un, sn) = if self.contacts.is_some() {
                        let mut extra = Vec::new();
                        self.refine_contact(lam, lam, &state, un, sn, &mut extra)
                    } else {
                        (un, sn)
                    };
                    let max_ep = sn.max_ep();
                    let iterations = residuals.len();
                    if std::env::var("NL_DEBUG").is_ok() {
                        eprintln!("arc step ok: lambda {lam:.5e} ds {ds:.2e} iterations {iterations}");
                    }
                    steps.push(StepInfo { lambda: lam, iterations, residuals, max_ep, plastic_fraction: sn.plastic_fraction(), cuts, indefinite, master_force: Vec::new() });
                    dir = Some((du, dlam));
                    u = un;
                    *self.last_start.borrow_mut() = Some(state.clone());
                    state = sn;
                    lambda = lam;
                    cuts = 0;
                    if iterations <= 4 {
                        ds = (ds * 1.5).min(4.0 * ds0);
                    } else if iterations > 8 {
                        ds *= 0.6;
                    }
                    if self.opt.failure_ep.is_some_and(|lim| max_ep >= lim)
                        || self.opt.failure_monitor.as_ref().is_some_and(|monitor| (monitor.0)(&state)) {
                        return Ok(self.finish(u, state, lambda, steps, Stop::FailureStrain));
                    }
                }
                _ => {
                    if std::env::var("NL_DEBUG").is_ok() {
                        eprintln!("arc step from lambda {lambda:.5e} failed at ds {ds:.2e}: {reason} (residuals {:?})", residuals.iter().map(|r| format!("{r:.1e}")).collect::<Vec<_>>());
                    }
                    cuts += 1;
                    ds *= 0.5;
                    if reason.is_empty() {
                        reason = format!("no convergence in {} iterations (residuals {:?})", self.opt.max_iter, residuals.iter().rev().take(4).rev().map(|r| format!("{r:.2e}")).collect::<Vec<_>>());
                    }
                    self.note(EventKind::StepCut, lambda, residuals.last().copied().unwrap_or(f64::NAN), reason.clone());
                    if cuts > self.opt.max_cuts {
                        return Ok(self.finish(u, state, lambda, steps, Stop::NoConvergence(format!("arc-length step could not converge at lambda {lambda:.5} (ds {ds:.2e}): {reason}"))));
                    }
                }
            }
        }
        Ok(self.finish(u, state, lambda, steps, Stop::StepLimit))
    }
}

#[cfg(test)]
mod tangent_tests {
    use super::*;

    /// The 2D specialisation of the element tangent equals the generic 9 x 9 contraction.
    #[test]
    fn the_2d_tangent_accumulation_matches_the_generic_one() {
        let nn = 9;
        let nd = 2 * nn;
        let gr: Vec<f64> = (0..nn * 2).map(|i| ((i * 37 + 11) as f64 * 0.731).sin()).collect();
        let nsh = vec![0.1; nn];
        let mut tangent = [[0.0f64; 9]; 9];
        for r in 0..9 {
            for c in 0..9 {
                tangent[r][c] = ((r * 13 + c * 7 + 3) as f64 * 0.37).cos();
            }
        }
        let (mut a, mut b) = (vec![0.0; nd * nd], vec![0.0; nd * nd]);
        accumulate_tangent_generic(&mut a, nn, 2, nd, &gr, &nsh, 1.0, false, &tangent, 0.7);
        accumulate_tangent_2d(&mut b, nn, &gr, &tangent, 0.7);
        let diff = a.iter().zip(&b).fold(0.0f64, |m, (x, y)| m.max((x - y).abs()));
        assert!(diff < 1e-12, "{diff:e}");
    }

    /// The column-restricted accumulation equals, bit for bit, the full 9-term contraction with the dense `dH/du` it replaced
    /// (axisymmetric 2D with its hoop entry, and 3D).
    #[test]
    fn the_sparse_generic_tangent_accumulation_is_the_dense_contraction() {
        for (nn, d, axisym) in [(6usize, 2usize, true), (10, 3, false)] {
            let nd = nn * d;
            let gr: Vec<f64> = (0..nn * d).map(|i| ((i * 37 + 11) as f64 * 0.731).sin()).collect();
            let nsh: Vec<f64> = (0..nn).map(|i| 0.05 + 0.01 * i as f64).collect();
            let (radius, w) = (1.3, 0.7);
            let mut tangent = [[0.0f64; 9]; 9];
            for r in 0..9 {
                for c in 0..9 {
                    tangent[r][c] = ((r * 13 + c * 7 + 3) as f64 * 0.37).cos();
                }
            }
            // The dense reference: the 9-vector dH/du of every dof written out, all nine terms summed.
            let mut ba = vec![[0.0f64; 9]; nd];
            for a in 0..nn {
                for i in 0..d {
                    for jj in 0..d {
                        ba[a * d + i][3 * i + jj] = gr[a * d + jj];
                    }
                    if axisym && i == 0 {
                        ba[a * d][8] = nsh[a] / radius;
                    }
                }
            }
            let ab: Vec<[f64; 9]> = (0..nd).map(|b| std::array::from_fn(|r| (0..9).map(|c| tangent[r][c] * ba[b][c]).sum())).collect();
            let mut dense = vec![0.0; nd * nd];
            for a in 0..nd {
                for b in 0..nd {
                    dense[a * nd + b] += w * (0..9).map(|r| ba[a][r] * ab[b][r]).sum::<f64>();
                }
            }
            let mut sparse = vec![0.0; nd * nd];
            accumulate_tangent_generic(&mut sparse, nn, d, nd, &gr, &nsh, radius, axisym, &tangent, w);
            assert_eq!(dense, sparse, "nn {nn}, d {d}, axisymmetric {axisym}");
        }
    }
}

#[cfg(test)]
mod plateau_tests {
    use super::*;

    fn step(lambda: f64, load: f64) -> StepInfo {
        StepInfo { lambda, iterations: 5, residuals: vec![], max_ep: 0.0, plastic_fraction: 0.0, cuts: 0, indefinite: false, master_force: vec![[load, 0.0, 0.0]] }
    }

    #[test]
    fn a_plateau_is_read_on_travel_not_on_the_number_of_steps() {
        // Rising load with regular steps: not flat. Flat over 6 % of the travel: flat.
        let rising: Vec<StepInfo> = (1..=10).map(|i| step(0.03 * i as f64, 1000.0 * i as f64)).collect();
        assert!(!load_flat(&rising, 0.012));
        let mut flat = rising.clone();
        flat.extend((11..=13).map(|i| step(0.03 * i as f64, 10_000.0)));
        assert!(load_flat(&flat, 0.012), "flat over the last 9 % of the travel");
        // After a convergence trouble the steps shrink: three equal loads over a sliver of travel say nothing.
        let mut tiny = rising.clone();
        tiny.extend([step(0.3005, 10_000.0), step(0.3011, 10_000.0), step(0.3015, 10_000.0)]);
        assert!(!load_flat(&tiny, 0.012), "tiny steps must not read as a plateau");
        // A falling load is flat (the collapse is behind it).
        let mut falling = rising;
        falling.extend((11..=14).map(|i| step(0.03 * i as f64, 10_000.0 - 400.0 * (i - 10) as f64)));
        assert!(load_flat(&falling, 0.012));
        assert!(load_fell(&falling, 0.1) && !load_fell(&falling, 0.2));
    }
}

#[cfg(test)]
mod scatter_guard_tests {
    use super::*;
    use crate::element::ElementKind;
    use crate::mesh::Elastic;
    use mechanics_core::hardening::Hardening;

    /// `assemble_nl` writes the Gauss-point state through raw pointers: a state that does not span the plastic
    /// elements must be refused, not written past its end.
    #[test]
    fn a_gauss_point_state_that_does_not_span_the_elements_is_refused() {
        let mut mesh = Mesh::new(Physics::PlaneStress { thickness: 1.0 });
        for x in [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]] {
            mesh.add_node(x);
        }
        mesh.add_block(ElementKind::Quad4, vec![0, 1, 2, 3], Elastic::new(1000.0, 0.3), "plate").unwrap();
        mesh.set_plasticity(0, J2::small(Hardening::linear(1.0e30, 0.0, 1.0).unwrap())).unwrap();
        let pat = Pattern::new(&mesh).unwrap();
        let old = NlState::new(&mesh);
        let u = vec![0.0; mesh.n_dofs()];

        let mut new = old.clone();
        let (f, k) = assemble_nl(&mesh, &pat, &u, &old, &mut new, true).unwrap();
        assert_eq!(f.len(), mesh.n_dofs());
        assert!(k.is_some());

        let mut short = old.clone();
        short.gp[0].pop();
        let err = assemble_nl(&mesh, &pat, &u, &old, &mut short, false).unwrap_err();
        assert!(err.contains("Gauss-point state shorter"), "{err}");
        let mut none = old.clone();
        none.gp[0].clear();
        assert!(assemble_nl(&mesh, &pat, &u, &old, &mut none, false).is_err());
    }
}

#[cfg(test)]
mod elastic_cache_tests {
    use super::*;
    use crate::element::ElementKind;
    use crate::mesh::Elastic;
    use mechanics_core::hardening::Hardening;

    /// Two small-strain plastic hexahedra and one elastic one in a row. The element tangents the cache reuses are those of the
    /// elastic block and of the plastic elements while every Gauss point is elastic; a solve with the cache equals one without it
    /// bit for bit, over a path that is elastic, then yields in part of the plastic block, then is elastic again.
    #[test]
    fn a_cached_elastic_tangent_changes_nothing() {
        let mut mesh = Mesh::new(Physics::Solid);
        let node = |mesh: &mut Mesh, i: usize| {
            for z in 0..2 {
                for y in 0..2 {
                    mesh.add_node([i as f64, y as f64 * 0.8, z as f64 * 0.6]);
                }
            }
        };
        for i in 0..4 {
            node(&mut mesh, i);
        }
        // Node `4 i + 2 z + y`; hexahedron `i` between slabs `i` and `i + 1`, in the reference corner order.
        let hex = |i: usize| -> Vec<usize> {
            let n = |x: usize, y: usize, z: usize| 4 * (i + x) + 2 * z + y;
            vec![n(0, 0, 0), n(1, 0, 0), n(1, 1, 0), n(0, 1, 0), n(0, 0, 1), n(1, 0, 1), n(1, 1, 1), n(0, 1, 1)]
        };
        mesh.add_block(ElementKind::Hex8, [hex(0), hex(1)].concat(), Elastic::new(1000.0, 0.3), "plastic").unwrap();
        mesh.add_block(ElementKind::Hex8, hex(2), Elastic::new(2000.0, 0.25), "elastic").unwrap();
        mesh.set_plasticity(0, J2::small(Hardening::linear(2.0, 50.0, 1.0).unwrap())).unwrap();
        let pat = Pattern::new(&mesh).unwrap();
        let cache = ElasticCache::new(&mesh);
        let n = mesh.n_dofs();
        let shape: Vec<f64> = (0..n).map(|i| ((i * 31 + 7) as f64 * 0.37).sin()).collect();
        let mut old = NlState::new(&mesh);
        let mut cached_hits = 0;
        // Elastic, yielding (the second element's strain is larger), elastic again at the committed plastic state, elastic again.
        for (round, scale) in [1e-5, 0.02, 1e-5, 1e-5].into_iter().enumerate() {
            let u: Vec<f64> = shape.iter().enumerate().map(|(i, s)| scale * s * (1.0 + 0.4 * (i / 12) as f64)).collect();
            let (mut a, mut b) = (old.clone(), old.clone());
            let (fa, ka) = assemble_nl(&mesh, &pat, &u, &old, &mut a, true).unwrap();
            let (fb, kb) = assemble_nl_cached(&mesh, &pat, &u, &old, &mut b, true, Some(&cache)).unwrap();
            assert_eq!(fa, fb, "round {round}: internal force");
            assert_eq!(ka.unwrap().vals, kb.unwrap().vals, "round {round}: tangent");
            assert_eq!(a.gp, b.gp, "round {round}: material state");
            cached_hits = cache.slots.iter().flatten().filter(|s| s.get().is_some()).count();
            if round == 1 {
                assert!(a.max_ep() > 0.0, "the second round must yield somewhere");
                old = a;
            }
        }
        assert!(cached_hits >= 2, "the elastic block and an elastic plastic element were cached ({cached_hits})");

        // Marginal yield: a hardened point a hair past its yield surface. The plastic increment rounds away (the state does not
        // change) but the tangent is the plastic one, so an unchanged state is no proof that the cached elastic matrix applies. A
        // steep hardening segment makes the increment small enough to round away over a wide band of strains.
        let steep = Hardening::table(&[(0.0, 2.0), (1.0, 2.5), (2.0, 1.0e5)]).unwrap();
        mesh.set_plasticity(0, J2::small(steep)).unwrap();
        let cache = ElasticCache::new(&mesh);
        let hardened: GpState = [2.0, -1.0, -1.0, 2.0, 1.5, 1.0, 1.0 + 1e-6];
        let mut past = NlState::new(&mesh);
        past.gp[0].fill(hardened);
        let at_yield = steep.stress(hardened[6]) / (3.0f64.sqrt() * (1000.0 / 2.6));
        let strained = |gamma: f64| -> Vec<f64> {
            let e = [[2.0, 2.0 + 0.5 * gamma, 1.0], [2.0 + 0.5 * gamma, -1.0, 1.5], [1.0, 1.5, -1.0]];
            mesh.nodes.iter().flat_map(|x| (0..3).map(|i| (0..3).map(|k| e[i][k] * x[k]).sum::<f64>()).collect::<Vec<_>>()).collect()
        };
        // Inside the yield surface: fills the cache and gives the elastic matrix to compare with.
        let mut inside = past.clone();
        let k_elastic = assemble_nl_cached(&mesh, &pat, &strained(0.5 * at_yield), &past, &mut inside, true, Some(&cache)).unwrap().1.unwrap().vals;
        let mut marginal = 0;
        for step in -40i32..=40 {
            let u = strained(at_yield * (1.0 + 2e-13 * f64::from(step)));
            let (mut a, mut b) = (past.clone(), past.clone());
            let (fa, ka) = assemble_nl(&mesh, &pat, &u, &past, &mut a, true).unwrap();
            let (fb, kb) = assemble_nl_cached(&mesh, &pat, &u, &past, &mut b, true, Some(&cache)).unwrap();
            let ka = ka.unwrap().vals;
            assert_eq!(fa, fb, "step {step}: internal force");
            assert_eq!(a.gp, b.gp, "step {step}: material state");
            assert_eq!(ka, kb.unwrap().vals, "step {step}: tangent");
            let plastic_tangent = ka.iter().zip(&k_elastic).any(|(x, y)| (x - y).abs() > 1e-6 * y.abs().max(1.0));
            marginal += usize::from(plastic_tangent && a.gp == past.gp);
        }
        assert!(marginal > 0, "no step had an unchanged state with a plastic tangent");
    }
}
