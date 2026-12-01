//! Native cylinder booleans on a [`NativeBrep`]: a round hole drilled from a planar face (blind or through, across cavities) and a
//! round boss standing on a planar face. These are the two booleans the solid editor performs (`SolidOp::Hole` / `Boss`).
//!
//! Method (no general surface-surface intersection): the tool is a cylinder whose axis is perpendicular to the start face, so its
//! intersection with the solid is decided on the axis. Every other face is either a plane perpendicular to the axis (which the
//! tool circle crosses cleanly, misses, or partly overlaps) or must be provably clear of the tool; anything else is refused with
//! an explicit error, never a wrong shape. Faces are appended after the existing ones; the existing faces keep their indices.
use crate::native_brep::{Curve, Edge, Face, NativeBrep, Surface, Use};
use crate::native_brep_cylinder::{Host, Saddle, Section};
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
fn unit(a: V3) -> V3 {
    mul(a, 1.0 / norm(a))
}
/// A unit vector perpendicular to the unit vector `a`.
fn perpendicular(a: V3) -> V3 {
    let k = if a[0].abs() <= a[1].abs() && a[0].abs() <= a[2].abs() { 0 } else if a[1].abs() <= a[2].abs() { 1 } else { 2 };
    let mut e = [0.0; 3];
    e[k] = 1.0;
    unit(sub(e, mul(a, dot(e, a))))
}

/// The sampled boundary polyline (3D) of one edge use, in the direction of use.
pub(crate) fn polyline(b: &NativeBrep, u: &Use) -> Vec<V3> {
    let e = &b.edges[u.edge];
    let (p0, p1) = (b.vertices[e.start], b.vertices[e.end]);
    let mut pts = match &e.curve {
        Curve::Line { .. } => vec![p0, p1],
        Curve::Circle { centre, axis, xdir, radius } => {
            let y = cross(*axis, *xdir);
            let rel = sub(p0, *centre);
            let a0 = dot(rel, y).atan2(dot(rel, *xdir));
            let rel1 = sub(p1, *centre);
            let mut sweep = dot(rel1, y).atan2(dot(rel1, *xdir)) - a0;
            if e.start == e.end || sweep <= 1e-12 {
                sweep += TAU;
            }
            let n = 256;
            let mut pts: Vec<V3> = (0..=n)
                .map(|i| {
                    let a = a0 + sweep * i as f64 / n as f64;
                    add(*centre, add(mul(*xdir, radius * a.cos()), mul(y, radius * a.sin())))
                })
                .collect();
            // The ends are the edge's vertices exactly: a full circle's last sample (cos/sin of 2 pi) is otherwise off its start by
            // rounding, so the polygon of a one-edge loop is not closed and a ray through that vertex (the axis of a pocket floor)
            // can miss the closing crossing.
            pts[0] = p0;
            pts[n] = p1;
            pts
        }
        Curve::Ellipse { centre, axis, xdir, major, minor } => {
            let y = cross(*axis, *xdir);
            let angle = |p: V3| {
                let rel = sub(p, *centre);
                (dot(rel, y) / minor).atan2(dot(rel, *xdir) / major)
            };
            let a0 = angle(p0);
            let mut sweep = angle(p1) - a0;
            if e.start == e.end || sweep <= 1e-12 {
                sweep += TAU;
            }
            let n = 256;
            let mut pts: Vec<V3> = (0..=n)
                .map(|i| {
                    let a = a0 + sweep * i as f64 / n as f64;
                    add(*centre, add(mul(*xdir, major * a.cos()), mul(y, minor * a.sin())))
                })
                .collect();
            pts[0] = p0;
            pts[n] = p1;
            pts
        }
        Curve::Spline { range, .. } => {
            let n = 256;
            let mut pts: Vec<V3> = match e.curve.nurbs() {
                Some(curve) => (0..=n).filter_map(|i| curve.evaluate(range[0] + (range[1] - range[0]) * i as f64 / n as f64).ok()).collect(),
                None => Vec::new(),
            };
            if pts.len() != n + 1 {
                pts = vec![p0; n + 1];
            }
            pts[0] = p0;
            pts[n] = p1;
            pts
        }
    };
    if !u.forward {
        pts.reverse();
    }
    pts
}

