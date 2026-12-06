//! A conforming triangle mesh of the surface. Every vertex lies exactly on the surface; every triangle corner
//! keeps the patch parameters it came from, so any point of a triangle maps back to the exact surface.
//! Patches are joined by connectivity (shared nodes and edges), never by closeness, so walls, folds and two
//! layers over the same X, Y are ordinary cases.

use crate::check::edge_curve;
use crate::project::{Project, Rule};
use crate::surface::{EdgeCurve, Geo, Reversible};
use crate::v3::*;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct Face {
    pub v: [u32; 3],
    pub uv: [[f64; 2]; 3],
    pub geo: u32,
    /// Continuation past the surface edge.
    pub ext: bool,
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub verts: Vec<V3>,
    pub faces: Vec<Face>,
    pub geos: Vec<Geo>,
    /// Patch row of each geometry (a split quad has two).
    pub geo_patch: Vec<usize>,
    /// Vertex of each node row that a patch uses.
    pub node_vertex: Vec<Option<u32>>,
    /// Mesh edges that lie on a patch edge: sorted vertex pair to node-row pair.
    pub edge_tags: HashMap<(u32, u32), (usize, usize)>,
    /// The patches could not be given one consistent top side.
    pub one_sided: bool,
}

pub fn key(a: u32, b: u32) -> (u32, u32) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Wanted triangle edge as a fraction of the model size.
    pub divisions: f64,
    /// How far past the open edges to continue the surface; 0 for none.
    pub margin: f64,
    pub max_faces: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self { divisions: 60.0, margin: 0.0, max_faces: 24_000 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum VKey {
    Node(usize),
    Edge(usize, usize, usize),
    /// On the straight continuation of edge (a, b) beyond node `end`, `k` steps out.
    Line(usize, usize, usize, usize),
    Inner(usize, i64, i64, u8),
}

/// One geometry with the node rows at its corners.
struct Part {
    nodes: Vec<usize>,
    geo: Geo,
    patch: usize,
}

fn parts(project: &Project) -> Result<Vec<Part>, String> {
    let mut rows: HashMap<&str, usize> = HashMap::new();
    for (i, n) in project.nodes.iter().enumerate() {
        rows.entry(n.id.as_str()).or_insert(i);
    }
    let mut out = Vec::new();
    for (patch, p) in project.patches.iter().enumerate() {
        let nodes: Vec<usize> = p.nodes.iter().map(|id| rows.get(id.as_str()).copied().ok_or_else(|| format!("unknown node {id}"))).collect::<Result<_, _>>()?;
        let pos: Vec<V3> = nodes.iter().map(|&i| project.nodes[i].pos().ok_or_else(|| format!("node {} has no position", project.nodes[i].id))).collect::<Result<_, _>>()?;
        let side = |i: usize, j: usize| -> Result<Reversible, String> {
            let (curve, flip) = edge_curve(project, &p.nodes[i], &p.nodes[j], pos[i], pos[j])?;
            Ok(Reversible { curve, flip })
        };
        let tri = |c: [usize; 3]| -> Result<Part, String> {
            Ok(Part {
                nodes: c.iter().map(|&i| nodes[i]).collect(),
                geo: Geo::Tri { p: [pos[c[0]], pos[c[1]], pos[c[2]]], e: [side(c[0], c[1])?, side(c[1], c[2])?, side(c[2], c[0])?] },
                patch,
            })
        };
        match (nodes.len(), p.rule) {
            (3, _) => out.push(tri([0, 1, 2])?),
            (4, Rule::Ruled) => out.push(Part { nodes: nodes.clone(), geo: Geo::Quad { p: [pos[0], pos[1], pos[2], pos[3]], e: [side(0, 1)?, side(1, 2)?, side(3, 2)?, side(0, 3)?] }, patch }),
            (4, Rule::Split13) => {
                out.push(tri([0, 1, 2])?);
                out.push(tri([0, 2, 3])?);
            }
            (4, Rule::Split24) => {
                out.push(tri([0, 1, 3])?);
                out.push(tri([1, 2, 3])?);
            }
            _ => return Err(format!("patch {} needs 3 or 4 nodes", p.id)),
        }
    }
    Ok(out)
}

/// Corner pairs of the sides of a geometry, as the geometry walks them.
fn sides(g: &Geo) -> &'static [(usize, usize)] {
    match g {
        Geo::Quad { .. } => &[(0, 1), (1, 2), (3, 2), (0, 3)],
        Geo::Tri { .. } => &[(0, 1), (1, 2), (2, 0)],
    }
}

