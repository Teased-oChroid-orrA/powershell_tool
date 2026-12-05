//! Finding points on a mesh: nearest in 3-D, every layer over an X, Y, and how far outside the real surface.

use crate::mesh::{key, Mesh};
use crate::v3::*;
use std::collections::HashMap;

/// A place on the mesh.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub face: usize,
    pub bary: [f64; 3],
    /// The point on the (flat) triangle.
    pub p: V3,
}

/// Barycentric coordinates of the projection of `p` onto the plane of face `f`.
pub fn bary(m: &Mesh, f: usize, p: V3) -> [f64; 3] {
    let [a, b, c] = m.faces[f].v.map(|i| m.verts[i as usize]);
    let (u, v, w) = (sub(b, a), sub(c, a), sub(p, a));
    let (uu, uv, vv, wu, wv) = (dot(u, u), dot(u, v), dot(v, v), dot(w, u), dot(w, v));
    let den = uu * vv - uv * uv;
    let s = (vv * wu - uv * wv) / den;
    let t = (uu * wv - uv * wu) / den;
    [1.0 - s - t, s, t]
}

/// The point of face `f` nearest `p`.
pub fn closest(m: &Mesh, f: usize, p: V3) -> Spot {
    let b = bary(m, f, p);
    if b.iter().all(|&x| x >= 0.0) {
        return Spot { face: f, bary: b, p: m.point(f, b) };
    }
    let v = m.faces[f].v.map(|i| m.verts[i as usize]);
    let mut best = Spot { face: f, bary: [1.0, 0.0, 0.0], p: v[0] };
    for k in 0..3 {
        let (i, j) = (k, (k + 1) % 3);
        let t = segment_param(p, v[i], v[j]);
        let q = lerp(v[i], v[j], t);
        if dist(p, q) < dist(p, best.p) || k == 0 {
            let mut b = [0.0; 3];
            b[i] = 1.0 - t;
            b[j] = t;
            best = Spot { face: f, bary: b, p: q };
        }
    }
    best
}

/// The place on the mesh nearest `p`.
pub fn nearest(m: &Mesh, p: V3) -> Spot {
    let mut best = closest(m, 0, p);
    for f in 1..m.faces.len() {
        let v = m.faces[f].v.map(|i| m.verts[i as usize]);
        // Cheap rejection: farther than the nearest corner minus the longest side.
        let longest = dist(v[0], v[1]).max(dist(v[1], v[2])).max(dist(v[2], v[0]));
        if dist(p, v[0]) - longest > dist(p, best.p) {
            continue;
        }
        let s = closest(m, f, p);
        if dist(p, s.p) < dist(p, best.p) {
            best = s;
        }
    }
    best
}

/// A face whose closure holds both ends of the segment `a`-`b`, trying `hint` first.
pub fn face_of(m: &Mesh, a: V3, b: V3, hint: usize) -> usize {
    let miss = |f: usize| dist(closest(m, f, a).p, a) + dist(closest(m, f, b).p, b) + dist(closest(m, f, mid(a, b)).p, mid(a, b));
    let tol = 1e-8 * (dist(a, b) + 1e-12);
    if hint < m.faces.len() && miss(hint) <= tol {
        return hint;
    }
    let mut best = (f64::INFINITY, hint.min(m.faces.len().saturating_sub(1)));
    for f in 0..m.faces.len() {
        let v = m.faces[f].v.map(|i| m.verts[i as usize]);
        let longest = dist(v[0], v[1]).max(dist(v[1], v[2])).max(dist(v[2], v[0]));
        if dist(a, v[0]) > longest + best.0.min(longest) {
            continue;
        }
        let d = miss(f);
        if d < best.0 {
            best = (d, f);
            if d <= tol {
                break;
            }
        }
    }
    best.1
}

/// One sheet of surface found over an X, Y.
#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub spot: Spot,
    /// On the continuation past the surface edge.
    pub ext: bool,
}

/// Every sheet crossed by the vertical line at (x, y), highest first. Upright walls are not sheets.
pub fn layers(m: &Mesh, x: f64, y: f64) -> Vec<Layer> {
    let mut found: Vec<Layer> = Vec::new();
    for (f, face) in m.faces.iter().enumerate() {
        let [a, b, c] = face.v.map(|i| m.verts[i as usize]);
        let (u, v, w) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]], [x - a[0], y - a[1]]);
        let den = u[0] * v[1] - u[1] * v[0];
        if den.abs() <= 1e-9 * (u[0].hypot(u[1]) * v[0].hypot(v[1])).max(1e-300) {
            continue;
        }
        let s = (w[0] * v[1] - w[1] * v[0]) / den;
        let t = (u[0] * w[1] - u[1] * w[0]) / den;
        if s < -1e-9 || t < -1e-9 || s + t > 1.0 + 1e-9 {
            continue;
        }
        let bary = [1.0 - s - t, s, t];
        let p = m.point(f, bary);
        let near = 1e-6 * dist(a, b).max(dist(a, c));
        match found.iter_mut().find(|l| (l.spot.p[2] - p[2]).abs() <= near) {
            Some(l) if l.ext && !face.ext => *l = Layer { spot: Spot { face: f, bary, p }, ext: false },
            Some(_) => {}
            None => found.push(Layer { spot: Spot { face: f, bary, p }, ext: face.ext }),
        }
    }
    found.sort_by(|a, b| b.spot.p[2].total_cmp(&a.spot.p[2]));
    found
}

/// The edges of the real surface that are open (where continuation starts).
pub fn rim(m: &Mesh) -> Vec<(V3, V3)> {
    let mut uses: HashMap<(u32, u32), u32> = HashMap::new();
    for face in m.faces.iter().filter(|f| !f.ext) {
        for k in 0..3 {
            *uses.entry(key(face.v[k], face.v[(k + 1) % 3])).or_default() += 1;
        }
    }
    let mut out: Vec<(u32, u32)> = uses.into_iter().filter(|&(_, n)| n == 1).map(|(e, _)| e).collect();
    out.sort_unstable();
    out.into_iter().map(|(a, b)| (m.verts[a as usize], m.verts[b as usize])).collect()
}

/// How far a spot is past the surface edge: 0 on the real surface.
pub fn outside(m: &Mesh, rim: &[(V3, V3)], spot: &Spot) -> f64 {
    if !m.faces[spot.face].ext {
        return 0.0;
    }
    rim.iter().map(|&(a, b)| segment_distance(spot.p, a, b)).fold(f64::INFINITY, f64::min)
}
