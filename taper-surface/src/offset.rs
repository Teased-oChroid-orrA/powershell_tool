//! One offset line laid on a mesh: where the distance from its source equals the typed value, on the typed side.
//! Every value comes from the exact mesh distance ([`crate::geodesic`]); nothing is interpolated from corners.

use crate::geodesic::{self, Field};
use crate::locate;
use crate::mesh::Mesh;
use crate::project::{Offset, Project};
use crate::source::{self, chain, Built};
use crate::topology::{Frame, Topology};
use crate::v3::*;

/// A mesh with what is needed to ask questions of it.
pub struct Surface {
    pub mesh: Mesh,
    pub topo: Topology,
    pub rim: Vec<(V3, V3)>,
}

impl Surface {
    pub fn new(mesh: Mesh) -> Self {
        let topo = Topology::new(&mesh);
        let rim = locate::rim(&mesh);
        Self { mesh, topo, rim }
    }
    pub fn size(&self) -> f64 {
        self.topo.size
    }
    pub fn corners(&self, f: usize) -> [V3; 3] {
        self.mesh.faces[f].v.map(|i| self.mesh.verts[i as usize])
    }
    pub fn longest_edge(&self, f: usize) -> f64 {
        let [a, b, c] = self.corners(f);
        dist(a, b).max(dist(b, c)).max(dist(c, a))
    }
    pub fn spacing(&self) -> f64 {
        (0..self.mesh.faces.len()).map(|f| self.longest_edge(f)).fold(0.0, f64::max)
    }
}

pub struct Level {
    pub built: Built,
    pub field: Field,
    /// The typed distance; 0 on a line means the line itself.
    pub want: f64,
    pub side: i8,
    signed: bool,
}

/// How far a place is from the offset line, in distance, and which way that grows.
#[derive(Clone, Copy, Debug)]
pub struct Value {
    pub g: f64,
    pub grad: V3,
}

impl Level {
    pub fn new(project: &Project, s: &Surface, offset: &Offset) -> Result<Level, String> {
        let want = offset.distance;
        if !want.is_finite() || want < 0.0 {
            return Err("The offset distance must be zero or positive.".into());
        }
        let built = source::build(project, &s.mesh, &s.topo, &offset.source, offset.extend)?;
        let signed = !built.is_point() && want <= 1e-12 * s.size();
        if built.is_point() && want <= 1e-12 * s.size() {
            return Err("A distance from a node must be more than zero.".into());
        }
        let field = geodesic::solve(&s.mesh, &s.topo, &built.source, want + 3.0 * s.spacing())?;
        Ok(Level { built, field, want, side: if offset.side < 0 { -1 } else { 1 }, signed })
    }

    /// `None` out of reach or on the other side of the line.
    pub fn value(&self, s: &Surface, f: usize, p: V3) -> Option<Value> {
        let x = self.field.sample(&s.mesh, f, p)?;
        if self.signed {
            let side = f64::from(x.side);
            let mut grad = scale(x.grad, side);
            if x.d <= 1e-7 * s.size() {
                // On the line itself: across it, toward its left.
                let piece = self.built.source.pieces.iter().min_by(|a, b| segment_distance(p, a.a, a.b).total_cmp(&segment_distance(p, b.a, b.b)))?;
                grad = unit(cross(s.mesh.normal(f), sub(piece.b, piece.a)));
                return Some(Value { g: dot(sub(p, piece.a), grad), grad });
            }
            return Some(Value { g: side * x.d, grad });
        }
        if !self.built.is_point() && x.side == -self.side {
            return None;
        }
        Some(Value { g: x.d - self.want, grad: x.grad })
    }

    /// Whether the offset line can pass through face `f`: distance changes no faster than position.
    pub fn may_cross(&self, s: &Surface, f: usize) -> bool {
        let reach = s.longest_edge(f);
        let want = if self.signed { 0.0 } else { self.want };
        s.mesh.faces[f].v.iter().any(|&v| (self.field.at_vertex(v as usize).0 - want).abs() <= reach)
    }

    /// The shortest line from the source to a place.
    pub fn path(&self, s: &Surface, f: usize, p: V3) -> Vec<V3> {
        self.field.path(&s.mesh, f, p).into_iter().map(|x| x.0).collect()
    }

    /// Whether the nearest point of the source is a free end of it.
    pub fn from_end(&self, s: &Surface, path: &[V3]) -> bool {
        let Some(&foot) = path.first() else { return false };
        if self.built.is_point() {
            return false;
        }
        let tol = 1e-6 * s.size();
        self.built.polylines(true).iter().any(|run| {
            let (a, b) = (run[0], run[run.len() - 1]);
            dist(a, b) > tol && (dist(foot, a) <= tol || dist(foot, b) <= tol)
        })
    }

