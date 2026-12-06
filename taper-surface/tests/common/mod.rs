//! Shapes and probes shared by the tests.
#![allow(dead_code)]

use taper_surface::geodesic::Piece;
use taper_surface::mesh::{Mesh, Options};
use taper_surface::project::{Node, Patch, Project, Rule};
use taper_surface::topology::Topology;
use taper_surface::v3::*;

pub fn project(nodes: &[[f64; 3]], patches: &[&[usize]]) -> Project {
    Project {
        nodes: nodes.iter().enumerate().map(|(i, p)| Node::new(i.to_string(), p[0], p[1], p[2])).collect(),
        patches: patches.iter().enumerate().map(|(i, p)| Patch { id: format!("P{i}"), nodes: p.iter().map(usize::to_string).collect(), rule: Rule::Ruled }).collect(),
        ..Default::default()
    }
}

pub fn mesh(p: &Project, divisions: f64) -> (Mesh, Topology) {
    let m = Mesh::build(p, Options { divisions, margin: 0.0, max_faces: 20_000 }).unwrap();
    let t = Topology::new(&m);
    (m, t)
}

/// A face containing `p`.
pub fn face_at(m: &Mesh, p: V3) -> usize {
    (0..m.faces.len()).min_by(|&a, &b| off(m, a, p).total_cmp(&off(m, b, p))).unwrap()
}

/// How far `p` is from lying on face `f`.
pub fn off(m: &Mesh, f: usize, p: V3) -> f64 {
    let [a, b, c] = m.faces[f].v.map(|i| m.verts[i as usize]);
    let area = |x: V3, y: V3, z: V3| norm(cross(sub(y, x), sub(z, x)));
    let whole = area(a, b, c);
    (area(p, b, c) + area(a, p, c) + area(a, b, p) - whole) / whole + dot(sub(p, a), m.normal(f)).abs()
}

/// The patch edge from node row `a` to node row `b` as source pieces.
pub fn run(m: &Mesh, a: usize, b: usize) -> Vec<Piece> {
    m.edge_run(a, b)
        .unwrap()
        .windows(2)
        .map(|w| {
            let f = (0..m.faces.len()).find(|&f| m.faces[f].v.contains(&w[0]) && m.faces[f].v.contains(&w[1])).unwrap();
            Piece { face: f, a: m.verts[w[0] as usize], b: m.verts[w[1] as usize] }
        })
        .collect()
}
