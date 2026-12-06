//! Tables in and out: node / patch / curve import from CSV or an Excel paste, point export, unit conversion.

use crate::project::*;
use crate::solve::{Place, Solved, Status};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct RowError {
    /// "nodes", "patches" or "curve".
    pub table: &'static str,
    /// 1-based line of the pasted text.
    pub line: usize,
    pub message: String,
}

/// Non-empty lines as trimmed cells, with their line numbers. Tabs (Excel) win over commas and semicolons.
fn rows(text: &str) -> Vec<(usize, Vec<String>)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .map(|(i, l)| {
            let cells: Vec<&str> = if l.contains('\t') { l.split('\t').collect() } else { l.split([',', ';']).collect() };
            let mut cells: Vec<String> = cells.into_iter().map(|c| c.trim().trim_matches('"').trim().to_string()).collect();
            while cells.last().is_some_and(|c| c.is_empty()) {
                cells.pop();
            }
            (i + 1, cells)
        })
        .filter(|(_, c)| !c.is_empty())
        .collect()
}

fn number(cell: &str) -> Option<f64> {
    cell.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Drop a first row whose `at` cell is not a number: it is a header.
fn without_header(mut r: Vec<(usize, Vec<String>)>, at: usize) -> Vec<(usize, Vec<String>)> {
    if r.first().is_some_and(|(_, c)| c.get(at).is_some_and(|x| number(x).is_none() && x.chars().any(|ch| ch.is_alphabetic()))) {
        r.remove(0);
    }
    r
}

pub fn parse_nodes(text: &str, errors: &mut Vec<RowError>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    for (line, c) in without_header(rows(text), 1) {
        let mut fail = |message: String| errors.push(RowError { table: "nodes", line, message });
        if c.len() != 4 {
            fail(format!("Expected ID, X, Y, Z; found {} value{}.", c.len(), if c.len() == 1 { "" } else { "s" }));
            continue;
        }
        if c[0].is_empty() {
            fail("The node ID is empty.".into());
            continue;
        }
        if out.iter().any(|n| n.id == c[0]) {
            fail(format!("Node {} is listed twice.", c[0]));
            continue;
        }
        match (number(&c[1]), number(&c[2]), number(&c[3])) {
            (Some(x), Some(y), Some(z)) => out.push(Node::new(c[0].clone(), x, y, z)),
            _ => {
                let bad: Vec<&str> = ["X", "Y", "Z"].iter().zip(&c[1..]).filter(|(_, v)| number(v).is_none()).map(|(k, _)| *k).collect();
                fail(format!("{} of node {} is not a number.", bad.join(", "), c[0]));
            }
        }
    }
    out
}

pub fn parse_patches(text: &str, errors: &mut Vec<RowError>) -> Vec<Patch> {
    let mut out: Vec<Patch> = Vec::new();
    let mut list = rows(text);
    // A header names its node columns ("N1"); data rows name nodes that exist.
    if list.first().is_some_and(|(_, c)| c.get(1).is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "n1" | "node1" | "node 1" | "g1"))) {
        list.remove(0);
    }
    for (line, c) in list {
        let mut fail = |message: String| errors.push(RowError { table: "patches", line, message });
        let nodes: Vec<String> = c.iter().skip(1).filter(|v| !v.is_empty()).cloned().collect();
        if c[0].is_empty() || !(3..=4).contains(&nodes.len()) {
            fail("Expected a patch ID and 3 or 4 node IDs.".into());
        } else if out.iter().any(|p| p.id == c[0]) {
            fail(format!("Patch {} is listed twice.", c[0]));
        } else {
            out.push(Patch { id: c[0].clone(), nodes, rule: Rule::Ruled });
        }
    }
    out
}

pub fn parse_curve(text: &str, errors: &mut Vec<RowError>) -> Vec<CurvePoint> {
    let mut out = Vec::new();
    for (line, c) in without_header(rows(text), 0) {
        let x = c.first().and_then(|v| number(v));
        let y = c.get(1).and_then(|v| number(v));
        let z = c.get(2).map(|v| number(v));
        match (x, y, z) {
            (Some(x), Some(y), None) if c.len() == 2 => out.push(CurvePoint { x, y, z: None }),
            (Some(x), Some(y), Some(Some(z))) if c.len() == 3 => out.push(CurvePoint { x, y, z: Some(z) }),
            _ => errors.push(RowError { table: "curve", line, message: "Expected X, Y and optionally Z.".into() }),
        }
    }
    out
}

/// The same project measured in another unit.
pub fn convert(project: &Project, to: Unit) -> Project {
    let mut p = project.clone();
    let (from, into) = (project.unit.mm(), to.mm());
    if from == into {
        return p;
    }
    p.unit = to;
    // Multiply, then divide: `x * (from / into)` turns 25.4 mm into 0.9999999999999999 in.
    let scale = |x: f64| x * from / into;
    let v = |x: &mut f64| *x = scale(*x);
    let o = |x: &mut Option<f64>| {
        if let Some(x) = x {
            *x = scale(*x);
        }
    };
    let a = |x: &mut [f64; 3]| x.iter_mut().for_each(|x| *x = scale(*x));
    for n in &mut p.nodes {
        o(&mut n.x);
        o(&mut n.y);
        o(&mut n.z);
    }
    p.edges.iter_mut().flat_map(|e| e.through.iter_mut()).for_each(a);
    for c in &mut p.curves {
        for q in &mut c.points {
            v(&mut q.x);
            v(&mut q.y);
            o(&mut q.z);
        }
    }
    let offset = |f: &mut Offset| {
        f.distance = scale(f.distance);
        if let Source::Cut { value, .. } = &mut f.source {
            *value = scale(*value);
        }
    };
    for point in &mut p.points {
        match &mut point.method {
            Method::Offsets { offsets, near } => {
                offsets.iter_mut().for_each(offset);
                near.iter_mut().for_each(a);
            }
            Method::Xy { x, y, z_near } => {
                v(x);
                v(y);
                o(z_near);
            }
            Method::Row(r) => {
                offset(&mut r.offset);
                o(&mut r.pitch);
                v(&mut r.start_margin);
                v(&mut r.end_margin);
                r.near.iter_mut().for_each(a);
            }
        }
    }
    v(&mut p.settings.margin);
    v(&mut p.settings.tolerance);
    p
}