fn curve_of(g: &Geo, side: usize) -> &Reversible {
    match g {
        Geo::Quad { e, .. } => &e[side],
        Geo::Tri { e, .. } => &e[side],
    }
}

fn pair(a: usize, b: usize) -> (usize, usize) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

fn find(parent: &mut [usize], i: usize) -> usize {
    let mut r = i;
    while parent[r] != r {
        r = parent[r];
    }
    parent[i] = r;
    r
}

struct Builder<'a> {
    project: &'a Project,
    mesh: Mesh,
    keys: HashMap<VKey, u32>,
}

impl Builder<'_> {
    fn vertex(&mut self, k: VKey, pos: impl FnOnce() -> V3) -> u32 {
        if let Some(&v) = self.keys.get(&k) {
            return v;
        }
        let p = match k {
            // Nodes are kept bit-exact.
            VKey::Node(i) => self.project.nodes[i].pos().unwrap_or_else(pos),
            _ => pos(),
        };
        let v = self.mesh.verts.len() as u32;
        self.mesh.verts.push(p);
        self.keys.insert(k, v);
        if let VKey::Node(i) = k {
            self.mesh.node_vertex[i] = Some(v);
        }
        v
    }

    fn face(&mut self, v: [u32; 3], uv: [[f64; 2]; 3], geo: usize, ext: bool) {
        let (mut v, mut uv) = (v, uv);
        let area = (uv[1][0] - uv[0][0]) * (uv[2][1] - uv[0][1]) - (uv[1][1] - uv[0][1]) * (uv[2][0] - uv[0][0]);
        if area < 0.0 {
            v.swap(1, 2);
            uv.swap(1, 2);
        }
        let [a, b, c] = v.map(|i| self.mesh.verts[i as usize]);
        let n = cross(sub(b, a), sub(c, a));
        let longest = dist(a, b).max(dist(b, c)).max(dist(c, a));
        if norm(n) <= 1e-10 * longest * longest {
            return;
        }
        if ext {
            // A continuation that has folded back on itself is dropped.
            let u = (uv[0][0] + uv[1][0] + uv[2][0]) / 3.0;
            let w = (uv[0][1] + uv[1][1] + uv[2][1]) / 3.0;
            let (u, w) = clamp_uv(&self.mesh.geos[geo], u, w);
            let (du, dv) = self.mesh.geos[geo].tangents(u, w);
            if dot(n, cross(du, dv)) <= 0.0 {
                return;
            }
        }
        self.mesh.faces.push(Face { v, uv, geo: geo as u32, ext });
    }

    /// Two triangles for a cell, cut along its shorter diagonal.
    fn cell(&mut self, c: [(u32, [f64; 2]); 4], geo: usize, ext: bool) {
        let p = |i: usize| self.mesh.verts[c[i].0 as usize];
        let split = if dist(p(0), p(2)) <= dist(p(1), p(3)) { [[0, 1, 2], [0, 2, 3]] } else { [[0, 1, 3], [1, 2, 3]] };
        for t in split {
            self.face(t.map(|i| c[i].0), t.map(|i| c[i].1), geo, ext);
        }
    }
}

/// The nearest parameters inside the patch.
pub fn clamp_uv(g: &Geo, u: f64, v: f64) -> (f64, f64) {
    match g {
        Geo::Quad { .. } => (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)),
        Geo::Tri { .. } => {
            let (u, v) = (u.max(0.0), v.max(0.0));
            let s = u + v;
            if s > 1.0 {
                (u / s, v / s)
            } else {
                (u, v)
            }
        }
    }
}

/// Speed (length per unit parameter) of a side at one of its ends.
fn end_speed(r: &Reversible, at_end: bool) -> f64 {
    let h = 1e-6;
    let (a, b) = if at_end { (1.0 - h, 1.0) } else { (0.0, h) };
    (dist(r.eval(a), r.eval(b)) / h).max(1e-12)
}