pub(crate) fn seg_distance(p: V3, a: V3, b: V3) -> f64 {
    let d = sub(b, a);
    let l2 = dot(d, d);
    let t = if l2 > 0.0 { (dot(sub(p, a), d) / l2).clamp(0.0, 1.0) } else { 0.0 };
    norm(sub(p, add(a, mul(d, t))))
}

#[derive(Debug, PartialEq)]
pub(crate) enum Fit {
    /// The circle lies in the face's material region, clear of its boundary.
    Inside,
    /// The circle lies in the plane but outside the face (beyond its outer loop, or within one of its holes).
    Outside,
    /// The circle touches or crosses the face's boundary.
    Partial,
}

/// Where the circle (`centre` in the plane of planar face `f`, `radius`) lies against the face.
fn fit(b: &NativeBrep, f: &Face, centre: V3, radius: f64, tol: f64) -> Fit {
    let Surface::Plane { origin, normal, xdir } = &f.surface else { return Fit::Partial };
    let y = cross(*normal, *xdir);
    let to2 = |p: V3| {
        let d = sub(p, *origin);
        [dot(d, *xdir), dot(d, y)]
    };
    let c2 = to2(centre);
    let mut clearance = f64::INFINITY;
    let mut crossings = 0usize;
    for l in std::iter::once(&f.outer).chain(f.holes.iter()) {
        for u in l {
            let e = &b.edges[u.edge];
            if let (Curve::Circle { centre: cc, radius: rr, .. }, true) = (&e.curve, e.start == e.end) {
                clearance = clearance.min(((norm(sub(centre, *cc))) - rr).abs());
            }
            let pts = polyline(b, u);
            for w in pts.windows(2) {
                if !matches!(e.curve, Curve::Circle { .. }) || e.start != e.end {
                    clearance = clearance.min(seg_distance(centre, w[0], w[1]));
                }
                let (p, q) = (to2(w[0]), to2(w[1]));
                if (p[1] > c2[1]) != (q[1] > c2[1]) && c2[0] < p[0] + (c2[1] - p[1]) * (q[0] - p[0]) / (q[1] - p[1]) {
                    crossings += 1;
                }
            }
        }
    }
    if clearance < radius + tol {
        Fit::Partial
    } else if crossings % 2 == 1 {
        Fit::Inside
    } else {
        Fit::Outside
    }
}

fn extent_box(b: &NativeBrep, f: &Face) -> (V3, V3) {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut grow = |p: V3, r: V3| {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k] - r[k]);
            hi[k] = hi[k].max(p[k] + r[k]);
        }
    };
    for l in std::iter::once(&f.outer).chain(f.holes.iter()) {
        for u in l {
            let e = &b.edges[u.edge];
            grow(b.vertices[e.start], [0.0; 3]);
            grow(b.vertices[e.end], [0.0; 3]);
            match &e.curve {
                Curve::Circle { centre, axis, radius, .. } => grow(*centre, [0, 1, 2].map(|k| radius * (1.0 - axis[k] * axis[k]).max(0.0).sqrt())),
                Curve::Ellipse { centre, axis, major, minor, .. } => grow(*centre, [0, 1, 2].map(|k| major.max(*minor) * (1.0 - axis[k] * axis[k]).max(0.0).sqrt())),
                // the control polygon's hull holds the curve
                Curve::Spline { poles, .. } => poles.iter().for_each(|p| grow(*p, [0.0; 3])),
                Curve::Line { .. } => {}
            }
        }
    }
    match &f.surface {
        Surface::Sphere { centre, radius, .. } => grow(*centre, [*radius; 3]),
        Surface::Torus { centre, major, minor, .. } => grow(*centre, [major + minor; 3]),
        _ => {}
    }
    (lo, hi)
}

/// A face the tool's axis crosses at height `t`: whether the tool leaves the material there, and the section the tool's cylinder
/// cuts on it.
pub(crate) struct Crossing {
    t: f64,
    face: usize,
    exits: bool,
    section: Section,
}

/// The tool: a cylinder of `radius` on the axis through `base` with direction `axis` (unit), from `t = 0` to `t = length`.
pub(crate) struct Tool {
    pub(crate) base: V3,
    pub(crate) axis: V3,
    pub(crate) radius: f64,
    pub(crate) length: f64,
}
impl Tool {
    pub(crate) fn at(&self, t: f64) -> V3 {
        add(self.base, mul(self.axis, t))
    }
    fn bbox(&self, pad: f64) -> (V3, V3) {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for t in [0.0, self.length] {
            let c = self.at(t);
            for k in 0..3 {
                let r = self.radius * (1.0 - self.axis[k] * self.axis[k]).max(0.0).sqrt() + pad;
                lo[k] = lo[k].min(c[k] - r);
                hi[k] = hi[k].max(c[k] + r);
            }
        }
        (lo, hi)
    }
}

