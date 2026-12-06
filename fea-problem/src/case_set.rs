//! Multi-case analysis: solve every load case in one go, combine cases with factors, compare them, envelope them.
//!
//! Everything here works in the problem's own internal unit system (`Problem::units`): the numbers are whatever the solves
//! produced, factors are dimensionless, and nothing converts a unit. The display layer converts at the very end.
//!
//! * [`solve_case_set`] solves each case (a failing case keeps its reason, the others still solve) and then each
//!   [`CaseCombination`]: by superposition of the case results when the problem is linear static ([`Problem::combination_refusal`]
//!   says why it is not), else as a load case of its own ([`Problem::combined_case`]) because contact, plasticity and fixed
//!   temperatures do not superpose.
//! * [`CaseSet::difference`], [`CaseSet::extremes_table`], [`CaseSet::envelope`] compare and envelope entries (cases and
//!   combinations) node by node and element by element; they need entries that share one mesh.
//! * [`CaseSet::probe_table`] reads a [`crate::probe::Probe`] (a node, an element or a point) for every entry.

use crate::case_adapt::{common_adaptive_refusal, solve_cases_adaptive, solve_on_mesh};
use crate::cases::LoadCase;
use crate::probe::Probe;
use crate::problem::{Analysis, Geometry, Problem, Support};
use crate::solve::{field_values, node_moduli, solve_observed, Field, Solved};
use crate::thermal::Study;
use fea_core::Mesh;

/// A solve plus what the entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// `Problem::cases[i]` (or the whole problem when it has no cases).
    Case(usize),
    /// `Problem::combinations[i]`.
    Combination(usize),
}

/// How a combination's result was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// A solve of the case's own loads and supports.
    Solved,
    /// `sum factor * (case result)` of a linear static problem.
    Superposed,
}

/// The result of a superposition: displacements and nodal stresses on the mesh of its terms. Plastic strain and temperature are
/// absent (a problem that has them is never superposed).
#[derive(Debug, Clone)]
pub struct Superposed {
    pub u: Vec<f64>,
    pub nodal: Vec<[f64; 6]>,
    moduli: Vec<(f64, f64)>,
    dim: usize,
}

impl Superposed {
    pub fn node_values(&self, field: Field) -> Vec<f64> {
        match field {
            Field::Temperature | Field::PlasticStrain => vec![0.0; self.nodal.len()],
            _ => field_values(self.dim, &self.u, &self.nodal, field, &self.moduli),
        }
    }
}

#[derive(Clone)]
pub enum Data {
    Solved(Box<Solved>),
    Superposed(Box<Superposed>),
}

impl Data {
    pub fn node_values(&self, field: Field) -> Vec<f64> {
        match self {
            Data::Solved(s) => s.node_values(field),
            Data::Superposed(s) => s.node_values(field),
        }
    }
    pub fn u(&self) -> &[f64] {
        match self {
            Data::Solved(s) => &s.u,
            Data::Superposed(s) => &s.u,
        }
    }
    pub fn nodal(&self) -> &[[f64; 6]] {
        match self {
            Data::Solved(s) => &s.nodal,
            Data::Superposed(s) => &s.nodal,
        }
    }
    pub fn solved(&self) -> Option<&Solved> {
        match self {
            Data::Solved(s) => Some(s),
            Data::Superposed(_) => None,
        }
    }
    pub fn method(&self) -> Method {
        match self {
            Data::Solved(_) => Method::Solved,
            Data::Superposed(_) => Method::Superposed,
        }
    }
}

#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    /// The result, or why there is none.
    pub data: Result<Data, String>,
}

/// One result per case, then one per combination, all of one problem.
#[derive(Clone)]
pub struct CaseSet {
    pub problem: Problem,
    pub entries: Vec<Entry>,
    /// What the run did that the person should know (adaptive refinement switched off so the cases share one mesh).
    pub notes: Vec<String>,
    /// For an imported mesh: the fingerprint of the file text the set was solved from (`case_store::import_fingerprint`).
    pub import: Option<String>,
}