impl Mesh {
    pub fn build(project: &Project, opt: Options) -> Result<Mesh, String> {
        let parts = parts(project)?;
        if parts.is_empty() {
            return Err("there are no patches".into());
        }
        // Undirected patch edges and how many geometries use each.
        let mut edge_ids: HashMap<(usize, usize), usize> = HashMap::new();
        let mut uses: Vec<u32> = Vec::new();
        let mut length: Vec<f64> = Vec::new();
        let mut curved: Vec<bool> = Vec::new();
        let mut part_edges: Vec<Vec<usize>> = Vec::new();
        for part in &parts {
            let mut ids = Vec::new();
            for (s, &(i, j)) in sides(&part.geo).iter().enumerate() {
                let k = pair(part.nodes[i], part.nodes[j]);
                let id = *edge_ids.entry(k).or_insert_with(|| {
                    uses.push(0);
                    length.push(0.0);
                    curved.push(false);
                    uses.len() - 1
                });
                uses[id] += 1;
                let c: &EdgeCurve = &curve_of(&part.geo, s).curve;
                length[id] = length[id].max(c.length());
                curved[id] |= !c.is_line();
                ids.push(id);
            }
            part_edges.push(ids);
        }
        // Opposite sides of a quad, and all sides of a triangle, take the same number of divisions.
        let mut parent: Vec<usize> = (0..uses.len()).collect();
        for (part, e) in parts.iter().zip(&part_edges) {
            let joined: &[(usize, usize)] = match part.geo {
                Geo::Quad { .. } => &[(0, 2), (1, 3)],
                Geo::Tri { .. } => &[(0, 1), (1, 2)],
            };
            for &(i, j) in joined {
                let (a, b) = (find(&mut parent, e[i]), find(&mut parent, e[j]));
                parent[a] = b;
            }
            if let Geo::Quad { p, .. } = &part.geo {
                if crate::check::warp(p) > 1e-9 * crate::check::size(project) {
                    e.iter().for_each(|&i| curved[i] = true);
                }
            }
        }
        let classes: Vec<usize> = (0..uses.len()).map(|i| find(&mut parent, i)).collect();
        let mut h = crate::check::size(project) / opt.divisions.max(1.0);
        let counts = |h: f64| {
            let mut n = vec![1usize; uses.len()];
            for i in 0..uses.len() {
                let c = classes[i];
                let want = ((length[i] / h).ceil() as usize).clamp(1, 600).max(if curved[i] { 8 } else { 1 });
                n[c] = n[c].max(want);
            }
            (0..uses.len()).map(|i| n[classes[i]]).collect::<Vec<_>>()
        };
        let estimate = |n: &[usize]| -> usize {
            parts.iter().zip(&part_edges).map(|(p, e)| if matches!(p.geo, Geo::Quad { .. }) { 2 * n[e[0]] * n[e[1]] } else { n[e[0]] * n[e[0]] }).sum()
        };
        let mut n = counts(h);
        for _ in 0..24 {
            let total = estimate(&n);
            if total <= opt.max_faces {
                break;
            }
            h *= (total as f64 / opt.max_faces as f64).sqrt().max(1.05);
            n = counts(h);
        }
        let margin = opt.margin.max(0.0);
        let steps = if margin > 0.0 { ((margin / h).ceil() as usize).clamp(1, 80) } else { 0 };

        let mut b = Builder {
            project,
            mesh: Mesh { verts: Vec::new(), faces: Vec::new(), geos: parts.iter().map(|p| p.geo.clone()).collect(), geo_patch: parts.iter().map(|p| p.patch).collect(), node_vertex: vec![None; project.nodes.len()], edge_tags: HashMap::new(), one_sided: false },
            keys: HashMap::new(),
        };
        for (g, (part, ids)) in parts.iter().zip(&part_edges).enumerate() {
            let open: Vec<bool> = ids.iter().map(|&i| steps > 0 && uses[i] == 1).collect();
            match &part.geo {
                Geo::Quad { .. } => b.quad(g, part, n[ids[0]], n[ids[1]], &open, margin, steps),
                Geo::Tri { .. } => b.triangle(g, part, n[ids[0]], &open, margin, steps),
            }
        }
        b.tag_edges(&parts, &part_edges, &n);
        let mut mesh = b.mesh;
        mesh.orient();
        Ok(mesh)
    }
}

