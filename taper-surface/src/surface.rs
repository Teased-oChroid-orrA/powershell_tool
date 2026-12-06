//! Exact geometry: edge curves and the surface of one patch, including its continuation past the edges.
//!
//! A four-node patch is a Coons blend of its four edges (plain ruled / bilinear when they are straight). A
//! three-node patch blends the departure of each edge from its chord over barycentric coordinates (a flat
//! triangle when the edges are straight). Outside its parameter domain a patch continues along its tangent, so
//! an extrapolated taper keeps the slope it has at the edge.

use crate::v3::*;

#[derive(Clone, Debug)]
pub enum EdgeCurve {
    Line {
        a: V3,
        b: V3,
    },
    Arc {
        centre: V3,
        /// Unit vector from the centre to the start, and the perpendicular one in the direction of travel.
        x: V3,
        y: V3,
        radius: f64,
        sweep: f64,
    },
    /// Natural cubic spline, parametrised by chord length scaled to [0, 1].
    Spline {
        t: Vec<f64>,
        p: Vec<V3>,
        m: Vec<V3>,
    },
}

impl EdgeCurve {
    /// Circular arc from `a` through `via` to `b`; `None` when the three points are in line.
    pub fn arc(a: V3, via: V3, b: V3) -> Option<Self> {
        let (u, v) = (sub(via, a), sub(b, a));
        let n = cross(u, v);
        let n2 = dot(n, n);
        let scale2 = dot(u, u).max(dot(v, v));
        if n2 <= 1e-20 * scale2 * scale2 {
            return None;
        }
        // Circumcentre of the triangle (a, via, b).
        let to_centre = scale(add(scale(cross(v, n), dot(u, u)), scale(cross(n, u), dot(v, v))), 0.5 / n2);
        let centre = add(a, to_centre);
        let radius = norm(to_centre);
        let x = unit(sub(a, centre));
        let axis = unit(n);
        let y = cross(axis, x);
        let angle = |p: V3| {
            let r = sub(p, centre);
            let t = dot(r, y).atan2(dot(r, x));
            if t <= 0.0 {
                t + std::f64::consts::TAU
            } else {
                t
            }
        };
        Some(EdgeCurve::Arc { centre, x, y, radius, sweep: angle(b) })
    }

    /// Smooth curve through `points` (at least two); `None` when two consecutive points coincide.
    pub fn spline(points: &[V3]) -> Option<Self> {
        let n = points.len();
        if n < 2 {
            return None;
        }
        let mut t = vec![0.0; n];
        for i in 1..n {
            let d = dist(points[i - 1], points[i]);
            if d <= 0.0 {
                return None;
            }
            t[i] = t[i - 1] + d;
        }
        let total = t[n - 1];
        t.iter_mut().for_each(|v| *v /= total);
        // Second derivatives of the natural spline: one tridiagonal solve shared by the three coordinates.
        let mut m = vec![[0.0; 3]; n];
        if n > 2 {
            let mut diag = vec![0.0; n];
            let mut rhs = vec![[0.0; 3]; n];
            for i in 1..n - 1 {
                let (h0, h1) = (t[i] - t[i - 1], t[i + 1] - t[i]);
                diag[i] = 2.0 * (h0 + h1);
                rhs[i] = scale(sub(scale(sub(points[i + 1], points[i]), 1.0 / h1), scale(sub(points[i], points[i - 1]), 1.0 / h0)), 6.0);
            }
            for i in 2..n - 1 {
                let h = t[i] - t[i - 1];
                let w = h / diag[i - 1];
                diag[i] -= w * h;
                rhs[i] = sub(rhs[i], scale(rhs[i - 1], w));
            }
            for i in (1..n - 1).rev() {
                let h = t[i + 1] - t[i];
                m[i] = scale(sub(rhs[i], scale(m[i + 1], h)), 1.0 / diag[i]);
            }
        }
        Some(EdgeCurve::Spline { t, p: points.to_vec(), m })
    }

    pub fn eval(&self, s: f64) -> V3 {
        match self {
            EdgeCurve::Line { a, b } => lerp(*a, *b, s),
            EdgeCurve::Arc { centre, x, y, radius, sweep } => {
                let a = sweep * s;
                add(*centre, scale(add(scale(*x, a.cos()), scale(*y, a.sin())), *radius))
            }
            EdgeCurve::Spline { t, p, m } => {
                let n = t.len();
                let mut i = 0;
                while i + 2 < n && s > t[i + 1] {
                    i += 1;
                }
                let h = t[i + 1] - t[i];
                let (a, b) = ((t[i + 1] - s) / h, (s - t[i]) / h);
                let mut out = add(scale(p[i], a), scale(p[i + 1], b));
                out = add(out, scale(m[i], (a * a * a - a) * h * h / 6.0));
                add(out, scale(m[i + 1], (b * b * b - b) * h * h / 6.0))
            }
        }
    }

    pub fn length(&self) -> f64 {
        let n = if matches!(self, EdgeCurve::Line { .. }) { 1 } else { 64 };
        (0..n).map(|i| dist(self.eval(i as f64 / n as f64), self.eval((i + 1) as f64 / n as f64))).sum()
    }

    pub fn is_line(&self) -> bool {
        matches!(self, EdgeCurve::Line { .. })
    }
}

/// An edge curve as one patch walks it: `eval(0)` is the patch's start node.
#[derive(Clone, Debug)]
pub struct Reversible {
    pub curve: EdgeCurve,
    pub flip: bool,
}

