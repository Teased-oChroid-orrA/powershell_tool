//! Adjacency of a [`Mesh`] and the planar frames triangles are unfolded in.

use crate::mesh::{key, Mesh};
use crate::v3::*;
use std::collections::HashMap;

/// A face and a corner (or the edge starting at that corner).
pub type Half = (u32, u8);

pub struct Topology {
    /// For each face edge, the other faces sharing it.
    twins: Vec<[(u32, u32); 3]>,
    twin_list: Vec<Half>,
    vertex_start: Vec<u32>,
    vertex_list: Vec<Half>,
    /// Vertices a shortest path may bend at: saddles, boundary vertices and junctions of three or more faces.
    pub bends: Vec<bool>,
    /// Length scale for tolerances: the diagonal of the box around the mesh.
    pub size: f64,
}

/// The plane of a face with the origin at corner `k`, x along the edge to corner `k+1`, y toward corner `k+2`.
#[derive(Clone, Copy)]
pub struct Frame {
    pub o: V3,
    pub ex: V3,
    pub ey: V3,
    pub len: f64,
    /// The third corner.
    pub c: [f64; 2],
}

impl Frame {
    pub fn of(m: &Mesh, f: usize, k: usize) -> Self {
        let v = m.faces[f].v;
        let (a, b, c) = (m.verts[v[k] as usize], m.verts[v[(k + 1) % 3] as usize], m.verts[v[(k + 2) % 3] as usize]);
        let len = dist(a, b);
        let ex = scale(sub(b, a), 1.0 / len);
        let ac = sub(c, a);
        let cx = dot(ac, ex);
        let up = sub(ac, scale(ex, cx));
        let cy = norm(up);
        Self { o: a, ex, ey: scale(up, 1.0 / cy), len, c: [cx, cy] }
    }
    pub fn to2(&self, p: V3) -> [f64; 2] {
        let d = sub(p, self.o);
        [dot(d, self.ex), dot(d, self.ey)]
    }
    pub fn to3(&self, p: [f64; 2]) -> V3 {
        add(self.o, add(scale(self.ex, p[0]), scale(self.ey, p[1])))
    }
    pub fn dir3(&self, d: [f64; 2]) -> V3 {
        add(scale(self.ex, d[0]), scale(self.ey, d[1]))
    }
}

impl Topology {
    pub fn new(m: &Mesh) -> Self {
        let mut edges: HashMap<(u32, u32), Vec<Half>> = HashMap::with_capacity(m.faces.len() * 2);
        for (f, face) in m.faces.iter().enumerate() {
            for k in 0..3 {
                edges.entry(key(face.v[k], face.v[(k + 1) % 3])).or_default().push((f as u32, k as u8));
            }
        }
        let mut twins = vec![[(0, 0); 3]; m.faces.len()];
        let mut twin_list = Vec::with_capacity(m.faces.len() * 3);
        let mut open = vec![false; m.verts.len()];
        for (f, face) in m.faces.iter().enumerate() {
            for (k, slot) in twins[f].iter_mut().enumerate() {
                let e = key(face.v[k], face.v[(k + 1) % 3]);
                let all = &edges[&e];
                let start = twin_list.len() as u32;
                twin_list.extend(all.iter().copied().filter(|h| h.0 != f as u32));
                *slot = (start, twin_list.len() as u32);
                if all.len() != 2 {
                    open[e.0 as usize] = true;
                    open[e.1 as usize] = true;
                }
            }
        }
        let mut count = vec![0u32; m.verts.len() + 1];
        let mut angle = vec![0.0; m.verts.len()];
        for face in &m.faces {
            for k in 0..3 {
                let v = face.v[k] as usize;
                count[v + 1] += 1;
                let p = m.verts[v];
                let a = unit(sub(m.verts[face.v[(k + 1) % 3] as usize], p));
                let b = unit(sub(m.verts[face.v[(k + 2) % 3] as usize], p));
                angle[v] += dot(a, b).clamp(-1.0, 1.0).acos();
            }
        }
        for i in 1..count.len() {
            count[i] += count[i - 1];
        }
        let mut fill = count.clone();
        let mut vertex_list = vec![(0, 0); m.faces.len() * 3];
        for (f, face) in m.faces.iter().enumerate() {
            for k in 0..3 {
                let v = face.v[k] as usize;
                vertex_list[fill[v] as usize] = (f as u32, k as u8);
                fill[v] += 1;
            }
        }
        let bends = (0..m.verts.len()).map(|v| open[v] || angle[v] > std::f64::consts::TAU + 1e-9).collect();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &m.verts {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        Self { twins, twin_list, vertex_start: count, vertex_list, bends, size: dist(lo, hi).max(1e-30) }
    }

    pub fn twins(&self, f: usize, k: usize) -> &[Half] {
        let (a, b) = self.twins[f][k];
        &self.twin_list[a as usize..b as usize]
    }

    /// The faces around a vertex, with the corner it is in each.
    pub fn around(&self, v: usize) -> &[Half] {
        &self.vertex_list[self.vertex_start[v] as usize..self.vertex_start[v + 1] as usize]
    }
}