impl Builder<'_> {
    /// The vertex `i` of `n` along the side from node row `a` to node row `b`.
    fn side_key(a: usize, b: usize, i: usize, n: usize) -> VKey {
        if i == 0 {
            VKey::Node(a)
        } else if i == n {
            VKey::Node(b)
        } else if a < b {
            VKey::Edge(a, b, i)
        } else {
            VKey::Edge(b, a, n - i)
        }
    }

    fn line_key(a: usize, b: usize, end: usize, k: usize) -> VKey {
        let (a, b) = pair(a, b);
        VKey::Line(a, b, end, k)
    }

    #[allow(clippy::too_many_arguments)]
    fn quad(&mut self, g: usize, part: &Part, nu: usize, nv: usize, open: &[bool], margin: f64, steps: usize) {
        let nd = &part.nodes;
        let geo = part.geo.clone();
        let s = |side: usize, at_end: bool| margin / end_speed(curve_of(&geo, side), at_end);
        // Parameter reach beyond each side, at its two ends.
        let left = [s(0, false), s(2, false)];
        let right = [s(0, true), s(2, true)];
        let below = [s(3, false), s(1, false)];
        let above = [s(3, true), s(1, true)];
        let (nu_i, nv_i, st) = (nu as i64, nv as i64, steps as i64);
        let lo_i = if open[3] { -st } else { 0 };
        let hi_i = nu_i + if open[1] { st } else { 0 };
        let lo_j = if open[0] { -st } else { 0 };
        let hi_j = nv_i + if open[2] { st } else { 0 };
        let width = (hi_i - lo_i + 1) as usize;
        let mut grid = Vec::with_capacity(width * (hi_j - lo_j + 1) as usize);
        for j in lo_j..=hi_j {
            for i in lo_i..=hi_i {
                let vc = (j as f64 / nv as f64).clamp(0.0, 1.0);
                let uc = (i as f64 / nu as f64).clamp(0.0, 1.0);
                let reach = |r: [f64; 2], t: f64| r[0] + (r[1] - r[0]) * t;
                let u = if i < 0 {
                    (i as f64 / st as f64) * reach(left, vc)
                } else if i > nu_i {
                    1.0 + ((i - nu_i) as f64 / st as f64) * reach(right, vc)
                } else {
                    uc
                };
                let v = if j < 0 {
                    (j as f64 / st as f64) * reach(below, uc)
                } else if j > nv_i {
                    1.0 + ((j - nv_i) as f64 / st as f64) * reach(above, uc)
                } else {
                    vc
                };
                let in_i = (0..=nu_i).contains(&i);
                let in_j = (0..=nv_i).contains(&j);
                let beyond = |x: i64, n: i64| (if x < 0 { -x } else { x - n }) as usize;
                let k = if in_i && in_j {
                    let (iu, jv) = (i as usize, j as usize);
                    if jv == 0 {
                        Self::side_key(nd[0], nd[1], iu, nu)
                    } else if jv == nv {
                        Self::side_key(nd[3], nd[2], iu, nu)
                    } else if iu == 0 {
                        Self::side_key(nd[0], nd[3], jv, nv)
                    } else if iu == nu {
                        Self::side_key(nd[1], nd[2], jv, nv)
                    } else {
                        VKey::Inner(g, i, j, 0)
                    }
                } else if !in_i && (j == 0 || j == nv_i) {
                    let (a, c) = if j == 0 { (nd[0], nd[1]) } else { (nd[3], nd[2]) };
                    Self::line_key(a, c, if i < 0 { a } else { c }, beyond(i, nu_i))
                } else if !in_j && (i == 0 || i == nu_i) {
                    let (a, c) = if i == 0 { (nd[0], nd[3]) } else { (nd[1], nd[2]) };
                    Self::line_key(a, c, if j < 0 { a } else { c }, beyond(j, nv_i))
                } else {
                    VKey::Inner(g, i, j, 0)
                };
                let vertex = self.vertex(k, || geo.eval(u, v));
                grid.push((vertex, [u, v]));
            }
        }
        for j in lo_j..hi_j {
            for i in lo_i..hi_i {
                let at = |i: i64, j: i64| grid[(j - lo_j) as usize * width + (i - lo_i) as usize];
                let ext = i < 0 || i >= nu_i || j < 0 || j >= nv_i;
                self.cell([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)], g, ext);
            }
        }
    }

    fn triangle(&mut self, g: usize, part: &Part, n: usize, open: &[bool], margin: f64, steps: usize) {
        let nd = part.nodes.clone();
        let geo = part.geo.clone();
        let mut rows: Vec<Vec<(u32, [f64; 2])>> = Vec::new();
        for j in 0..=n {
            let mut row = Vec::new();
            for i in 0..=n - j {
                let uv = [i as f64 / n as f64, j as f64 / n as f64];
                let k = if j == 0 {
                    Self::side_key(nd[0], nd[1], i, n)
                } else if i + j == n {
                    Self::side_key(nd[1], nd[2], j, n)
                } else if i == 0 {
                    Self::side_key(nd[2], nd[0], n - j, n)
                } else {
                    VKey::Inner(g, i as i64, j as i64, 0)
                };
                row.push((self.vertex(k, || geo.eval(uv[0], uv[1])), uv));
            }
            rows.push(row);
        }
        for j in 0..n {
            for i in 0..n - j {
                let t = [rows[j][i], rows[j][i + 1], rows[j + 1][i]];
                self.face(t.map(|x| x.0), t.map(|x| x.1), g, false);
                if i + j + 1 < n {
                    let t = [rows[j][i + 1], rows[j + 1][i + 1], rows[j + 1][i]];
                    self.face(t.map(|x| x.0), t.map(|x| x.1), g, false);
                }
            }
        }
        if steps == 0 {
            return;
        }
        // Side `s` joins corners s and s+1.
        let side_of = |i: usize, j: usize| if (i + 1) % 3 == j { i } else { j };
        let speed_at = |at: usize, other: usize| {
            let s = side_of(at, other);
            end_speed(curve_of(&geo, s), s != at)
        };
        let uv_of = |b: [f64; 3]| [b[1], b[2]];
        for (s, &is_open) in open.iter().enumerate().take(3) {
            if !is_open {
                continue;
            }
            let (i, j, k) = (s, (s + 1) % 3, (s + 2) % 3);
            let reach = [margin / speed_at(i, k), margin / speed_at(j, k)];
            let mut bands: Vec<Vec<(u32, [f64; 2])>> = Vec::new();
            for r in 0..=steps {
                let mut row = Vec::new();
                for a in 0..=n {
                    let t = a as f64 / n as f64;
                    let rr = 1.0 + r as f64 / steps as f64 * (reach[0] + (reach[1] - reach[0]) * t);
                    let mut bary = [0.0; 3];
                    bary[i] = rr * (1.0 - t);
                    bary[j] = rr * t;
                    bary[k] = 1.0 - rr;
                    let uv = uv_of(bary);
                    let key = if r == 0 {
                        Self::side_key(nd[i], nd[j], a, n)
                    } else if a == 0 {
                        Self::line_key(nd[k], nd[i], nd[i], r)
                    } else if a == n {
                        Self::line_key(nd[k], nd[j], nd[j], r)
                    } else {
                        VKey::Inner(g, a as i64, r as i64, 1 + s as u8)
                    };
                    row.push((self.vertex(key, || geo.eval(uv[0], uv[1])), uv));
                }
                bands.push(row);
            }
            for r in 0..steps {
                for a in 0..n {
                    self.cell([bands[r][a], bands[r][a + 1], bands[r + 1][a + 1], bands[r + 1][a]], g, true);
                }
            }
        }
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            if !open[side_of(i, j)] || !open[side_of(i, k)] {
                continue;
            }
            let reach = [margin / speed_at(i, j), margin / speed_at(i, k)];
            let mut wedge: Vec<Vec<(u32, [f64; 2])>> = Vec::new();
            for a in 0..=steps {
                let mut row = Vec::new();
                for c in 0..=steps {
                    let mut bary = [0.0; 3];
                    bary[j] = -(a as f64 / steps as f64) * reach[0];
                    bary[k] = -(c as f64 / steps as f64) * reach[1];
                    bary[i] = 1.0 - bary[j] - bary[k];
                    let uv = uv_of(bary);
                    let key = match (a, c) {
                        (0, 0) => VKey::Node(nd[i]),
                        (0, c) => Self::line_key(nd[i], nd[k], nd[i], c),
                        (a, 0) => Self::line_key(nd[i], nd[j], nd[i], a),
                        (a, c) => VKey::Inner(g, a as i64, c as i64, 4 + i as u8),
                    };
                    row.push((self.vertex(key, || geo.eval(uv[0], uv[1])), uv));
                }
                wedge.push(row);
            }
            for a in 0..steps {
                for c in 0..steps {
                    self.cell([wedge[a][c], wedge[a + 1][c], wedge[a + 1][c + 1], wedge[a][c + 1]], g, true);
                }
            }
        }
    }

    fn tag_edges(&mut self, parts: &[Part], part_edges: &[Vec<usize>], n: &[usize]) {
        for (part, ids) in parts.iter().zip(part_edges) {
            for (s, &(i, j)) in sides(&part.geo).iter().enumerate() {
                let (a, b) = (part.nodes[i], part.nodes[j]);
                let count = n[ids[s]];
                for k in 0..count {
                    if let (Some(&u), Some(&v)) = (self.keys.get(&Self::side_key(a, b, k, count)), self.keys.get(&Self::side_key(a, b, k + 1, count))) {
                        self.mesh.edge_tags.insert(key(u, v), pair(a, b));
                    }
                }
            }
        }
    }
}

