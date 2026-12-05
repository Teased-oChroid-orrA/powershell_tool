//! Margin-of-safety envelope of a case set (#44, #234): the smallest margin `MS = allowable / demand - 1` at every node over all
//! the results of a [`CaseSet`] (cases and combinations), which result governs it, and the smallest margin of each result.
//!
//! * The allowables are the material's own ([`MaterialSpec::yield_stress`], `ftu`, `fsu`); nothing is defaulted. A material
//!   that lacks the allowable makes that check say so ([`Margins`] is an `Err` naming the material), never a guess.
//! * Each check compares one stress measure of the node with one allowable: **Yield** the von Mises stress with the yield stress,
//!   **Ultimate** the maximum principal stress (tension only: a compressive node has no tensile demand) with `ftu`,
//!   **ShearUltimate** the maximum shear stress `(s1 - s3) / 2` with `fsu`. No factor of safety is applied: the cases are the
//!   loads the person wants checked. A node shared by two materials (bonded regions) takes the lower allowable.
//! * Bearing (`fbru`) is not a field: it needs the bearing stress at a fastener or pin, which the Bushing and Plate Edge
//!   workbenches compute. [`Strength::BearingUltimate`] says so.
//!
//! Everything is in the problem's own unit system: the margin is a ratio of two stresses, so it is the same number in any unit
//! (scaling the loads and the allowables together leaves it unchanged; scaling only the loads by `k` turns a margin `m` into
//! `(m + 1) / k - 1`).

use crate::build::block_region;
use crate::case_set::{CaseSet, EntryKind};
use crate::problem::{MaterialSpec, Problem};
use crate::solve::principal;
use fea_core::kernel::von_mises;
use fea_core::Mesh;

/// Margins above this are drawn as this: a node with little or no demand has a margin that grows without bound (and is infinite
/// where the demand is zero), which would flatten every colour scale.
pub const MARGIN_SHOWN_MAX: f64 = 10.0;

/// Which strength of the material a margin compares with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strength {
    /// von Mises stress against the yield stress.
    Yield,
    /// Maximum principal (tensile) stress against the ultimate tensile strength `ftu`.
    Ultimate,
    /// Maximum shear stress against the ultimate shear strength `fsu`.
    ShearUltimate,
    /// Bearing ultimate `fbru`: not computable from a stress field.
    BearingUltimate,
}

impl Strength {
    pub const ALL: [Strength; 4] = [Strength::Yield, Strength::Ultimate, Strength::ShearUltimate, Strength::BearingUltimate];

    /// The checks a stress field can give.
    pub const FIELD_CHECKS: [Strength; 3] = [Strength::Yield, Strength::Ultimate, Strength::ShearUltimate];

    pub fn label(self) -> &'static str {
        match self {
            Strength::Yield => "Yield",
            Strength::Ultimate => "Ultimate (Ftu)",
            Strength::ShearUltimate => "Shear (Fsu)",
            Strength::BearingUltimate => "Bearing (Fbru)",
        }
    }

    /// What the margin is called in a title or a column.
    pub fn title(self) -> &'static str {
        match self {
            Strength::Yield => "Yield margin of safety",
            Strength::Ultimate => "Tensile ultimate margin of safety",
            Strength::ShearUltimate => "Shear ultimate margin of safety",
            Strength::BearingUltimate => "Bearing ultimate margin of safety",
        }
    }

    /// The stress the allowable is compared with.
    pub fn demand_name(self) -> &'static str {
        match self {
            Strength::Yield => "von Mises stress",
            Strength::Ultimate => "maximum principal stress",
            Strength::ShearUltimate => "maximum shear stress",
            Strength::BearingUltimate => "bearing stress",
        }
    }

    fn allowable_name(self) -> &'static str {
        match self {
            Strength::Yield => "yield stress",
            Strength::Ultimate => "tensile ultimate strength (Ftu)",
            Strength::ShearUltimate => "shear ultimate strength (Fsu)",
            Strength::BearingUltimate => "bearing ultimate strength (Fbru)",
        }
    }

    fn allowable(self, m: &MaterialSpec) -> Option<f64> {
        match self {
            Strength::Yield => m.yield_stress,
            Strength::Ultimate => m.ftu,
            Strength::ShearUltimate => m.fsu,
            Strength::BearingUltimate => m.fbru,
        }
    }

    /// The stress measure of a nodal stress `[xx, yy, zz, xy, yz, zx]` this check compares: `<= 0` means no demand.
    fn demand(self, s: &[f64; 6]) -> f64 {
        match self {
            Strength::Yield => von_mises(s),
            Strength::Ultimate => principal(s)[0],
            Strength::ShearUltimate => {
                let p = principal(s);
                0.5 * (p[0] - p[2])
            }
            Strength::BearingUltimate => 0.0,
        }
    }
}

/// `allowable / demand - 1`; infinite where there is no demand.
pub fn margin_of(allowable: f64, demand: f64) -> f64 {
    if demand > 0.0 { allowable / demand - 1.0 } else { f64::INFINITY }
}

/// The material of every block of `mesh`: the region's own (`Problem::region_material`), the bushings (the last blocks) theirs.
pub(crate) fn block_materials<'a>(p: &'a Problem, mesh: &Mesh) -> Vec<&'a MaterialSpec> {
    let first_bushing = mesh.blocks.len().saturating_sub(p.bushings.len());
    (0..mesh.blocks.len())
        .map(|b| match b.checked_sub(first_bushing).filter(|_| !p.bushings.is_empty()) {
            Some(i) => &p.bushings[i].material,
            None => p.region_material(block_region(&mesh.blocks[b]).saturating_sub(1)),
        })
        .collect()
}

