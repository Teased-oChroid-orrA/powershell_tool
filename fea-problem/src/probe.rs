//! Result probes: a point, a node or an element as a set of weights on nodal values, so one probe reads any field of any result
//! on the mesh (every case and combination) by a dot product. A line of probes gives the profile of a result along it.
//!
//! The weights are the element's shape functions at the point (the same isoparametric interpolation the solution has), so a
//! probe at a node reads exactly that node's value. Positions are in the mesh's own unit system; the weights are pure numbers.

use fea_core::element::ElementKind;
use fea_core::locate::Locator;
use fea_core::{Mesh, Model};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeTarget {
    /// A mesh node.
    Node(usize),
    /// An element (global index: blocks in order): the mean of its nodal values.
    Element(usize),
    /// A point inside the element `elem` of block `block` (a point on an element edge or a node averages the elements there).
    Point { block: usize, elem: usize },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    /// Where the probe reads: the node, the element's centroid (mean of its nodes) or the point asked for.
    pub at: [f64; 3],
    pub target: ProbeTarget,
    /// `(node, weight)`, ascending in node, weights adding to 1.
    weights: Vec<(usize, f64)>,
}

/// Merge repeated nodes and sort ascending.
fn merged(mut w: Vec<(usize, f64)>) -> Vec<(usize, f64)> {
    w.sort_by_key(|(n, _)| *n);
    let mut out: Vec<(usize, f64)> = Vec::with_capacity(w.len());
    for (n, x) in w {
        match out.last_mut() {
            Some((m, y)) if *m == n => *y += x,
            _ => out.push((n, x)),
        }
    }
    out
}

/// A point a hair outside its element (the locator accepts those within 2 % of the natural extent) is read at the element's edge.
fn clamp_natural(kind: ElementKind, mut xi: [f64; 3]) -> [f64; 3] {
    let d = kind.dim();
    if kind.is_simplex() {
        for v in xi.iter_mut().take(d) {
            *v = v.max(0.0);
        }
        let sum: f64 = xi[..d].iter().sum();
        if sum > 1.0 {
            for v in xi.iter_mut().take(d) {
                *v /= sum;
            }
        }
    } else {
        for v in xi.iter_mut().take(d) {
            *v = v.clamp(-1.0, 1.0);
        }
    }
    xi
}

impl Probe {
    /// The probe of node `node`.
    pub fn node(mesh: &Mesh, node: usize) -> Result<Probe, String> {
        let at = *mesh.nodes.get(node).ok_or_else(|| format!("the mesh has no node {node}"))?;
        Ok(Probe { at, target: ProbeTarget::Node(node), weights: vec![(node, 1.0)] })
    }

    /// The probe of element `global` (blocks in order): the mean of its nodes.
    pub fn element(mesh: &Mesh, global: usize) -> Result<Probe, String> {
        let mut rest = global;
        for blk in &mesh.blocks {
            if rest < blk.n_elems() {
                let nodes = blk.elem(rest);
                let w = 1.0 / nodes.len() as f64;
                let mut at = [0.0; 3];
                for &n in nodes {
                    for (a, x) in at.iter_mut().zip(mesh.nodes[n]) {
                        *a += x * w;
                    }
                }
                return Ok(Probe { at, target: ProbeTarget::Element(global), weights: merged(nodes.iter().map(|&n| (n, w)).collect()) });
            }
            rest -= blk.n_elems();
        }
        Err(format!("the mesh has no element {global}"))
    }

    /// The probe at the point `x`; `None` outside the mesh.
    pub fn point(locator: &Locator, model: &Model, x: [f64; 3]) -> Option<Probe> {
        let hits = locator.locate(model, x);
        let first = hits.first()?;
        let mut w = Vec::new();
        for h in &hits {
            let blk = &model.mesh.blocks[h.block];
            let (n, _) = blk.kind.shape(clamp_natural(blk.kind, h.xi));
            for (a, &node) in blk.elem(h.elem).iter().enumerate() {
                w.push((node, n[a] / hits.len() as f64));
            }
        }
        Some(Probe { at: x, target: ProbeTarget::Point { block: first.block, elem: first.elem }, weights: merged(w) })
    }

    /// The value of a nodal field at the probe.
    pub fn value(&self, nodal: &[f64]) -> f64 {
        self.weights.iter().map(|&(n, w)| w * nodal[n]).sum()
    }

    pub fn weights(&self) -> &[(usize, f64)] {
        &self.weights
    }
}

/// `n >= 2` probes evenly spaced from `a` to `b` (inclusive) with their distance from `a`; `None` where the line leaves the model.
pub fn line_probes(locator: &Locator, model: &Model, a: [f64; 3], b: [f64; 3], n: usize) -> Vec<(f64, Option<Probe>)> {
    let n = n.max(2);
    let len = (0..3).map(|i| (b[i] - a[i]).powi(2)).sum::<f64>().sqrt();
    (0..n)
        .map(|k| {
            let t = k as f64 / (n - 1) as f64;
            let x = std::array::from_fn(|i| a[i] + t * (b[i] - a[i]));
            (t * len, Probe::point(locator, model, x))
        })
        .collect()
}