impl Mesh {
    pub fn point(&self, f: usize, bary: [f64; 3]) -> V3 {
        let [a, b, c] = self.faces[f].v.map(|i| self.verts[i as usize]);
        add(add(scale(a, bary[0]), scale(b, bary[1])), scale(c, bary[2]))
    }
    pub fn uv(&self, f: usize, bary: [f64; 3]) -> [f64; 2] {
        let uv = self.faces[f].uv;
        [0, 1].map(|k| uv[0][k] * bary[0] + uv[1][k] * bary[1] + uv[2][k] * bary[2])
    }
    /// The exact surface point at barycentric position `bary` of face `f`.
    pub fn exact(&self, f: usize, bary: [f64; 3]) -> V3 {
        let uv = self.uv(f, bary);
        self.geos[self.faces[f].geo as usize].eval(uv[0], uv[1])
    }
    /// Unit normal of a face, from its winding.
    pub fn normal(&self, f: usize) -> V3 {
        let [a, b, c] = self.faces[f].v.map(|i| self.verts[i as usize]);
        unit(cross(sub(b, a), sub(c, a)))
    }
    pub fn area(&self, f: usize) -> f64 {
        let [a, b, c] = self.faces[f].v.map(|i| self.verts[i as usize]);
        0.5 * norm(cross(sub(b, a), sub(c, a)))
    }
    /// How far the surface leaves face `f` at its centre and edge middles.
    pub fn sag(&self, f: usize) -> f64 {
        [[1.0 / 3.0; 3], [0.5, 0.5, 0.0], [0.0, 0.5, 0.5], [0.5, 0.0, 0.5]].into_iter().map(|b| dist(self.exact(f, b), self.point(f, b))).fold(0.0, f64::max)
    }