    /// The point on segment `a`-`b` of face `f` where the value crosses zero.
    fn root(&self, s: &Surface, f: usize, (mut a, mut ga): (V3, f64), (mut b, mut gb): (V3, f64)) -> V3 {
        let tol = 1e-11 * s.size();
        if ga == 0.0 {
            return a;
        }
        if gb == 0.0 {
            return b;
        }
        let mut kept = 0;
        for _ in 0..60 {
            let m = lerp(a, b, ga / (ga - gb));
            let Some(v) = self.value(s, f, m) else { return m };
            if v.g.abs() <= tol || dist(a, b) <= tol {
                return m;
            }
            // Regula falsi, halving the end that stays put (Illinois).
            if (v.g > 0.0) == (ga > 0.0) {
                (a, ga) = (m, v.g);
                if kept == 1 {
                    gb *= 0.5;
                }
                kept = 1;
            } else {
                (b, gb) = (m, v.g);
                if kept == -1 {
                    ga *= 0.5;
                }
                kept = -1;
            }
        }
        lerp(a, b, ga / (ga - gb))
    }

    /// The offset line as segments, each inside one face; `fine` cuts every face into `fine²` parts to look in.
    pub fn segments(&self, s: &Surface, fine: usize, real_only: bool) -> Vec<geodesic::Piece> {
        let snap = 1e-10 * s.size();
        let mut out = Vec::new();
        for f in 0..s.mesh.faces.len() {
            if (real_only && s.mesh.faces[f].ext) || !self.may_cross(s, f) {
                continue;
            }
            let mut rows: Vec<Vec<(V3, Option<f64>)>> = Vec::new();
            for j in 0..=fine {
                rows.push(
                    (0..=fine - j)
                        .map(|i| {
                            let (u, v) = (i as f64 / fine as f64, j as f64 / fine as f64);
                            let p = s.mesh.point(f, [1.0 - u - v, u, v]);
                            (p, self.value(s, f, p).map(|x| if x.g.abs() <= snap { 0.0 } else { x.g }))
                        })
                        .collect(),
                );
            }
            let mut look = |t: [(V3, Option<f64>); 3]| {
                let mut ends = Vec::new();
                for k in 0..3 {
                    let ((a, ga), (b, gb)) = (t[k], t[(k + 1) % 3]);
                    let (Some(ga), Some(gb)) = (ga, gb) else { continue };
                    // A jump (the two sides of a line end) is not a crossing.
                    if (ga >= 0.0) != (gb >= 0.0) && (ga - gb).abs() <= 1.5 * dist(a, b) + snap {
                        ends.push(self.root(s, f, (a, ga), (b, gb)));
                    }
                }
                if let [a, b] = ends[..] {
                    if dist(a, b) > snap {
                        out.push(geodesic::Piece { face: f, a, b });
                    }
                }
            };
            for j in 0..fine {
                for i in 0..fine - j {
                    look([rows[j][i], rows[j][i + 1], rows[j + 1][i]]);
                    if i + j + 1 < fine {
                        look([rows[j][i + 1], rows[j + 1][i + 1], rows[j + 1][i]]);
                    }
                }
            }
        }
        out
    }

    /// The offset line as connected runs.
    pub fn runs(&self, s: &Surface, fine: usize, real_only: bool) -> Vec<Vec<geodesic::Piece>> {
        chain(&self.segments(s, fine, real_only), 1e-7 * s.size(), false)
    }

    /// Slide `p` within face `f` onto the offset line.
    pub fn project(&self, s: &Surface, f: usize, p: V3) -> V3 {
        let mut p = p;
        for _ in 0..30 {
            let Some(v) = self.value(s, f, p) else { break };
            let n = s.mesh.normal(f);
            let grad = sub(v.grad, scale(n, dot(v.grad, n)));
            let g2 = dot(grad, grad);
            if v.g.abs() <= 1e-11 * s.size() || g2 < 1e-12 {
                break;
            }
            p = locate::closest(&s.mesh, f, sub(p, scale(grad, v.g / g2))).p;
        }
        p
    }
}

/// A place where offset lines meet.
#[derive(Clone, Copy, Debug)]
pub struct Meeting {
    pub face: usize,
    pub p: V3,
}

