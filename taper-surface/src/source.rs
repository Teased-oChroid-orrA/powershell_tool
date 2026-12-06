//! Turning what an offset is measured from into line pieces on the mesh: patch edges, shortest lines between
//! nodes, typed curves, plane cuts, and the straight continuation past the open ends of a line.

use crate::check;
use crate::geodesic::{self, Piece};
use crate::locate;
use crate::mesh::Mesh;
use crate::project::{CurvePoint, Project, Source};
use crate::surface::{one_sided, Reversible};
use crate::topology::Topology;
use crate::v3::*;
use std::collections::HashMap;

/// A source laid onto the mesh.
#[derive(Clone, Debug)]
pub struct Built {
    pub source: geodesic::Source,
    /// Per piece: it is a continuation past an end of the line.
    pub extension: Vec<bool>,
    pub notes: Vec<String>,
}

impl Built {
    pub fn is_point(&self) -> bool {
        self.source.is_point()
    }
    /// The connected runs of the line, as polylines; `extended` includes the continuations.
    pub fn polylines(&self, extended: bool) -> Vec<Vec<V3>> {
        let mut out: Vec<Vec<V3>> = Vec::new();
        for (piece, &ext) in self.source.pieces.iter().zip(&self.extension) {
            if ext && !extended {
                continue;
            }
            match out.last_mut() {
                Some(run) if dist(*run.last().unwrap_or(&piece.a), piece.a) <= 1e-9 * (1.0 + norm(piece.a)) => run.push(piece.b),
                _ => out.push(vec![piece.a, piece.b]),
            }
        }
        out
    }
    /// Whether `p`, a point of the source, lies only on a continuation.
    pub fn on_extension(&self, p: V3, tol: f64) -> bool {
        let near = |want: bool| self.source.pieces.iter().zip(&self.extension).filter(|(_, &e)| e == want).any(|(s, _)| segment_distance(p, s.a, s.b) <= tol);
        near(true) && !near(false)
    }
}

fn node_row(project: &Project, id: &str) -> Result<usize, String> {
    project.nodes.iter().position(|n| n.id == id).ok_or_else(|| format!("There is no node {id}."))
}

fn node_vertex(project: &Project, m: &Mesh, id: &str) -> Result<(usize, u32), String> {
    let row = node_row(project, id)?;
    let v = m.node_vertex[row].ok_or_else(|| format!("Node {id} is not part of any patch."))?;
    Ok((row, v))
}

/// A face holding both mesh vertices.
fn face_with(m: &Mesh, t: &Topology, a: u32, b: u32) -> Option<usize> {
    let around = t.around(a as usize);
    let pick = |ext: bool| around.iter().map(|h| h.0 as usize).find(|&f| m.faces[f].ext == ext && m.faces[f].v.contains(&b));
    pick(false).or_else(|| pick(true))
}

/// The shortest line along the surface from `a` (on face `fa`) to `b` (on face `fb`).
fn shortest(m: &Mesh, t: &Topology, (a, fa): (V3, usize), (b, fb): (V3, usize)) -> Result<Vec<Piece>, String> {
    let from = geodesic::Source::point(fa, a);
    // The cut-off grows until the far end is reached, so short links on big surfaces stay cheap.
    let mut cutoff = 1.5 * dist(a, b) + 0.05 * t.size;
    loop {
        let field = geodesic::solve(m, t, &from, cutoff)?;
        let path = field.path(m, fb, b);
        if path.len() >= 2 {
            let mut out = Vec::new();
            for w in path.windows(2) {
                if dist(w[0].0, w[1].0) > 1e-10 * t.size {
                    out.push(Piece { face: locate::face_of(m, w[0].0, w[1].0, w[1].1), a: w[0].0, b: w[1].0 });
                }
            }
            return Ok(out);
        }
        if cutoff > 1e3 * t.size {
            return Err("those two places are on parts of the surface that are not joined".into());
        }
        cutoff *= 4.0;
    }
}