/// Smallest and largest value of a field with the node where each occurs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldExtremes {
    pub min: f64,
    pub min_node: usize,
    pub min_at: [f64; 3],
    pub max: f64,
    pub max_node: usize,
    pub max_at: [f64; 3],
}

/// A row of the table of extremes: one entry, or the reason it has none.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtremesRow {
    pub entry: usize,
    pub name: String,
    pub extremes: Result<FieldExtremes, String>,
}

/// One row of a probe table: an entry's value of each requested field at the probe.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeRow {
    pub entry: usize,
    pub name: String,
    pub values: Result<Vec<f64>, String>,
}

/// Per-node and per-element minimum and maximum of a field over some entries, and the entry that gives each (the first of equal
/// values). An element's value is the mean of its nodal values (blocks in order, elements within).
#[derive(Debug, Clone)]
pub struct Envelope {
    pub field: Field,
    /// The entries enveloped.
    pub entries: Vec<usize>,
    pub node_min: Vec<f64>,
    pub node_min_entry: Vec<usize>,
    pub node_max: Vec<f64>,
    pub node_max_entry: Vec<usize>,
    pub elem_min: Vec<f64>,
    pub elem_min_entry: Vec<usize>,
    pub elem_max: Vec<f64>,
    pub elem_max_entry: Vec<usize>,
}

/// The mean of each element's nodal values (global element order: blocks in order, elements within a block).
pub fn element_means(mesh: &Mesh, node_values: &[f64]) -> Vec<f64> {
    let mut out = Vec::with_capacity(mesh.n_elems());
    for blk in &mesh.blocks {
        let nn = blk.kind.n_nodes();
        for e in 0..blk.n_elems() {
            out.push(blk.elem(e).iter().map(|&n| node_values[n]).sum::<f64>() / nn as f64);
        }
    }
    out
}

/// Two meshes with the same nodes and connectivity (what one problem's cases produce when they are solved alike).
pub fn same_mesh(a: &Mesh, b: &Mesh) -> bool {
    a.nodes == b.nodes && a.blocks.len() == b.blocks.len() && a.blocks.iter().zip(&b.blocks).all(|(x, y)| x.kind == y.kind && x.conn == y.conn)
}

impl Problem {
    /// Why the results of this problem's cases cannot be added: only a linear static analysis superposes. `None` when it can.
    pub fn superposition_refusal(&self) -> Option<String> {
        if self.study.is_thermal() {
            return Some("a thermal study has a temperature field that no case scales, so its results do not superpose".into());
        }
        if !self.bushings.is_empty() || !self.contacts.is_empty() || !self.fasteners.is_empty() || self.ties.iter().any(crate::ties::Tie::is_contact) {
            return Some("contact (bushings, contact pairs, bolts, contact ties) is nonlinear: a combination of cases is solved, not added".into());
        }
        if self.any_plastic() {
            return Some("an elastic-plastic material is nonlinear: a combination of cases is solved, not added".into());
        }
        None
    }

