//! Fillet of the circular edge between a flat face and a cylinder (a rim): the ball of radius `rho` rolls along the circle where the
//! plane (outward normal `n`) meets the cylinder (radius `R`, material inside or outside it), the plane perpendicular to the axis.
//! The ball's centre lies `rho` into the free or the material side of the plane (`eps = -1` into the material, a convex edge,
//! `+1` into the void, a concave one) and `rho` off the cylinder (`R_ball = R + delta rho`, `delta = +1` outside it): a circle of
//! radius `R_ball` about the axis, and the fillet is the torus of that major radius and minor radius `rho` about it. It meets the
//! plane in the circle of radius `R_ball` and the cylinder in the circle of radius `R` at `eps rho` along `n`: the old rim circle
//! moves onto the cylinder (so the seam shortens), the plane takes a new circle, and the torus is bounded by the two and a
//! meridian arc. A fillet whose axis is tilted to the plane (an ellipse edge, a pipe surface) is not built: it is refused by name.
//! `docs/issue-46-phase-187.md`.
use crate::native_brep::{Curve, Edge, Face, NativeBrep, Surface, Use};
use crate::native_brep_cylinder::{surface_name, Host};
use crate::native_brep_drill::polyline;
use crate::V3;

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
fn unit(a: V3) -> V3 {
    mul(a, 1.0 / norm(a))
}

/// A use of an edge in a face's loop.
struct Place {
    face: usize,
    /// 0 for the outer loop, `1 + k` for hole `k`.
    loop_: usize,
    at: usize,
    forward: bool,
}

impl NativeBrep {
    fn uses_of(&self, edge: usize) -> Vec<Place> {
        let mut out = Vec::new();
        for (face, f) in self.faces.iter().enumerate() {
            for (loop_, l) in std::iter::once(&f.outer).chain(f.holes.iter()).enumerate() {
                for (at, u) in l.iter().enumerate() {
                    if u.edge == edge {
                        out.push(Place { face, loop_, at, forward: u.forward });
                    }
                }
            }
        }
        out
    }

    /// The edges that are not seams (an edge a single face uses twice): each is shared by two faces.
    fn real_edges(&self) -> Vec<usize> {
        (0..self.edges.len()).filter(|&e| {
            let uses = self.uses_of(e);
            !(uses.len() == 2 && uses[0].face == uses[1].face)
        }).collect()
    }

