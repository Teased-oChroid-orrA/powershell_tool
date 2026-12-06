//! Model checks, run before anything is built. Errors stop the surface being built; the points are kept.

use crate::project::{EdgeKind, Project, Rule};
use crate::surface::EdgeCurve;
use crate::v3::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// A repair that cannot change the intended shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Fix {
    /// Put the patch's nodes in this order.
    Reorder { patch: usize, nodes: Vec<String> },
    /// Remove an unused node.
    DeleteNode { node: usize },
}

#[derive(Clone, Debug, Serialize)]
pub struct Issue {
    pub severity: Severity,
    pub title: String,
    pub text: String,
    /// Row in the node table.
    pub node: Option<usize>,
    /// Row in the patch table.
    pub patch: Option<usize>,
    pub fix: Option<Fix>,
}

fn issue(severity: Severity, title: String, text: String) -> Issue {
    Issue { severity, title, text, node: None, patch: None, fix: None }
}

/// The size of the model: the diagonal of the box around its nodes (1 when there is none).
pub fn size(project: &Project) -> f64 {
    let pts: Vec<V3> = project.nodes.iter().filter_map(|n| n.pos()).collect();
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let d = if pts.is_empty() { 0.0 } else { dist(lo, hi) };
    if d > 0.0 {
        d
    } else {
        1.0
    }
}

/// Newell normal (twice the area vector) of a corner loop.
fn newell(v: &[V3]) -> V3 {
    let mut n = [0.0; 3];
    for i in 0..v.len() {
        n = add(n, cross(v[i], v[(i + 1) % v.len()]));
    }
    n
}

/// A quad is usable when it turns the same way at every corner, seen along its mean normal.
fn convex(v: &[V3]) -> bool {
    let n = unit(newell(v));
    if norm(n) == 0.0 {
        return false;
    }
    (0..v.len()).all(|i| {
        let (a, b, c) = (v[i], v[(i + 1) % v.len()], v[(i + 2) % v.len()]);
        dot(cross(sub(b, a), sub(c, b)), n) > 0.0
    })
}

/// Distance of the fourth corner from the plane of the first three.
pub fn warp(v: &[V3; 4]) -> f64 {
    let n = unit(cross(sub(v[1], v[0]), sub(v[2], v[0])));
    dot(n, sub(v[3], v[0])).abs()
}

/// The curve of the edge from node `a` to node `b` (`pa`, `pb` their positions).
pub fn edge_curve(project: &Project, a: &str, b: &str, pa: V3, pb: V3) -> Result<(EdgeCurve, bool), String> {
    let Some((e, reversed)) = project.edge_shape(a, b) else {
        return Ok((EdgeCurve::Line { a: pa, b: pb }, false));
    };
    let (start, end) = if reversed { (pb, pa) } else { (pa, pb) };
    let curve = match e.kind {
        EdgeKind::Arc => {
            let [via] = e.through.as_slice() else {
                return Err(format!("The arc on edge {}–{} needs exactly one point to pass through.", e.a, e.b));
            };
            EdgeCurve::arc(start, *via, end).ok_or_else(|| format!("The arc point on edge {}–{} is in line with the two nodes.", e.a, e.b))?
        }
        EdgeKind::Spline => {
            if e.through.is_empty() {
                return Err(format!("The curve on edge {}–{} needs at least one point to pass through.", e.a, e.b));
            }
            let mut pts = vec![start];
            pts.extend_from_slice(&e.through);
            pts.push(end);
            EdgeCurve::spline(&pts).ok_or_else(|| format!("Two points of the curve on edge {}–{} coincide.", e.a, e.b))?
        }
    };
    Ok((curve, reversed))
}

