//! Holes and bosses on a cylindrical face: the tool cylinder meets the host cylinder in a closed space curve (a saddle), which is
//! no circle. For the tool circle of radius `r` about the axis through `base` along `d`, the point at angle `phi` lies on the host
//! cylinder (axis `a`, radius `R`, through `o`) where the distance to the host axis is `R`: a quadratic in the height `s` along the
//! tool axis, `A s^2 + 2 B s + C = 0` with `A = 1 - (d.a)^2`, `B = w.d - (w.a)(d.a)`, `C = |w|^2 - (w.a)^2 - R^2` and
//! `w = base + r (cos phi x0 + sin phi y0) - o`. Its smaller root (`sigma = -1`) is where the tool enters a convex host, the larger
//! where it leaves. The curve and its tangent are exact; the edge is stored as a C1 cubic spline through 512 exact points with exact
//! tangents (a Hermite spline, error about `h^4 / 384` times the fourth derivative, 1e-10 of the radius), and the fit is measured
//! against the exact curve before the edge is built. `docs/issue-46-phase-186.md`.
use crate::native_brep::{Curve, Edge, Face, NativeBrep, Surface};
use crate::native_brep_drill::{polyline, seg_distance, Fit, Tool};
use crate::V3;
use std::f64::consts::TAU;

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// Segments of the Hermite spline of a saddle curve.
const SEGMENTS: usize = 512;
/// Samples of the saddle curve tested against a face (a footprint) and against the host's silhouette.
const FOOTPRINT: usize = 192;

/// A cylindrical face's surface, seen as the host of a tool.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Host {
    pub origin: V3,
    pub axis: V3,
    pub xdir: V3,
    pub radius: f64,
    /// Material inside the cylinder (a boss or a shank), not outside it (a bore).
    pub convex: bool,
}

impl Host {
    pub(crate) fn of(f: &Face) -> Option<Host> {
        let Surface::Cylinder { origin, axis, xdir, radius } = &f.surface else { return None };
        let l = norm(*axis);
        let a = mul(*axis, 1.0 / l);
        let x = sub(*xdir, mul(a, dot(*xdir, a)));
        Some(Host { origin: *origin, axis: a, xdir: mul(x, 1.0 / norm(x)), radius: *radius, convex: f.same_sense })
    }
    /// The heights `t1 < t2` at which the tool's axis line meets the cylinder; `None` for a line parallel to the cylinder's axis
    /// or one that misses it.
    pub(crate) fn axis_roots(&self, tool: &Tool) -> Option<[f64; 2]> {
        let w = sub(tool.base, self.origin);
        let (da, wa) = (dot(tool.axis, self.axis), dot(w, self.axis));
        let aa = 1.0 - da * da;
        if aa < 1e-9 {
            return None;
        }
        let b = dot(w, tool.axis) - wa * da;
        let c = dot(w, w) - wa * wa - self.radius * self.radius;
        let disc = b * b - aa * c;
        (disc > 0.0).then(|| [(-b - disc.sqrt()) / aa, (-b + disc.sqrt()) / aa])
    }
    /// The angle and height of a point in the cylinder's own frame.
    fn develop(&self, p: V3) -> [f64; 2] {
        let w = sub(p, self.origin);
        let y = cross(self.axis, self.xdir);
        [dot(w, y).atan2(dot(w, self.xdir)), dot(w, self.axis)]
    }
}

/// The curve where the tool's cylinder meets the host: `sigma` -1 or +1 picks the smaller or the larger root.
pub(crate) struct Saddle<'a> {
    pub host: &'a Host,
    pub tool: &'a Tool,
    pub x0: V3,
    pub sigma: f64,
}

