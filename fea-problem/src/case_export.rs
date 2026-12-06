//! A case set as files: a text report, CSV tables (extremes, envelope with the margins of safety, probe, section profile) and
//! ParaView `.vtu` files per result and for the envelope. Pure text; the caller writes it. Every number is in the problem's own
//! unit system (`Problem::units`), the column headers name the unit and nothing is converted; the CSV files carry full
//! precision, the report rounds for reading. Results, nodes and elements are numbered from 1, as the editor shows them.

use crate::case_set::{element_means, CaseSet, Data, Envelope, EntryKind, Method};
use crate::margin::{Margins, Strength, MARGIN_SHOWN_MAX};
use crate::probe::{line_probes, Probe};
use crate::section::{Plane, Section};
use crate::solve::{result_vtu, Field};
use fea_core::locate::Locator;
use fea_core::vtu::{self, Field as VtkField};
use fea_core::Mesh;
use std::fmt::Write;

/// The fields the extremes table, the envelope and the section profile carry.
pub const EXPORT_FIELDS: [Field; 4] = [Field::VonMises, Field::MaxPrincipal, Field::MinPrincipal, Field::Displacement];

/// A straight line to read every result along: `samples` points from `from` to `to`, both ends included.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineSpec {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub samples: usize,
}

/// What besides the cases the files describe.
#[derive(Debug, Default, Clone, Copy)]
pub struct ExportRequest<'a> {
    /// A probe on the shared mesh: `probe.csv` and a table in the report.
    pub probe: Option<&'a Probe>,
    /// The section profile: `profile.csv` and the extremes along the line in the report.
    pub line: Option<LineSpec>,
    /// The cut plane of a solid: its position and the cut's area in the report.
    pub section: Option<Plane>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportFile {
    /// A bare file name, to be written into one folder.
    pub name: String,
    pub text: String,
}

/// A column-name form of a field.
fn key(f: Field) -> &'static str {
    match f {
        Field::VonMises => "von_mises",
        Field::Displacement => "displacement",
        Field::Ux => "ux",
        Field::Uy => "uy",
        Field::Uz => "uz",
        Field::Sxx => "sxx",
        Field::Syy => "syy",
        Field::Szz => "szz",
        Field::Sxy => "sxy",
        Field::MaxPrincipal => "max_principal",
        Field::MinPrincipal => "min_principal",
        Field::EqStrain => "equivalent_strain",
        Field::MaxPrincipalStrain => "max_principal_strain",
        Field::MinPrincipalStrain => "min_principal_strain",
        Field::Temperature => "temperature",
        Field::PlasticStrain => "plastic_strain",
    }
}

fn strength_key(s: Strength) -> &'static str {
    match s {
        Strength::Yield => "yield",
        Strength::Ultimate => "ftu",
        Strength::ShearUltimate => "fsu",
        Strength::BearingUltimate => "fbru",
    }
}

/// A full-precision number, empty where there is none (outside the model, or an unloaded node's margin).
fn num(v: f64) -> String {
    if v.is_finite() {
        format!("{v:e}")
    } else {
        String::new()
    }
}

/// A text cell: quoted when it needs to be, and a leading `= + - @` neutralised so a spreadsheet does not run a case name from
/// someone else's model file as a formula.
fn cell(t: &str) -> String {
    let t = if t.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{t}") } else { t.to_string() };
    if t.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", t.replace('"', "\"\""))
    } else {
        t
    }
}

fn row(out: &mut String, cells: Vec<String>) {
    out.push_str(&cells.join(","));
    out.push('\n');
}

/// A number for the report: six significant digits.
fn short(v: f64) -> String {
    if !v.is_finite() {
        "-".into()
    } else if v == 0.0 || (1e-3..1e6).contains(&v.abs()) {
        let mag = if v == 0.0 { 0 } else { v.abs().log10().floor() as i32 };
        format!("{v:.*}", (5 - mag).clamp(0, 8) as usize)
    } else {
        format!("{v:.5e}")
    }
}