    fn flip(&mut self, f: usize) {
        self.faces[f].v.swap(1, 2);
        self.faces[f].uv.swap(1, 2);
    }

    /// Wind neighbouring faces the same way, and each connected piece with its top (+Z) side out.
    fn orient(&mut self) {
        let mut edges: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (f, face) in self.faces.iter().enumerate() {
            for k in 0..3 {
                edges.entry(key(face.v[k], face.v[(k + 1) % 3])).or_default().push(f);
            }
        }
        let mut seen = vec![false; self.faces.len()];
        for start in 0..self.faces.len() {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut stack = vec![start];
            let mut piece = Vec::new();
            while let Some(f) = stack.pop() {
                piece.push(f);
                for k in 0..3 {
                    let (a, b) = (self.faces[f].v[k], self.faces[f].v[(k + 1) % 3]);
                    let around = &edges[&key(a, b)];
                    if around.len() != 2 {
                        continue;
                    }
                    let g = if around[0] == f { around[1] } else { around[0] };
                    let same_way = (0..3).any(|m| self.faces[g].v[m] == a && self.faces[g].v[(m + 1) % 3] == b);
                    if !seen[g] {
                        if same_way {
                            self.flip(g);
                        }
                        seen[g] = true;
                        stack.push(g);
                    } else if same_way {
                        self.one_sided = true;
                    }
                }
            }
            let (mut up, mut total) = (0.0, 0.0);
            for &f in &piece {
                let a = self.area(f);
                up += self.normal(f)[2] * a;
                total += a;
            }
            if up < -1e-9 * total {
                piece.iter().for_each(|&f| self.flip(f));
            }
        }
    }