/// Where a typed curve point lies on the surface; `previous` picks the layer when several share its X, Y.
fn place(m: &Mesh, point: &CurvePoint, previous: Option<f64>) -> Result<locate::Spot, String> {
    if let Some(z) = point.z {
        return Ok(locate::nearest(m, [point.x, point.y, z]));
    }
    let layers = locate::layers(m, point.x, point.y);
    let real: Vec<_> = layers.iter().filter(|l| !l.ext).collect();
    let pool: Vec<_> = if real.is_empty() { layers.iter().collect() } else { real };
    match (pool.as_slice(), previous) {
        ([], _) => Err(format!("Curve point ({}, {}) is not over the surface.", point.x, point.y)),
        ([only], _) => Ok(only.spot),
        (many, Some(z)) => Ok(many.iter().min_by(|a, b| (a.spot.p[2] - z).abs().total_cmp(&(b.spot.p[2] - z).abs())).map(|l| l.spot).unwrap_or(many[0].spot)),
        (_, None) => Err(format!("Two layers of surface are over ({}, {}). Give that curve point a Z.", point.x, point.y)),
    }
}

/// Segments where the surface meets the plane `p[axis] = value`, each walked with increasing coordinate on its left.
fn cut(m: &Mesh, axis: usize, value: f64, strict: bool) -> Vec<Piece> {
    let above: Vec<bool> = m.verts.iter().map(|p| if strict { p[axis] > value } else { p[axis] >= value }).collect();
    let mut out = Vec::new();
    for (f, face) in m.faces.iter().enumerate() {
        let mut ends = Vec::new();
        for k in 0..3 {
            let (i, j) = (face.v[k], face.v[(k + 1) % 3]);
            if above[i as usize] == above[j as usize] {
                continue;
            }
            // Always interpolated from the same end, so the two faces on an edge agree to the last bit.
            let (i, j) = (i.min(j), i.max(j));
            let (a, b) = (m.verts[i as usize], m.verts[j as usize]);
            ends.push(lerp(a, b, ((value - a[axis]) / (b[axis] - a[axis])).clamp(0.0, 1.0)));
        }
        if let [a, b] = ends[..] {
            let n = m.normal(f);
            let mut e = [0.0; 3];
            e[axis] = 1.0;
            let left = cross(n, sub(b, a));
            let (a, b) = if dot(left, e) >= 0.0 { (a, b) } else { (b, a) };
            if dist(a, b) > 0.0 {
                out.push(Piece { face: f, a, b });
            }
        }
    }
    out
}

/// Join loose segments into runs, end to start; a run stops where three or more segments meet. `directed` keeps
/// each segment's own direction.
pub fn chain(pieces: &[Piece], eps: f64, directed: bool) -> Vec<Vec<Piece>> {
    let cell = |p: V3| p.map(|x| (x / (4.0 * eps)).round() as i64);
    let mut points: Vec<V3> = Vec::new();
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    let mut id = |p: V3| {
        let c = cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                        if let Some(&i) = list.iter().find(|&&i| dist(points[i], p) <= eps) {
                            return i;
                        }
                    }
                }
            }
        }
        points.push(p);
        grid.entry(c).or_default().push(points.len() - 1);
        points.len() - 1
    };
    let mut list: Vec<(usize, usize, Piece)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for &p in pieces {
        let (i, j) = (id(p.a), id(p.b));
        // A segment along a mesh edge arrives once from each face.
        if i != j && seen.insert((i.min(j), i.max(j))) {
            list.push((i, j, p));
        }
    }
    let mut at: HashMap<usize, Vec<usize>> = HashMap::new();
    for (k, &(i, j, _)) in list.iter().enumerate() {
        at.entry(i).or_default().push(k);
        at.entry(j).or_default().push(k);
    }
    let flipped = |p: Piece| Piece { face: p.face, a: p.b, b: p.a };
    let mut used = vec![false; list.len()];
    let mut runs = Vec::new();
    // Runs that start at an end or a junction first, then closed loops.
    for pass in 0..2 {
        for k in 0..list.len() {
            let (i, j, _) = list[k];
            let start = if pass == 1 || at[&i].len() != 2 {
                i
            } else if !directed && at[&j].len() != 2 {
                j
            } else {
                continue;
            };
            if used[k] {
                continue;
            }
            let mut run = Vec::new();
            let (mut k, mut from) = (k, start);
            loop {
                used[k] = true;
                let (i, j, p) = list[k];
                let (piece, to) = if i == from { (p, j) } else { (flipped(p), i) };
                run.push(piece);
                let next = at[&to].iter().copied().find(|&n| !used[n]);
                match next {
                    Some(n) if at[&to].len() == 2 => (k, from) = (n, to),
                    _ => break,
                }
            }
            runs.push(run);
        }
    }
    runs
}

