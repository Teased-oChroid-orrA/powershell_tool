//! The request / reply interface of the front end. A request is `{"op": …}`; the reply is `{"ok": true, …}` or
//! `{"ok": false, "error": "…"}`. File dialogs and the window itself belong to the host.

use crate::check::{self, Fix, Issue};
use crate::io;
use crate::locate;
use crate::mesh::{Mesh, Options};
use crate::offset::Surface;
use crate::project::*;
use crate::revision;
use crate::solve::{self, Solved};
use crate::source;
use crate::v3::*;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Everything cached between requests. Nothing here is saved: the front end owns the project.
#[derive(Default)]
pub struct Session {
    geometry: String,
    base: Option<(Vec<Issue>, Result<Surface, String>)>,
    solved: HashMap<String, Solved>,
}

fn field<T: DeserializeOwned>(request: &Value, name: &str) -> Result<T, String> {
    serde_json::from_value(request.get(name).cloned().unwrap_or(Value::Null)).map_err(|e| format!("Bad request field {name}: {e}"))
}

fn geometry_key(p: &Project) -> String {
    serde_json::to_string(&(&p.nodes, &p.patches, &p.edges, &p.curves, &p.settings, p.unit)).unwrap_or_default()
}

/// A coarser mesh for drawing, with exact normals and the patch edges as polylines.
fn drawing(p: &Project) -> Result<Value, String> {
    let margin = if p.settings.extrapolate { p.settings.margin.max(0.0) } else { 0.0 };
    let m = Mesh::build(p, Options { divisions: 48.0, margin, max_faces: 9_000 })?;
    let rim = locate::rim(&m);
    let round = |x: f64| (x * 1e6).round() / 1e6;
    let (mut pos, mut nrm, mut ext, mut patch, mut out) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (f, face) in m.faces.iter().enumerate() {
        let geo = &m.geos[face.geo as usize];
        let flat = m.normal(f);
        for k in 0..3 {
            let v = m.verts[face.v[k] as usize];
            pos.extend(v.map(round));
            let (du, dv) = geo.tangents(face.uv[k][0], face.uv[k][1]);
            let mut n = unit(cross(du, dv));
            if norm(n) == 0.0 {
                n = flat;
            }
            if dot(n, flat) < 0.0 {
                n = scale(n, -1.0);
            }
            nrm.extend(n.map(round));
            let mut bary = [0.0; 3];
            bary[k] = 1.0;
            out.push(round(locate::outside(&m, &rim, &locate::Spot { face: f, bary, p: v })));
        }
        ext.push(u8::from(face.ext));
        patch.push(m.geo_patch[face.geo as usize]);
    }
    let mut edges = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let row = |id: &str| p.nodes.iter().position(|n| n.id == id);
    for q in &p.patches {
        for i in 0..q.nodes.len() {
            let (a, b) = (&q.nodes[i], &q.nodes[(i + 1) % q.nodes.len()]);
            let key = if a <= b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
            if !seen.insert(key) {
                continue;
            }
            if let (Some(ra), Some(rb)) = (row(a), row(b)) {
                if let Some(run) = m.edge_run(ra, rb) {
                    edges.push(json!({"a": a, "b": b, "points": run.iter().map(|&v| m.verts[v as usize].map(round)).collect::<Vec<_>>()}));
                }
            }
        }
    }
    Ok(json!({"pos": pos, "nrm": nrm, "outside": out, "ext": ext, "patch": patch, "edges": edges, "oneSided": m.one_sided}))
}

impl Session {
    fn base(&mut self, p: &Project) -> &(Vec<Issue>, Result<Surface, String>) {
        let key = geometry_key(p);
        if key != self.geometry || self.base.is_none() {
            self.geometry = key;
            self.base = None;
            self.solved.clear();
        }
        self.base.get_or_insert_with(|| solve::prepare(p))
    }

    /// Solve one point, reusing the answer while neither the geometry nor its definition changes.
    pub fn solve_point(&mut self, p: &Project, point: &Point) -> Solved {
        let key = serde_json::to_string(&point.method).unwrap_or_default();
        self.base(p);
        if let Some(s) = self.solved.get(&key) {
            let mut s = s.clone();
            s.id = point.id.clone();
            return s;
        }
        let s = match &self.base(p).1 {
            Ok(surface) => solve::point(p, surface, point),
            Err(why) => solve::blocked(&point.id, why),
        };
        if self.solved.len() > 2000 {
            self.solved.clear();
        }
        self.solved.insert(key, s.clone());
        s
    }