impl Reversible {
    pub fn forward(curve: EdgeCurve) -> Self {
        Self { curve, flip: false }
    }
    pub fn eval(&self, s: f64) -> V3 {
        self.curve.eval(if self.flip { 1.0 - s } else { s })
    }
}

/// Step of the one-sided differences used for tangents at patch edges.
const H: f64 = 1e-5;

/// d/ds of `f` at `s0`, using samples on the side of `s0` given by `dir` (+1 or -1), second order.
pub(crate) fn one_sided(f: impl Fn(f64) -> V3, s0: f64, dir: f64) -> V3 {
    let (a, b, c) = (f(s0), f(s0 + dir * H), f(s0 + 2.0 * dir * H));
    scale(add(add(scale(a, -3.0), scale(b, 4.0)), scale(c, -1.0)), dir / (2.0 * H))
}

/// The surface of one patch.
#[derive(Clone, Debug)]
pub enum Geo {
    /// Corners 0..3 at (0,0), (1,0), (1,1), (0,1). Edges: bottom 0→1, right 1→2, top 3→2, left 0→3.
    Quad { p: [V3; 4], e: [Reversible; 4] },
    /// Corners at (0,0), (1,0), (0,1). Edges 0→1, 1→2, 2→0.
    Tri { p: [V3; 3], e: [Reversible; 3] },
}

impl Geo {
    fn inside_quad(p: &[V3; 4], e: &[Reversible; 4], u: f64, v: f64) -> V3 {
        let ruled_v = add(scale(e[0].eval(u), 1.0 - v), scale(e[2].eval(u), v));
        let ruled_u = add(scale(e[3].eval(v), 1.0 - u), scale(e[1].eval(v), u));
        let corners = add(add(scale(p[0], (1.0 - u) * (1.0 - v)), scale(p[1], u * (1.0 - v))), add(scale(p[2], u * v), scale(p[3], (1.0 - u) * v)));
        sub(add(ruled_u, ruled_v), corners)
    }

    fn inside_tri(p: &[V3; 3], e: &[Reversible; 3], b: [f64; 3]) -> V3 {
        let mut out = add(add(scale(p[0], b[0]), scale(p[1], b[1])), scale(p[2], b[2]));
        for (k, edge) in e.iter().enumerate() {
            if edge.curve.is_line() {
                continue;
            }
            let (i, j) = (k, (k + 1) % 3);
            let w = b[i] + b[j];
            if w > 1e-12 {
                let s = (b[j] / w).clamp(0.0, 1.0);
                let bulge = sub(edge.eval(s), lerp(p[i], p[j], s));
                out = add(out, scale(bulge, w * w));
            }
        }
        out
    }

    /// The surface at parameters (u, v), continued along the tangent outside the patch.
    pub fn eval(&self, u: f64, v: f64) -> V3 {
        match self {
            Geo::Quad { p, e } => {
                let (u0, v0) = (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
                let mut out = Self::inside_quad(p, e, u0, v0);
                if u != u0 {
                    let d = one_sided(|s| Self::inside_quad(p, e, s, v0), u0, if u0 == 0.0 { 1.0 } else { -1.0 });
                    out = add(out, scale(d, u - u0));
                }
                if v != v0 {
                    let d = one_sided(|s| Self::inside_quad(p, e, u0, s), v0, if v0 == 0.0 { 1.0 } else { -1.0 });
                    out = add(out, scale(d, v - v0));
                }
                out
            }
            Geo::Tri { p, e } => {
                let b = [1.0 - u - v, u, v];
                let negative: Vec<usize> = (0..3).filter(|&i| b[i] < -1e-13).collect();
                match negative.as_slice() {
                    [] => Self::inside_tri(p, e, [b[0].max(0.0), b[1].max(0.0), b[2].max(0.0)]),
                    &[k] => {
                        // Beyond the edge opposite corner k: continue the rays that leave corner k.
                        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                        let r = b[i] + b[j];
                        let s = (b[j] / r).clamp(0.0, 1.0);
                        let ray = |q: f64| {
                            let mut c = [0.0; 3];
                            c[i] = q * (1.0 - s);
                            c[j] = q * s;
                            c[k] = 1.0 - q;
                            Self::inside_tri(p, e, c)
                        };
                        add(ray(1.0), scale(one_sided(ray, 1.0, -1.0), r - 1.0))
                    }
                    _ => {
                        // Beyond a corner: the tangents of the two edges that meet there.
                        let i = (0..3).max_by(|&x, &y| b[x].total_cmp(&b[y])).unwrap_or(0);
                        let mut out = p[i];
                        for j in [(i + 1) % 3, (i + 2) % 3] {
                            let toward = |q: f64| {
                                let mut c = [0.0; 3];
                                c[i] = 1.0 - q;
                                c[j] = q;
                                Self::inside_tri(p, e, c)
                            };
                            out = add(out, scale(one_sided(toward, 0.0, 1.0), b[j]));
                        }
                        out
                    }
                }
            }
        }
    }

    /// Partial derivatives at (u, v).
    pub fn tangents(&self, u: f64, v: f64) -> (V3, V3) {
        let du = scale(sub(self.eval(u + H, v), self.eval(u - H, v)), 0.5 / H);
        let dv = scale(sub(self.eval(u, v + H), self.eval(u, v - H)), 0.5 / H);
        (du, dv)
    }
}