impl NativeBrep {
    pub(crate) fn bounds(&self) -> (V3, V3) {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for f in &self.faces {
            let (a, b) = extent_box(self, f);
            for k in 0..3 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
        }
        (lo, hi)
    }

    /// Whether the tool may touch face `g` (a face that is not a perpendicular plane): conservative, a `true` is refused.
    fn tool_may_touch(&self, g: &Face, tool: &Tool, tol: f64) -> bool {
        // Cylinders parallel to the tool: exact (two coaxial-direction circles meet iff |R - r| <= gap <= R + r).
        if let Surface::Cylinder { origin, axis, radius, .. } = &g.surface {
            if dot(*axis, tool.axis).abs() >= 1.0 - 1e-9 {
                let d = sub(*origin, tool.base);
                let gap = norm(sub(d, mul(tool.axis, dot(d, tool.axis))));
                let (big, small) = (radius.max(tool.radius), radius.min(tool.radius));
                return !(gap > radius + tool.radius + tol || gap < big - small - tol);
            }
        }
        // A tool strictly inside a convex cylinder (material inside) cannot reach its wall: each end circle lies within
        // `distance of its centre from the cylinder's axis + radius` of that axis.
        if let (Surface::Cylinder { origin, axis, radius, .. }, true) = (&g.surface, g.same_sense) {
            let from_axis = |p: V3| {
                let d = sub(p, *origin);
                norm(sub(d, mul(*axis, dot(d, *axis))))
            };
            if [0.0, tool.length].iter().all(|t| from_axis(tool.at(*t)) + tool.radius + tol < *radius) {
                return false;
            }
        }
        let (tl, th) = tool.bbox(tol);
        let (fl, fh) = extent_box(self, g);
        (0..3).all(|k| fl[k] <= th[k] && fh[k] >= tl[k])
    }

    pub(crate) fn circle_edge(&mut self, t: f64, tool: &Tool, x0: V3) -> usize {
        let c = tool.at(t);
        let v = self.vertices.len();
        self.vertices.push(add(c, mul(x0, tool.radius)));
        self.edges.push(Edge { curve: Curve::Circle { centre: c, axis: tool.axis, xdir: x0, radius: tool.radius }, start: v, end: v });
        self.edges.len() - 1
    }
    fn seam_edge(&mut self, from: usize, to: usize) -> usize {
        let (a, b) = (self.vertices[self.edges[from].start], self.vertices[self.edges[to].start]);
        let (s, e) = (self.edges[from].start, self.edges[to].start);
        self.edges.push(Edge { curve: Curve::Line { origin: a, direction: unit(sub(b, a)) }, start: s, end: e });
        self.edges.len() - 1
    }
    fn wall(&mut self, tool: &Tool, x0: V3, from: usize, to: usize, t_from: f64, outward: bool) {
        let seam = self.seam_edge(from, to);
        // Outward-facing wall (boss): the bottom circle runs counter-clockwise about the axis; an inward-facing wall (hole), clockwise.
        let loop_ = vec![
            Use { edge: from, forward: outward },
            Use { edge: seam, forward: true },
            Use { edge: to, forward: !outward },
            Use { edge: seam, forward: false },
        ];
        let surface = Surface::Cylinder { origin: tool.at(t_from), axis: tool.axis, xdir: x0, radius: tool.radius };
        self.faces.push(Face { surface, same_sense: outward, outer: loop_, holes: vec![] });
    }

    /// The planar face `face` and its outward unit normal.
    fn planar(&self, face: usize) -> Result<(V3, V3), String> {
        let f = self.faces.get(face).ok_or_else(|| format!("the solid has no face {face}"))?;
        match &f.surface {
            Surface::Plane { origin, normal, .. } => Ok((*origin, if f.same_sense { unit(*normal) } else { mul(unit(*normal), -1.0) })),
            _ => Err(format!("face {face} is not flat")),
        }
    }