pub fn check(project: &Project) -> Vec<Issue> {
    use Severity::*;
    let mut out = Vec::new();
    let eps = 1e-6 * size(project);
    let unit_name = project.unit.name();
    let mut ids: HashMap<&str, usize> = HashMap::new();
    for (i, n) in project.nodes.iter().enumerate() {
        if n.id.trim().is_empty() {
            let mut x = issue(Error, format!("Node row {} has no ID", i + 1), "Give every node an ID.".into());
            x.node = Some(i);
            out.push(x);
        } else if ids.insert(&n.id, i).is_some() {
            let mut x = issue(Error, format!("Duplicate node ID {}", n.id), format!("Two rows use ID {}. Give one of them a different ID.", n.id));
            x.node = Some(i);
            out.push(x);
        }
        if n.pos().is_none() {
            let mut x = issue(Error, format!("Node {} has a missing coordinate", n.id), "Every node needs numeric X, Y and Z.".into());
            x.node = Some(i);
            out.push(x);
        }
    }
    let placed: Vec<(usize, V3)> = project.nodes.iter().enumerate().filter_map(|(i, n)| Some((i, n.pos()?))).collect();
    let mut by_x = placed.clone();
    by_x.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    for (k, &(i, p)) in by_x.iter().enumerate() {
        for &(j, q) in by_x[k + 1..].iter().take_while(|(_, q)| q[0] - p[0] <= eps) {
            if dist(p, q) <= eps {
                let (a, b) = (&project.nodes[i].id, &project.nodes[j].id);
                let mut x = issue(Warning, format!("Nodes {a} and {b} coincide"), "Patches using different ones are not joined there.".into());
                x.node = Some(j.max(i));
                out.push(x);
            }
        }
    }
    let pos = |id: &str| ids.get(id).and_then(|&i| project.nodes[i].pos());
    let mut used: HashSet<&str> = HashSet::new();
    let mut patch_ids = HashSet::new();
    let mut edges: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for (k, p) in project.patches.iter().enumerate() {
        let at = |mut x: Issue| {
            x.patch = Some(k);
            x
        };
        if !patch_ids.insert(p.id.as_str()) {
            out.push(at(issue(Error, format!("Duplicate patch ID {}", p.id), "Patch IDs must be unique.".into())));
        }
        used.extend(p.nodes.iter().map(String::as_str));
        if !(3..=4).contains(&p.nodes.len()) {
            out.push(at(issue(Error, format!("Patch {} needs 3 or 4 nodes", p.id), format!("It lists {}.", p.nodes.len()))));
            continue;
        }
        let missing: Vec<&str> = p.nodes.iter().map(String::as_str).filter(|n| !ids.contains_key(n)).collect();
        if !missing.is_empty() {
            out.push(at(issue(Error, format!("Patch {} uses unknown node {}", p.id, missing.join(", ")), "Add that node or correct the connectivity.".into())));
            continue;
        }
        if p.nodes.iter().collect::<HashSet<_>>().len() != p.nodes.len() {
            out.push(at(issue(Error, format!("Patch {} repeats a node", p.id), "Use 3 nodes for a triangle instead of repeating one.".into())));
            continue;
        }
        let Some(v) = p.nodes.iter().map(|n| pos(n)).collect::<Option<Vec<_>>>() else { continue };
        let longest = (0..v.len()).map(|i| dist(v[i], v[(i + 1) % v.len()])).fold(0.0, f64::max);
        if norm(newell(&v)) <= 1e-9 * longest * longest {
            let mut x = issue(Error, format!("Patch {} encloses no area", p.id), "Its nodes are in a line, or listed so that it crosses itself.".into());
            x.fix = reorder(k, p, &v);
            out.push(at(x));
            continue;
        }
        if v.len() == 4 {
            if !convex(&v) {
                let mut x = issue(Error, format!("Patch {} is twisted or re-entrant", p.id), format!("Nodes must go around the patch in order, without crossing, with no inward corner. Check the order {}.", p.nodes.join(" – ")));
                x.fix = reorder(k, p, &v);
                out.push(at(x));
                continue;
            }
            let w = warp(&[v[0], v[1], v[2], v[3]]);
            // Report warp of 0.0001 in (0.00254 mm) or more.
            if w > eps.max(1e-4 * 25.4 / project.unit.mm()) {
                let c = scale(add(add(v[0], v[1]), add(v[2], v[3])), 0.25);
                let (d13, d24) = (mid(v[0], v[2]), mid(v[1], v[3]));
                let rule = match p.rule {
                    Rule::Ruled => "ruled",
                    Rule::Split13 => "split 1–3",
                    Rule::Split24 => "split 2–4",
                };
                out.push(at(issue(Info, format!("Patch {} is warped by {w:.4} {unit_name}", p.id), format!("Its 4th node is off the plane of the other three. Current rule: {rule}. At the patch centre Z is {:.4} (ruled), {:.4} (split 1–3) or {:.4} (split 2–4) {unit_name}.", c[2], d13[2], d24[2]))));
            }
        }
        let mut loops: Vec<(&str, &str)> = (0..p.nodes.len()).map(|i| (p.nodes[i].as_str(), p.nodes[(i + 1) % p.nodes.len()].as_str())).collect();
        loops.iter_mut().for_each(|e| {
            if e.0 > e.1 {
                *e = (e.1, e.0)
            }
        });
        for e in loops {
            edges.entry(e).or_default().push(&p.id);
        }
    }
    for ((a, b), patches) in &edges {
        if patches.len() > 2 {
            out.push(issue(Warning, format!("Edge {a}–{b} is shared by {} patches", patches.len()), format!("Patches {} meet there. Distances run into every one of them; left and right of a line are not defined across it.", patches.join(", "))));
        }
        if let (Some(pa), Some(pb)) = (pos(a), pos(b)) {
            if let Err(e) = edge_curve(project, a, b, pa, pb) {
                out.push(issue(Error, format!("Edge {a}–{b} cannot be curved as typed"), e));
            }
        }
    }
    let mut shaped = HashSet::new();
    for e in &project.edges {
        let key = if e.a <= e.b { (e.a.as_str(), e.b.as_str()) } else { (e.b.as_str(), e.a.as_str()) };
        if !shaped.insert(key) {
            out.push(issue(Error, format!("Edge {}–{} is curved twice", e.a, e.b), "Keep one curve per edge.".into()));
        } else if !edges.contains_key(&key) {
            out.push(issue(Warning, format!("Curve typed for {}–{}, which is not a patch edge", e.a, e.b), "It does not shape the surface.".into()));
        }
    }
    for (i, n) in project.nodes.iter().enumerate() {
        if !used.contains(n.id.as_str()) && !n.id.is_empty() {
            let mut x = issue(Warning, format!("Node {} is not used by any patch", n.id), "It does not shape the surface.".into());
            x.node = Some(i);
            x.fix = Some(Fix::DeleteNode { node: i });
            out.push(x);
        }
    }
    // A node lying on another patch's open edge leaves a seam that distances cannot cross.
    for ((a, b), patches) in &edges {
        if patches.len() != 1 {
            continue;
        }
        let (Some(pa), Some(pb)) = (pos(a), pos(b)) else { continue };
        let Ok((curve, reversed)) = edge_curve(project, a, b, pa, pb) else { continue };
        let steps = if curve.is_line() { 1 } else { 64 };
        let at = |i: usize| {
            let s = i as f64 / steps as f64;
            curve.eval(if reversed { 1.0 - s } else { s })
        };
        let tol = if curve.is_line() { 1e-4 * size(project) } else { 1e-3 * size(project) };
        for (i, n) in project.nodes.iter().enumerate() {
            let id = n.id.as_str();
            if id == *a || id == *b || !used.contains(id) {
                continue;
            }
            let Some(p) = n.pos() else { continue };
            if dist(p, pa) <= tol || dist(p, pb) <= tol {
                continue;
            }
            if (0..steps).any(|s| segment_distance(p, at(s), at(s + 1)) <= tol) {
                let mut x = issue(Error, format!("Node {id} sits on edge {a}–{b} of patch {}", patches[0]), format!("That leaves a seam (hanging node). Split patch {} so both sides use node {id}.", patches[0]));
                x.node = Some(i);
                out.push(x);
            }
        }
    }
    for c in &project.curves {
        if c.points.len() < 2 {
            out.push(issue(Warning, format!("Curve {} has fewer than two points", c.name), "Offsets from it cannot be solved.".into()));
        }
    }
    if project.patches.is_empty() {
        out.push(issue(Error, "No patches yet".into(), "Add connectivity: 3 or 4 node IDs per patch.".into()));
    }
    out
}

/// The first reordering of a quad's nodes that makes it convex.
fn reorder(k: usize, p: &crate::project::Patch, v: &[V3]) -> Option<Fix> {
    if v.len() != 4 {
        return None;
    }
    [[0, 1, 3, 2], [0, 2, 1, 3]].into_iter().find_map(|o| {
        let w: Vec<V3> = o.iter().map(|&i| v[i]).collect();
        convex(&w).then(|| Fix::Reorder { patch: k, nodes: o.iter().map(|&i| p.nodes[i].clone()).collect() })
    })
}

pub fn has_errors(issues: &[Issue]) -> bool {
    issues.iter().any(|i| i.severity == Severity::Error)
}
