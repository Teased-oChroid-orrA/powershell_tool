//! What changed between two revisions of the nodes, and how far each located point moved because of it.

use crate::io;
use crate::project::{Node, Project};
use crate::solve::{self, Solved, Status};
use crate::v3::dist;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct NodeChange {
    pub id: String,
    /// "added", "removed" or "moved".
    pub kind: &'static str,
    pub old: Option<[f64; 3]>,
    pub new: Option<[f64; 3]>,
    pub moved: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PointChange {
    /// `P3`, or `P3.2` for the second point of a row.
    pub id: String,
    pub name: String,
    pub old: Option<[f64; 3]>,
    pub new: Option<[f64; 3]>,
    pub moved: Option<f64>,
    pub old_status: &'static str,
    pub new_status: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct Comparison {
    pub old_revision: String,
    pub new_revision: String,
    pub unit: &'static str,
    pub nodes: Vec<NodeChange>,
    /// Patches added, removed or reconnected.
    pub patches: Vec<String>,
    pub points: Vec<PointChange>,
}

/// Compare `old` with `new`. Both geometries are solved with the point definitions of `new`, in its unit.
pub fn compare(old: &Project, new: &Project) -> Comparison {
    against(old, new, &solve::project(new).points)
}

/// [`compare`] where the points of `new` are already solved.
pub fn against(old: &Project, new: &Project, solved: &[Solved]) -> Comparison {
    let old = io::convert(old, new.unit);
    let tol = 1e-9 * crate::check::size(new);
    let find = |p: &Project, id: &str| p.node(id).and_then(Node::pos);
    let mut nodes = Vec::new();
    for n in &new.nodes {
        match (old.node(&n.id).is_some(), find(&old, &n.id), n.pos()) {
            (false, _, new) => nodes.push(NodeChange { id: n.id.clone(), kind: "added", old: None, new, moved: None }),
            (true, a, b) => {
                let moved = a.zip(b).map(|(a, b)| dist(a, b));
                if moved.is_none_or(|m| m > tol) && a != b {
                    nodes.push(NodeChange { id: n.id.clone(), kind: "moved", old: a, new: b, moved });
                }
            }
        }
    }
    for n in &old.nodes {
        if new.node(&n.id).is_none() {
            nodes.push(NodeChange { id: n.id.clone(), kind: "removed", old: n.pos(), new: None, moved: None });
        }
    }
    let mut patches = Vec::new();
    for p in &new.patches {
        match old.patches.iter().find(|o| o.id == p.id) {
            None => patches.push(format!("Patch {} was added.", p.id)),
            Some(o) if o.nodes != p.nodes => patches.push(format!("Patch {} was reconnected: {} became {}.", p.id, o.nodes.join("–"), p.nodes.join("–"))),
            Some(o) if o.rule != p.rule => patches.push(format!("Patch {} changed its surface rule.", p.id)),
            Some(_) => {}
        }
    }
    patches.extend(old.patches.iter().filter(|o| !new.patches.iter().any(|p| p.id == o.id)).map(|o| format!("Patch {} was removed.", o.id)));
    if old.edges != new.edges {
        patches.push("The curved edges differ.".into());
    }
    // The new definitions on the old geometry.
    let mut before = old.clone();
    before.points = new.points.clone();
    before.curves = new.curves.clone();
    before.settings = new.settings.clone();
    let a = solve::project(&before);
    let mut points = Vec::new();
    for point in &new.points {
        let pick = |r: &[Solved]| r.iter().find(|s| s.id == point.id).cloned();
        let (Some(a), Some(b)) = (pick(&a.points), pick(solved)) else { continue };
        let places = |s: &Solved| -> Vec<[f64; 3]> {
            if s.row.is_empty() {
                s.at.iter().map(|p| p.xyz).collect()
            } else {
                s.row.iter().map(|r| r.at.xyz).collect()
            }
        };
        let (pa, pb) = (places(&a), places(&b));
        let row = !a.row.is_empty() || !b.row.is_empty();
        for i in 0..pa.len().max(pb.len()).max(1) {
            let (o, n) = (pa.get(i).copied(), pb.get(i).copied());
            let state = |s: &Solved, at: Option<[f64; 3]>| io::status_text(if at.is_none() && s.status == Status::Ok { Status::None } else { s.status });
            points.push(PointChange {
                id: if row { format!("{}.{}", point.id, i + 1) } else { point.id.clone() },
                name: point.name.clone(),
                old: o,
                new: n,
                moved: o.zip(n).map(|(o, n)| dist(o, n)),
                old_status: state(&a, o),
                new_status: state(&b, n),
            });
        }
    }
    Comparison { old_revision: old.revision.clone(), new_revision: new.revision.clone(), unit: new.unit.name(), nodes, patches, points }
}