    /// The planar faces that lie in the plane through `point` with outward direction `normal` (a unit vector, to 1e-6).
    pub fn planar_faces_through(&self, point: V3, normal: V3) -> Vec<usize> {
        let tol = self.scale_tol() * 1e3;
        (0..self.faces.len()).filter(|&i| self.planar(i).is_ok_and(|(origin, n)| dot(n, normal) > 1.0 - 1e-6 && dot(sub(point, origin), n).abs() <= tol)).collect()
    }

    /// Whether `point` (in the plane of planar face `face`) lies in its material region, off its boundary.
    pub fn face_holds(&self, face: usize, point: V3) -> bool {
        self.faces.get(face).is_some_and(|f| fit(self, f, point, 0.0, self.scale_tol()) == Fit::Inside)
    }

    fn scale_tol(&self) -> f64 {
        let (lo, hi) = self.bounds();
        1e-9 * norm(sub(hi, lo)).max(1e-9)
    }

    /// The faces met by the tool's axis within `(tol, length + tol]`: planes across the tool axis and cylinders whose axis is not
    /// the tool's (the tool circle's curve on each must lie wholly inside the face). The start face `skip` is a candidate only when
    /// it is a cylinder (the tool leaves it again on the far side). Every other face must be provably clear of the tool.
    fn crossings(&self, skip: usize, tool: &Tool, p0: V3, tol: f64) -> Result<Vec<Crossing>, String> {
        let mut out = Vec::new();
        for (i, g) in self.faces.iter().enumerate() {
            if let Some(host) = Host::of(g) {
                if let Some(roots) = host.axis_roots(tool) {
                    let hits: Vec<(usize, f64)> = roots.iter().copied().enumerate().filter(|(_, t)| *t > tol && *t <= tool.length + tol).collect();
                    if !hits.is_empty() {
                        for (k, t) in hits {
                            let sigma = if k == 0 { -1.0 } else { 1.0 };
                            let saddle = Saddle { host: &host, tool, x0: perpendicular(tool.axis), sigma };
                            let points = saddle.footprint().map_err(|e| format!("face {i}: {e}"))?;
                            match self.fit_cylinder_face(i, &points, tol)? {
                                Fit::Inside => out.push(Crossing { t, face: i, exits: (k == 1) == host.convex, section: Section::Cylinder { face: i, sigma } }),
                                Fit::Outside => {}
                                Fit::Partial => return Err(format!("the tool circle meets a boundary of cylinder face {i} (an edge, its seam, or another hole): move the tool or rotate the part, the native cylinder boolean needs the whole curve inside the face")),
                            }
                        }
                        continue;
                    }
                }
            }
            if i == skip {
                continue;
            }
            if let Surface::Plane { origin, normal, .. } = &g.surface {
                if dot(unit(*normal), tool.axis).abs() >= 1.0 - 1e-9 {
                    let t = dot(sub(*origin, p0), tool.axis);
                    if t <= tol && t >= -tol {
                        return Err(format!("face {i} lies in the plane of the start face"));
                    }
                    if t > tol && t <= tool.length + tol {
                        let c = tool.at(t);
                        match fit(self, g, c, tool.radius, tol) {
                            Fit::Inside => {
                                let n = if g.same_sense { unit(*normal) } else { mul(unit(*normal), -1.0) };
                                out.push(Crossing { t, face: i, exits: dot(n, tool.axis) > 0.0, section: Section::Plane });
                            }
                            Fit::Outside => {}
                            Fit::Partial => return Err(format!("the tool circle meets the edge of face {i}: not supported by the native cylinder boolean")),
                        }
                    }
                    continue;
                }
            }
            if self.tool_may_touch(g, tool, tol) {
                return Err(format!("the tool may touch face {i}: not supported by the native cylinder boolean"));
            }
        }
        out.sort_by(|a, b| a.t.total_cmp(&b.t));
        Ok(out)
    }