    /// Why `terms` (case index, factor) cannot be combined at all: they must name cases, have finite factors and agree on the
    /// supports (cases with different supports are different structures).
    fn combination_invalid(&self, terms: &[(usize, f64)]) -> Option<String> {
        if self.cases.is_empty() {
            return Some("the problem has no load cases to combine".into());
        }
        if terms.is_empty() {
            return Some("a combination needs at least one case".into());
        }
        for &(c, f) in terms {
            if c >= self.cases.len() {
                return Some(format!("a combination names case {} but there are {}", c + 1, self.cases.len()));
            }
            if !f.is_finite() {
                return Some(format!("the factor of case '{}' is not a finite number", self.cases[c].name));
            }
        }
        let first = &self.cases[terms[0].0];
        if let Some(&(c, _)) = terms.iter().find(|(c, _)| self.cases[*c].supports_off != first.supports_off) {
            return Some(format!("cases '{}' and '{}' have different supports: they are different structures and cannot be combined", first.name, self.cases[c].name));
        }
        // A prescribed displacement or a temperature change belongs to every case once: scaling the cases by factors that do not
        // add to 1 would scale it too in a sum of results, but not in the sum of loads.
        let sum: f64 = terms.iter().map(|(_, f)| f).sum();
        if (sum - 1.0).abs() > 1e-12 {
            let prescribed = self.supports.iter().enumerate().filter(|(i, _)| first.support_on(*i)).any(|(_, s)| match s {
                Support::Edge { ux, uy, uz, .. } | Support::Point { ux, uy, uz, .. } => [ux, uy, uz].iter().any(|v| v.is_some_and(|v| v != 0.0)),
            });
            if prescribed || self.delta_t != 0.0 {
                return Some("the problem has a prescribed displacement or a temperature change that no case scales: the factors of a combination must add to 1".into());
            }
        }
        None
    }

    /// Why a combination of these terms cannot be superposed (see [`Problem::superposition_refusal`]), or `None`.
    pub fn combination_refusal(&self, terms: &[(usize, f64)]) -> Option<String> {
        self.combination_invalid(terms).or_else(|| self.superposition_refusal())
    }

    /// The load case that has the loads of `sum factor_k * case_k`: solving it is solving the combination directly, whatever the
    /// physics. The cases must share their supports.
    pub fn combined_case(&self, name: &str, terms: &[(usize, f64)]) -> Result<LoadCase, String> {
        if let Some(why) = self.combination_invalid(terms) {
            return Err(why);
        }
        let mut case = LoadCase::new(name);
        case.supports_off = self.cases[terms[0].0].supports_off.clone();
        for load in 0..self.loads.len() {
            case.set_factor(load, terms.iter().map(|&(c, f)| f * self.cases[c].factor(load)).sum());
        }
        Ok(case)
    }
}

