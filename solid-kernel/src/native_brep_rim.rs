//! Fillet of the circular edge between a flat face and a cylinder (a rim): the ball of radius `rho` rolls along the circle where the
//! plane (outward normal `n`) meets the cylinder (radius `R`, material inside or outside it), the plane perpendicular to the axis.
//! The ball's centre lies `rho` into the free or the material side of the plane (`eps = -1` into the material, a convex edge,
//! `+1` into the void, a concave one) and `rho` off the cylinder (`R_ball = R + delta rho`, `delta = +1` outside it): a circle of
//! radius `R_ball` about the axis, and the fillet is the torus of that major radius and minor radius `rho` about it. It meets the
//! plane in the circle of radius `R_ball` and the cylinder in the circle of radius `R` at `eps rho` along `n`: the old rim circle
//! moves onto the cylinder (so the seam shortens), the plane takes a new circle, and the torus is bounded by the two and a
//! meridian arc. A fillet whose axis is tilted to the plane (an ellipse edge, a pipe surface) is not built: it is refused by name.
//! The straight edge between a plane parallel to the cylinder's axis and the cylinder is rounded by a cylinder along it
//! (`fillet_line`) when both its ends meet a face that cuts the edge, the fillet ending there in an arc of its radius.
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
                Curve::Line { .. } => "a straight edge: use `fillet_edge`",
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
            out = out.fillet_edge(e, radius)?;
        }
        Ok(out)
    }
}

impl NativeBrep {
    /// Round one edge between a flat face and a cylinder: a circle (a rim, [`Self::fillet_rim`]) or a straight edge
    /// ([`Self::fillet_line`]); any other edge is refused with the reason.
    pub fn fillet_edge(&self, edge: usize, radius: f64) -> Result<NativeBrep, String> {
        match self.edges.get(edge).map(|e| &e.curve) {
            Some(Curve::Line { .. }) => self.fillet_line(edge, radius),
            _ => self.fillet_rim(edge, radius),
        }
    }