    /// The start of a tool on `face` near `centre`: the point on the face, the tool's axis (into the material for a hole, out of it
    /// for a boss) and the tool's x direction when the face fixes it. A flat face takes the projection of `centre` and goes along
    /// its normal; a cylinder face the radial line through `centre`, or the line along `direction` when one is given (an axis
    /// across the cylinder, off its own axis).
    fn start(&self, face: usize, centre: V3, direction: Option<V3>, into: bool) -> Result<(V3, V3, Option<V3>), String> {
        match self.faces.get(face).map(|f| &f.surface) {
            Some(Surface::Cylinder { .. }) => match direction {
                None => {
                    let (p0, n, x0) = self.cylinder_start(face, centre)?;
                    Ok((p0, if into { mul(n, -1.0) } else { n }, Some(x0)))
                }
                Some(d) => {
                    let (p0, axis, x0) = self.cylinder_start_along(face, centre, d, into)?;
                    Ok((p0, axis, Some(x0)))
                }
            },
            Some(Surface::Cone { .. } | Surface::Sphere { .. } | Surface::Torus { .. }) => Err(format!(
                "a hole or boss on {} face {face}: the native STEP reader takes a cone, sphere or torus face with one boundary only (`sampled_periodic_trims`), so a face with a hole could not be read back; flat and cylindrical faces are supported",
                crate::native_brep_cylinder::surface_name(&self.faces[face].surface)
            )),
            _ => {
                let (origin, n) = self.planar(face)?;
                if let Some(d) = direction {
                    if dot(unit(d), n).abs() < 1.0 - 1e-9 {
                        return Err(format!("a hole or boss on flat face {face} goes along its normal: a tilted tool cuts an ellipse there, which the native modeller does not build"));
                    }
                }
                Ok((add(centre, mul(n, -dot(sub(centre, origin), n))), if into { mul(n, -1.0) } else { n }, None))
            }
        }
    }

    /// The start section of a tool on `face`: a circle on a flat face (it must lie inside the face), the saddle on a cylinder
    /// face (its footprint inside the face). Also the greatest height of the surface above the tool's base along the tool's
    /// direction (0 for a flat face): a hole's flat bottom or a boss's top must lie beyond it.
    fn start_section(&self, face: usize, tool: &Tool, x0: V3, what: &str, tol: f64) -> Result<(Section, f64), String> {
        match Host::of(&self.faces[face]) {
            None => match fit(self, &self.faces[face], tool.base, tool.radius, tol) {
                Fit::Inside => Ok((Section::Plane, 0.0)),
                _ => Err(format!("the {what} does not lie inside the flat face")),
            },
            Some(host) => {
                let roots = host.axis_roots(tool).ok_or_else(|| format!("the {what}'s axis does not meet cylinder face {face}: not supported by the native modeller"))?;
                // the root at the start point is the one nearest 0
                let sigma = if roots[0].abs() <= roots[1].abs() { -1.0 } else { 1.0 };
                let saddle = Saddle { host: &host, tool, x0, sigma };
                let points = saddle.footprint().map_err(|e| format!("the {what}: {e}"))?;
                match self.fit_cylinder_face(face, &points, tol)? {
                    Fit::Inside => {}
                    _ => return Err(format!("the {what} does not lie inside the cylinder face (it meets an edge, the seam, or another hole)")),
                }
                let [_, hi] = saddle.heights()?;
                Ok((Section::Cylinder { face, sigma }, hi))
            }
        }
    }

    /// Drill a round hole of `radius` into the solid from face `face` (flat, or a cylinder: the hole is then radial through the
    /// point of the cylinder nearest `centre`), perpendicular to it, with its axis through `centre` (projected onto the face).
    /// `depth: None` goes through every wall the axis meets; `Some(d)` stops at depth `d` measured along the axis from the
    /// start point (a flat bottom, or through if the depth reaches the far face). The new faces are appended after the existing ones.
    pub fn drill(&self, face: usize, centre: V3, radius: f64, depth: Option<f64>) -> Result<NativeBrep, String> {
        self.drill_along(face, centre, None, radius, depth)
    }