impl Saddle<'_> {
    /// The point at tool angle `phi` and its derivative with respect to `phi`; `None` where the tool circle's line no longer
    /// meets the host in two points (the circle reaches the cylinder's silhouette).
    pub(crate) fn at(&self, phi: f64) -> Option<(V3, V3)> {
        let (host, tool) = (self.host, self.tool);
        let y0 = cross(tool.axis, self.x0);
        let r = tool.radius;
        let (c, s) = (phi.cos(), phi.sin());
        let off = add(mul(self.x0, r * c), mul(y0, r * s));
        let doff = add(mul(self.x0, -r * s), mul(y0, r * c));
        let w = add(sub(tool.base, host.origin), off);
        let (a, d) = (host.axis, tool.axis);
        let da = dot(d, a);
        let aa = 1.0 - da * da;
        let wa = dot(w, a);
        let b = dot(w, d) - wa * da;
        let cc = dot(w, w) - wa * wa - host.radius * host.radius;
        let disc = b * b - aa * cc;
        // the roots are at least this far apart (relative to the radius), or the circle is at the silhouette
        if aa < 1e-9 || disc <= (1e-6 * host.radius).powi(2) * aa {
            return None;
        }
        let root = disc.sqrt();
        let t = (-b + self.sigma * root) / aa;
        let dwa = dot(doff, a);
        let db = dot(doff, d) - dwa * da;
        let dc = 2.0 * dot(w, doff) - 2.0 * wa * dwa;
        let dt = (-db + self.sigma * (2.0 * b * db - aa * dc) / (2.0 * root)) / aa;
        Some((add(add(tool.base, off), mul(d, t)), add(doff, mul(d, dt))))
    }
    /// The curve's points at `FOOTPRINT` angles, or the reason the tool does not cross the host cleanly.
    pub(crate) fn footprint(&self) -> Result<Vec<V3>, String> {
        (0..FOOTPRINT)
            .map(|i| {
                self.at(TAU * i as f64 / FOOTPRINT as f64).map(|q| q.0).ok_or_else(|| {
                    "the tool circle reaches the silhouette of the cylinder (the hole or boss is as wide as the cylinder, or its axis is parallel to the cylinder's): not supported by the native modeller".to_string()
                })
            })
            .collect()
    }
    /// The least and greatest height along the tool axis of the curve (measured from `tool.base`).
    pub(crate) fn heights(&self) -> Result<[f64; 2], String> {
        let mut out = [f64::INFINITY, f64::NEG_INFINITY];
        for p in self.footprint()? {
            let t = dot(sub(p, self.tool.base), self.tool.axis);
            out = [out[0].min(t), out[1].max(t)];
        }
        Ok(out)
    }
    /// The edge curve: a closed C1 cubic Hermite spline through exact points with exact tangents, checked against the exact curve.
    fn curve(&self, scale: f64) -> Result<(V3, Curve), String> {
        let h = TAU / SEGMENTS as f64;
        let mut data: Vec<(V3, V3)> = Vec::with_capacity(SEGMENTS + 1);
        for i in 0..SEGMENTS {
            data.push(self.at(h * i as f64).ok_or("the tool circle reaches the silhouette of the cylinder")?);
        }
        data.push(data[0]);
        let mut poles = Vec::with_capacity(3 * SEGMENTS + 1);
        for i in 0..SEGMENTS {
            poles.push(data[i].0);
            poles.push(add(data[i].0, mul(data[i].1, h / 3.0)));
            poles.push(sub(data[i + 1].0, mul(data[i + 1].1, h / 3.0)));
        }
        poles.push(data[SEGMENTS].0);
        let mut knots = vec![0.0; 4];
        for i in 1..SEGMENTS {
            knots.extend([h * i as f64; 3]);
        }
        knots.extend([TAU; 4]);
        let weights = vec![1.0; poles.len()];
        let spline = Curve::Spline { degree: 3, knots, poles, weights, range: [0.0, TAU] };
        let nurbs = spline.nurbs().ok_or("the intersection curve does not build")?;
        let mut worst: f64 = 0.0;
        for i in 0..SEGMENTS {
            let phi = h * (i as f64 + 0.5);
            let exact = self.at(phi).ok_or("the tool circle reaches the silhouette of the cylinder")?.0;
            let got = nurbs.evaluate(phi).map_err(|e| e.detail)?;
            worst = worst.max(norm(sub(exact, got)));
        }
        if worst > 1e-8 * scale {
            return Err(format!("the intersection curve of the tool and the cylinder is fitted to {worst} (more than 1e-8 of the model size {scale}): not supported by the native modeller"));
        }
        Ok((data[0].0, spline))
    }
}

/// What a tool section is cut by: a plane across the tool axis (a circle) or a cylinder (a saddle curve).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Section {
    Plane,
    Cylinder { face: usize, sigma: f64 },
}

impl NativeBrep {
    /// A closed edge of the tool's section at height `t`: a circle across the tool axis, or the saddle on cylinder face `face`.
    pub(crate) fn section_edge(&mut self, tool: &Tool, x0: V3, section: Section, t: f64) -> Result<usize, String> {
        match section {
            Section::Plane => Ok(self.circle_edge(t, tool, x0)),
            Section::Cylinder { face, sigma } => {
                let host = Host::of(&self.faces[face]).ok_or("internal: a cylinder section on another surface")?;
                let scale = norm(sub(self.bounds().1, self.bounds().0)).max(1e-9);
                let (start, curve) = Saddle { host: &host, tool, x0, sigma }.curve(scale)?;
                let v = self.vertices.len();
                self.vertices.push(start);
                self.edges.push(Edge { curve, start: v, end: v });
                Ok(self.edges.len() - 1)
            }
        }
    }