/// The exact direction in which the patch edge from node `a` to node `b` leaves `a`, when that edge is curved.
fn leaving(project: &Project, a: &str, b: &str) -> Option<V3> {
    project.edge_shape(a, b)?;
    let (curve, flip) = check::edge_curve(project, a, b, project.node(a)?.pos()?, project.node(b)?.pos()?).ok()?;
    let edge = Reversible { curve, flip };
    Some(unit(one_sided(|s| edge.eval(s), 0.0, 1.0)))
}

/// Carry straight on from the end `q` of a line that arrived from direction `back` (`exact`: its true tangent
/// there), face by face, to the edge of the mesh.
fn trace(m: &Mesh, t: &Topology, face: usize, q: V3, back: V3, mut exact: Option<V3>) -> Vec<Piece> {
    let mut out = Vec::new();
    let (mut face, mut q, mut back) = (face, q, back);
    let tiny = 1e-9 * t.size;
    for _ in 0..(2 * m.faces.len() + 8) {
        let Some((g, dir)) = geodesic::straight_on(m, t, face, q, back, exact.take()) else { break };
        let v = m.faces[g].v.map(|i| m.verts[i as usize]);
        let n = m.normal(g);
        let mut reach = f64::INFINITY;
        for k in 0..3 {
            let (a, b) = (v[k], v[(k + 1) % 3]);
            let inward = unit(cross(n, sub(b, a)));
            let toward = dot(dir, inward);
            if toward < -1e-12 {
                reach = reach.min(dot(sub(q, a), inward).max(0.0) / -toward);
            }
        }
        if !reach.is_finite() || reach <= tiny {
            break;
        }
        let mut end = add(q, scale(dir, reach));
        // Land exactly on a corner when the ray all but passes through it.
        if let Some(&c) = v.iter().find(|&&c| dist(c, end) <= 1e-7 * t.size) {
            end = c;
        }
        out.push(Piece { face: g, a: q, b: end });
        (face, q, back) = (g, end, scale(dir, -1.0));
    }
    out
}

/// Add the continuations at both open ends of each run. `ends` are the exact tangents into the line at its first
/// and last point, where known.
fn extend(m: &Mesh, t: &Topology, runs: Vec<Vec<Piece>>, ends: [Option<V3>; 2]) -> (Vec<Piece>, Vec<bool>) {
    let mut pieces = Vec::new();
    let mut flags = Vec::new();
    for run in runs {
        let (Some(&first), Some(&last)) = (run.first(), run.last()) else { continue };
        let closed = run.len() > 2 && dist(first.a, last.b) <= 1e-8 * t.size;
        let (before, after) = if closed {
            (Vec::new(), Vec::new())
        } else {
            (trace(m, t, first.face, first.a, unit(sub(first.b, first.a)), ends[0]), trace(m, t, last.face, last.b, unit(sub(last.a, last.b)), ends[1]))
        };
        for p in before.into_iter().rev() {
            pieces.push(Piece { face: p.face, a: p.b, b: p.a });
            flags.push(true);
        }
        flags.extend(std::iter::repeat_n(false, run.len()));
        pieces.extend(run);
        flags.extend(std::iter::repeat_n(true, after.len()));
        pieces.extend(after);
    }
    (pieces, flags)
}

