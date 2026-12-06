//! Section cut: a plane through a solid mesh as a triangulated surface whose vertices carry interpolation weights, so any field of
//! any result is read on the cut by a dot product (`Section::values`), and a line in the plane gives a profile (`probe::line_probes`).
//!
//! Each element is cut in its natural coordinates: the reference element is split into tetrahedra, each tetrahedron edge that the
//! plane crosses is bisected on the element's own isoparametric map (so a curved quadratic element is cut where it really is, to
//! about 1e-13 of its natural extent), and a vertex keeps the element's shape functions at the crossing. Positions are in the
//! mesh's own unit system; the plane is given in the same one; the weights are pure numbers.

use fea_core::element::{ElementKind, MAX_NODES};
use fea_core::Mesh;

/// A plane by a point on it and its normal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    pub origin: [f64; 3],
    /// Unit normal.
    pub normal: [f64; 3],
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

impl Plane {
    /// The plane through `origin` with the given (not necessarily unit) normal.
    pub fn new(origin: [f64; 3], normal: [f64; 3]) -> Result<Plane, String> {
        let len = dot(normal, normal).sqrt();
        if !len.is_finite() || len <= 0.0 || origin.iter().any(|v| !v.is_finite()) {
            return Err("a cut plane needs a finite point and a normal that is not zero".into());
        }
        Ok(Plane { origin, normal: normal.map(|v| v / len) })
    }

    /// The plane normal to a coordinate axis (0 = x, 1 = y, 2 = z) at `position` along it.
    pub fn at_axis(axis: usize, position: f64) -> Result<Plane, String> {
        if axis > 2 {
            return Err("an axis is 0, 1 or 2".into());
        }
        let (mut origin, mut normal) = ([0.0; 3], [0.0; 3]);
        origin[axis] = position;
        normal[axis] = 1.0;
        Plane::new(origin, normal)
    }

    /// Signed distance of `x` from the plane (positive on the normal's side).
    pub fn distance(&self, x: [f64; 3]) -> f64 {
        (0..3).map(|i| (x[i] - self.origin[i]) * self.normal[i]).sum()
    }

    /// Two unit vectors that span the plane and make a right-handed frame with the normal (`u x v = normal`). For a plane normal
    /// to a coordinate axis they are the two other axes in cyclic order (an x-plane has `u = y`, `v = z`; a y-plane `u = z`,
    /// `v = x`; a z-plane `u = x`, `v = y`, with `v` reversed when the normal points to the negative axis); otherwise the
    /// first is the coordinate axis least aligned with the normal, projected into the plane.
    pub fn axes(&self) -> ([f64; 3], [f64; 3]) {
        let n = self.normal;
        if let Some(k) = (0..3).find(|k| (0..3).all(|i| i == *k || n[i] == 0.0)) {
            let (mut u, mut v) = ([0.0; 3], [0.0; 3]);
            u[(k + 1) % 3] = 1.0;
            v[(k + 2) % 3] = if n[k] > 0.0 { 1.0 } else { -1.0 };
            return (u, v);
        }
        let k = (0..3).min_by(|a, b| n[*a].abs().total_cmp(&n[*b].abs())).unwrap_or(0);
        let mut seed = [0.0; 3];
        seed[k] = 1.0;
        let mut u = cross(n, seed);
        let ul = dot(u, u).sqrt();
        u = u.map(|v| v / ul);
        let v = cross(n, u);
        (u, v)
    }

    /// The point at in-plane coordinates `(u, v)` measured from `origin` along [`Plane::axes`].
    pub fn point(&self, u: f64, v: f64) -> [f64; 3] {
        let (a, b) = self.axes();
        std::array::from_fn(|i| self.origin[i] + u * a[i] + v * b[i])
    }
}