fn trimmed(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn offset_text(project: &Project, o: &Offset) -> String {
    let u = project.unit.name();
    let what = match &o.source {
        Source::Node { id } => return format!("{} {u} from node {id}", trimmed(o.distance)),
        Source::Path { nodes } => format!("line {}", nodes.join("–")),
        Source::Curve { id } => project.curves.iter().find(|c| &c.id == id).map(|c| c.name.clone()).unwrap_or_else(|| id.clone()),
        Source::Cut { axis, value } => format!("cut {} = {}", ["X", "Y", "Z"][usize::from(*axis).min(2)], trimmed(*value)),
    };
    if o.distance == 0.0 {
        format!("on {what}")
    } else {
        format!("{} {u} from {what}, {} side", trimmed(o.distance), if o.side < 0 { "right" } else { "left" })
    }
}

/// How a point is defined, in one line.
pub fn definition(project: &Project, point: &Point) -> String {
    match &point.method {
        Method::Offsets { offsets, .. } => offsets.iter().map(|o| offset_text(project, o)).collect::<Vec<_>>().join(" × "),
        Method::Xy { x, y, .. } => format!("at X {}, Y {}", trimmed(*x), trimmed(*y)),
        Method::Row(r) => {
            let spacing = match r.pitch {
                Some(p) => format!("every {} {}", trimmed(p), project.unit.name()),
                None => format!("{} points", r.count),
            };
            format!("row {spacing} on {}", offset_text(project, &r.offset))
        }
    }
}

pub fn status_text(s: Status) -> &'static str {
    match s {
        Status::Ok => "ON SURFACE",
        Status::Extrapolated => "EXTRAPOLATED",
        Status::Disagree => "OFFSETS DISAGREE",
        Status::None => "NO POINT",
        Status::Blocked => "MODEL ERRORS",
    }
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(default)]
pub struct Export {
    pub decimals: usize,
    pub normal: bool,
    pub definition: bool,
}

impl Default for Export {
    fn default() -> Self {
        Self { decimals: 4, normal: true, definition: true }
    }
}

/// A CSV cell: quoted when needed, and never read as a formula by a spreadsheet.
fn cell(text: &str) -> String {
    let guarded = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) && number(text).is_none() { format!("'{text}") } else { text.to_string() };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

/// One line per point (one per station for a row). Unsolved points keep empty coordinates, never zeros.
pub fn export_csv(project: &Project, solved: &[Solved], opt: Export) -> String {
    let u = project.unit.name();
    let d = opt.decimals.min(10);
    let mut head: Vec<String> = ["ID", "Name"].map(String::from).to_vec();
    head.extend([format!("X_{u}"), format!("Y_{u}"), format!("Z_{u}"), "Status".into()]);
    if opt.normal {
        head.extend(["nx", "ny", "nz"].map(String::from));
    }
    if opt.definition {
        head.extend(["Patch".into(), "Taper_deg".into(), format!("Past_edge_{u}"), format!("Along_row_{u}"), format!("Refinement_change_{u}"), "Definition".into(), "Notes".into()]);
    }
    let mut out = head.join(",") + "\r\n";
    for point in &project.points {
        let Some(s) = solved.iter().find(|s| s.id == point.id) else { continue };
        let mut line = |id: String, at: Option<&Place>, along: Option<f64>| {
            let num = |v: Option<f64>, d: usize| v.map(|v| format!("{v:.d$}")).unwrap_or_default();
            let mut c = vec![cell(&id), cell(&point.name)];
            c.extend((0..3).map(|k| num(at.map(|a| a.xyz[k]), d)));
            c.push(status_text(s.status).into());
            if opt.normal {
                c.extend((0..3).map(|k| num(at.map(|a| a.normal[k]), 6)));
            }
            if opt.definition {
                let mut notes = s.messages.clone();
                if !s.accurate {
                    notes.push("accuracy target not reached".into());
                }
                c.push(cell(&at.map(|a| a.patch.clone()).unwrap_or_default()));
                c.push(num(at.map(|a| a.slope), 4));
                c.push(num(at.map(|a| a.outside), d));
                c.push(num(along, d));
                c.push(s.error.map(|e| format!("{e:.1e}")).unwrap_or_default());
                c.push(cell(&definition(project, point)));
                c.push(cell(&notes.join(" ")));
            }
            out += &(c.join(",") + "\r\n");
        };
        if s.row.is_empty() {
            line(point.id.clone(), s.at.as_ref(), None);
        } else {
            for (i, r) in s.row.iter().enumerate() {
                line(format!("{}.{}", point.id, i + 1), Some(&r.at), Some(r.along));
            }
        }
    }
    out
}