/// Solve every load case (a problem without cases is one entry), then every combination. `step(done, total, name)` is called before
/// each solve and may stop the run by returning an error; `observe` is the per-solve stage observer.
pub fn solve_case_set(p: &Problem, import_text: Option<&str>, step: &dyn Fn(usize, usize, &str) -> Result<(), String>, observe: &dyn Fn(&'static str) -> Result<(), String>) -> Result<CaseSet, String> {
    let n_cases = p.cases.len().max(1);
    let combos = p.combination_entries();
    let total = n_cases + combos.len();
    let mut entries: Vec<Entry> = Vec::with_capacity(total);
    // Cases are added, compared and enveloped node by node, so they share one mesh. Adaptive refinement follows the envelope of the
    // error estimates of all cases (`case_adapt`), which gives one common mesh; where that is not possible the set is solved on the
    // first-pass mesh they all share.
    let mut base = p.clone();
    let mut notes = Vec::new();
    let adaptive = matches!(base.geometry, Geometry::Sketch { .. }) && base.analysis != Analysis::Solid && base.mesh.adapt_passes > 0 && base.study.is_structural();
    let mut adapted: Vec<Result<Solved, String>> = Vec::new();
    let mut common: Option<Mesh> = None;
    if n_cases > 1 && adaptive {
        match common_adaptive_refusal(&base) {
            None => {
                let r = solve_cases_adaptive(&base, n_cases, total, import_text, step, observe)?;
                if !r.note.is_empty() {
                    notes.push(r.note);
                }
                adapted = r.solved;
                common = r.mesh;
            }
            Some(why) => notes.push(format!("Adaptive refinement is off for a set of load cases: {why}. Every case is solved on the same mesh so the results can be added, compared and enveloped.")),
        }
        if common.is_none() {
            base.mesh.adapt_passes = 0;
        }
    } else if n_cases > 1 && matches!(base.geometry, Geometry::Sketch { .. }) && base.analysis != Analysis::Solid && base.mesh.adapt_passes == 0 && base.study == Study::Structural && !base.any_plastic() && base.bushings.is_empty() && base.contacts.is_empty() && base.fasteners.is_empty() && base.ties.is_empty() {
        let r = solve_cases_adaptive(&base, n_cases, total, import_text, step, observe)?;
        adapted = r.solved;
        common = r.mesh;
    }
    let mut adapted = adapted.into_iter();
    for k in 0..n_cases {
        let name = p.cases.get(k).map_or_else(|| if p.name.is_empty() { "Problem".to_string() } else { p.name.clone() }, |c| c.name.clone());
        let result = match adapted.next() {
            Some(result) => result,
            None => {
                step(k, total, &name)?;
                let mut q = base.clone();
                q.active_case = k;
                solve_observed(&q, import_text, observe)
            }
        };
        entries.push(Entry { name, kind: EntryKind::Case(k), data: result.map(|s| Data::Solved(Box::new(s))) });
    }
    let import = matches!(p.geometry, Geometry::Imported { .. }).then(|| import_text.map(crate::case_store::import_fingerprint)).flatten();
    let mut set = CaseSet { problem: p.clone(), entries, notes, import };
    for (k, combo) in combos.into_iter().enumerate() {
        step(n_cases + k, total, &combo.name)?;
        let data = match &combo.refusal {
            Some(why) => Err(why.clone()),
            None => match p.combination_refusal(&combo.terms) {
                None => set.superpose(&combo.terms).map(|s| Data::Superposed(Box::new(s))),
                // Not linear static: the combination (each end pattern of a ranged one) is a load case of its own, solved (on the
                // common mesh when the set has one).
                Some(_) if p.combination_invalid(&combo.terms).is_none() => solve_combined(&base, &combo.name, &combo.terms, common.as_ref(), import_text, observe),
                Some(why) => Err(why),
            },
        };
        set.entries.push(Entry { name: combo.name, kind: EntryKind::Combination(combo.combo), data });
    }
    Ok(set)
}

fn solve_combined(p: &Problem, name: &str, terms: &[(usize, f64)], common: Option<&Mesh>, import_text: Option<&str>, observe: &dyn Fn(&'static str) -> Result<(), String>) -> Result<Data, String> {
    let mut q = p.clone();
    q.cases.push(p.combined_case(name, terms)?);
    q.combinations.clear();
    q.active_case = q.cases.len() - 1;
    match common {
        Some(mesh) => {
            observe("Assembling and solving equilibrium")?;
            solve_on_mesh(&q, mesh)
        }
        None => solve_observed(&q, import_text, observe),
    }
    .map(|s| Data::Solved(Box::new(s)))
}

impl CaseSet {
    /// The same case results with the combinations of `p` worked out again, without solving: for an edit that changed only the
    /// combinations (a factor, a new one, a removed one). `None` when a combination of `p` cannot be superposed (it needs its own
    /// solve) or the case results are not those of `p`'s cases.
    pub fn recombine(&self, p: &Problem) -> Option<CaseSet> {
        let n = p.cases.len().max(1);
        if self.entries.len() < n || self.problem.cases != p.cases {
            return None;
        }
        let mut set = CaseSet { problem: p.clone(), entries: self.entries[..n].to_vec(), notes: self.notes.clone(), import: self.import.clone() };
        for combo in p.combination_entries() {
            let data = match (&combo.refusal, p.combination_refusal(&combo.terms)) {
                (Some(why), _) => Err(why.clone()),
                (None, None) => set.superpose(&combo.terms).map(|s| Data::Superposed(Box::new(s))),
                (None, Some(_)) if p.combination_invalid(&combo.terms).is_some() => Err(p.combination_invalid(&combo.terms).unwrap_or_default()),
                (None, Some(_)) => return None,
            };
            set.entries.push(Entry { name: combo.name, kind: EntryKind::Combination(combo.combo), data });
        }
        Some(set)
    }

    /// What the combinations asked for entry `i` (a case has none): its terms, and for a ranged combination which end pattern it is.
    pub fn combination_entry(&self, i: usize) -> Option<crate::cases::CombinationEntry> {
        let n_cases = self.problem.cases.len().max(1);
        self.problem.combination_entries().into_iter().nth(i.checked_sub(n_cases)?)
    }

    /// The mesh the entries share (the first solved one's).
    pub fn mesh(&self) -> Option<&Mesh> {
        self.entries.iter().find_map(|e| e.data.as_ref().ok()?.solved()).map(|s| &s.model.mesh)
    }

    pub(crate) fn data(&self, entry: usize) -> Result<&Data, String> {
        let e = self.entries.get(entry).ok_or_else(|| format!("there is no result number {}", entry + 1))?;
        e.data.as_ref().map_err(|why| format!("'{}' has no result: {why}", e.name))
    }

    /// The result entries `[entries]` must all share one mesh and have a result; says which one does not.
    pub(crate) fn check_common(&self, entries: &[usize]) -> Result<(), String> {
        let mut first: Option<(&str, &Mesh)> = None;
        for &i in entries {
            let d = self.data(i)?;
            if let Some(s) = d.solved() {
                match first {
                    None => first = Some((&self.entries[i].name, &s.model.mesh)),
                    Some((n, m)) if !same_mesh(m, &s.model.mesh) => {
                        return Err(format!("'{}' and '{}' were solved on different meshes: they cannot be compared node by node", n, self.entries[i].name));
                    }
                    Some(_) => {}
                }
            }
        }
        Ok(())
    }

    /// `sum factor_k * (result of case k)` of a linear static problem: displacements and nodal stresses add; the von Mises
    /// stress and every other derived field is computed from the sum, never summed itself. Refused with the reason when the
    /// problem is not linear static, the cases differ in their supports, a case has no result or the meshes differ.
    pub fn superpose(&self, terms: &[(usize, f64)]) -> Result<Superposed, String> {
        if let Some(why) = self.problem.combination_refusal(terms) {
            return Err(why);
        }
        let cases: Vec<usize> = terms.iter().map(|(c, _)| *c).collect();
        self.check_common(&cases)?;
        let first = self.data(cases[0])?.solved().ok_or("a combination can only be built from solved cases")?;
        let (mut u, mut nodal) = (vec![0.0; first.u.len()], vec![[0.0; 6]; first.nodal.len()]);
        for &(c, f) in terms {
            let d = self.data(c)?;
            if d.u().len() != u.len() || d.nodal().len() != nodal.len() {
                return Err(format!("case '{}' has a different number of unknowns", self.entries[c].name));
            }
            for (a, b) in u.iter_mut().zip(d.u()) {
                *a += f * b;
            }
            for (a, b) in nodal.iter_mut().zip(d.nodal()) {
                for k in 0..6 {
                    a[k] += f * b[k];
                }
            }
        }
        Ok(Superposed { u, nodal, moduli: node_moduli(&first.problem, &first.model.mesh), dim: first.model.mesh.dim() })
    }

    /// Values of `field` at every node of entry `entry`.
    pub fn node_values(&self, entry: usize, field: Field) -> Result<Vec<f64>, String> {
        Ok(self.data(entry)?.node_values(field))
    }

    /// `a - b` of a field, node by node (for von Mises and the other derived fields: the difference of the two fields).
    pub fn difference(&self, a: usize, b: usize, field: Field) -> Result<Vec<f64>, String> {
        self.check_common(&[a, b])?;
        let (va, vb) = (self.node_values(a, field)?, self.node_values(b, field)?);
        Ok(va.iter().zip(&vb).map(|(x, y)| x - y).collect())
    }

    /// Smallest and largest `field` of every entry with where they occur.
    pub fn extremes_table(&self, field: Field) -> Vec<ExtremesRow> {
        let mesh = self.mesh();
        (0..self.entries.len())
            .map(|i| ExtremesRow {
                entry: i,
                name: self.entries[i].name.clone(),
                extremes: self.node_values(i, field).and_then(|v| extremes_of(&v, mesh.ok_or("no solved case")?)),
            })
            .collect()
    }

    /// The envelope of `field` over `entries` (all entries with a result when empty): the smallest and largest value at each node
    /// and element and the entry that gives it.
    pub fn envelope(&self, field: Field, entries: &[usize]) -> Result<Envelope, String> {
        let entries: Vec<usize> = if entries.is_empty() { (0..self.entries.len()).filter(|i| self.entries[*i].data.is_ok()).collect() } else { entries.to_vec() };
        if entries.is_empty() {
            return Err("no entry has a result".into());
        }
        self.check_common(&entries)?;
        let mesh = self.mesh().ok_or("an envelope needs a solved case")?;
        let n = mesh.nodes.len();
        let mut env = Envelope { field, entries: entries.clone(), node_min: vec![f64::INFINITY; n], node_min_entry: vec![entries[0]; n], node_max: vec![f64::NEG_INFINITY; n], node_max_entry: vec![entries[0]; n], elem_min: Vec::new(), elem_min_entry: Vec::new(), elem_max: Vec::new(), elem_max_entry: Vec::new() };
        let n_elem = mesh.n_elems();
        env.elem_min = vec![f64::INFINITY; n_elem];
        env.elem_min_entry = vec![entries[0]; n_elem];
        env.elem_max = vec![f64::NEG_INFINITY; n_elem];
        env.elem_max_entry = vec![entries[0]; n_elem];
        for &i in &entries {
            let v = self.node_values(i, field)?;
            if v.len() != n {
                return Err(format!("'{}' has {} node values, the mesh {n}", self.entries[i].name, v.len()));
            }
            for (k, &x) in v.iter().enumerate() {
                if x < env.node_min[k] {
                    (env.node_min[k], env.node_min_entry[k]) = (x, i);
                }
                if x > env.node_max[k] {
                    (env.node_max[k], env.node_max_entry[k]) = (x, i);
                }
            }
            for (k, x) in element_means(mesh, &v).into_iter().enumerate() {
                if x < env.elem_min[k] {
                    (env.elem_min[k], env.elem_min_entry[k]) = (x, i);
                }
                if x > env.elem_max[k] {
                    (env.elem_max[k], env.elem_max_entry[k]) = (x, i);
                }
            }
        }
        Ok(env)
    }

    /// The value of each of `fields` at `probe` for every entry.
    pub fn probe_table(&self, probe: &Probe, fields: &[Field]) -> Vec<ProbeRow> {
        (0..self.entries.len())
            .map(|i| ProbeRow {
                entry: i,
                name: self.entries[i].name.clone(),
                values: self.data(i).map(|d| fields.iter().map(|&f| probe.value(&d.node_values(f))).collect()),
            })
            .collect()
    }
}

/// Smallest and largest of `values` with their nodes and positions (first of equal values).
pub fn extremes_of(values: &[f64], mesh: &Mesh) -> Result<FieldExtremes, String> {
    if values.is_empty() || values.len() != mesh.nodes.len() {
        return Err("the field does not match the mesh".into());
    }
    let (mut lo, mut hi) = (0usize, 0usize);
    for (i, &v) in values.iter().enumerate() {
        if v < values[lo] {
            lo = i;
        }
        if v > values[hi] {
            hi = i;
        }
    }
    Ok(FieldExtremes { min: values[lo], min_node: lo, min_at: mesh.nodes[lo], max: values[hi], max_node: hi, max_at: mesh.nodes[hi] })
}