    /// Where the footprint `points` (a closed curve on cylinder face `face`) lies against the face, by its angle and height on
    /// the cylinder: `Inside` its material, `Outside` it, `Partial` when it meets a boundary or lies on both sides of one. The
    /// face's loops are developed (angle unwrapped along each loop, copies one turn either way) so a seam is no obstacle.
    pub(crate) fn fit_cylinder_face(&self, face: usize, points: &[V3], tol: f64) -> Result<Fit, String> {
        let f = &self.faces[face];
        let host = Host::of(f).ok_or("internal: not a cylinder face")?;
        let mut loops: Vec<Vec<V3>> = Vec::new();
        for l in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let mut pts: Vec<V3> = Vec::new();
            for u in l {
                let mut p = polyline(self, u);
                if !pts.is_empty() {
                    p.remove(0);
                }
                pts.extend(p);
            }
            loops.push(pts);
        }
        // 3D clearance of the footprint from every boundary segment
        for p in points {
            for l in &loops {
                if l.windows(2).any(|w| seg_distance(*p, w[0], w[1]) <= tol) {
                    return Ok(Fit::Partial);
                }
            }
        }
        // the developed loops: angle unwrapped by continuity
        let mut developed: Vec<Vec<[f64; 2]>> = Vec::new();
        for l in &loops {
            let mut out: Vec<[f64; 2]> = Vec::with_capacity(l.len());
            for p in l {
                let [mut th, z] = host.develop(*p);
                if let Some(prev) = out.last() {
                    th += TAU * ((prev[0] - th) / TAU).round();
                }
                out.push([th, z]);
            }
            if let (Some(first), Some(last)) = (out.first(), out.last()) {
                if (last[0] - first[0]).abs() > 0.5 * TAU {
                    return Err("a loop of the cylinder face winds round it without a seam: not supported by the native modeller".into());
                }
            }
            developed.push(out);
        }
        let inside = |q: [f64; 2]| -> bool {
            let mut odd = false;
            for l in &developed {
                for k in -2i32..=2 {
                    let shift = TAU * k as f64;
                    for w in l.windows(2) {
                        let (a, b) = ([w[0][0] + shift, w[0][1]], [w[1][0] + shift, w[1][1]]);
                        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]) {
                            odd = !odd;
                        }
                    }
                }
            }
            odd
        };
        // every sample of the footprint must agree (a loop crossing between two samples would split them)
        let verdicts: Vec<bool> = points.iter().map(|p| inside(host.develop(*p))).collect();
        Ok(if verdicts.iter().all(|v| *v) {
            Fit::Inside
        } else if verdicts.iter().all(|v| !*v) {
            Fit::Outside
        } else {
            Fit::Partial
        })
    }

    /// Where the line through `point` along `direction` meets cylinder face `face` going into the material (`into`) or out of it:
    /// the point, the tool axis (the unit direction), and the tool's x direction (the cylinder's axis across the tool).
    pub(crate) fn cylinder_start_along(&self, face: usize, point: V3, direction: V3, into: bool) -> Result<(V3, V3, V3), String> {
        let host = Host::of(&self.faces[face]).ok_or("internal: not a cylinder face")?;
        let d = mul(direction, 1.0 / norm(direction));
        let probe = Tool { base: point, axis: d, radius: 0.0, length: 0.0 };
        let roots = host.axis_roots(&probe).ok_or_else(|| format!("the line along the given direction misses cylinder face {face} or runs parallel to its axis: not supported by the native modeller"))?;
        let mut best: Option<(f64, V3)> = None;
        for t in roots {
            let p = add(point, mul(d, t));
            let w = sub(p, host.origin);
            let radial = sub(w, mul(host.axis, dot(w, host.axis)));
            let u = mul(radial, 1.0 / norm(radial));
            let n = if host.convex { u } else { mul(u, -1.0) };
            let c = dot(d, n);
            if (into && c < -1e-9) || (!into && c > 1e-9) {
                if best.map_or(true, |b| t.abs() < b.0.abs()) {
                    best = Some((t, p));
                }
            }
        }
        let (_, p0) = best.ok_or_else(|| format!("the line along the given direction does not {} the material of cylinder face {face}", if into { "enter" } else { "leave" }))?;
        let across = sub(host.axis, mul(d, dot(host.axis, d)));
        if norm(across) < 1e-6 {
            return Err("the tool's axis is parallel to the cylinder's: not supported by the native modeller".into());
        }
        Ok((p0, d, mul(across, 1.0 / norm(across))))
    }

    /// The point of cylinder face `face` on the radial line through `centre` and its outward unit normal there.
    pub(crate) fn cylinder_start(&self, face: usize, centre: V3) -> Result<(V3, V3, V3), String> {
        let host = Host::of(&self.faces[face]).ok_or("internal: not a cylinder face")?;
        let w = sub(centre, host.origin);
        let radial = sub(w, mul(host.axis, dot(w, host.axis)));
        let l = norm(radial);
        if l <= 1e-9 * host.radius {
            return Err(format!("the point lies on the axis of cylinder face {face}: pick a point on the cylinder"));
        }
        let u = mul(radial, 1.0 / l);
        let p0 = add(add(host.origin, mul(host.axis, dot(w, host.axis))), mul(u, host.radius));
        let n = if host.convex { u } else { mul(u, -1.0) };
        // the generator direction (the seam of the tool wall) is the cylinder's own axis
        Ok((p0, n, host.axis))
    }
}