    /// [`Self::drill`] along `direction` (into the material) on a cylinder face: the hole's axis is the line through `centre`
    /// along `direction`, which may lie across the cylinder off its own axis (a chordal hole) or be tilted to it; it starts where
    /// that line enters the material. `None` is the radial hole of `drill`.
    pub fn drill_along(&self, face: usize, centre: V3, direction: Option<V3>, radius: f64, depth: Option<f64>) -> Result<NativeBrep, String> {
        if !(radius.is_finite() && radius > 0.0) {
            return Err("the hole radius must be positive".into());
        }
        if depth.is_some_and(|d| !(d.is_finite() && d > 0.0)) {
            return Err("the hole depth must be positive".into());
        }
        let (p0, axis, x_hint) = self.start(face, centre, direction, true)?;
        let tol = self.scale_tol();
        let (lo, hi) = self.bounds();
        let length = depth.unwrap_or(norm(sub(hi, lo)) * 1.5 + 1.0);
        let tool = Tool { base: p0, axis, radius, length };
        let x0 = x_hint.unwrap_or_else(|| perpendicular(axis));
        let (first, rise) = self.start_section(face, &tool, x0, "hole", tol)?;
        if let Some(d) = depth {
            if d <= rise + tol {
                return Err(format!("the hole is shallower ({d}) than the cylinder's curve across it ({rise}): its flat bottom would lie above the surface"));
            }
        }
        let cross = self.crossings(face, &tool, p0, tol)?;
        let mut out = self.clone();
        // `segment` is the start (t, section edge) of the stretch of material the hole is currently in; None while it crosses a void.
        let e0 = out.section_edge(&tool, x0, first, 0.0)?;
        // The start face is entered, so its hole loop runs counter-clockwise about the axis (clockwise about its own normal).
        out.faces[face].holes.push(vec![Use { edge: e0, forward: true }]);
        let mut segment = Some((0.0, e0));
        for c in &cross {
            if c.exits != segment.is_some() {
                return Err(format!("face {} does not alternate with the material along the axis: the solid is not a consistent shell here", c.face));
            }
            let e = out.section_edge(&tool, x0, c.section, c.t)?;
            if let Some((s, es)) = segment.take() {
                out.wall(&tool, x0, es, e, s, false);
                out.faces[c.face].holes.push(vec![Use { edge: e, forward: false }]);
            } else {
                out.faces[c.face].holes.push(vec![Use { edge: e, forward: true }]);
                segment = Some((c.t, e));
            }
        }
        if let Some((s, es)) = segment {
            let Some(d) = depth else { return Err("the hole never leaves the solid".into()) };
            let bottom = out.circle_edge(d, &tool, x0);
            out.wall(&tool, x0, es, bottom, s, false);
            out.faces.push(Face {
                surface: Surface::Plane { origin: tool.at(d), normal: mul(axis, -1.0), xdir: x0 },
                same_sense: true,
                outer: vec![Use { edge: bottom, forward: false }],
                holes: vec![],
            });
        }
        Ok(out)
    }

    /// Stand a round boss of `radius` and `height` on face `face` (flat, or a cylinder: radial, its height measured along the
    /// axis from the point of the cylinder nearest `centre`), its axis through `centre` (projected onto the face).
    pub fn boss(&self, face: usize, centre: V3, radius: f64, height: f64) -> Result<NativeBrep, String> {
        self.boss_along(face, centre, None, radius, height)
    }

    /// [`Self::boss`] along `direction` (out of the material); see [`Self::drill_along`].
    pub fn boss_along(&self, face: usize, centre: V3, direction: Option<V3>, radius: f64, height: f64) -> Result<NativeBrep, String> {
        if !(radius.is_finite() && radius > 0.0 && height.is_finite() && height > 0.0) {
            return Err("the boss radius and height must be positive".into());
        }
        let (p0, n, x_hint) = self.start(face, centre, direction, false)?;
        let tol = self.scale_tol();
        let tool = Tool { base: p0, axis: n, radius, length: height };
        let x0 = x_hint.unwrap_or_else(|| perpendicular(n));
        let (first, rise) = self.start_section(face, &tool, x0, "boss", tol)?;
        if height <= rise + tol {
            return Err(format!("the boss is lower ({height}) than the cylinder's curve across it ({rise}): its top would lie below the surface"));
        }
        if let Some(c) = self.crossings(face, &tool, p0, tol)?.first() {
            return Err(format!("the boss would meet face {} at height {}", c.face, c.t));
        }
        let mut out = self.clone();
        let base = out.section_edge(&tool, x0, first, 0.0)?;
        let top = out.circle_edge(height, &tool, x0);
        out.faces[face].holes.push(vec![Use { edge: base, forward: false }]);
        out.wall(&tool, x0, base, top, 0.0, true);
        out.faces.push(Face {
            surface: Surface::Plane { origin: tool.at(height), normal: n, xdir: x0 },
            same_sense: true,
            outer: vec![Use { edge: top, forward: true }],
            holes: vec![],
        });
        Ok(out)
    }
}
