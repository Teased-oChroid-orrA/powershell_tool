//! Exact shortest distance along a triangle mesh from points and line pieces, on any shape: non-convex, folded,
//! layered, with holes, or with three faces on an edge.
//!
//! Distance is carried as *windows*: an interval of a mesh edge lit by one wave, either circular (around a point,
//! real or unfolded) or straight (from a line piece). Windows are unfolded from face to face in order of
//! distance (the Chen–Han scheme with Xin–Wang filtering); a path can only bend at a saddle, boundary or
//! junction vertex, which then acts as a new point source. Distances are exact for the mesh; how close the mesh
//! is to the curved surface is the caller's business ([`crate::solve`]).

use crate::mesh::Mesh;
use crate::topology::{Frame, Topology};
use crate::v3::*;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// A straight piece of a source lying in the closure of one face; `a == b` for a point.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub face: usize,
    pub a: V3,
    pub b: V3,
}

/// A source: one point, or a run of pieces each starting where the one before ends.
#[derive(Clone, Debug)]
pub struct Source {
    pub pieces: Vec<Piece>,
}

impl Source {
    pub fn point(face: usize, p: V3) -> Self {
        Self { pieces: vec![Piece { face, a: p, b: p }] }
    }
    pub fn is_point(&self) -> bool {
        self.pieces.len() == 1 && self.pieces[0].a == self.pieces[0].b
    }
}

#[derive(Clone, Copy)]
enum Wave {
    /// `sigma + |p - (sx, sy)|`, with `sy < 0`.
    Point { sx: f64, sy: f64, sigma: f64 },
    /// `base + n·p`, with `ny > 0`.
    Plane { nx: f64, ny: f64, base: f64 },
}

impl Wave {
    fn at(&self, p: [f64; 2]) -> f64 {
        match *self {
            Wave::Point { sx, sy, sigma } => sigma + (p[0] - sx).hypot(p[1] - sy),
            Wave::Plane { nx, ny, base } => base + nx * p[0] + ny * p[1],
        }
    }
    /// Where the ray that reaches `p` crossed the window edge (y = 0).
    fn crossing(&self, p: [f64; 2]) -> Option<f64> {
        match *self {
            Wave::Point { sx, sy, .. } => (p[1] - sy > 0.0).then(|| sx + (p[0] - sx) * (-sy) / (p[1] - sy)),
            Wave::Plane { nx, ny, .. } => Some(p[0] - nx / ny * p[1]),
        }
    }
    /// Direction of travel through the point (x, 0) of the window edge.
    fn ray(&self, x: f64) -> [f64; 2] {
        match *self {
            Wave::Point { sx, sy, .. } => [x - sx, -sy],
            Wave::Plane { nx, ny, .. } => [nx, ny],
        }
    }
    fn least(&self, x0: f64, x1: f64) -> f64 {
        match *self {
            Wave::Point { sx, .. } => self.at([sx.clamp(x0, x1), 0.0]),
            Wave::Plane { .. } => self.at([x0, 0.0]).min(self.at([x1, 0.0])),
        }
    }
}

/// Where a distance came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    Window(u32),
    Vertex(u32),
    /// A piece of the source (index into the field's piece list).
    Source(u32),
}

struct Window {
    face: u32,
    k: u8,
    side: i8,
    x0: f64,
    x1: f64,
    wave: Wave,
    origin: Via,
}

#[derive(Clone, Copy)]
struct Vertex {
    d: f64,
    side: i8,
    face: u32,
    via: Via,
}

enum Item {
    Window(u32),
    Vertex(u32),
}

struct Event {
    d: f64,
    item: Item,
}

impl PartialEq for Event {
    fn eq(&self, o: &Self) -> bool {
        self.d == o.d
    }
}
impl Eq for Event {}
impl PartialOrd for Event {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Event {
    fn cmp(&self, o: &Self) -> Ordering {
        o.d.total_cmp(&self.d)
    }
}

/// A source piece as registered in one face, with the sector it may be seen in (point pieces at the ends and
/// corners of a line: left of it, right of it).
#[derive(Clone, Copy)]
struct Held {
    piece: Piece,
    /// Directions bounding the sector, counter-clockwise from the first to the second, for a point.
    sector: Option<(V3, V3)>,
    side: i8,
}

/// The distance field of one source.
pub struct Field {
    windows: Vec<Window>,
    /// Accepted windows per face edge (3 face + k).
    on_edge: Vec<Vec<u32>>,
    vertex: Vec<Vertex>,
    held: Vec<Held>,
    in_face: Vec<Vec<u32>>,
    cutoff: f64,
}

/// The distance at one point of a face.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub d: f64,
    /// +1 left of the source, -1 right, 0 for point sources.
    pub side: i8,
    pub via: Via,
    /// Unit direction, in the face, of increasing distance.
    pub grad: V3,
}