    /// Round the straight edge `edge` between a flat face parallel to a cylinder's axis and the cylinder: the rolling ball's
    /// centre runs along a line parallel to the axis, `rho` from the plane and `rho` off the cylinder (the same rule as the rim),
    /// and the fillet is the cylinder of radius `rho` about it. At each end of the edge a third face cuts it (typically a flat
    /// cap): the fillet ends there in an arc of radius `rho`, the cap's two edges at that corner (the plane's line and the cylinder's
    /// arc) are shortened to the tangent points and the arc joins them.
    pub fn fillet_line(&self, edge: usize, radius: f64) -> Result<NativeBrep, String> {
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
            (x, y) => return Err(format!("edge {edge} lies between face {} ({}) and face {} ({}): the native fillet takes flat-to-cylinder edges, or a convex polyhedron whose faces are all flat", a.face, surface_name(x), b.face, surface_name(y))),
        };
        let (plane, cylinder) = (&self.faces[plane_use.face], &self.faces[cyl_use.face]);
        let Surface::Plane { normal, .. } = &plane.surface else { unreachable!("matched above") };
        let n = if plane.same_sense { unit(*normal) } else { mul(unit(*normal), -1.0) };
        let host = Host::of(cylinder).ok_or("internal: a cylinder face without a cylinder")?;
        let (p_start, p_end) = (self.vertices[e.start], self.vertices[e.end]);
        let along = sub(p_end, p_start);
        let scale = norm(sub(self.bounds().1, self.bounds().0)).max(1e-9);
        let tol = 1e-9 * scale;
        if dot(n, host.axis).abs() > 1e-9 || dot(unit(along), host.axis).abs() < 1.0 - 1e-9 {
            return Err(format!("edge {edge}: the flat face is not parallel to the cylinder's axis (the edge is not a generator of the cylinder): not supported by the native modeller"));
        }
        // the cross-section: coordinates across the axis, `q` from the axis, `d` the plane's offset along `n`, `t` along the plane
        let across = |p: V3| {
            let w = sub(p, host.origin);
            sub(w, mul(host.axis, dot(w, host.axis)))
        };
        let height = |p: V3| dot(sub(p, host.origin), host.axis);
        let q_edge = across(p_start);
        let d = dot(n, q_edge);
        let t = unit(cross(n, host.axis));
        let ends = [e.start, e.end];
        let mut caps = Vec::new();
        for &v in &ends {
            let mut found: Vec<(usize, usize, usize)> = Vec::new(); // (face, loop, at) of the use of the next edge, a cap's corner
            for (fi, f) in self.faces.iter().enumerate() {
                if fi == plane_use.face || fi == cyl_use.face {
                    continue;
                }
                for (li, l) in std::iter::once(&f.outer).chain(f.holes.iter()).enumerate() {
                    for (at, u) in l.iter().enumerate() {
                        let ed = &self.edges[u.edge];
                        if (if u.forward { ed.end } else { ed.start }) == v {
                            found.push((fi, li, at));
                        }
                    }
                }
            }
            let [one] = found.as_slice() else { return Err(format!("the end of edge {edge} (vertex {v}) meets {} faces other than the two: the native fillet needs one face cutting each end", found.len())) };
            caps.push(*one);
        }
        let cap_loop = |f: usize, l: usize| -> &Vec<Use> { if l == 0 { &self.faces[f].outer } else { &self.faces[f].holes[l - 1] } };
        // each cap corner: the use arriving at the vertex and the use leaving it; one is the plane's line, the other the cylinder's arc
        let mut corner = Vec::new();
        for (k, &(f, l, at)) in caps.iter().enumerate() {
            let lp = cap_loop(f, l);
            let (arrive, leave) = (lp[at], lp[(at + 1) % lp.len()]);
            let plane_edges: Vec<usize> = std::iter::once(&plane.outer).chain(plane.holes.iter()).flatten().map(|u| u.edge).collect();
            let cyl_edges: Vec<usize> = std::iter::once(&cylinder.outer).chain(cylinder.holes.iter()).flatten().map(|u| u.edge).collect();
            let (line_use, arc_use, arc_arrives) = if plane_edges.contains(&arrive.edge) && cyl_edges.contains(&leave.edge) {
                (arrive, leave, false)
            } else if plane_edges.contains(&leave.edge) && cyl_edges.contains(&arrive.edge) {
                (leave, arrive, true)
            } else {
                return Err(format!("the cap at the end of edge {edge} does not meet both the flat face and the cylinder at its corner: not supported by the native modeller"));
            };
            if !matches!(self.edges[line_use.edge].curve, Curve::Line { .. }) || !matches!(self.edges[arc_use.edge].curve, Curve::Circle { .. }) {
                return Err(format!("the cap at the end of edge {edge} is not bounded by a line and a circle at the corner: not supported by the native modeller"));
            }
            corner.push((k, f, l, at, line_use, arc_use, arc_arrives));
        }
        // the direction the cylinder face leaves the edge (along its arc at the first cap): the edge is convex when it points
        // to the material side of the plane
        let (_, _, _, _, _, arc0, _) = corner[0];
        let arc_pts = polyline(self, &Use { edge: arc0.edge, forward: true });
        let v0 = self.vertices[ends[0]];
        let arc_edge = &self.edges[arc0.edge];
        let (from_v, toward) = if norm(sub(self.vertices[arc_edge.start], v0)) <= norm(sub(self.vertices[arc_edge.end], v0)) { (0usize, 1usize) } else { (arc_pts.len() - 1, arc_pts.len() - 2) };
        let w = unit(sub(across(arc_pts[toward]), across(arc_pts[from_v])));
        let convex = dot(n, w) < 0.0;
        let eps = if convex { -1.0 } else { 1.0 };
        let delta = if host.convex != convex { 1.0 } else { -1.0 };
        let r_ball = host.radius + delta * rho;
        let plane_off = d + eps * rho;
        let s2 = r_ball * r_ball - plane_off * plane_off;
        if r_ball <= 0.0 || s2 <= 0.0 {
            return Err(format!("the radius {rho} is too big for edge {edge}: the rolling ball's centre line does not exist"));
        }
        let side = if dot(q_edge, t) >= 0.0 { 1.0 } else { -1.0 };
        let q_c = add(mul(n, plane_off), mul(t, side * s2.sqrt()));
        let q_p = sub(q_c, mul(n, eps * rho));
        let q_k = mul(q_c, host.radius / norm(q_c));
        let mut out = self.clone();
        let lift = |q: V3, z: f64| add(add(host.origin, q), mul(host.axis, z));
        let mut new_p = Vec::new();
        let mut new_c = Vec::new();
        for &v in &ends {
            let z = height(self.vertices[v]);
            new_p.push(out.vertices.len());
            out.vertices.push(lift(q_p, z));
            new_c.push(out.vertices.len());
            out.vertices.push(lift(q_k, z));
        }
        // the plane's new straight edge, and the cylinder's moved onto the cylinder
        let line_p = out.edges.len();
        out.edges.push(Edge { curve: Curve::Line { origin: out.vertices[new_p[0]], direction: unit(sub(out.vertices[new_p[1]], out.vertices[new_p[0]])) }, start: new_p[0], end: new_p[1] });
        let (cyl_start, cyl_end) = if e.start == ends[0] { (new_c[0], new_c[1]) } else { (new_c[1], new_c[0]) };
        out.edges[edge] = Edge { curve: Curve::Line { origin: out.vertices[new_c[0]], direction: unit(sub(out.vertices[new_c[1]], out.vertices[new_c[0]])) }, start: cyl_start, end: cyl_end };
        // the plane face's use of the old edge becomes the new line, in the same sense along the faces' common direction
        let p_forward = if (e.start == ends[0]) == (new_p[0] == out.edges[line_p].start) { plane_use.forward } else { !plane_use.forward };
        let slot = if plane_use.loop_ == 0 { &mut out.faces[plane_use.face].outer } else { &mut out.faces[plane_use.face].holes[plane_use.loop_ - 1] };
        slot[plane_use.at] = Use { edge: line_p, forward: p_forward };
        // the ends: shorten the cap's line and arc, and join them with an arc of the fillet's radius
        let mut arcs = Vec::new();
        for (k, f, l, at, line_use, arc_use, arc_arrives) in corner {
            let v = ends[k];
            let z = height(self.vertices[v]);
            for (edge_id, new_v) in [(line_use.edge, new_p[k]), (arc_use.edge, new_c[k])] {
                let ed = &mut out.edges[edge_id];
                if ed.start == v {
                    ed.start = new_v;
                } else if ed.end == v {
                    ed.end = new_v;
                } else {
                    return Err("internal: a cap edge that does not meet the corner".into());
                }
            }
            // the shortened line and arc must stay positive in length
            let line_ed = &out.edges[line_use.edge];
            if norm(sub(out.vertices[line_ed.end], out.vertices[line_ed.start])) <= tol * 1e3 {
                return Err(format!("the radius {rho} is too big for edge {edge}: the fillet reaches the end of the cap's flat edge"));
            }
            let centre_k = lift(q_c, z);
            let (from_c, to_p) = (unit(sub(out.vertices[new_c[k]], centre_k)), unit(sub(out.vertices[new_p[k]], centre_k)));
            let arc_edge = out.edges.len();
            out.edges.push(Edge { curve: Curve::Circle { centre: centre_k, axis: unit(cross(from_c, to_p)), xdir: from_c, radius: rho }, start: new_c[k], end: new_p[k] });
            // traversal in the cap loop: ... arc, [fillet arc], line ... or ... line, [fillet arc], arc ...
            let lp = if l == 0 { &mut out.faces[f].outer } else { &mut out.faces[f].holes[l - 1] };
            let at_ins = at + 1;
            let use_new = Use { edge: arc_edge, forward: arc_arrives };
            lp.insert(at_ins, use_new);
            arcs.push((arc_edge, use_new.forward));
        }
        // the fillet's face: along the cylinder's edge, an arc, back along the plane's, and the other arc
        let tube_surface = Surface::Cylinder { origin: lift(q_c, 0.0), axis: host.axis, xdir: unit(sub(q_k, q_c)), radius: rho };
        let mut loop_ = vec![
            Use { edge, forward: !cyl_use.forward },
            Use { edge: arcs[1].0, forward: !arcs[1].1 },
            Use { edge: line_p, forward: !p_forward },
            Use { edge: arcs[0].0, forward: !arcs[0].1 },
        ];
        // a loop must chain: each use ends where the next begins; if the arcs are the other way round, reverse the whole loop
        let end_of = |u: &Use, o: &NativeBrep| if u.forward { o.edges[u.edge].end } else { o.edges[u.edge].start };
        let start_of = |u: &Use, o: &NativeBrep| if u.forward { o.edges[u.edge].start } else { o.edges[u.edge].end };
        let chains = |l: &Vec<Use>, o: &NativeBrep| (0..l.len()).all(|i| end_of(&l[i], o) == start_of(&l[(i + 1) % l.len()], o));
        if !chains(&loop_, &out) {
            loop_ = vec![
                Use { edge, forward: !cyl_use.forward },
                Use { edge: arcs[0].0, forward: !arcs[0].1 },
                Use { edge: line_p, forward: !p_forward },
                Use { edge: arcs[1].0, forward: !arcs[1].1 },
            ];
            if !chains(&loop_, &out) {
                loop_.reverse();
                for u in &mut loop_ {
                    u.forward = !u.forward;
                }
            }
        }
        out.faces.push(Face { surface: tube_surface, same_sense: convex, outer: loop_, holes: vec![] });
        Ok(out)
    }
}