/// Newton for `a = 0, b = 0` within face `f` from `start`. `Err(true)` where the two lines run alongside.
fn newton(s: &Surface, a: &Level, b: &Level, f: usize, start: V3, reach: f64) -> Result<V3, bool> {
    let fr = Frame::of(&s.mesh, f, 0);
    let tol = 1e-9 * s.size();
    let mut p = start;
    let mut flat = false;
    for _ in 0..40 {
        let (Some(u), Some(v)) = (a.value(s, f, p), b.value(s, f, p)) else { return Err(flat) };
        if u.g.abs() <= tol && v.g.abs() <= tol {
            return Ok(p);
        }
        let (j0, j1) = ([dot(u.grad, fr.ex), dot(u.grad, fr.ey)], [dot(v.grad, fr.ex), dot(v.grad, fr.ey)]);
        let det = j0[0] * j1[1] - j0[1] * j1[0];
        flat = det.abs() < 2e-3;
        if flat {
            return Err(u.g.abs() <= reach && v.g.abs() <= reach);
        }
        let step = [-(j1[1] * u.g - j0[1] * v.g) / det, -(j0[0] * v.g - j1[0] * u.g) / det];
        let len = step[0].hypot(step[1]);
        let k = if len > reach { reach / len } else { 1.0 };
        let q = fr.to2(p);
        let next = locate::closest(&s.mesh, f, fr.to3([q[0] + k * step[0], q[1] + k * step[1]])).p;
        if dist(next, p) <= 1e-14 * s.size() {
            return Err(false);
        }
        p = next;
    }
    Err(flat)
}

/// Every place the two offset lines cross, and whether somewhere they run alongside each other instead.
pub fn crossings(s: &Surface, a: &Level, b: &Level) -> (Vec<Meeting>, bool) {
    let mut found: Vec<Meeting> = Vec::new();
    let mut alongside = false;
    for f in 0..s.mesh.faces.len() {
        if !a.may_cross(s, f) || !b.may_cross(s, f) {
            continue;
        }
        let c = s.corners(f);
        let m = [mid(c[0], c[1]), mid(c[1], c[2]), mid(c[2], c[0])];
        for t in [[c[0], m[0], m[2]], [m[0], c[1], m[1]], [m[2], m[1], c[2]], [m[0], m[1], m[2]]] {
            let centre = scale(add(add(t[0], t[1]), t[2]), 1.0 / 3.0);
            let radius = 1.2 * t.iter().map(|&p| dist(p, centre)).fold(0.0, f64::max);
            let near = |l: &Level| l.value(s, f, centre).is_none_or(|v| v.g.abs() <= radius);
            if !near(a) || !near(b) {
                continue;
            }
            // A centre on the wrong side of a line says nothing: start from a corner that is valid.
            let Some(start) = [centre, t[0], t[1], t[2]].into_iter().find(|&p| a.value(s, f, p).is_some() && b.value(s, f, p).is_some()) else { continue };
            match newton(s, a, b, f, start, s.longest_edge(f)) {
                Ok(p) => {
                    if !found.iter().any(|x| dist(x.p, p) <= 1e-5 * s.size()) {
                        found.push(Meeting { face: f, p });
                    }
                }
                Err(flat) => alongside |= flat,
            }
        }
    }
    found.sort_by(|x, y| x.p[0].total_cmp(&y.p[0]).then(x.p[1].total_cmp(&y.p[1])).then(x.p[2].total_cmp(&y.p[2])));
    (found, alongside)
}

/// The least-squares meeting of three offset lines near `start`.
pub fn best_fit(s: &Surface, levels: &[Level], start: Meeting) -> Meeting {
    let mut at = start;
    for _ in 0..30 {
        let fr = Frame::of(&s.mesh, at.face, 0);
        let (mut a, mut b, mut c, mut u, mut v) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for l in levels {
            let Some(x) = l.value(s, at.face, at.p) else { return at };
            let j = [dot(x.grad, fr.ex), dot(x.grad, fr.ey)];
            a += j[0] * j[0];
            b += j[0] * j[1];
            c += j[1] * j[1];
            u += j[0] * x.g;
            v += j[1] * x.g;
        }
        let det = a * c - b * b;
        if det.abs() < 1e-9 {
            break;
        }
        let q = fr.to2(at.p);
        let target = fr.to3([q[0] - (c * u - b * v) / det, q[1] - (a * v - b * u) / det]);
        let mut next = locate::closest(&s.mesh, at.face, target);
        if dist(next.p, target) > 1e-9 * s.size() {
            // The fit lies past this face.
            next = locate::nearest(&s.mesh, target);
        }
        let moved = dist(next.p, at.p);
        at = Meeting { face: next.face, p: next.p };
        if moved <= 1e-10 * s.size() {
            break;
        }
    }
    at
}
