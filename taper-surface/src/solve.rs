//! Points of interest: build the surface, solve each point on it, then refine the mesh where the answer lives
//! until the answer stops moving.

use crate::check::{self, Issue};
use crate::locate::{self, Spot};
use crate::mesh::{clamp_uv, Mesh, Options};
use crate::offset::{best_fit, crossings, Level, Meeting, Surface};
use crate::project::{Method, Offset, Point, Project, RowSpec};
use crate::v3::*;
use serde::Serialize;

/// Largest mesh the accuracy refinement may grow to.
const MAX_REFINED: usize = 90_000;
const ROUNDS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Extrapolated,
    /// Three offsets that do not meet in one place.
    Disagree,
    None,
    /// The model has errors.
    Blocked,
}

/// A point on the exact surface.
#[derive(Clone, Debug, Serialize)]
pub struct Place {
    pub xyz: V3,
    pub normal: V3,
    pub patch: String,
    /// Angle between the surface and the XY plane, degrees.
    pub slope: f64,
    /// How far past the surface edge; 0 on the surface.
    pub outside: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct OffsetReport {
    pub wanted: f64,
    /// Distance along the surface from the source to the solved point.
    pub distance: Option<f64>,
    /// The shortest line from the source to the point.
    pub path: Vec<V3>,
    /// The offset line itself.
    pub line: Vec<Vec<V3>>,
    pub source: Vec<Vec<V3>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RowPoint {
    /// Distance along the offset line from its start.
    pub along: f64,
    pub at: Place,
}

#[derive(Clone, Debug, Serialize)]
pub struct Solved {
    pub id: String,
    pub status: Status,
    /// Plain sentences for the user, most important first.
    pub messages: Vec<String>,
    pub at: Option<Place>,
    /// Other places that satisfy the same definition.
    pub candidates: Vec<V3>,
    pub offsets: Vec<OffsetReport>,
    /// Largest gap between the pairwise crossings of three offsets.
    pub spread: Option<f64>,
    /// How much the position moved in the last mesh refinement.
    pub error: Option<f64>,
    pub accurate: bool,
    pub row: Vec<RowPoint>,
    /// Length of the offset line a row lies on.
    pub row_length: Option<f64>,
}

impl Solved {
    fn new(id: &str) -> Self {
        Self { id: id.into(), status: Status::Ok, messages: Vec::new(), at: None, candidates: Vec::new(), offsets: Vec::new(), spread: None, error: None, accurate: true, row: Vec::new(), row_length: None }
    }
    fn failed(id: &str, why: impl Into<String>) -> Self {
        let mut s = Self::new(id);
        s.status = Status::None;
        s.messages.push(why.into());
        s
    }
    fn positions(&self) -> Vec<V3> {
        self.at.iter().map(|p| p.xyz).chain(self.row.iter().map(|r| r.at.xyz)).collect()
    }
}

/// One attempt on one mesh, with what the refinement needs.
struct Attempt {
    solved: Solved,
    /// Places the answer depends on.
    focus: Vec<(V3, V3)>,
}

fn options(project: &Project) -> Options {
    let margin = if project.settings.extrapolate { project.settings.margin.max(0.0) } else { 0.0 };
    Options { margin, ..Options::default() }
}

pub fn surface(project: &Project) -> Result<Surface, String> {
    Ok(Surface::new(Mesh::build(project, options(project))?))
}

/// The exact surface point for a place on the mesh.
pub fn place(project: &Project, s: &Surface, spot: &Spot) -> Place {
    let face = &s.mesh.faces[spot.face];
    let geo = &s.mesh.geos[face.geo as usize];
    let uv = s.mesh.uv(spot.face, spot.bary);
    place_at(project, s, spot, geo.eval(uv[0], uv[1]), uv)
}

fn place_at(project: &Project, s: &Surface, spot: &Spot, xyz: V3, uv: [f64; 2]) -> Place {
    let g = s.mesh.faces[spot.face].geo as usize;
    let (du, dv) = s.mesh.geos[g].tangents(uv[0], uv[1]);
    let mut normal = unit(cross(du, dv));
    if dot(normal, s.mesh.normal(spot.face)) < 0.0 {
        normal = scale(normal, -1.0);
    }
    Place {
        xyz,
        normal,
        patch: project.patches.get(s.mesh.geo_patch[g]).map(|p| p.id.clone()).unwrap_or_default(),
        slope: normal[2].abs().min(1.0).acos().to_degrees(),
        outside: locate::outside(&s.mesh, &s.rim, spot),
    }
}

fn spot(s: &Surface, m: Meeting) -> Spot {
    locate::closest(&s.mesh, m.face, m.p)
}

fn allowed(project: &Project) -> f64 {
    let o = options(project);
    o.margin * 1.02 + 1e-6
}

fn flag_place(solved: &mut Solved, project: &Project, at: &Place) {
    if at.outside > 1e-6 {
        if solved.status == Status::Ok {
            solved.status = Status::Extrapolated;
        }
        solved.messages.push(format!("Past the surface edge by {:.4} {}: the edge patch is continued at its own slope.", at.outside, project.unit.name()));
    }
}

/// Offset reports for the solved point, and the places they depend on.
fn reports(s: &Surface, levels: &[Level], at: Option<&Spot>, solved: &mut Solved, focus: &mut Vec<(V3, V3)>) {
    for (k, l) in levels.iter().enumerate() {
        let mut r = OffsetReport { wanted: l.want, source: l.built.polylines(false), ..Default::default() };
        r.line = l.runs(s, 2, false).into_iter().filter_map(|run| Some(std::iter::once(run.first()?.a).chain(run.iter().map(|p| p.b)).collect())).collect();
        solved.messages.extend(l.built.notes.iter().cloned());
        if let Some(at) = at {
            let path = l.path(s, at.face, at.p);
            r.distance = l.field.sample(&s.mesh, at.face, at.p).map(|x| x.d);
            if let Some(&foot) = path.first() {
                if l.built.on_extension(foot, 1e-6 * s.size()) {
                    solved.messages.push(format!("Offset {} is measured from its line carried on past its end.", k + 1));
                } else if l.from_end(s, &path) {
                    solved.messages.push(format!("Offset {} is measured from the end of its line.", k + 1));
                }
            }
            focus.extend(path.windows(2).map(|w| (w[0], w[1])));
            focus.push((at.p, at.p));
            r.path = path;
        }
        focus.extend(l.built.source.pieces.iter().map(|p| (p.a, p.b)));
        solved.offsets.push(r);
    }
}

fn offsets_point(project: &Project, s: &Surface, id: &str, offsets: &[Offset], near: Option<V3>) -> Attempt {
    let mut focus = Vec::new();
    if !(2..=3).contains(&offsets.len()) {
        return Attempt { solved: Solved::failed(id, "A point needs two or three offsets."), focus };
    }
    let mut levels = Vec::new();
    for (k, o) in offsets.iter().enumerate() {
        match Level::new(project, s, o) {
            Ok(l) => levels.push(l),
            Err(e) => return Attempt { solved: Solved::failed(id, format!("Offset {}: {e}", k + 1)), focus },
        }
    }
    let limit = allowed(project);
    let inside = |m: &Meeting| locate::outside(&s.mesh, &s.rim, &spot(s, *m)) <= limit;
    let pairs: &[(usize, usize)] = if levels.len() == 2 { &[(0, 1)] } else { &[(0, 1), (0, 2), (1, 2)] };
    let mut lists = Vec::new();
    let mut why = Vec::new();
    for &(i, j) in pairs {
        let (found, alongside) = crossings(s, &levels[i], &levels[j]);
        let found: Vec<Meeting> = found.into_iter().filter(inside).collect();
        if found.is_empty() {
            why.push(if alongside {
                format!("Offsets {} and {} run alongside each other, so they fix no point.", i + 1, j + 1)
            } else {
                format!("Offsets {} and {} do not cross on this surface{}.", i + 1, j + 1, if project.settings.extrapolate { " or its allowed continuation" } else { "" })
            });
        }
        lists.push(found);
    }
    let mut solved = Solved::new(id);
    // Candidates with the gap between pairwise crossings.
    let mut options: Vec<(Meeting, f64)> = Vec::new();
    if why.is_empty() {
        if levels.len() == 2 {
            options = lists[0].iter().map(|&m| (m, 0.0)).collect();
        } else {
            for &a in &lists[0] {
                let closest = |l: &[Meeting]| l.iter().copied().min_by(|x, y| dist(x.p, a.p).total_cmp(&dist(y.p, a.p))).unwrap_or(a);
                let (b, c) = (closest(&lists[1]), closest(&lists[2]));
                let gap = dist(a.p, b.p).max(dist(a.p, c.p)).max(dist(b.p, c.p));
                let centre = scale(add(add(a.p, b.p), c.p), 1.0 / 3.0);
                let n = locate::nearest(&s.mesh, centre);
                options.push((best_fit(s, &levels, Meeting { face: n.face, p: n.p }), gap));
            }
            // Crossings far apart in the three pairs are different places, not one poor fit.
            let least = options.iter().map(|o| o.1).fold(f64::INFINITY, f64::min);
            options.retain(|o| o.1 <= 4.0 * least + project.settings.tolerance);
        }
    }
    let chosen = match near {
        Some(n) => options.iter().min_by(|a, b| dist(a.0.p, n).total_cmp(&dist(b.0.p, n))).copied(),
        None => options.iter().min_by_key(|o| u8::from(s.mesh.faces[o.0.face].ext)).copied(),
    };
    let at = chosen.map(|(m, _)| spot(s, m));
    reports(s, &levels, at.as_ref(), &mut solved, &mut focus);
    let Some((meeting, gap)) = chosen else {
        solved.status = Status::None;
        why.append(&mut solved.messages);
        solved.messages = why;
        return Attempt { solved, focus };
    };
    let at = place(project, s, &spot(s, meeting));
    solved.candidates = options.iter().filter(|o| dist(o.0.p, meeting.p) > 1e-5 * s.size()).map(|o| o.0.p).collect();
    if !solved.candidates.is_empty() {
        solved.messages.insert(0, format!("{} places fit these offsets. Pick another if this is not the one.", solved.candidates.len() + 1));
    }
    flag_place(&mut solved, project, &at);
    if levels.len() == 3 {
        solved.spread = Some(gap);
        let limit = 0.005 * 25.4 / project.unit.mm();
        if gap > limit {
            solved.status = Status::Disagree;
            solved.messages.insert(0, format!("The three offsets do not meet: their crossings are {gap:.4} {u} apart. The point shown is the best fit.", u = project.unit.name()));
        }
    }
    solved.at = Some(at);
    Attempt { solved, focus }
}

/// Solve (u, v) so that the exact surface is over (x, y).
fn polish_xy(s: &Surface, at: &Spot, x: f64, y: f64) -> (V3, [f64; 2]) {
    let geo = &s.mesh.geos[s.mesh.faces[at.face].geo as usize];
    let mut uv = s.mesh.uv(at.face, at.bary);
    for _ in 0..30 {
        let p = geo.eval(uv[0], uv[1]);
        let (rx, ry) = (p[0] - x, p[1] - y);
        let (du, dv) = geo.tangents(uv[0], uv[1]);
        let det = du[0] * dv[1] - du[1] * dv[0];
        if rx.hypot(ry) <= 1e-11 * s.size() || det.abs() < 1e-12 * norm(du) * norm(dv) {
            break;
        }
        uv = [uv[0] - (rx * dv[1] - ry * dv[0]) / det, uv[1] - (du[0] * ry - du[1] * rx) / det];
        if !s.mesh.faces[at.face].ext {
            let c = clamp_uv(geo, uv[0], uv[1]);
            uv = [c.0, c.1];
        }
    }
    (geo.eval(uv[0], uv[1]), uv)
}

fn xy_point(project: &Project, s: &Surface, id: &str, x: f64, y: f64, z_near: Option<f64>) -> Solved {
    if !x.is_finite() || !y.is_finite() {
        return Solved::failed(id, "Give both X and Y.");
    }
    let limit = allowed(project);
    let found: Vec<(Spot, bool)> = locate::layers(&s.mesh, x, y).into_iter().filter(|l| locate::outside(&s.mesh, &s.rim, &l.spot) <= limit).map(|l| (l.spot, l.ext)).collect();
    let real: Vec<&(Spot, bool)> = found.iter().filter(|f| !f.1).collect();
    let chosen = match z_near {
        Some(z) => found.iter().min_by(|a, b| (a.0.p[2] - z).abs().total_cmp(&(b.0.p[2] - z).abs())),
        None => real.first().copied().or_else(|| found.iter().min_by(|a, b| locate::outside(&s.mesh, &s.rim, &a.0).total_cmp(&locate::outside(&s.mesh, &s.rim, &b.0)))),
    };
    let Some(&(at, _)) = chosen else {
        return Solved::failed(id, format!("There is no surface over X {x}, Y {y}{}.", if project.settings.extrapolate { ", even continued past its edge" } else { "" }));
    };
    let mut solved = Solved::new(id);
    let (xyz, uv) = polish_xy(s, &at, x, y);
    let here = place_at(project, s, &at, xyz, uv);
    let others = if real.is_empty() { found.iter().collect() } else { real };
    solved.candidates = others.iter().filter(|o| (o.0.p[2] - at.p[2]).abs() > 1e-5 * s.size()).map(|o| o.0.p).collect();
    if !solved.candidates.is_empty() {
        solved.messages.push(format!("{} layers of surface are over this X, Y. {}", solved.candidates.len() + 1, if z_near.is_some() { "The one nearest your Z is shown." } else { "The highest is shown; pick another layer or give a Z." }));
    }
    flag_place(&mut solved, project, &here);
    solved.at = Some(here);
    solved
}

/// Where along a row the points go.
fn stations(spec: &RowSpec, length: f64, closed: bool) -> Result<Vec<f64>, String> {
    let (a, b) = (spec.start_margin.max(0.0), spec.end_margin.max(0.0));
    let usable = length - a - b;
    if usable < -1e-9 {
        return Err(format!("The margins ({}) are longer than the offset line ({length:.4}).", a + b));
    }
    let usable = usable.max(0.0);
    let out: Vec<f64> = match spec.pitch {
        Some(p) if p.is_finite() && p > 0.0 => {
            if usable / p > 2000.0 {
                return Err("That spacing gives more than 2000 points.".into());
            }
            let n = (usable / p + 1e-6).floor() as usize;
            (0..=n).map(|i| a + i as f64 * p).filter(|&s| !closed || s < a + length - 1e-6).collect()
        }
        Some(_) => return Err("The spacing must be more than zero.".into()),
        None => match spec.count {
            0 => return Err("Give a spacing or a number of points.".into()),
            n if n > 2000 => return Err("A row is limited to 2000 points.".into()),
            1 => vec![a + 0.5 * usable],
            n => {
                let gaps = if closed && a + b == 0.0 { n } else { n - 1 };
                (0..n).map(|i| a + usable * f64::from(i) / f64::from(gaps)).collect()
            }
        },
    };
    Ok(out)
}

fn row_point(project: &Project, s: &Surface, id: &str, spec: &RowSpec) -> Attempt {
    let mut focus = Vec::new();
    let fail = |e: String| Attempt { solved: Solved::failed(id, e), focus: Vec::new() };
    let level = match Level::new(project, s, &spec.offset) {
        Ok(l) => l,
        Err(e) => return fail(e),
    };
    let on_source = !level.built.is_point() && level.want <= 1e-12 * s.size();
    // The part of the offset line on the real surface, alongside the source (not wrapping round its ends).
    let runs: Vec<Vec<crate::geodesic::Piece>> = if on_source {
        let pieces: Vec<_> = level.built.source.pieces.iter().zip(&level.built.extension).filter(|(p, &e)| !e && !s.mesh.faces[p.face].ext).map(|(p, _)| *p).collect();
        crate::source::chain(&pieces, 1e-7 * s.size(), false)
    } else {
        let open_ends = !spec.offset.extend && !level.built.is_point();
        let segments: Vec<_> = level
            .segments(s, 4, true)
            .into_iter()
            .filter(|p| !open_ends || !level.from_end(s, &level.path(s, p.face, mid(p.a, p.b))))
            .collect();
        crate::source::chain(&segments, 1e-7 * s.size(), false)
    };
    let length_of = |r: &[crate::geodesic::Piece]| r.iter().map(|p| dist(p.a, p.b)).sum::<f64>();
    let picked = match spec.near {
        Some(n) => runs.iter().min_by(|a, b| {
            let d = |r: &[crate::geodesic::Piece]| r.iter().map(|p| segment_distance(n, p.a, p.b)).fold(f64::INFINITY, f64::min);
            d(a).total_cmp(&d(b))
        }),
        None => runs.iter().max_by(|a, b| length_of(a).total_cmp(&length_of(b))),
    };
    let mut solved = Solved::new(id);
    reports(s, std::slice::from_ref(&level), None, &mut solved, &mut focus);
    let Some(run) = picked else {
        solved.status = Status::None;
        solved.messages.insert(0, "That offset line does not appear on the surface.".into());
        return Attempt { solved, focus };
    };
    let mut run = run.clone();
    let closed = run.len() > 2 && dist(run[0].a, run[run.len() - 1].b) <= 1e-6 * s.size();
    // Start at the end that matches the source's start, unless asked to reverse.
    let heading = match (level.built.source.pieces.first(), level.built.source.pieces.last()) {
        (Some(a), Some(b)) if !level.built.is_point() => sub(b.b, a.a),
        _ => [1.0, 1e-3, 1e-6],
    };
    let backwards = dot(sub(run[run.len() - 1].b, run[0].a), heading) < 0.0;
    if backwards != spec.reverse {
        run.reverse();
        for p in &mut run {
            std::mem::swap(&mut p.a, &mut p.b);
        }
    }
    // Arc length of each piece from its two chords through the mid point of the true line (Richardson).
    let lengths: Vec<f64> = run
        .iter()
        .map(|p| {
            let chord = dist(p.a, p.b);
            if on_source {
                return chord;
            }
            let m = level.project(s, p.face, mid(p.a, p.b));
            let two = dist(p.a, m) + dist(m, p.b);
            if two - chord < 0.05 * chord {
                two + (two - chord) / 3.0
            } else {
                chord
            }
        })
        .collect();
    let length: f64 = lengths.iter().sum();
    solved.row_length = Some(length);
    if runs.len() > 1 {
        solved.messages.insert(0, format!("This offset line is in {} separate pieces; the row is on one of them.", runs.len()));
    }
    let wanted = match stations(spec, length, closed) {
        Ok(w) => w,
        Err(e) => {
            solved.status = Status::None;
            solved.messages.insert(0, e);
            return Attempt { solved, focus };
        }
    };
    let (mut i, mut before) = (0, 0.0);
    for station in wanted {
        while i + 1 < run.len() && station > before + lengths[i] {
            before += lengths[i];
            i += 1;
        }
        let piece = run[i];
        let t = if lengths[i] > 0.0 { ((station - before) / lengths[i]).clamp(0.0, 1.0) } else { 0.0 };
        let mut p = lerp(piece.a, piece.b, t);
        if !on_source {
            p = level.project(s, piece.face, p);
        }
        let at = place(project, s, &locate::closest(&s.mesh, piece.face, p));
        focus.push((p, p));
        if !on_source {
            let path = level.path(s, piece.face, p);
            focus.extend(path.windows(2).map(|w| (w[0], w[1])));
        }
        solved.row.push(RowPoint { along: station, at });
    }
    focus.extend(run.iter().map(|p| (p.a, p.b)));
    if solved.row.is_empty() {
        solved.status = Status::None;
        solved.messages.insert(0, "No points fit on that line.".into());
    }
    Attempt { solved, focus }
}

fn attempt(project: &Project, s: &Surface, point: &Point, near: Option<V3>) -> Attempt {
    match &point.method {
        Method::Offsets { offsets, near: typed } => offsets_point(project, s, &point.id, offsets, near.or(*typed)),
        Method::Xy { x, y, z_near } => Attempt { solved: xy_point(project, s, &point.id, *x, *y, *z_near), focus: Vec::new() },
        Method::Row(spec) => {
            let mut spec = spec.clone();
            spec.near = near.or(spec.near);
            row_point(project, s, &point.id, &spec)
        }
    }
}

/// Faces close to the places an answer depends on, and curved enough for refining them to matter.
fn marked(s: &Surface, focus: &[(V3, V3)]) -> Vec<usize> {
    let flat = 1e-9 * s.size();
    (0..s.mesh.faces.len())
        .filter(|&f| {
            if s.mesh.sag(f) <= flat {
                return false;
            }
            let c = s.mesh.point(f, [1.0 / 3.0; 3]);
            let reach = 1.2 * s.longest_edge(f);
            focus.iter().any(|&(a, b)| segment_distance(c, a, b) <= reach)
        })
        .collect()
}

/// Solve one point on the base surface, refining until it holds still to the project tolerance.
pub fn point(project: &Project, base: &Surface, p: &Point) -> Solved {
    let mut now = attempt(project, base, p, None);
    // XY points are solved on the exact surface already.
    if matches!(p.method, Method::Xy { .. }) || now.solved.positions().is_empty() {
        return now.solved;
    }
    let tolerance = project.settings.tolerance.max(1e-9 * base.size());
    let mut mesh = base.mesh.clone();
    let mut error: Option<f64> = None;
    let mut candidates = marked(base, &now.focus);
    if candidates.is_empty() {
        // Flat where it matters: the mesh is the surface.
        now.solved.error = Some(0.0);
        return now.solved;
    }
    for _ in 0..ROUNDS {
        if mesh.faces.len() + 6 * candidates.len() > MAX_REFINED {
            break;
        }
        // Two bisections halve the triangle size.
        mesh.refine(&candidates);
        let again = marked(&Surface::new(mesh.clone()), &now.focus);
        mesh.refine(&again);
        let s = Surface::new(mesh.clone());
        let near = now.solved.at.as_ref().map(|a| a.xyz).or_else(|| match &p.method {
            Method::Row(r) => r.near.or_else(|| now.solved.row.get(now.solved.row.len() / 2).map(|x| x.at.xyz)),
            _ => None,
        });
        let next = attempt(project, &s, p, near);
        let (old, new) = (now.solved.positions(), next.solved.positions());
        if new.is_empty() {
            break;
        }
        let moved = if old.len() == new.len() { old.iter().zip(&new).map(|(a, b)| dist(*a, *b)).fold(0.0, f64::max) } else { f64::INFINITY };
        error = Some(moved);
        now = next;
        candidates = marked(&s, &now.focus);
        if moved <= tolerance || candidates.is_empty() {
            break;
        }
    }
    now.solved.error = error.filter(|e| e.is_finite());
    now.solved.accurate = error.is_some_and(|e| e <= tolerance);
    if !now.solved.accurate {
        let unit = project.unit.name();
        now.solved.messages.push(match now.solved.error {
            Some(e) => format!("Accuracy target not reached: the last refinement still moved the point {e:.5} {unit} (target {tolerance} {unit})."),
            None => "Accuracy could not be confirmed by refining the mesh.".into(),
        });
    }
    now.solved
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub issues: Vec<Issue>,
    pub points: Vec<Solved>,
}

/// A model with errors, or one that cannot be meshed, blocks every point.
pub fn prepare(project: &Project) -> (Vec<Issue>, Result<Surface, String>) {
    let issues = check::check(project);
    if check::has_errors(&issues) {
        let why = issues.iter().find(|i| i.severity == check::Severity::Error).map(|i| i.title.clone()).unwrap_or_default();
        return (issues, Err(format!("Fix the model first: {why}.")));
    }
    let built = surface(project);
    (issues, built)
}

pub fn blocked(id: &str, why: &str) -> Solved {
    let mut s = Solved::failed(id, why);
    s.status = Status::Blocked;
    s
}

pub fn project(p: &Project) -> Report {
    let (issues, built) = prepare(p);
    let points = p
        .points
        .iter()
        .map(|x| match &built {
            Ok(s) => point(p, s, x),
            Err(e) => blocked(&x.id, e),
        })
        .collect();
    Report { issues, points }
}