    /// Round the circular edge `edge` between a flat face and a cylinder with radius `radius` (see the module doc).
    pub fn fillet_rim(&self, edge: usize, radius: f64) -> Result<NativeBrep, String> {
        if !(radius.is_finite() && radius > 0.0) {
            return Err("a fillet radius must be positive".into());
        }
        let rho = radius;
        let e = self.edges.get(edge).ok_or_else(|| format!("the solid has no edge {edge}"))?;
        let uses = self.uses_of(edge);
        let [a, b] = uses.as_slice() else { return Err(format!("edge {edge} is used by {} face loops, not two: the native fillet needs an edge between two faces", uses.len())) };
        let (plane_use, cyl_use) = match (&self.faces[a.face].surface, &self.faces[b.face].surface) {
            (Surface::Plane { .. }, Surface::Cylinder { .. }) => (a, b),
            (Surface::Cylinder { .. }, Surface::Plane { .. }) => (b, a),
            (x, y) => return Err(format!("edge {edge} lies between face {} ({}) and face {} ({}): the native fillet takes the rims between a flat face and a cylinder, or a convex polyhedron whose faces are all flat", a.face, surface_name(x), b.face, surface_name(y))),
        };
        let (plane, cylinder) = (&self.faces[plane_use.face], &self.faces[cyl_use.face]);
        let Surface::Plane { normal, .. } = &plane.surface else { unreachable!("matched above") };
        let n = if plane.same_sense { unit(*normal) } else { mul(unit(*normal), -1.0) };
        let host = Host::of(cylinder).ok_or("internal: a cylinder face without a cylinder")?;
        let Curve::Circle { centre: c, axis: circle_axis, xdir, radius: r_edge } = &e.curve else {
            let why = match &e.curve {
                Curve::Line { .. } => "a straight edge (the plane is parallel to the cylinder's axis): a rolling ball there ends on the neighbouring faces, which need corner patches",
                Curve::Ellipse { .. } => "an ellipse (the plane is tilted to the cylinder's axis): the fillet is a pipe surface along it",
                _ => "not a circle",
            };
            return Err(format!("edge {edge} between face {} (flat) and face {} (cylindrical) is {why}: not supported by the native modeller", plane_use.face, cyl_use.face));
        };
        let scale = norm(sub(self.bounds().1, self.bounds().0)).max(1e-9);
        let tol = 1e-9 * scale;
        if e.start != e.end || dot(n, host.axis).abs() < 1.0 - 1e-9 || (r_edge - host.radius).abs() > tol * 1e3 {
            return Err(format!("edge {edge}: the flat face is not perpendicular to the cylinder's axis, or the edge is not the full rim circle: not supported by the native modeller"));
        }
        let off_axis = {
            let w = sub(*c, host.origin);
            norm(sub(w, mul(host.axis, dot(w, host.axis))))
        };
        if off_axis > tol * 1e3 {
            return Err(format!("edge {edge}: its circle is not coaxial with the cylinder: not supported by the native modeller"));
        }
        let v = e.start;
        let pv = self.vertices[v];
        // Convex or concave edge: on which side of the plane the cylinder's own boundary lies.
        let mut side = [f64::INFINITY, f64::NEG_INFINITY];
        for l in std::iter::once(&cylinder.outer).chain(cylinder.holes.iter()) {
            for u in l {
                if u.edge == edge {
                    continue;
                }
                for p in polyline(self, u) {
                    if norm(sub(p, pv)) <= tol * 1e3 {
                        continue;
                    }
                    let z = dot(n, sub(p, *c));
                    side = [side[0].min(z), side[1].max(z)];
                }
            }
        }
        let convex = if side[1] <= tol * 1e3 {
            true
        } else if side[0] >= -tol * 1e3 {
            false
        } else {
            return Err(format!("the cylinder face of edge {edge} lies on both sides of the flat face: not supported by the native modeller"));
        };
        let eps = if convex { -1.0 } else { 1.0 };
        // the ball's centre circle: outside the cylinder when the void is outside it (a convex cylinder at a concave edge, or a
        // bore at a convex one), inside otherwise
        let delta = if host.convex != convex { 1.0 } else { -1.0 };
        let r_ball = host.radius + delta * rho;
        if r_ball <= rho * (1.0 + 1e-9) {
            return Err(format!("the radius {rho} is too big for edge {edge} (the rolling ball would reach the axis of the cylinder of radius {})", host.radius));
        }
        // the flat face's other loops must stay on the side of the new circle they were on of the old
        for (k, l) in std::iter::once(&plane.outer).chain(plane.holes.iter()).enumerate() {
            if k == plane_use.loop_ {
                continue;
            }
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for u in l {
                for p in polyline(self, u) {
                    let w = sub(p, *c);
                    let rad = norm(sub(w, mul(n, dot(w, n))));
                    lo = lo.min(rad);
                    hi = hi.max(rad);
                }
            }
            let ok = if hi < host.radius { hi < r_ball - tol * 1e3 } else if lo > host.radius { lo > r_ball + tol * 1e3 } else { false };
            if !ok {
                return Err(format!("the radius {rho} is too big for edge {edge}: the fillet would reach another boundary of the flat face (at radius {lo} to {hi} from the axis)"));
            }
        }
        // and the cylinder's other boundary must be farther than the fillet is high
        let far = if convex { -side[0] } else { side[1] };
        if far <= rho + tol * 1e3 {
            return Err(format!("the radius {rho} is too big for edge {edge}: the cylinder is only {far} long from the rim, the fillet needs more"));
        }
        // build
        let mut out = self.clone();
        let w = sub(pv, *c);
        let u_dir = unit(sub(w, mul(n, dot(w, n))));
        let tube = add(*c, mul(n, eps * rho));
        let moved = add(pv, mul(n, eps * rho));
        for (k, other) in out.edges.iter().enumerate() {
            if k != edge && (other.start == v || other.end == v) {
                let Curve::Line { direction, .. } = &other.curve else {
                    return Err(format!("the rim of edge {edge} meets edge {k}, which is not a generator of the cylinder: not supported by the native modeller"));
                };
                if dot(unit(*direction), host.axis).abs() < 1.0 - 1e-9 {
                    return Err(format!("the rim of edge {edge} meets edge {k}, which is not a generator of the cylinder: not supported by the native modeller"));
                }
            }
        }
        out.vertices[v] = moved;
        out.edges[edge].curve = Curve::Circle { centre: tube, axis: *circle_axis, xdir: *xdir, radius: host.radius };
        let vp = out.vertices.len();
        out.vertices.push(add(*c, mul(u_dir, r_ball)));
        let e_plane = out.edges.len();
        out.edges.push(Edge { curve: Curve::Circle { centre: *c, axis: *circle_axis, xdir: *xdir, radius: r_ball }, start: vp, end: vp });
        let slot = if plane_use.loop_ == 0 { &mut out.faces[plane_use.face].outer } else { &mut out.faces[plane_use.face].holes[plane_use.loop_ - 1] };
        slot[plane_use.at] = Use { edge: e_plane, forward: plane_use.forward };
        // the meridian arc of the torus from the plane's circle to the cylinder's
        let (from, to) = (mul(n, -eps), mul(u_dir, -delta));
        let seam = out.edges.len();
        let apex = add(tube, mul(u_dir, r_ball));
        out.edges.push(Edge { curve: Curve::Circle { centre: apex, axis: unit(cross(from, to)), xdir: from, radius: rho }, start: vp, end: v });
        let surface = Surface::Torus { centre: tube, axis: n, xdir: *xdir, major: r_ball, minor: rho };
        out.faces.push(Face {
            surface,
            same_sense: convex,
            outer: vec![
                Use { edge, forward: !cyl_use.forward },
                Use { edge: seam, forward: false },
                Use { edge: e_plane, forward: !plane_use.forward },
                Use { edge: seam, forward: true },
            ],
            holes: vec![],
        });
        Ok(out)
    }

    /// Round every edge of the solid with radius `radius`: a convex polyhedron (`fillet_all_convex`), or a solid whose every edge
    /// is a flat-to-cylinder rim (each rounded in turn by [`Self::fillet_rim`]).
    pub fn fillet_all(&self, radius: f64) -> Result<NativeBrep, String> {
        if self.faces.iter().all(|f| matches!(f.surface, Surface::Plane { .. })) {
            return self.fillet_all_convex(radius);
        }
        let mut out = self.clone();
        let edges = self.real_edges();
        if edges.is_empty() {
            return Err("the solid has no edge to round".into());
        }
        for e in edges {
            out = out.fillet_rim(e, radius)?;
        }
        Ok(out)
    }
}