    /// Where a source runs, and what its two sides are called.
    fn describe_source(&mut self, p: &Project, offset: &Offset) -> Result<Value, String> {
        let surface = self.base(p).1.as_ref().map_err(Clone::clone)?;
        let built = source::build(p, &surface.mesh, &surface.topo, &offset.source, offset.extend)?;
        let core: Vec<_> = built.source.pieces.iter().zip(&built.extension).filter(|(_, &e)| !e).map(|(s, _)| *s).collect();
        let mut labels = Value::Null;
        if let (false, Some(piece)) = (built.is_point(), core.get(core.len() / 2).or_else(|| built.source.pieces.first())) {
            let left = cross(surface.mesh.normal(piece.face), unit(sub(piece.b, piece.a)));
            let axis = (0..3).max_by(|&a, &b| left[a].abs().total_cmp(&left[b].abs())).unwrap_or(0);
            let name = ["X", "Y", "Z"][axis];
            let (plus, minus) = if left[axis] >= 0.0 { (1, -1) } else { (-1, 1) };
            labels = json!([[plus, format!("toward +{name}")], [minus, format!("toward −{name}")]]);
        }
        Ok(json!({"lines": built.polylines(false), "sides": labels, "notes": built.notes}))
    }

    /// Height profile along a straight plan line: every sheet met at each station.
    fn section(&mut self, p: &Project, a: [f64; 2], b: [f64; 2]) -> Result<Value, String> {
        let surface = self.base(p).1.as_ref().map_err(Clone::clone)?;
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let samples: Vec<Value> = (0..=240)
            .map(|i| {
                let t = f64::from(i) / 240.0;
                let (x, y) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
                let all = locate::layers(&surface.mesh, x, y);
                let real = all.iter().any(|l| !l.ext);
                let sheets: Vec<Value> = all
                    .iter()
                    .filter(|l| !(real && l.ext))
                    .map(|l| json!({"z": solve::place(p, surface, &l.spot).xyz[2], "ext": l.ext, "patch": p.patches.get(surface.mesh.geo_patch[surface.mesh.faces[l.spot.face].geo as usize]).map(|q| q.id.clone())}))
                    .collect();
                json!({"s": t * length, "x": x, "y": y, "sheets": sheets})
            })
            .collect();
        Ok(json!({"length": length, "samples": samples}))
    }

    fn answer(&mut self, request: &Value) -> Result<Value, String> {
        let op: String = field(request, "op")?;
        let project = || field::<Project>(request, "project");
        Ok(match op.as_str() {
            "sample" => json!({"project": sample()}),
            "load" => {
                let p = project()?;
                let (issues, built) = self.base(&p);
                let issues = issues.clone();
                let failed = built.as_ref().err().cloned();
                let (surface, failed) = match failed {
                    None => match drawing(&p) {
                        Ok(d) => (d, None),
                        Err(e) => (Value::Null, Some(e)),
                    },
                    Some(e) => (Value::Null, Some(e)),
                };
                json!({"issues": issues, "surface": surface, "failed": failed})
            }
            "solve" => {
                let p = project()?;
                let point: Point = field(request, "point")?;
                json!({"result": self.solve_point(&p, &point)})
            }
            "source" => {
                let p = project()?;
                self.describe_source(&p, &field(request, "offset")?)?
            }
            "section" => {
                let p = project()?;
                self.section(&p, field(request, "a")?, field(request, "b")?)?
            }
            "fix" => {
                let mut p = project()?;
                match field::<Fix>(request, "fix")? {
                    Fix::Reorder { patch, nodes } => p.patches.get_mut(patch).ok_or("That patch is gone.")?.nodes = nodes,
                    Fix::DeleteNode { node } => {
                        if node >= p.nodes.len() {
                            return Err("That node is gone.".into());
                        }
                        p.nodes.remove(node);
                    }
                }
                json!({"project": p})
            }
            "import" => import(project()?, request)?,
            "curve" => {
                let mut errors = Vec::new();
                let points = io::parse_curve(&field::<String>(request, "text")?, &mut errors);
                json!({"points": points, "errors": errors})
            }
            "convert" => json!({"project": io::convert(&project()?, field(request, "unit")?)}),
            "export" => {
                let p = project()?;
                let solved: Vec<Solved> = p.points.iter().map(|x| self.solve_point(&p, x)).collect();
                json!({"csv": io::export_csv(&p, &solved, field::<Option<io::Export>>(request, "options")?.unwrap_or_default())})
            }
            "definitions" => {
                let p = project()?;
                json!({"definitions": p.points.iter().map(|x| io::definition(&p, x)).collect::<Vec<_>>()})
            }
            "format" => json!({"text": project()?.to_json()}),
            "parse" => json!({"project": Project::from_json(&field::<String>(request, "text")?)?}),
            "compare" => {
                let new = project()?;
                let old = Project::from_json(&field::<String>(request, "text")?)?;
                let solved: Vec<Solved> = new.points.iter().map(|x| self.solve_point(&new, x)).collect();
                json!({"comparison": revision::against(&old, &new, &solved)})
            }
            "check" => json!({"issues": check::check(&project()?)}),
            other => return Err(format!("Unknown request {other}.")),
        })
    }

    pub fn handle(&mut self, request: &str) -> String {
        let reply = serde_json::from_str::<Value>(request).map_err(|e| format!("Bad request: {e}")).and_then(|r| self.answer(&r));
        match reply {
            Ok(Value::Object(mut m)) => {
                m.insert("ok".into(), Value::Bool(true));
                Value::Object(m).to_string()
            }
            Ok(other) => json!({"ok": true, "value": other}).to_string(),
            Err(e) => json!({"ok": false, "error": e}).to_string(),
        }
    }
}