/// Lay `source` onto the mesh. `carry_on` continues the open ends of node lines and curves straight on.
pub fn build(project: &Project, m: &Mesh, t: &Topology, source: &Source, carry_on: bool) -> Result<Built, String> {
    let mut notes = Vec::new();
    let mut ends = [None, None];
    let runs: Vec<Vec<Piece>> = match source {
        Source::Node { id } => {
            let (_, v) = node_vertex(project, m, id)?;
            let p = m.verts[v as usize];
            let face = t.around(v as usize).iter().map(|h| h.0 as usize).find(|&f| !m.faces[f].ext).ok_or_else(|| format!("Node {id} is not part of any patch."))?;
            return Ok(Built { source: geodesic::Source::point(face, p), extension: vec![false], notes });
        }
        Source::Path { nodes } => {
            if nodes.len() < 2 {
                return Err("A line needs at least two nodes.".into());
            }
            let mut run: Vec<Piece> = Vec::new();
            for w in nodes.windows(2) {
                if w[0] == w[1] {
                    return Err(format!("The line names node {} twice in a row.", w[0]));
                }
                let (ra, va) = node_vertex(project, m, &w[0])?;
                let (rb, vb) = node_vertex(project, m, &w[1])?;
                if let Some(along) = m.edge_run(ra, rb) {
                    for s in along.windows(2) {
                        let face = face_with(m, t, s[0], s[1]).ok_or("a patch edge has lost its faces")?;
                        run.push(Piece { face, a: m.verts[s[0] as usize], b: m.verts[s[1] as usize] });
                    }
                } else {
                    let at = |v: u32| (m.verts[v as usize], t.around(v as usize)[0].0 as usize);
                    let path = shortest(m, t, at(va), at(vb)).map_err(|e| format!("No line from node {} to node {}: {e}.", w[0], w[1]))?;
                    notes.push(format!("{} to {} is not a patch edge: the shortest line along the surface is used.", w[0], w[1]));
                    run.extend(path);
                }
            }
            let n = nodes.len();
            ends = [leaving(project, &nodes[0], &nodes[1]), leaving(project, &nodes[n - 1], &nodes[n - 2])];
            vec![run]
        }
        Source::Curve { id } => {
            let curve = project.curves.iter().find(|c| &c.id == id).ok_or("That curve no longer exists.")?;
            if curve.points.len() < 2 {
                return Err(format!("Curve {} needs at least two points.", curve.name));
            }
            let mut spots = Vec::new();
            let mut previous = None;
            for point in &curve.points {
                let spot = place(m, point, previous)?;
                previous = Some(spot.p[2]);
                spots.push(spot);
            }
            let mut run = Vec::new();
            for w in spots.windows(2) {
                if dist(w[0].p, w[1].p) > 1e-9 * t.size {
                    run.extend(shortest(m, t, (w[0].p, w[0].face), (w[1].p, w[1].face)).map_err(|e| format!("Curve {} cannot be followed: {e}.", curve.name))?);
                }
            }
            vec![run]
        }
        Source::Cut { axis, value } => {
            let axis = usize::from(*axis).min(2);
            let name = ["X", "Y", "Z"][axis];
            if !value.is_finite() {
                return Err(format!("Give the {name} value of the cut."));
            }
            let mut found = cut(m, axis, *value, false);
            if found.is_empty() {
                found = cut(m, axis, *value, true);
            }
            if found.is_empty() {
                return Err(format!("The surface does not reach {name} = {value}."));
            }
            let runs = chain(&found, 1e-9 * t.size, true);
            let pieces: Vec<Piece> = runs.into_iter().flatten().collect();
            let n = pieces.len();
            // A cut already runs the whole width of the surface and its continuation.
            let extension = pieces.iter().map(|p| m.faces[p.face].ext).take(n).collect();
            return Ok(Built { source: geodesic::Source { pieces }, extension, notes });
        }
    };
    if runs.iter().all(|r| r.is_empty()) {
        return Err("That line has no length.".into());
    }
    let (pieces, extension) = if carry_on {
        extend(m, t, runs, ends)
    } else {
        let pieces: Vec<Piece> = runs.into_iter().flatten().collect();
        let n = pieces.len();
        (pieces, vec![false; n])
    };
    Ok(Built { source: geodesic::Source { pieces }, extension, notes })
}