const NONE: Vertex = Vertex { d: f64::INFINITY, side: 0, face: 0, via: Via::Source(u32::MAX) };

fn cross2(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn minus(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// The part of [lo, hi] where `a x + b >= 0`.
fn keep(range: (f64, f64), a: f64, b: f64) -> (f64, f64) {
    let (lo, hi) = range;
    if a.abs() < 1e-14 {
        if b >= -1e-12 {
            (lo, hi)
        } else {
            (hi, lo)
        }
    } else if a > 0.0 {
        (lo.max(-b / a), hi)
    } else {
        (lo, hi.min(-b / a))
    }
}

struct Engine<'a> {
    mesh: &'a Mesh,
    topo: &'a Topology,
    field: Field,
    heap: BinaryHeap<Event>,
    /// Best distance to the far corner lit through each face edge, and where that ray crossed.
    split: Vec<(f64, f64)>,
    eps: f64,
}

/// Directions around a point, developed flat: each incident face covers a span of angle.
struct Sector {
    face: usize,
    /// Unit direction at the start of the span, and the angle it covers.
    first: V3,
    normal: V3,
    from: f64,
    span: f64,
}

impl Sector {
    fn direction(&self, angle: f64) -> V3 {
        let a = angle - self.from;
        add(scale(self.first, a.cos()), scale(cross(self.normal, self.first), a.sin()))
    }
    fn angle_of(&self, d: V3) -> Option<f64> {
        let x = dot(d, self.first);
        let y = dot(d, cross(self.normal, self.first));
        let mut a = y.atan2(x);
        if a < -1e-7 {
            a += std::f64::consts::TAU;
        }
        (a <= self.span + 1e-7).then(|| self.from + a.clamp(0.0, self.span))
    }
}

/// The faces around `p` (a point of face `face`) in counter-clockwise order, and whether they close up.
fn sectors(mesh: &Mesh, topo: &Topology, face: usize, p: V3) -> (Vec<Sector>, bool) {
    let eps = 1e-9 * topo.size;
    let v = mesh.faces[face].v;
    if let Some(k) = (0..3).find(|&k| dist(mesh.verts[v[k] as usize], p) <= eps) {
        return fan(mesh, topo, v[k] as usize);
    }
    let one = |f: usize, first: V3, from: f64, span: f64| Sector { face: f, first, normal: mesh.normal(f), from, span };
    for k in 0..3 {
        let (a, b) = (mesh.verts[v[k] as usize], mesh.verts[v[(k + 1) % 3] as usize]);
        if segment_distance(p, a, b) <= eps {
            let along = unit(sub(b, a));
            let mut out = vec![one(face, along, 0.0, std::f64::consts::PI)];
            for &(g, kg) in topo.twins(face, k) {
                let (g, kg) = (g as usize, kg as usize);
                let w = mesh.faces[g].v;
                let along = unit(sub(mesh.verts[w[(kg + 1) % 3] as usize], mesh.verts[w[kg] as usize]));
                out.push(one(g, along, std::f64::consts::PI, std::f64::consts::PI));
            }
            let closed = out.len() > 1;
            return (out, closed);
        }
    }
    let first = unit(sub(mesh.verts[v[1] as usize], mesh.verts[v[0] as usize]));
    (vec![one(face, first, 0.0, std::f64::consts::TAU)], true)
}

/// The faces around a vertex, counter-clockwise where the surface is a plain sheet there.
fn fan(mesh: &Mesh, topo: &Topology, v: usize) -> (Vec<Sector>, bool) {
    let around = topo.around(v);
    if around.is_empty() {
        return (Vec::new(), false);
    }
    // Walk clockwise to an open edge (if any), then collect counter-clockwise.
    let back = |h: (u32, u8)| -> Option<(u32, u8)> {
        let t = topo.twins(h.0 as usize, h.1 as usize);
        let &[(g, kg)] = t else { return None };
        let k = (kg + 1) % 3;
        (mesh.faces[g as usize].v[k as usize] as usize == v).then_some((g, k))
    };
    let mut start = around[0];
    for _ in 0..around.len() {
        match back(start) {
            Some(h) if h != around[0] => start = h,
            _ => break,
        }
    }
    let mut out = Vec::with_capacity(around.len());
    let mut seen = std::collections::HashSet::new();
    let mut at = start;
    let mut from = 0.0;
    let mut closed = false;
    let push = |out: &mut Vec<Sector>, h: (u32, u8), from: &mut f64| {
        let (f, k) = (h.0 as usize, h.1 as usize);
        let w = mesh.faces[f].v;
        let p = mesh.verts[v];
        let a = unit(sub(mesh.verts[w[(k + 1) % 3] as usize], p));
        let b = unit(sub(mesh.verts[w[(k + 2) % 3] as usize], p));
        let span = dot(a, b).clamp(-1.0, 1.0).acos();
        out.push(Sector { face: f, first: a, normal: mesh.normal(f), from: *from, span });
        *from += span;
    };
    loop {
        push(&mut out, at, &mut from);
        seen.insert(at);
        let t = topo.twins(at.0 as usize, (at.1 as usize + 2) % 3);
        let &[(g, kg)] = t else { break };
        if mesh.faces[g as usize].v[kg as usize] as usize != v {
            break;
        }
        if (g, kg) == start {
            closed = true;
            break;
        }
        if seen.contains(&(g, kg)) {
            break;
        }
        at = (g, kg);
    }
    // Faces the walk could not reach (junctions, pinched vertices) get their own spans.
    for &h in around {
        if !seen.contains(&h) {
            push(&mut out, h, &mut from);
            closed = false;
        }
    }
    (out, closed)
}

impl<'a> Engine<'a> {
    fn lower(&mut self, v: usize, d: f64, side: i8, face: usize, via: Via, emit: bool) {
        if d < self.field.vertex[v].d - self.eps {
            self.field.vertex[v] = Vertex { d, side, face: face as u32, via };
            if emit && self.topo.bends[v] && d <= self.field.cutoff {
                self.heap.push(Event { d, item: Item::Vertex(v as u32) });
            }
        }
    }

    fn dominated(&self, w: &Window) -> bool {
        let (f, k) = (w.face as usize, w.k as usize);
        let fr = Frame::of(self.mesh, f, k);
        let v = self.mesh.faces[f].v;
        let d = |i: usize| self.field.vertex[v[(k + i) % 3] as usize].d;
        let (f0, f1) = (w.wave.at([w.x0, 0.0]), w.wave.at([w.x1, 0.0]));
        if f1 - w.x1 > d(0) + self.eps || f0 + w.x0 - fr.len > d(1) + self.eps {
            return true;
        }
        let far = |x: f64| (fr.c[0] - x).hypot(fr.c[1]);
        w.wave.least(w.x0, w.x1) > d(2) + far(w.x0).max(far(w.x1)) + self.eps
    }

    fn push(&mut self, w: Window) {
        let least = w.wave.least(w.x0, w.x1);
        if w.x1 - w.x0 <= 1e-10 * self.topo.size || least > self.field.cutoff || !least.is_finite() || self.dominated(&w) {
            return;
        }
        self.field.windows.push(w);
        self.heap.push(Event { d: least, item: Item::Window(self.field.windows.len() as u32 - 1) });
    }

    /// Send the part `[lo, hi]` (measured from corner `kc`) of edge `kc` into the faces beyond it. `wave` and
    /// `frame` are those of face `f`; `third` is its corner away from that edge, in the frame.
    #[allow(clippy::too_many_arguments)]
    fn across(&mut self, f: usize, frame: &Frame, kc: usize, wave: Wave, lo: f64, hi: f64, side: i8, origin: Via) {
        let v = self.mesh.faces[f].v;
        let p0 = frame.to2(self.mesh.verts[v[kc] as usize]);
        let p1 = frame.to2(self.mesh.verts[v[(kc + 1) % 3] as usize]);
        let third = frame.to2(self.mesh.verts[v[(kc + 2) % 3] as usize]);
        let e = minus(p1, p0);
        let len = e[0].hypot(e[1]);
        for t in 0..self.topo.twins(f, kc).len() {
            let (g, kg) = self.topo.twins(f, kc)[t];
            let flipped = self.mesh.faces[g as usize].v[kg as usize] != v[kc];
            let (a, b, x0, x1) = if flipped { (p1, p0, len - hi, len - lo) } else { (p0, p1, lo, hi) };
            let ex = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
            let mut ey = [-ex[1], ex[0]];
            let rel = minus(third, a);
            if rel[0] * ey[0] + rel[1] * ey[1] > 0.0 {
                ey = [-ey[0], -ey[1]];
            }
            let dot2 = |p: [f64; 2], q: [f64; 2]| p[0] * q[0] + p[1] * q[1];
            let child = match wave {
                Wave::Point { sx, sy, sigma } => {
                    let s = minus([sx, sy], a);
                    Wave::Point { sx: dot2(s, ex), sy: dot2(s, ey).min(-1e-11 * len), sigma }
                }
                Wave::Plane { nx, ny, base } => {
                    let (n2x, n2y) = (dot2([nx, ny], ex), dot2([nx, ny], ey));
                    if n2y <= 1e-10 {
                        continue;
                    }
                    Wave::Plane { nx: n2x, ny: n2y, base: base + nx * a[0] + ny * a[1] }
                }
            };
            let glen = len;
            self.push(Window { face: g, k: kg, side, x0: x0.clamp(0.0, glen), x1: x1.clamp(0.0, glen), wave: child, origin });
        }
    }

    fn propagate(&mut self, id: u32) {
        let (f, k, side, x0, x1, wave) = {
            let w = &self.field.windows[id as usize];
            (w.face as usize, w.k as usize, w.side, w.x0, w.x1, w.wave)
        };
        let fr = Frame::of(self.mesh, f, k);
        let c = fr.c;
        let tol = 1e-9 * fr.len;
        let xc = wave.crossing(c);
        let lit = xc.is_some_and(|x| x >= x0 - tol && x <= x1 + tol);
        let xc = xc.unwrap_or(f64::INFINITY);
        // Which of the two far edges the window reaches.
        let mut to_right = xc < x1 - tol;
        let mut to_left = xc > x0 + tol;
        if lit {
            let d = wave.at(c);
            let apex = self.mesh.faces[f].v[(k + 2) % 3] as usize;
            self.lower(apex, d, side, f, Via::Window(id), true);
            let slot = &mut self.split[3 * f + k];
            if d < slot.0 - self.eps {
                *slot = (d, xc);
            } else if d > slot.0 + self.eps {
                // Shortest paths do not cross: a longer window can only serve its own side of the best one.
                if xc < slot.1 {
                    to_right = false;
                } else {
                    to_left = false;
                }
            }
        }
        let a = [0.0, 0.0];
        let b = [fr.len, 0.0];
        let hit = |x: f64, p: [f64; 2], q: [f64; 2]| -> f64 {
            let dir = wave.ray(x);
            let e = minus(q, p);
            let den = cross2(dir, e);
            if den.abs() < 1e-300 {
                return 0.0;
            }
            (cross2(dir, minus([x, 0.0], p)) / den).clamp(0.0, 1.0)
        };
        if to_right {
            // Edge from b to the apex.
            let near_apex = if xc >= x0 - tol { 1.0 } else { hit(x0, b, c) };
            let near_b = hit(x1, b, c);
            let len = (c[0] - b[0]).hypot(c[1] - b[1]);
            let (lo, hi) = (near_b.min(near_apex), near_b.max(near_apex));
            self.across(f, &fr, (k + 1) % 3, wave, lo * len, hi * len, side, Via::Window(id));
        }
        if to_left {
            // Edge from the apex to a.
            let near_apex = if xc <= x1 + tol { 0.0 } else { hit(x1, c, a) };
            let near_a = hit(x0, c, a);
            let len = c[0].hypot(c[1]);
            let (lo, hi) = (near_a.min(near_apex), near_a.max(near_apex));
            self.across(f, &fr, (k + 2) % 3, wave, lo * len, hi * len, side, Via::Window(id));
        }
    }

    /// A saddle, boundary or junction vertex reached at distance d sends waves of its own.
    fn bend(&mut self, v: usize) {
        let from = self.field.vertex[v];
        let p = self.mesh.verts[v];
        for h in 0..self.topo.around(v).len() {
            let (g, k) = self.topo.around(v)[h];
            let (g, k) = (g as usize, k as usize);
            let opposite = (k + 1) % 3;
            let fr = Frame::of(self.mesh, g, opposite);
            let s = fr.to2(p);
            let wave = Wave::Point { sx: s[0], sy: s[1], sigma: from.d };
            self.across(g, &fr, opposite, wave, 0.0, fr.len, from.side, Via::Vertex(v as u32));
            let w = self.mesh.faces[g].v;
            for u in [w[(k + 1) % 3] as usize, w[(k + 2) % 3] as usize] {
                let d = from.d + dist(p, self.mesh.verts[u]);
                self.lower(u, d, from.side, g, Via::Vertex(v as u32), true);
            }
        }
    }

    fn hold(&mut self, held: Held) -> u32 {
        let id = self.field.held.len() as u32;
        self.field.held.push(held);
        self.field.in_face[held.piece.face].push(id);
        id
    }

    /// Waves from the point `p` into the directions between `a0` and `a1` of one face around it.
    fn emit_point(&mut self, s: &Sector, p: V3, a0: f64, a1: f64, side: i8, whole: bool) {
        if a1 - a0 <= 1e-9 {
            return;
        }
        // Spans of half a turn at most, so a sector is the overlap of two half planes.
        if a1 - a0 > std::f64::consts::PI + 1e-9 {
            let m = 0.5 * (a0 + a1);
            self.emit_point(s, p, a0, m, side, false);
            self.emit_point(s, p, m, a1, side, false);
            return;
        }
        let f = s.face;
        let sector = (!whole).then(|| (s.direction(a0), s.direction(a1)));
        let item = self.hold(Held { piece: Piece { face: f, a: p, b: p }, sector, side });
        let seen = |d: V3| sector.is_none_or(|(u, w)| dot(cross(u, d), s.normal) >= -1e-9 * norm(d) && dot(cross(d, w), s.normal) >= -1e-9 * norm(d));
        let v = self.mesh.faces[f].v;
        for corner in v {
            let q = self.mesh.verts[corner as usize];
            if seen(sub(q, p)) {
                let d = dist(p, q);
                if d > self.eps {
                    self.lower(corner as usize, d, side, f, Via::Source(item), true);
                } else {
                    self.field.vertex[corner as usize] = Vertex { d: 0.0, side: 0, face: f as u32, via: Via::Source(item) };
                }
            }
        }
        for k in 0..3 {
            let fr = Frame::of(self.mesh, f, k);
            let q = fr.to2(p);
            if q[1] <= 1e-9 * self.topo.size {
                continue;
            }
            let mut range = (0.0, fr.len);
            if let Some((u, w)) = sector {
                let (u, w) = ([dot(u, fr.ex), dot(u, fr.ey)], [dot(w, fr.ex), dot(w, fr.ey)]);
                // cross(u, (x,0) - q) >= 0 and cross((x,0) - q, w) >= 0.
                range = keep(range, -u[1], -cross2(u, q));
                range = keep(range, w[1], -cross2(q, w));
            }
            if range.1 > range.0 {
                let wave = Wave::Point { sx: q[0], sy: q[1], sigma: 0.0 };
                self.across(f, &fr, k, wave, range.0, range.1, side, Via::Source(item));
            }
        }
    }

    /// Straight waves from a line piece lying in one face, to both of its sides.
    fn emit_line(&mut self, piece: Piece) {
        let f = piece.face;
        let item = self.hold(Held { piece, sector: None, side: 0 });
        let normal = self.mesh.normal(f);
        let along = unit(sub(piece.b, piece.a));
        let v = self.mesh.faces[f].v;
        for corner in v {
            let q = self.mesh.verts[corner as usize];
            let t = segment_param(q, piece.a, piece.b);
            let d = dist(q, lerp(piece.a, piece.b, t));
            let side = side_of(normal, along, sub(q, piece.a), self.eps);
            if d <= self.eps {
                self.field.vertex[corner as usize] = Vertex { d: 0.0, side: 0, face: f as u32, via: Via::Source(item) };
            } else if t > 1e-12 && t < 1.0 - 1e-12 {
                self.lower(corner as usize, d, side, f, Via::Source(item), true);
            }
        }
        for k in 0..3 {
            let fr = Frame::of(self.mesh, f, k);
            let (a, b) = (fr.to2(piece.a), fr.to2(piece.b));
            let length = (b[0] - a[0]).hypot(b[1] - a[1]);
            let t = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
            for (n, side) in [([-t[1], t[0]], 1i8), ([t[1], -t[0]], -1i8)] {
                // Only waves leaving the face through this edge.
                if n[1] >= -1e-10 {
                    continue;
                }
                // Foot of the perpendicular within the piece, and the edge point on the side the wave goes.
                let at_a = t[0] * a[0] + t[1] * a[1];
                let mut range = (0.0, fr.len);
                range = keep(range, t[0], -at_a);
                range = keep(range, -t[0], at_a + length);
                range = keep(range, n[0], -(n[0] * a[0] + n[1] * a[1]));
                if range.1 > range.0 {
                    let wave = Wave::Plane { nx: n[0], ny: n[1], base: -(n[0] * a[0] + n[1] * a[1]) };
                    // `across` mirrors the direction into the next face.
                    self.across(f, &fr, k, wave, range.0, range.1, side, Via::Source(item));
                }
            }
        }
    }

    fn start(&mut self, source: &Source) {
        if source.is_point() {
            let p = source.pieces[0];
            let (around, _) = sectors(self.mesh, self.topo, p.face, p.a);
            for s in &around {
                self.emit_point(s, p.a, s.from, s.from + s.span, 0, true);
            }
            return;
        }
        let pieces: Vec<Piece> = source.pieces.iter().copied().filter(|p| dist(p.a, p.b) > self.eps).collect();
        for p in &pieces {
            self.emit_line(*p);
            // A piece along an edge also radiates from the faces on the other side of that edge.
            for k in 0..3 {
                let v = self.mesh.faces[p.face].v;
                let (u, w) = (self.mesh.verts[v[k] as usize], self.mesh.verts[v[(k + 1) % 3] as usize]);
                if segment_distance(p.a, u, w) <= self.eps && segment_distance(p.b, u, w) <= self.eps {
                    for t in 0..self.topo.twins(p.face, k).len() {
                        let g = self.topo.twins(p.face, k)[t].0 as usize;
                        self.emit_line(Piece { face: g, a: p.a, b: p.b });
                    }
                }
            }
        }
        // A source may be several separate runs (a plane cut through two walls).
        let mut first = 0;
        for i in 1..=pieces.len() {
            if i == pieces.len() || dist(pieces[i - 1].b, pieces[i].a) > 1e-8 * self.topo.size {
                self.corners(&pieces[first..i]);
                first = i;
            }
        }
    }

    /// Point waves from the ends and corners of one run, split into its two sides.
    fn corners(&mut self, pieces: &[Piece]) {
        let closed_run = pieces.len() > 2 && dist(pieces[0].a, pieces[pieces.len() - 1].b) <= 1e-8 * self.topo.size;
        for i in 0..=pieces.len() {
            if closed_run && i == pieces.len() {
                break;
            }
            let before = if i > 0 { Some(pieces[i - 1]) } else if closed_run { pieces.last().copied() } else { None };
            let after = pieces.get(i).copied();
            let (q, face) = match (after, before) {
                (Some(a), _) => (a.a, a.face),
                (None, Some(b)) => (b.b, b.face),
                (None, None) => continue,
            };
            let (around, closed) = sectors(self.mesh, self.topo, face, q);
            let total: f64 = around.iter().map(|s| s.span).sum();
            let out = after.and_then(|a| angle_toward(&around, sub(a.b, q)));
            let back = before.and_then(|b| angle_toward(&around, sub(b.a, q)));
            let (out, back) = match (out, back) {
                (Some(o), Some(b)) => (o, b),
                (Some(o), None) => (o, wrap(o + 0.5 * total, total, closed)),
                (None, Some(b)) => (wrap(b + 0.5 * total, total, closed), b),
                (None, None) => continue,
            };
            // Left of the run: counter-clockwise from the way out to the way back.
            let spans: Vec<(f64, f64, i8)> = if out <= back {
                vec![(out, back, 1), (back, total, -1), (0.0, out, -1)]
            } else {
                vec![(out, total, 1), (0.0, back, 1), (back, out, -1)]
            };
            for s in &around {
                for &(a0, a1, side) in &spans {
                    let (lo, hi) = (a0.max(s.from), a1.min(s.from + s.span));
                    if hi > lo {
                        self.emit_point(s, q, lo, hi, side, false);
                    }
                }
            }
        }
    }
}

fn wrap(a: f64, total: f64, closed: bool) -> f64 {
    if a >= total {
        if closed {
            a - total
        } else {
            total
        }
    } else {
        a
    }
}

/// The direction carrying straight on through `q`, a point of face `face` reached from direction `back`: half
/// the surface angle at `q` on either side. `exact` is the true tangent back along the line where `back` is only
/// a chord of it. `None` at the edge of the mesh or where three faces meet.
pub(crate) fn straight_on(mesh: &Mesh, topo: &Topology, face: usize, q: V3, back: V3, exact: Option<V3>) -> Option<(usize, V3)> {
    let (around, closed) = sectors(mesh, topo, face, q);
    let total: f64 = around.iter().map(|s| s.span).sum();
    let at_vertex = mesh.faces[face].v.iter().any(|&v| dist(mesh.verts[v as usize], q) <= 1e-9 * topo.size);
    if !at_vertex && around.len() > 2 {
        return None;
    }
    // The turn from the chord to the tangent, read in the face the chord lies in.
    let turn = exact.map_or(0.0, |e| {
        let n = mesh.normal(face);
        let flat = sub(e, scale(n, dot(e, n)));
        dot(cross(back, flat), n).atan2(dot(back, flat))
    });
    let mut back = angle_toward(&around, back)? + turn;
    if turn != 0.0 {
        back = if closed { back.rem_euclid(total) } else { back.clamp(0.0, total) };
    }
    let angle = if closed {
        let a = back + 0.5 * total;
        if a >= total { a - total } else { a }
    } else if back + std::f64::consts::PI <= total + 1e-7 {
        (back + std::f64::consts::PI).min(total)
    } else if back - std::f64::consts::PI >= -1e-7 {
        (back - std::f64::consts::PI).max(0.0)
    } else {
        return None;
    };
    // Of two faces sharing a direction, the one the ray actually enters.
    around.iter().filter(|s| angle >= s.from - 1e-7 && angle <= s.from + s.span + 1e-7).map(|s| (s.face, s.direction(angle))).max_by(|x, y| enters(mesh, x.0, q, x.1).total_cmp(&enters(mesh, y.0, q, y.1)))
}

/// How far a ray from `q` along `d` runs inside face `f`.
fn enters(mesh: &Mesh, f: usize, q: V3, d: V3) -> f64 {
    let v = mesh.faces[f].v.map(|i| mesh.verts[i as usize]);
    let n = mesh.normal(f);
    (0..3)
        .filter_map(|k| {
            let inward = unit(cross(n, sub(v[(k + 1) % 3], v[k])));
            let toward = dot(d, inward);
            (toward < -1e-12).then(|| dot(sub(q, v[k]), inward).max(0.0) / -toward)
        })
        .fold(f64::INFINITY, f64::min)
}

/// The developed angle of the direction `d` (in the plane of one of the faces) around a point.
fn angle_toward(around: &[Sector], d: V3) -> Option<f64> {
    around.iter().find_map(|s| {
        let flat = sub(d, scale(s.normal, dot(d, s.normal)));
        (norm(sub(d, flat)) <= 1e-6 * norm(d)).then(|| s.angle_of(unit(flat))).flatten()
    })
}

fn side_of(normal: V3, along: V3, to: V3, eps: f64) -> i8 {
    let s = dot(cross(along, to), normal);
    if s > eps {
        1
    } else if s < -eps {
        -1
    } else {
        0
    }
}

/// Distances from `source` out to `cutoff`.
pub fn solve(mesh: &Mesh, topo: &Topology, source: &Source, cutoff: f64) -> Result<Field, String> {
    let n = mesh.faces.len();
    let field = Field { windows: Vec::new(), on_edge: vec![Vec::new(); 3 * n], vertex: vec![NONE; mesh.verts.len()], held: Vec::new(), in_face: vec![Vec::new(); n], cutoff };
    let mut e = Engine { mesh, topo, field, heap: BinaryHeap::new(), split: vec![(f64::INFINITY, 0.0); 3 * n], eps: 1e-10 * topo.size };
    e.start(source);
    let limit = 4_000 + 400 * n;
    while let Some(ev) = e.heap.pop() {
        if ev.d > cutoff {
            break;
        }
        match ev.item {
            Item::Vertex(v) => {
                if ev.d <= e.field.vertex[v as usize].d + e.eps {
                    e.bend(v as usize);
                }
            }
            Item::Window(id) => {
                if e.dominated(&e.field.windows[id as usize]) {
                    continue;
                }
                let w = &e.field.windows[id as usize];
                let slot = 3 * w.face as usize + w.k as usize;
                e.field.on_edge[slot].push(id);
                e.propagate(id);
            }
        }
        if e.field.windows.len() > limit * 4 {
            return Err("the distance calculation grew too large for this mesh; check for slivers or very thin patches".into());
        }
    }
    Ok(e.field)
}

impl Field {
    /// Distance at the vertex `v` (infinite beyond the cut-off).
    pub fn at_vertex(&self, v: usize) -> (f64, i8) {
        (self.vertex[v].d, self.vertex[v].side)
    }

    /// Distance at the point `p` of face `f`; `None` beyond the cut-off or unreachable.
    pub fn sample(&self, mesh: &Mesh, f: usize, p: V3) -> Option<Sample> {
        let eps = 1e-9 * (1.0 + norm(p));
        let mut best: Option<Sample> = None;
        let mut offer = |d: f64, side: i8, via: Via, grad: V3| {
            if best.is_none_or(|b| d < b.d) {
                best = Some(Sample { d, side, via, grad });
            }
        };
        let normal = mesh.normal(f);
        for &i in &self.in_face[f] {
            let h = &self.held[i as usize];
            let foot = lerp(h.piece.a, h.piece.b, segment_param(p, h.piece.a, h.piece.b));
            let d = sub(p, foot);
            let len = norm(d);
            if let Some((u, w)) = h.sector {
                if len > eps && (dot(cross(u, d), normal) < -1e-7 * len || dot(cross(d, w), normal) < -1e-7 * len) {
                    continue;
                }
            }
            let line = h.piece.a != h.piece.b;
            let side = if line { side_of(normal, unit(sub(h.piece.b, h.piece.a)), sub(p, h.piece.a), eps) } else { h.side };
            offer(len, side, Via::Source(i), unit(d));
        }
        for k in 0..3 {
            let list = &self.on_edge[3 * f + k];
            if list.is_empty() {
                continue;
            }
            let fr = Frame::of(mesh, f, k);
            let mut q = fr.to2(p);
            q[1] = q[1].max(0.0);
            for &id in list {
                let w = &self.windows[id as usize];
                let Some(x) = w.wave.crossing(q) else { continue };
                if x >= w.x0 - 1e-7 * fr.len && x <= w.x1 + 1e-7 * fr.len {
                    let g = match w.wave {
                        Wave::Point { sx, sy, .. } => unit(fr.dir3([q[0] - sx, q[1] - sy])),
                        Wave::Plane { nx, ny, .. } => unit(fr.dir3([nx, ny])),
                    };
                    offer(w.wave.at(q), w.side, Via::Window(id), g);
                }
            }
        }
        for v in mesh.faces[f].v {
            let s = &self.vertex[v as usize];
            if s.d.is_finite() {
                let d = sub(p, mesh.verts[v as usize]);
                offer(s.d + norm(d), s.side, Via::Vertex(v), unit(d));
            }
        }
        best.filter(|b| b.d <= self.cutoff)
    }

    /// The shortest path from the source to `p` in face `f`, as a polyline starting on the source.
    pub fn path(&self, mesh: &Mesh, f: usize, p: V3) -> Vec<(V3, usize)> {
        let Some(s) = self.sample(mesh, f, p) else { return Vec::new() };
        let mut out = vec![(p, f)];
        let (mut f, mut p, mut via) = (f, p, s.via);
        for _ in 0..(4 * mesh.faces.len() + 16) {
            match via {
                Via::Source(i) => {
                    let h = &self.held[i as usize];
                    out.push((lerp(h.piece.a, h.piece.b, segment_param(p, h.piece.a, h.piece.b)), h.piece.face));
                    break;
                }
                Via::Vertex(v) => {
                    let s = &self.vertex[v as usize];
                    p = mesh.verts[v as usize];
                    f = s.face as usize;
                    out.push((p, f));
                    via = s.via;
                }
                Via::Window(id) => {
                    let w = &self.windows[id as usize];
                    let fr = Frame::of(mesh, w.face as usize, w.k as usize);
                    let mut q = fr.to2(p);
                    q[1] = q[1].max(0.0);
                    let x = w.wave.crossing(q).unwrap_or(q[0]).clamp(w.x0, w.x1);
                    p = fr.to3([x, 0.0]);
                    via = w.origin;
                    f = match via {
                        Via::Window(u) => self.windows[u as usize].face as usize,
                        Via::Source(i) => self.held[i as usize].piece.face,
                        Via::Vertex(_) => f,
                    };
                    out.push((p, f));
                }
            }
        }
        out.reverse();
        out
    }
}