/// A vertex of the cut: where it is and the shape-function weights on the element's nodes that give any field there.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionVertex {
    pub pos: [f64; 3],
    /// `(node, weight)` of the element the vertex lies in; weights add to 1.
    pub weights: Vec<(u32, f64)>,
    /// That element, counted through the mesh's blocks in order (the numbering of element results).
    pub element: usize,
}

/// The cut surface: triangles over [`SectionVertex`] (wound so the triangle normal points to the plane normal's side).
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub plane: Plane,
    pub vertices: Vec<SectionVertex>,
    pub triangles: Vec<[usize; 3]>,
}

/// The tetrahedra (corner node indices) an element is split into: the cut is computed on these in natural coordinates.
fn tetrahedra(kind: ElementKind) -> &'static [[usize; 4]] {
    match kind {
        ElementKind::Tet4 | ElementKind::Tet10 => &[[0, 1, 2, 3]],
        // six around the diagonal 0-6 (VTK node order)
        ElementKind::Hex8 | ElementKind::Hex20 | ElementKind::Hex27 => &[[0, 1, 2, 6], [0, 2, 3, 6], [0, 3, 7, 6], [0, 7, 4, 6], [0, 4, 5, 6], [0, 5, 1, 6]],
        ElementKind::Wedge6 | ElementKind::Wedge15 => &[[0, 1, 2, 3], [1, 2, 3, 4], [2, 3, 4, 5]],
        ElementKind::Pyramid5 => &[[0, 1, 2, 4], [0, 2, 3, 4]],
        _ => &[],
    }
}

/// Number of bisection steps on an edge: the natural extent is 2 at most, so 2^-46 of it is below 1e-13.
const BISECT: usize = 46;

fn map_point(kind: ElementKind, xyz: &[[f64; 3]], xi: [f64; 3]) -> ([f64; 3], [f64; MAX_NODES]) {
    let (n, _) = kind.shape(xi);
    let mut x = [0.0; 3];
    for (a, p) in xyz.iter().enumerate() {
        for i in 0..3 {
            x[i] += n[a] * p[i];
        }
    }
    (x, n)
}