/// Where a margin is smallest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarginAt {
    pub margin: f64,
    pub node: usize,
    pub at: [f64; 3],
    /// The entry (`CaseSet::entries` index) that gives it.
    pub entry: usize,
    /// The allowable at that node.
    pub allowable: f64,
    /// The demand at that node in that entry.
    pub demand: f64,
}

/// The smallest margin of one entry.
#[derive(Debug, Clone, PartialEq)]
pub struct MarginRow {
    pub entry: usize,
    pub name: String,
    /// `None` where the entry has no demand anywhere (an unloaded result).
    pub min: Option<MarginAt>,
}

/// The margin of safety over a set of entries: per node the smallest margin and the entry that gives it.
#[derive(Debug, Clone)]
pub struct Margins {
    pub strength: Strength,
    /// The entries enveloped.
    pub entries: Vec<usize>,
    /// Smallest margin at each node over the entries (infinite where nothing loads it).
    pub node_margin: Vec<f64>,
    /// The entry that gives it (the first of equal margins).
    pub node_entry: Vec<usize>,
    /// The allowable at each node (the lowest of the materials around it; `NaN` for a node no element uses).
    pub node_allowable: Vec<f64>,
    /// The smallest margin of the whole set, `None` when nothing is loaded.
    pub governing: Option<MarginAt>,
    /// One row per enveloped entry.
    pub rows: Vec<MarginRow>,
}

impl Margins {
    /// The margin at every node, capped at [`MARGIN_SHOWN_MAX`], for drawing.
    pub fn field(&self) -> Vec<f64> {
        self.node_margin.iter().map(|m| m.min(MARGIN_SHOWN_MAX)).collect()
    }

    /// How many nodes have a negative margin (their demand exceeds the allowable).
    pub fn failing_nodes(&self) -> usize {
        self.node_margin.iter().filter(|m| **m < 0.0).count()
    }
}

/// The allowable at every node: each block's material, the lowest where blocks share a node. A material without the allowable
/// (or with one that is not a positive number) is an error that names it.
fn node_allowables(p: &Problem, mesh: &Mesh, strength: Strength) -> Result<Vec<f64>, String> {
    let mut out = vec![f64::NAN; mesh.nodes.len()];
    for (blk, m) in mesh.blocks.iter().zip(block_materials(p, mesh)) {
        let a = strength.allowable(m).ok_or_else(|| format!("material '{}' has no {}: the library gives none for it, so there is no margin to report", m.name, strength.allowable_name()))?;
        if !(a.is_finite() && a > 0.0) {
            return Err(format!("the {} of material '{}' is not a positive number", strength.allowable_name(), m.name));
        }
        for &n in &blk.conn {
            if out[n].is_nan() || a < out[n] {
                out[n] = a;
            }
        }
    }
    Ok(out)
}

impl CaseSet {
    /// The margin of safety of `strength` over `entries` (all entries with a result when empty). Errors: not a structural study,
    /// the check is not a field check, a material without the allowable, entries on different meshes.
    pub fn margins(&self, strength: Strength, entries: &[usize]) -> Result<Margins, String> {
        if strength == Strength::BearingUltimate {
            return Err("a bearing margin needs the bearing stress at a fastener or pin, which a stress field does not give: use the Bushing or Plate Edge workbench".into());
        }
        if !self.problem.study.is_structural() {
            return Err("margins of safety belong to a structural study".into());
        }
        let entries: Vec<usize> = if entries.is_empty() { (0..self.entries.len()).filter(|i| self.entries[*i].data.is_ok()).collect() } else { entries.to_vec() };
        if entries.is_empty() {
            return Err("no entry has a result".into());
        }
        self.check_common(&entries)?;
        let mesh = self.mesh().ok_or("margins need a solved case")?;
        let allowable = node_allowables(&self.problem, mesh, strength)?;
        let n = mesh.nodes.len();
        let (mut node_margin, mut node_entry) = (vec![f64::INFINITY; n], vec![entries[0]; n]);
        let mut rows = Vec::with_capacity(entries.len());
        for &i in &entries {
            let data = self.data(i)?;
            let nodal = data.nodal();
            if nodal.len() != n {
                return Err(format!("'{}' has {} nodal stresses, the mesh {n}", self.entries[i].name, nodal.len()));
            }
            let mut row = MarginRow { entry: i, name: self.entries[i].name.clone(), min: None };
            for (k, s) in nodal.iter().enumerate() {
                let demand = strength.demand(s);
                if allowable[k].is_nan() || demand <= 0.0 {
                    continue;
                }
                let margin = margin_of(allowable[k], demand);
                if margin < node_margin[k] {
                    (node_margin[k], node_entry[k]) = (margin, i);
                }
                if row.min.is_none_or(|b| margin < b.margin) {
                    row.min = Some(MarginAt { margin, node: k, at: mesh.nodes[k], entry: i, allowable: allowable[k], demand });
                }
            }
            rows.push(row);
        }
        let governing = rows.iter().filter_map(|r| r.min).fold(None::<MarginAt>, |best, m| if best.is_none_or(|b| m.margin < b.margin) { Some(m) } else { best });
        Ok(Margins { strength, entries, node_margin, node_entry, node_allowable: allowable, governing, rows })
    }

    /// The kind of entry `i` for a label ("case", "combination").
    pub fn entry_kind_label(&self, i: usize) -> &'static str {
        match self.entries.get(i).map(|e| e.kind) {
            Some(EntryKind::Combination(_)) => "combination",
            _ => "case",
        }
    }
}