    /// Split every face of `marked` (longest-edge bisection, neighbours follow so the mesh stays conforming).
    pub fn refine(&mut self, marked: &[usize]) {
        let mut edges: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (f, face) in self.faces.iter().enumerate() {
            for k in 0..3 {
                edges.entry(key(face.v[k], face.v[(k + 1) % 3])).or_default().push(f);
            }
        }
        let mut done = vec![false; self.faces.len()];
        for &target in marked {
            while !done[target] {
                let mut f = target;
                loop {
                    let e = self.longest(f);
                    let worse = edges[&e].iter().copied().find(|&g| g != f && self.longest(g) != e);
                    match worse {
                        Some(g) => f = g,
                        None => {
                            for g in self.bisect(e, &mut edges) {
                                if g < done.len() {
                                    done[g] = true;
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
    }

    /// The longest edge of a face, ties broken by vertex numbers so both neighbours agree.
    fn longest(&self, f: usize) -> (u32, u32) {
        let v = self.faces[f].v;
        (0..3)
            .map(|k| key(v[k], v[(k + 1) % 3]))
            .max_by(|a, b| {
                let len = |e: &(u32, u32)| dist(self.verts[e.0 as usize], self.verts[e.1 as usize]);
                len(a).total_cmp(&len(b)).then_with(|| a.cmp(b))
            })
            .unwrap_or((v[0], v[1]))
    }

    fn bisect(&mut self, e: (u32, u32), edges: &mut HashMap<(u32, u32), Vec<usize>>) -> Vec<usize> {
        let around = edges.remove(&e).unwrap_or_default();
        let m = self.verts.len() as u32;
        let mut placed = false;
        for &f in &around {
            let face = self.faces[f].clone();
            let Some(k) = (0..3).find(|&k| key(face.v[k], face.v[(k + 1) % 3]) == e) else { continue };
            let (i, j, o) = (k, (k + 1) % 3, (k + 2) % 3);
            let uv = [(face.uv[i][0] + face.uv[j][0]) * 0.5, (face.uv[i][1] + face.uv[j][1]) * 0.5];
            if !placed {
                self.verts.push(self.geos[face.geo as usize].eval(uv[0], uv[1]));
                placed = true;
            }
            let new = self.faces.len();
            self.faces[f] = Face { v: [face.v[i], m, face.v[o]], uv: [face.uv[i], uv, face.uv[o]], geo: face.geo, ext: face.ext };
            self.faces.push(Face { v: [m, face.v[j], face.v[o]], uv: [uv, face.uv[j], face.uv[o]], geo: face.geo, ext: face.ext });
            if let Some(list) = edges.get_mut(&key(face.v[j], face.v[o])) {
                list.iter_mut().filter(|g| **g == f).for_each(|g| *g = new);
            }
            edges.entry(key(face.v[i], m)).or_default().push(f);
            edges.entry(key(m, face.v[j])).or_default().push(new);
            edges.entry(key(m, face.v[o])).or_default().extend([f, new]);
        }
        if let Some(tag) = self.edge_tags.remove(&e) {
            self.edge_tags.insert(key(e.0, m), tag);
            self.edge_tags.insert(key(m, e.1), tag);
        }
        around
    }

    /// Mesh vertices along the patch edge from node row `a` to node row `b`, if there is one.
    pub fn edge_run(&self, a: usize, b: usize) -> Option<Vec<u32>> {
        let want = pair(a, b);
        let (start, end) = (self.node_vertex.get(a).copied()??, self.node_vertex.get(b).copied()??);
        let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
        for (&(u, v), &tag) in &self.edge_tags {
            if tag == want {
                next.entry(u).or_default().push(v);
                next.entry(v).or_default().push(u);
            }
        }
        let mut run = vec![start];
        let mut previous = u32::MAX;
        let mut at = start;
        while at != end {
            let step = *next.get(&at)?.iter().find(|&&v| v != previous)?;
            previous = at;
            at = step;
            run.push(at);
            if run.len() > self.verts.len() {
                return None;
            }
        }
        Some(run)
    }
}