/// What kind of surface a face lies on, for a diagnostic.
pub fn surface_name(s: &Surface) -> &'static str {
    match s {
        Surface::Plane { .. } => "flat",
        Surface::Cylinder { .. } => "cylindrical",
        Surface::Cone { .. } => "conical",
        Surface::Sphere { .. } => "spherical",
        Surface::Torus { .. } => "toroidal",
    }
}

impl NativeBrep {
    /// The faces whose surface carries every one of `points` to `tol` (a face of another kernel's tessellation, found in this
    /// B-rep by where its vertices lie). A face of a surface shared with other faces matches them all.
    pub fn faces_carrying(&self, points: &[V3], tol: f64) -> Vec<usize> {
        let off = |s: &Surface, p: V3| -> f64 {
            match s {
                Surface::Plane { origin, normal, .. } => dot(sub(p, *origin), mul(*normal, 1.0 / norm(*normal))).abs(),
                Surface::Cylinder { origin, axis, radius, .. } => {
                    let (a, w) = (mul(*axis, 1.0 / norm(*axis)), sub(p, *origin));
                    (norm(sub(w, mul(a, dot(w, a)))) - radius).abs()
                }
                Surface::Cone { origin, axis, radius, semi_angle, .. } => {
                    let (a, w) = (mul(*axis, 1.0 / norm(*axis)), sub(p, *origin));
                    let rho = norm(sub(w, mul(a, dot(w, a))));
                    (rho - (radius + dot(w, a) * semi_angle.tan())).abs() * semi_angle.cos()
                }
                Surface::Sphere { centre, radius, .. } => (norm(sub(p, *centre)) - radius).abs(),
                Surface::Torus { centre, axis, major, minor, .. } => {
                    let (a, w) = (mul(*axis, 1.0 / norm(*axis)), sub(p, *centre));
                    let (z, rho) = (dot(w, a), norm(sub(w, mul(a, dot(w, a)))));
                    (((rho - major).powi(2) + z * z).sqrt() - minor).abs()
                }
            }
        };
        (0..self.faces.len()).filter(|&i| points.iter().all(|p| off(&self.faces[i].surface, *p) <= tol)).collect()
    }

    /// The middle of cylinder face `face`: the point of the cylinder at the middle of its outer loop's developed angle and height.
    /// A face that goes once round has its seam at the ends of that angle: its middle is a quarter turn from the seam, so a hole
    /// through the part (which leaves a half turn further round) meets the face away from the seam on both sides.
    pub fn cylinder_face_spot(&self, face: usize) -> Result<V3, String> {
        let f = self.faces.get(face).ok_or_else(|| format!("the solid has no face {face}"))?;
        let host = Host::of(f).ok_or_else(|| format!("face {face} is not a cylinder"))?;
        let (mut th, mut z) = ([f64::INFINITY, f64::NEG_INFINITY], [f64::INFINITY, f64::NEG_INFINITY]);
        let mut prev: Option<f64> = None;
        for u in &f.outer {
            for p in polyline(self, u) {
                let [mut a, h] = host.develop(p);
                if let Some(q) = prev {
                    a += TAU * ((q - a) / TAU).round();
                }
                prev = Some(a);
                th = [th[0].min(a), th[1].max(a)];
                z = [z[0].min(h), z[1].max(h)];
            }
        }
        let full = th[1] - th[0] > TAU * (1.0 - 1e-9);
        let (a, h) = (if full { th[0] + 0.25 * TAU } else { 0.5 * (th[0] + th[1]) }, 0.5 * (z[0] + z[1]));
        let y = cross(host.axis, host.xdir);
        Ok(add(add(host.origin, mul(host.axis, h)), add(mul(host.xdir, host.radius * a.cos()), mul(y, host.radius * a.sin()))))
    }
}