impl Section {
    /// Cut a 3D mesh with `plane`. A plane (2D) mesh has no cut surface: probe along a line instead.
    pub fn cut(mesh: &Mesh, plane: Plane) -> Result<Section, String> {
        if mesh.dim() != 3 {
            return Err("a section cut needs a solid model; a plane model is read along a line".into());
        }
        let mut vertices: Vec<SectionVertex> = Vec::new();
        let mut triangles: Vec<[usize; 3]> = Vec::new();
        let mut first = 0;
        for blk in &mesh.blocks {
            let kind = blk.kind;
            let tets = tetrahedra(kind);
            let ref_xi = kind.node_coords();
            let base = first;
            first += blk.n_elems();
            for e in 0..blk.n_elems() {
                let conn = blk.elem(e);
                let xyz: Vec<[f64; 3]> = conn.iter().map(|&n| mesh.nodes[n]).collect();
                // every node (the mid-side ones too) on one side: the plane misses the element
                let d: Vec<f64> = xyz.iter().map(|x| plane.distance(*x)).collect();
                if d.iter().all(|v| *v > 0.0) || d.iter().all(|v| *v < 0.0) {
                    continue;
                }
                // vertices created in this element, by the edge (corner a, corner b) of the reference element they sit on
                let mut on_edge: Vec<((usize, usize), usize)> = Vec::new();
                for tet in tets {
                    let side: [bool; 4] = std::array::from_fn(|k| d[tet[k]] > 0.0);
                    let pos: Vec<usize> = (0..4).filter(|k| side[*k]).collect();
                    if pos.is_empty() || pos.len() == 4 {
                        continue;
                    }
                    let neg: Vec<usize> = (0..4).filter(|k| !side[*k]).collect();
                    let mut vertex = |a: usize, b: usize| -> usize {
                        let key = (tet[a].min(tet[b]), tet[a].max(tet[b]));
                        if let Some(&(_, v)) = on_edge.iter().find(|(k, _)| *k == key) {
                            return v;
                        }
                        let (lo, hi) = key;
                        // bisect the signed distance along the reference edge on the element's own map
                        let (mut t0, mut t1) = (0.0f64, 1.0f64);
                        let xi_at = |t: f64| -> [f64; 3] { std::array::from_fn(|i| ref_xi[lo][i] + t * (ref_xi[hi][i] - ref_xi[lo][i])) };
                        let lo_positive = d[lo] > 0.0;
                        for _ in 0..BISECT {
                            let t = 0.5 * (t0 + t1);
                            let (x, _) = map_point(kind, &xyz, xi_at(t));
                            if (plane.distance(x) > 0.0) == lo_positive {
                                t0 = t;
                            } else {
                                t1 = t;
                            }
                        }
                        let (x, n) = map_point(kind, &xyz, xi_at(0.5 * (t0 + t1)));
                        let weights = conn.iter().enumerate().map(|(a, &node)| (node as u32, n[a])).collect();
                        vertices.push(SectionVertex { pos: x, weights, element: base + e });
                        on_edge.push((key, vertices.len() - 1));
                        vertices.len() - 1
                    };
                    let tri = |a: usize, b: usize, c: usize, out: &mut Vec<[usize; 3]>| out.push([a, b, c]);
                    match (pos.len(), neg.len()) {
                        (1, 3) => {
                            let p = pos[0];
                            let (a, b, c) = (vertex(p, neg[0]), vertex(p, neg[1]), vertex(p, neg[2]));
                            tri(a, b, c, &mut triangles);
                        }
                        (3, 1) => {
                            let n = neg[0];
                            let (a, b, c) = (vertex(n, pos[0]), vertex(n, pos[1]), vertex(n, pos[2]));
                            tri(a, b, c, &mut triangles);
                        }
                        (2, 2) => {
                            // a quadrilateral around the four edges that join the two pairs, as two triangles
                            let (a, b) = (vertex(pos[0], neg[0]), vertex(pos[0], neg[1]));
                            let (c, dd) = (vertex(pos[1], neg[1]), vertex(pos[1], neg[0]));
                            tri(a, b, c, &mut triangles);
                            tri(a, c, dd, &mut triangles);
                        }
                        _ => unreachable!("four corners are split into two sides"),
                    }
                }
            }
        }
        // wind every triangle toward the plane normal; drop the ones of no area (a plane through a vertex or an edge)
        let mut kept = Vec::with_capacity(triangles.len());
        for [a, b, c] in triangles {
            let (pa, pb, pc) = (vertices[a].pos, vertices[b].pos, vertices[c].pos);
            let n = cross(std::array::from_fn(|i| pb[i] - pa[i]), std::array::from_fn(|i| pc[i] - pa[i]));
            let side = dot(n, plane.normal);
            if side == 0.0 {
                continue;
            }
            kept.push(if side > 0.0 { [a, b, c] } else { [a, c, b] });
        }
        Ok(Section { plane, vertices, triangles: kept })
    }

    /// A nodal field at every vertex of the cut.
    pub fn values(&self, nodal: &[f64]) -> Vec<f64> {
        self.vertices.iter().map(|v| v.weights.iter().map(|&(n, w)| w * nodal[n as usize]).sum()).collect()
    }

    /// Area of the cut (the triangles' areas; a straight-sided mesh gives the exact section area).
    pub fn area(&self) -> f64 {
        self.triangles
            .iter()
            .map(|&[a, b, c]| {
                let (pa, pb, pc) = (self.vertices[a].pos, self.vertices[b].pos, self.vertices[c].pos);
                0.5 * dot(cross(std::array::from_fn(|i| pb[i] - pa[i]), std::array::from_fn(|i| pc[i] - pa[i])), self.plane.normal)
            })
            .sum()
    }
}