impl CaseSet {
    /// The unit of a field's values: the stress or length unit of the problem, nothing for a strain.
    pub fn field_unit(&self, f: Field) -> &'static str {
        let u = self.problem.units;
        match f {
            Field::VonMises | Field::Sxx | Field::Syy | Field::Szz | Field::Sxy | Field::MaxPrincipal | Field::MinPrincipal => u.stress(),
            Field::Displacement | Field::Ux | Field::Uy | Field::Uz => u.length(),
            Field::Temperature => u.temperature(),
            Field::EqStrain | Field::MaxPrincipalStrain | Field::MinPrincipalStrain | Field::PlasticStrain => "",
        }
    }

    fn column(&self, f: Field, suffix: &str) -> String {
        match self.field_unit(f) {
            "" => format!("{}{suffix}", key(f)),
            unit => format!("{}{suffix} [{unit}]", key(f)),
        }
    }

    fn axis_columns(&self, dim: usize, prefix: &str) -> Vec<String> {
        ["x", "y", "z"][..dim].iter().map(|a| format!("{prefix}{a} [{}]", self.problem.units.length())).collect()
    }

    fn kind_text(&self, i: usize) -> (&'static str, &'static str) {
        let kind = self.entry_kind_label(i);
        let method = match self.entries[i].data.as_ref().map(Data::method) {
            Ok(Method::Superposed) => "superposed",
            Ok(Method::Solved) => "solved",
            Err(_) => "failed",
        };
        (kind, method)
    }

    /// The mesh entry `i` was solved on (a superposed result lives on the shared one).
    fn entry_mesh(&self, i: usize) -> Option<&Mesh> {
        let data = self.entries.get(i)?.data.as_ref().ok()?;
        data.solved().map(|s| &s.model.mesh).or_else(|| self.mesh())
    }

    /// `extremes.csv`: the smallest and largest value of every exported field in every result, with node and position.
    pub fn extremes_csv(&self) -> Result<String, String> {
        let dim = self.mesh().ok_or("none of the load cases solved")?.dim();
        let mut head = vec!["result".to_string(), "name".into(), "kind".into(), "method".into(), "field".into(), "unit".into()];
        for end in ["min", "max"] {
            head.extend([end.to_string(), format!("{end}_node")]);
            head.extend(self.axis_columns(dim, &format!("{end}_")));
        }
        head.push("status".into());
        let mut out = String::new();
        row(&mut out, head);
        for f in EXPORT_FIELDS {
            for i in 0..self.entries.len() {
                let (kind, method) = self.kind_text(i);
                let mut cells = vec![(i + 1).to_string(), cell(&self.entries[i].name), kind.into(), method.into(), key(f).into(), self.field_unit(f).into()];
                // each result on its own mesh: the table needs no common one
                let extremes = self.node_values(i, f).and_then(|v| crate::case_set::extremes_of(&v, self.entry_mesh(i).ok_or("no mesh")?));
                match extremes {
                    Ok(e) => {
                        for (v, node, at) in [(e.min, e.min_node, e.min_at), (e.max, e.max_node, e.max_at)] {
                            cells.extend([num(v), (node + 1).to_string()]);
                            cells.extend(at[..dim].iter().map(|x| num(*x)));
                        }
                        cells.push("ok".into());
                    }
                    Err(why) => {
                        cells.extend(std::iter::repeat_with(String::new).take(2 * (2 + dim)));
                        cells.push(cell(&why));
                    }
                }
                row(&mut out, cells);
            }
        }
        Ok(out)
    }

    fn envelopes(&self) -> Result<Vec<Envelope>, String> {
        EXPORT_FIELDS.iter().map(|&f| self.envelope(f, &[])).collect()
    }

    /// The margins that can be worked out, and for each that cannot the reason.
    fn margin_checks(&self) -> Vec<(Strength, Result<Margins, String>)> {
        Strength::FIELD_CHECKS.iter().map(|&s| (s, self.margins(s, &[]))).collect()
    }

    /// `envelope.csv`: per node the largest and smallest value of every exported field over all solved results with the result
    /// that gives it, and the smallest margin of safety of every strength the materials give. An unloaded node has no margin
    /// (empty cells).
    pub fn envelope_csv(&self) -> Result<String, String> {
        let envs = self.envelopes()?;
        let margins: Vec<(Strength, Margins)> = self.margin_checks().into_iter().filter_map(|(s, m)| Some((s, m.ok()?))).collect();
        let mesh = self.mesh().ok_or("none of the load cases solved")?;
        let dim = mesh.dim();
        let mut head = vec!["node".to_string()];
        head.extend(self.axis_columns(dim, ""));
        for e in &envs {
            head.extend([self.column(e.field, "_max"), format!("{}_max_result", key(e.field)), self.column(e.field, "_min"), format!("{}_min_result", key(e.field))]);
        }
        for (s, _) in &margins {
            head.extend([format!("margin_{}", strength_key(*s)), format!("margin_{}_result", strength_key(*s))]);
        }
        let mut out = String::new();
        row(&mut out, head);
        for (k, x) in mesh.nodes.iter().enumerate() {
            let mut cells = vec![(k + 1).to_string()];
            cells.extend(x[..dim].iter().map(|v| num(*v)));
            for e in &envs {
                cells.extend([num(e.node_max[k]), (e.node_max_entry[k] + 1).to_string(), num(e.node_min[k]), (e.node_min_entry[k] + 1).to_string()]);
            }
            for (_, m) in &margins {
                let v = m.node_margin[k];
                cells.extend([num(v), if v.is_finite() { (m.node_entry[k] + 1).to_string() } else { String::new() }]);
            }
            row(&mut out, cells);
        }
        Ok(out)
    }

    /// `envelope-elements.csv`: the same per element (an element's value is the mean of its nodes), at the element's centroid
    /// (mean of its nodes).
    pub fn element_envelope_csv(&self) -> Result<String, String> {
        let envs = self.envelopes()?;
        let mesh = self.mesh().ok_or("none of the load cases solved")?;
        let dim = mesh.dim();
        let centres: Vec<Vec<f64>> = (0..3).map(|a| element_means(mesh, &mesh.nodes.iter().map(|p| p[a]).collect::<Vec<_>>())).collect();
        let mut head = vec!["element".to_string()];
        head.extend(self.axis_columns(dim, ""));
        for e in &envs {
            head.extend([self.column(e.field, "_max"), format!("{}_max_result", key(e.field)), self.column(e.field, "_min"), format!("{}_min_result", key(e.field))]);
        }
        let mut out = String::new();
        row(&mut out, head);
        for k in 0..mesh.n_elems() {
            let mut cells = vec![(k + 1).to_string()];
            cells.extend(centres[..dim].iter().map(|c| num(c[k])));
            for e in &envs {
                cells.extend([num(e.elem_max[k]), (e.elem_max_entry[k] + 1).to_string(), num(e.elem_min[k]), (e.elem_min_entry[k] + 1).to_string()]);
            }
            row(&mut out, cells);
        }
        Ok(out)
    }

    /// `probe.csv`: every field of every result at the probe.
    pub fn probe_csv(&self, probe: &Probe) -> Result<String, String> {
        let dim = self.mesh().ok_or("none of the load cases solved")?.dim();
        let mut head = vec!["result".to_string(), "name".into()];
        head.extend(self.axis_columns(dim, ""));
        head.extend(Field::ALL.iter().map(|&f| self.column(f, "")));
        head.push("status".into());
        let mut out = String::new();
        row(&mut out, head);
        for r in self.probe_table(probe, &Field::ALL) {
            let mut cells = vec![(r.entry + 1).to_string(), cell(&r.name)];
            cells.extend(probe.at[..dim].iter().map(|v| num(*v)));
            match &r.values {
                Ok(v) => {
                    cells.extend(v.iter().map(|x| num(*x)));
                    cells.push("ok".into());
                }
                Err(why) => {
                    cells.extend(std::iter::repeat_with(String::new).take(Field::ALL.len()));
                    cells.push(cell(why));
                }
            }
            row(&mut out, cells);
        }
        Ok(out)
    }

    /// The probes along `line` on the shared mesh: `(distance from the start, point, probe)`; `None` where the line is outside.
    fn along(&self, line: &LineSpec) -> Result<Vec<(f64, [f64; 3], Option<Probe>)>, String> {
        let first = self.entries.iter().find_map(|e| e.data.as_ref().ok()?.solved()).ok_or("none of the load cases solved")?;
        let locator = Locator::new(&first.model);
        let n = line.samples.max(2);
        Ok(line_probes(&locator, &first.model, line.from, line.to, n)
            .into_iter()
            .enumerate()
            .map(|(k, (s, p))| {
                let t = k as f64 / (n - 1) as f64;
                (s, std::array::from_fn(|a| line.from[a] + t * (line.to[a] - line.from[a])), p)
            })
            .collect())
    }

    /// `profile.csv`: every exported field of every solved result along the line, one row per result and point; a point outside
    /// the model has empty values.
    pub fn profile_csv(&self, line: &LineSpec) -> Result<String, String> {
        let dim = self.mesh().ok_or("none of the load cases solved")?.dim();
        let points = self.along(line)?;
        let mut head = vec!["result".to_string(), "name".into(), format!("distance [{}]", self.problem.units.length())];
        head.extend(self.axis_columns(dim, ""));
        head.push("inside".into());
        head.extend(EXPORT_FIELDS.iter().map(|&f| self.column(f, "")));
        let mut out = String::new();
        row(&mut out, head);
        let ok: Vec<usize> = (0..self.entries.len()).filter(|i| self.entries[*i].data.is_ok()).collect();
        self.check_common(&ok)?;
        for &i in &ok {
            let values: Vec<Vec<f64>> = EXPORT_FIELDS.iter().map(|&f| self.node_values(i, f)).collect::<Result<_, _>>()?;
            for (s, x, p) in &points {
                let mut cells = vec![(i + 1).to_string(), cell(&self.entries[i].name), num(*s)];
                cells.extend(x[..dim].iter().map(|v| num(*v)));
                cells.push(if p.is_some() { "1" } else { "0" }.into());
                cells.extend(values.iter().map(|v| p.as_ref().map_or_else(String::new, |p| num(p.value(v)))));
                row(&mut out, cells);
            }
        }
        Ok(out)
    }

    /// `.vtu` of result `i`: the displacement vector and the stresses (and the temperature or plastic strain of a result that
    /// has them).
    pub fn entry_vtu(&self, i: usize) -> Result<String, String> {
        let data = self.data(i)?;
        match data.solved() {
            Some(s) => s.vtu(),
            None => {
                let (vm, p1, p3) = (data.node_values(Field::VonMises), data.node_values(Field::MaxPrincipal), data.node_values(Field::MinPrincipal));
                result_vtu(self.mesh().ok_or("none of the load cases solved")?, data.u(), data.nodal(), [&vm, &p1, &p3], None, None)
            }
        }
    }

    /// `envelope.vtu`: node and element envelopes of every exported field with the governing result's number, and the smallest
    /// margins of safety capped at [`MARGIN_SHOWN_MAX`] (an unloaded node's margin is infinite, which a viewer cannot read).
    pub fn envelope_vtu(&self) -> Result<String, String> {
        let envs = self.envelopes()?;
        let margins: Vec<(Strength, Margins)> = self.margin_checks().into_iter().filter_map(|(s, m)| Some((s, m.ok()?))).collect();
        let mesh = self.mesh().ok_or("none of the load cases solved")?;
        let numbers = |v: &[usize]| v.iter().map(|e| (e + 1) as f64).collect::<Vec<f64>>();
        let mut point: Vec<(String, Vec<f64>)> = Vec::new();
        let mut cells: Vec<(String, Vec<f64>)> = Vec::new();
        for e in &envs {
            let k = key(e.field);
            point.extend([(format!("{k}_max"), e.node_max.clone()), (format!("{k}_max_result"), numbers(&e.node_max_entry)), (format!("{k}_min"), e.node_min.clone()), (format!("{k}_min_result"), numbers(&e.node_min_entry))]);
            cells.extend([(format!("{k}_element_max"), e.elem_max.clone()), (format!("{k}_element_max_result"), numbers(&e.elem_max_entry)), (format!("{k}_element_min"), e.elem_min.clone()), (format!("{k}_element_min_result"), numbers(&e.elem_min_entry))]);
        }
        for (s, m) in &margins {
            let k = strength_key(*s);
            point.extend([(format!("margin_{k}_capped_at_{MARGIN_SHOWN_MAX}"), m.field()), (format!("margin_{k}_result"), numbers(&m.node_entry))]);
        }
        let p: Vec<VtkField> = point.iter().map(|(name, data)| VtkField { name, ncomp: 1, data }).collect();
        let c: Vec<VtkField> = cells.iter().map(|(name, data)| VtkField { name, ncomp: 1, data }).collect();
        vtu::write(mesh, &p, &c)
    }

    /// `report.txt`: the results and how they were worked out, extremes, envelope, margins of safety, probe and section profile.
    /// `files` are the other files of the same export.
    pub fn case_report(&self, req: &ExportRequest, files: &[String]) -> Result<String, String> {
        let mesh = self.mesh().ok_or("none of the load cases solved")?;
        let dim = mesh.dim();
        let (len, stress) = (self.problem.units.length(), self.problem.units.stress());
        let at = |p: [f64; 3]| format!("({})", p[..dim].iter().map(|v| short(*v)).collect::<Vec<_>>().join(", "));
        let mut o = String::new();
        let _ = writeln!(o, "Load cases: {}", self.problem.name);
        let _ = writeln!(o, "Units: {} (stress in {stress}, length in {len})", self.problem.units.label());
        let _ = writeln!(o, "Mesh: {} nodes, {} elements", mesh.nodes.len(), mesh.n_elems());
        let _ = writeln!(o, "Results, nodes and elements are numbered from 1.");
        let _ = writeln!(o, "\nResults");
        for (i, e) in self.entries.iter().enumerate() {
            let (kind, method) = self.kind_text(i);
            // An end pattern of a ranged combination names its own factors; the range itself is on the combination.
            let terms = match e.kind {
                EntryKind::Combination(j) => self.combination_entry(i).zip(self.problem.combinations.get(j)).map(|(entry, c)| {
                    let t: Vec<String> = entry.terms.iter().map(|(k, f)| format!("{f} x {}", self.problem.cases.get(*k).map_or("?", |c| c.name.as_str()))).collect();
                    let range: Vec<String> = c.upper.iter().map(|(k, hi)| format!("{} {} .. {hi}", self.problem.cases.get(*k).map_or("?", |c| c.name.as_str()), c.factor(*k))).collect();
                    format!(" = {}{}", t.join(" + "), if entry.ranged { format!("; end of a range ({})", range.join(", ")) } else { String::new() })
                }),
                EntryKind::Case(_) => None,
            };
            let _ = writeln!(o, "  {}. {kind} '{}'{} ({method})", i + 1, e.name, terms.unwrap_or_default());
            if let Err(why) = &e.data {
                let _ = writeln!(o, "     no result: {why}");
            }
        }
        for n in &self.notes {
            let _ = writeln!(o, "Note: {n}");
        }

        for f in EXPORT_FIELDS {
            let _ = writeln!(o, "\nExtremes of {} [{}]", f.label(), self.field_unit(f));
            for r in self.extremes_table(f) {
                match r.extremes {
                    Ok(e) => {
                        let _ = writeln!(o, "  {}. {}: min {} at node {} {}, max {} at node {} {}", r.entry + 1, r.name, short(e.min), e.min_node + 1, at(e.min_at), short(e.max), e.max_node + 1, at(e.max_at));
                    }
                    Err(why) => {
                        let _ = writeln!(o, "  {}. {}: {why}", r.entry + 1, r.name);
                    }
                }
            }
        }

        let _ = writeln!(o, "\nEnvelope over all solved results (per node and per element in the envelope files)");
        match self.envelopes() {
            Ok(envs) => {
                for env in envs {
                    let (hi, lo) = (arg(&env.node_max, true), arg(&env.node_min, false));
                    let _ = writeln!(o, "  {} [{}]: max {} at node {} {} from result {}, min {} at node {} {} from result {}", env.field.label(), self.field_unit(env.field), short(env.node_max[hi]), hi + 1, at(mesh.nodes[hi]), env.node_max_entry[hi] + 1, short(env.node_min[lo]), lo + 1, at(mesh.nodes[lo]), env.node_min_entry[lo] + 1);
                }
            }
            Err(why) => {
                let _ = writeln!(o, "  not worked out: {why}");
            }
        }

        let _ = writeln!(o, "\nMargins of safety, MS = allowable / demand - 1, no factor of safety applied");
        for (s, m) in self.margin_checks() {
            let _ = writeln!(o, "  {} (demand: {})", s.title(), s.demand_name());
            match m {
                Ok(m) => {
                    match m.governing {
                        Some(g) => {
                            let _ = writeln!(o, "    lowest {} at node {} {} from result {}: {} {stress} against {} {stress}; {} of {} nodes negative", short(g.margin), g.node + 1, at(g.at), g.entry + 1, short(g.demand), short(g.allowable), m.failing_nodes(), m.node_margin.len());
                        }
                        None => {
                            let _ = writeln!(o, "    no result loads the model: there is no margin");
                        }
                    }
                    for r in &m.rows {
                        let _ = writeln!(o, "    {}. {}: {}", r.entry + 1, r.name, r.min.map_or_else(|| "no demand".to_string(), |x| short(x.margin)));
                    }
                }
                Err(why) => {
                    let _ = writeln!(o, "    not worked out: {why}");
                }
            }
        }

        if let Some(probe) = req.probe {
            let fields = EXPORT_FIELDS;
            let _ = writeln!(o, "\nProbe at {} {len} (all fields in probe.csv)", at(probe.at));
            for r in self.probe_table(probe, &fields) {
                match r.values {
                    Ok(v) => {
                        let text: Vec<String> = fields.iter().zip(v).map(|(f, x)| format!("{} {} {}", f.label(), short(x), self.field_unit(*f))).collect();
                        let _ = writeln!(o, "  {}. {}: {}", r.entry + 1, r.name, text.join(", "));
                    }
                    Err(why) => {
                        let _ = writeln!(o, "  {}. {}: {why}", r.entry + 1, r.name);
                    }
                }
            }
        } else {
            let _ = writeln!(o, "\nProbe: none placed.");
        }

        if let Some(plane) = req.section {
            let _ = writeln!(o, "\nSection cut: plane through {} {len} with normal {}", at(plane.origin), at(plane.normal));
            match Section::cut(mesh, plane) {
                Ok(s) => {
                    let _ = writeln!(o, "  area of the cut {} {len}^2", short(s.area()));
                }
                Err(why) => {
                    let _ = writeln!(o, "  {why}");
                }
            }
        }
        if let Some(line) = &req.line {
            let _ = writeln!(o, "\nProfile of von Mises stress [{stress}] from {} to {} {len}, {} points (all fields in profile.csv)", at(line.from), at(line.to), line.samples.max(2));
            let points = self.along(line)?;
            let inside = points.iter().filter(|p| p.2.is_some()).count();
            let _ = writeln!(o, "  {inside} of {} points are inside the model", points.len());
            for (i, e) in self.entries.iter().enumerate() {
                let Ok(v) = self.node_values(i, Field::VonMises) else { continue };
                let read: Vec<(f64, f64)> = points.iter().filter_map(|(s, _, p)| Some((*s, p.as_ref()?.value(&v)))).collect();
                if let (Some(lo), Some(hi)) = (read.iter().min_by(|a, b| a.1.total_cmp(&b.1)), read.iter().max_by(|a, b| a.1.total_cmp(&b.1))) {
                    let _ = writeln!(o, "  {}. {}: min {} at distance {} {len}, max {} at distance {} {len}", i + 1, e.name, short(lo.1), short(lo.0), short(hi.1), short(hi.0));
                }
            }
        }

        let _ = writeln!(o, "\nFiles of this export (anything else in the folder is from an earlier one)");
        for f in files {
            let _ = writeln!(o, "  {f}");
        }
        Ok(o)
    }

    /// Every file of the case set: the report first, then the tables and the `.vtu` files. A table that cannot be worked out
    /// (the envelope of results on different meshes) is left out and the report says why.
    pub fn export_files(&self, req: &ExportRequest) -> Result<Vec<ExportFile>, String> {
        self.mesh().ok_or("none of the load cases solved")?;
        let mut files = Vec::new();
        let mut add = |name: String, text: String| files.push(ExportFile { name, text });
        add("extremes.csv".into(), self.extremes_csv()?);
        if self.envelopes().is_ok() {
            add("envelope.csv".into(), self.envelope_csv()?);
            add("envelope-elements.csv".into(), self.element_envelope_csv()?);
            add("envelope.vtu".into(), self.envelope_vtu()?);
        }
        if let Some(probe) = req.probe {
            add("probe.csv".into(), self.probe_csv(probe)?);
        }
        let ok: Vec<usize> = (0..self.entries.len()).filter(|i| self.entries[*i].data.is_ok()).collect();
        if let Some(line) = req.line.filter(|_| self.check_common(&ok).is_ok()) {
            add("profile.csv".into(), self.profile_csv(&line)?);
        }
        for i in ok {
            add(format!("result-{:02}.vtu", i + 1), self.entry_vtu(i)?);
        }
        let names: Vec<String> = files.iter().map(|f| f.name.clone()).collect();
        let line = req.line.filter(|_| names.iter().any(|n| n == "profile.csv"));
        files.insert(0, ExportFile { name: "report.txt".into(), text: self.case_report(&ExportRequest { line, ..*req }, &names)? });
        Ok(files)
    }
}

/// The index of the largest (or smallest) value; the first of equal ones.
fn arg(v: &[f64], largest: bool) -> usize {
    let mut best = 0;
    for (i, x) in v.iter().enumerate() {
        if if largest { *x > v[best] } else { *x < v[best] } {
            best = i;
        }
    }
    best
}