/// Pasted tables into the project: nothing changes unless every row reads.
fn import(mut p: Project, request: &Value) -> Result<Value, String> {
    let unit: Option<Unit> = field(request, "unit")?;
    let unit = unit.ok_or("Choose the units of the numbers being imported.")?;
    let replace = field::<String>(request, "mode")? != "merge";
    let mut errors = Vec::new();
    let nodes = io::parse_nodes(&field::<String>(request, "nodes")?, &mut errors);
    let patches = io::parse_patches(&field::<String>(request, "patches")?, &mut errors);
    let (n, m) = (nodes.len(), patches.len());
    if !errors.is_empty() || (n == 0 && m == 0) {
        return Ok(json!({"errors": errors, "nodes": n, "patches": m, "project": Value::Null, "issues": []}));
    }
    if replace {
        // The new numbers set the unit; what is kept (points, curves) is restated in it.
        p = io::convert(&p, unit);
        if !nodes.is_empty() {
            p.nodes = nodes;
            p.edges.clear();
        }
        if !patches.is_empty() {
            p.patches = patches;
        }
    } else {
        // Multiply, then divide: `x * (from / into)` turns 25.4 mm into 0.9999999999999999 in.
        let (from, into) = (unit.mm(), p.unit.mm());
        for mut node in nodes {
            for v in [&mut node.x, &mut node.y, &mut node.z] {
                *v = v.map(|x| x * from / into);
            }
            match p.nodes.iter_mut().find(|x| x.id == node.id) {
                Some(old) => *old = node,
                None => p.nodes.push(node),
            }
        }
        for patch in patches {
            match p.patches.iter_mut().find(|x| x.id == patch.id) {
                Some(old) => old.nodes = patch.nodes,
                None => p.patches.push(patch),
            }
        }
    }
    let issues = check::check(&p);
    Ok(json!({"errors": errors, "nodes": n, "patches": m, "project": p, "issues": issues}))
}

/// A tapered fitting 24 x 10 in with several tapers, one warped bay and two triangles.
pub fn sample() -> Project {
    let nodes = [
        ("101", 0.0, 0.0, 1.2), ("102", 7.0, 0.0, 0.95), ("103", 15.0, 0.0, 0.5), ("104", 24.0, 0.0, 0.35),
        ("201", 0.0, 4.0, 1.42), ("202", 7.0, 4.4, 1.16), ("203", 15.0, 5.0, 0.72), ("204", 24.0, 5.2, 0.43),
        ("301", 0.0, 10.0, 1.1), ("302", 7.0, 10.0, 0.9), ("303", 15.0, 9.4, 0.55), ("304", 24.0, 8.8, 0.3),
    ];
    let patches: [&[&str]; 7] = [&["101", "102", "202", "201"], &["102", "103", "203", "202"], &["103", "104", "204", "203"], &["201", "202", "302", "301"], &["202", "203", "303", "302"], &["203", "204", "304"], &["203", "304", "303"]];
    let line = |a: &str, b: &str| Source::Path { nodes: vec![a.into(), b.into()] };
    let offset = |source, distance, side| Offset { source, distance, side, extend: true };
    let point = |id: &str, name: &str, method| Point { id: id.into(), name: name.into(), show: true, method };
    Project {
        schema: SCHEMA,
        name: "Sample tapered fitting".into(),
        revision: "A".into(),
        unit: Unit::In,
        nodes: nodes.iter().map(|&(i, x, y, z)| Node::new(i, x, y, z)).collect(),
        patches: patches.iter().enumerate().map(|(i, n)| Patch { id: format!("P{}", i + 1), nodes: n.iter().map(|s| s.to_string()).collect(), rule: Rule::Ruled }).collect(),
        edges: Vec::new(),
        curves: vec![Curve { id: "C1".into(), name: "Stiffener trace".into(), points: [(1.0, 8.6), (6.0, 7.0), (12.0, 6.9), (18.0, 7.8), (23.0, 7.4)].map(|(x, y)| CurvePoint { x, y, z: None }).to_vec() }],
        points: vec![
            point("PT1", "Pilot hole A", Method::Offsets { offsets: vec![offset(Source::Path { nodes: ["101", "102", "103", "104"].map(String::from).to_vec() }, 1.5, 1), offset(Source::Cut { axis: 0, value: 7.0 }, 2.0, 1)], near: None }),
            point("PT2", "Clip datum", Method::Offsets { offsets: vec![offset(Source::Node { id: "204".into() }, 5.0, 1), offset(Source::Curve { id: "C1".into() }, 1.25, -1)], near: None }),
            point("PT3", "Fastener row", Method::Row(RowSpec { offset: offset(line("301", "302"), 1.0, -1), pitch: Some(1.0), count: 0, start_margin: 0.5, end_margin: 0.5, reverse: false, near: None })),
            point("PT4", "Probe check", Method::Xy { x: 11.5, y: 2.25, z_near: None }),
        ],
        settings: Settings::default(),
    }
}
