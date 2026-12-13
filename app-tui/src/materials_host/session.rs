//! The Material Lookup workbench without a window: the shared `MaterialLookupState` (query, hits, cursor, marks, compare)
//! plus what the page needs to draw it, as JSON. Nothing here filters, sorts, compares or formats a value the toolbox
//! (`toolboxes::material_lookup::model`) does not: the rows, the decimals, the best-of-row marks and the report text are
//! its own.

use crate::toolboxes::material_lookup::model::{self, Basis, FacetCounts, Floor, Query, SortKey, MAX_COMPARE};
use crate::toolboxes::material_lookup::MaterialLookupState;
use crate::widgets::material_detail;
use mechanics_core::materials::Material;
use serde_json::{json, Value};
use std::path::Path;

const HINT: &str = "Type to search; click a column to sort; double-click a row to mark it for Compare.";

pub struct MaterialsSession {
    st: MaterialLookupState,
    /// The rail's counts for the query they were made for (`facet_counts` walks the whole catalog).
    facets: Option<(Query, FacetCounts)>,
    status: String,
}

impl Default for MaterialsSession {
    fn default() -> Self {
        Self { st: MaterialLookupState::default(), facets: None, status: String::new() }
    }
}

/// The page's name of a sort key (`SortKey::ALL` order).
const SORT_NAMES: [&str; 8] = ["name", "ftu", "fty", "fbru", "modulus", "density", "specific_yield", "specific_modulus"];

pub fn sort_name(k: SortKey) -> &'static str {
    SORT_NAMES[SortKey::ALL.iter().position(|x| *x == k).unwrap_or(0)]
}

pub fn sort_key(name: &str) -> Option<SortKey> {
    SORT_NAMES.iter().position(|n| *n == name).map(|i| SortKey::ALL[i])
}

fn basis_name(b: Basis) -> &'static str {
    match b {
        Basis::Any => "any",
        Basis::A => "A",
        Basis::B => "B",
        Basis::S => "S",
    }
}

pub fn basis_of_name(name: &str) -> Option<Basis> {
    [Basis::Any, Basis::A, Basis::B, Basis::S].into_iter().find(|b| basis_name(*b) == name)
}

/// "Aluminum", "PH & TH Stainless Steels": the rail is narrow, the full name is in the table's second line.
fn short_group(g: &str) -> String {
    g.replace("Precipitation and Transformation-Hardening", "PH & TH").replace("Beta, Near-Beta and Metastable-Beta", "Beta").trim_end_matches(" Alloys").to_string()
}

fn si_opt(v: Option<f64>, us_decimals: usize, unit_name: &str, si: bool) -> String {
    if si {
        v.map_or_else(|| "-".to_string(), |x| crate::units::bare(&x.to_string(), crate::units::named(unit_name).expect("known unit")))
    } else {
        model::format_value(v, us_decimals)
    }
}

fn si_pos(v: f64, us_decimals: usize, unit_name: &str, si: bool) -> String {
    si_opt((v > 0.0).then_some(v), us_decimals, unit_name, si)
}

fn basis_cell(m: &Material) -> &'static str {
    m.extra.map_or("typ.", |x| if x.basis.is_empty() { "-" } else { x.basis })
}

/// `[catalog index, name, basis, Ftu, Fty, Fbru, E, density, Fty/density, group and spec]`: one result row.
fn row(i: usize, si: bool) -> Value {
    let m = model::catalog()[i];
    let mut sub = model::group_of(m).to_string();
    if let Some(x) = m.extra.filter(|x| !x.spec.is_empty()) {
        sub.push_str(&format!("  ·  {}", x.spec));
    }
    json!([
        i,
        m.name,
        basis_cell(m),
        si_pos(m.ftu_ksi, 1, "ksi", si),
        si_pos(m.sy_ksi, 1, "ksi", si),
        si_pos(m.fbru_ksi, 1, "ksi", si),
        si_pos(m.e_ksi, 0, "ksi", si),
        si_opt(model::density(m), 3, "lb/in^3", si),
        si_opt(model::specific_yield_in(m), 0, "in", si),
        sub
    ])
}

fn grid_row(cells: Vec<String>, section: bool, best: Vec<usize>) -> Value {
    json!({"c": cells, "s": section, "b": best})
}

fn convert_tagged(v: &str, u: &crate::units::Unit) -> String {
    let trimmed = v.trim();
    let (prefix, rest) = ["LT ", "ST ", "L "]
        .into_iter()
        .find_map(|p| trimmed.strip_prefix(p).map(|r| (p, r)))
        .unwrap_or(("", trimmed));
    let (core, suffix) = rest.strip_suffix('*').map_or((rest, ""), |c| (c, "*"));
    let converted = crate::units::bare(core.trim(), u);
    format!("{prefix}{converted}{suffix}")
}

fn prop(label: &str, v: String, unit: &str, si: bool) -> Value {
    if si {
        if let Some(u) = crate::units::named(unit) {
            return grid_row(vec![label.into(), convert_tagged(&v, u), u.si.into()], false, Vec::new());
        }
    }
    grid_row(vec![label.into(), v, unit.into()], false, Vec::new())
}

fn section(title: &str) -> Value {
    grid_row(vec![title.into()], true, Vec::new())
}

/// The highlighted material: every handbook value (or the curated solver fields), then the weight-specific figures.
pub fn property_grid(m: &Material) -> Value {
    property_grid_in(m, false)
}

pub fn property_grid_in(m: &Material, si: bool) -> Value {
    let mut rows = Vec::new();
    let pair = |a: &str, b: &str| -> (String, &'static str) {
        if si {
            let u = crate::units::named("ksi").expect("ksi unit");
            (format!("{} / {}", crate::units::bare(a, u), crate::units::bare(b, u)), u.si)
        } else {
            (format!("{a} / {b}"), "ksi")
        }
    };
    let note = match material_detail::facts(m) {
        Some(f) => {
            rows.push(section("Strength"));
            rows.push(prop("Ftu", f.ftu, "ksi", si));
            rows.push(prop("Fty", f.fty, "ksi", si));
            rows.push(prop("Fcy", f.fcy, "ksi", si));
            rows.push(prop("Fsu", f.fsu, "ksi", si));
            let (fbru_v, fbru_u) = pair(&f.fbru.0, &f.fbru.1);
            rows.push(grid_row(vec!["Fbru  e/D 2.0 / 1.5".into(), fbru_v, fbru_u.into()], false, Vec::new()));
            let (fbry_v, fbry_u) = pair(&f.fbry.0, &f.fbry.1);
            rows.push(grid_row(vec!["Fbry  e/D 2.0 / 1.5".into(), fbry_v, fbry_u.into()], false, Vec::new()));
            rows.push(prop("Elongation", f.elongation, "%", si));
            rows.push(section("Stiffness and weight"));
            rows.push(prop("E", f.e, "ksi", si));
            rows.push(prop("Ec", f.ec, "ksi", si));
            rows.push(prop("G", f.g, "ksi", si));
            rows.push(prop("Poisson ratio", f.nu, "", si));
            rows.push(prop("Density", f.density, "lb/in^3", si));
            f.note
        }
        None => {
            rows.push(section("Solver values"));
            for (label, v) in material_detail::curated_values(m) {
                rows.push(prop(label, v, if label == "Poisson ratio" { "" } else { "ksi" }, si));
            }
            "Curated typical values carry no density, so the weight-specific figures are not shown.".to_string()
        }
    };
    rows.push(section("Derived"));
    rows.push(prop("Fty / density", model::format_value(model::specific_yield_in(m), 0), "in", si));
    rows.push(prop("E / density", model::format_value(model::specific_modulus_in(m), 0), "in", si));
    rows.push(prop("Thermal expansion", format!("{:.1}", m.alpha_u_f), "microstrain/F", si));
    let note = if si { crate::units::to_si(&note, true) } else { note };
    json!({"columns": ["Property", "Value", "Unit"], "rows": rows, "note": note})
}

/// The marked materials side by side (`model::compare_rows`); `b` lists the columns holding a row's best value.
pub fn compare_grid(ms: &[&Material]) -> Value {
    compare_grid_in(ms, false)
}

pub fn compare_grid_in(ms: &[&Material], si: bool) -> Value {
    let mut columns = vec!["Property".to_string(), "Unit".to_string()];
    columns.extend((1..=ms.len()).map(|k| format!("#{k}")));
    let rows: Vec<Value> = model::compare_rows(ms)
        .into_iter()
        .map(|r| {
            let (unit_str, unit) = if si {
                crate::units::named(r.unit).map_or((r.unit, None), |u| (u.si, Some(u)))
            } else {
                (r.unit, None)
            };
            let mut cells = vec![r.label.to_string(), unit_str.to_string()];
            cells.extend(r.values.iter().map(|v| {
                let s = model::format_value(*v, r.decimals);
                match unit {
                    Some(u) => crate::units::bare(&s, u),
                    None => s,
                }
            }));
            grid_row(cells, false, r.best.iter().map(|c| c + 2).collect())
        })
        .collect();
    json!({"columns": columns, "rows": rows, "note": "Strengths use the lowest grain direction (L / LT / ST); the star marks the largest value of a row where larger is better."})
}

impl MaterialsSession {
    pub fn state(&self) -> &MaterialLookupState {
        &self.st
    }

    /// Whether the comparison (not the highlighted material's properties) is on show.
    pub fn comparing(&self) -> bool {
        self.st.compare && !self.st.marked.is_empty()
    }

    pub fn status(&self) -> &str {
        if self.status.is_empty() {
            HINT
        } else {
            &self.status
        }
    }

    pub fn set_status(&mut self, text: String) {
        self.status = text;
    }

    // ---------------------------------------------------------------- what the page asks for

    /// A new search text starts at the best match.
    pub fn search(&mut self, text: &str) {
        if text != self.st.query.text {
            self.status.clear();
            self.st.query.text = text.to_string();
            self.st.refilter_from_top();
        }
    }

    pub fn clear_search(&mut self) {
        self.status.clear();
        self.st.query.text.clear();
        self.st.refilter();
    }

    /// Highlight row `row` of the listed materials; a click on a row shows that material, also while comparing.
    pub fn select(&mut self, row: usize) {
        self.status.clear();
        if row < self.st.hits.len() {
            self.st.cursor = row;
            self.st.compare = false;
        }
    }

    pub fn move_cursor(&mut self, delta: isize) {
        self.status.clear();
        self.st.move_cursor(delta);
    }

    pub fn mark_current(&mut self) {
        self.status.clear();
        self.st.toggle_mark();
        self.settle();
    }

    pub fn toggle_mark(&mut self, catalog_index: usize) {
        self.status.clear();
        if catalog_index < model::catalog().len() {
            self.st.toggle_mark_at(catalog_index);
        }
        self.settle();
    }

    pub fn clear_marks(&mut self) {
        self.status.clear();
        self.st.marked.clear();
        self.st.compare = false;
    }

    /// Show the comparison of the marked materials instead of the highlighted one's properties, or back.
    pub fn toggle_compare(&mut self) {
        self.status.clear();
        self.st.compare = !self.st.compare && !self.st.marked.is_empty();
    }

    /// Group `g` of `model::groups()` (0 = All); the chosen group again goes back to All.
    pub fn group(&mut self, g: usize) {
        self.status.clear();
        if g < model::groups().len() {
            self.st.query.group = if g == self.st.query.group { 0 } else { g };
            self.st.refilter();
        }
    }

    /// A basis is one choice: the chosen one again goes back to "any".
    pub fn basis(&mut self, b: Basis) {
        self.status.clear();
        self.st.query.basis = if b == self.st.query.basis { Basis::Any } else { b };
        self.st.refilter();
    }

    /// Keep / stop keeping form class `f` of `model::FORMS`.
    pub fn form(&mut self, f: usize) {
        self.status.clear();
        if f >= model::FORMS.len() {
            return;
        }
        match self.st.query.forms.iter().position(|&x| x == f) {
            Some(p) => {
                self.st.query.forms.remove(p);
            }
            None => self.st.query.forms.push(f),
        }
        self.st.refilter();
    }

    /// A slider's value; an unparsable or empty text is "no limit".
    pub fn set_floor(&mut self, floor: usize, text: &str) {
        self.set_floor_in(floor, text, false);
    }

    pub fn set_floor_in(&mut self, floor: usize, text: &str, si: bool) {
        let Some(&f) = Floor::ALL.get(floor) else { return };
        let converted = if si && !text.trim().is_empty() {
            crate::units::named(f.unit()).map(|u| crate::units::to_us(text, u, false))
        } else {
            None
        };
        let raw = converted.as_deref().unwrap_or(text);
        let v = raw.trim().parse::<f64>().ok().filter(|v| v.is_finite());
        if v != self.st.query.limit(f) {
            self.status.clear();
            self.st.query.set_limit(f, v);
            self.st.refilter();
        }
    }

    pub fn clear_facets(&mut self) {
        self.status.clear();
        self.st.query.clear_facets();
        self.st.refilter();
    }

    /// Sort by a column; the sorted column again reverses it.
    pub fn sort_by(&mut self, k: SortKey) {
        self.status.clear();
        let q = &mut self.st.query;
        if q.sort == k {
            q.descending = !q.descending;
        } else {
            q.sort = k;
            // A property starts with the largest first, a name A-Z.
            q.descending = k != SortKey::Name;
        }
        self.st.refilter();
    }

    /// Escape leaves the comparison, else clears the search.
    pub fn escape(&mut self) {
        if self.comparing() {
            self.st.compare = false;
        } else if !self.st.query.text.is_empty() {
            self.clear_search();
        }
    }

    /// The plain-text report of the listed materials (and the comparison, when materials are marked).
    pub fn report_text(&self) -> String {
        self.st.report_text()
    }

    /// Write the report to `path` and say so in the status line; the failure is the status line too.
    pub fn export_to(&mut self, path: &Path) {
        self.status = match crate::persistence::write(path, self.report_text()) {
            Ok(()) => format!("Report written to {}.", path.display()),
            Err(e) => format!("Cannot write the report: {e}"),
        };
    }

    /// With no marks left, Compare turns itself off.
    fn settle(&mut self) {
        if self.st.marked.is_empty() {
            self.st.compare = false;
        }
    }

    // ---------------------------------------------------------------- what the page draws

    fn counts(&mut self) -> FacetCounts {
        if let Some((q, c)) = &self.facets {
            if *q == self.st.query {
                return c.clone();
            }
        }
        let c = model::facet_counts(&self.st.query);
        self.facets = Some((self.st.query.clone(), c.clone()));
        c
    }

    /// The listed materials, one row each (`row`); sent when the list changes, not when only the highlight does.
    pub fn rows(&self, si: bool) -> Vec<Value> {
        self.st.hits.iter().map(|&i| row(i, si)).collect()
    }

    /// Everything but the rows: the choices and their counts, the highlight, the marks, the detail card, the status.
    pub fn snapshot(&mut self, si: bool) -> Value {
        let counts = self.counts();
        let q = self.st.query.clone();
        let cat = model::catalog();
        let groups: Vec<Value> = model::groups().iter().enumerate().skip(1).map(|(k, g)| json!({"label": short_group(g), "full": g, "count": counts.groups[k], "on": q.group == k, "i": k})).collect();
        let bases: Vec<Value> = [(Basis::A, "A"), (Basis::B, "B"), (Basis::S, "S")].iter().enumerate().map(|(k, (b, key))| json!({"key": key, "label": b.label(), "count": counts.bases[k], "on": q.basis == *b})).collect();
        let forms: Vec<Value> = model::FORMS.iter().enumerate().map(|(k, f)| json!({"label": f, "count": counts.forms[k], "on": q.forms.contains(&k)})).collect();
        let floors: Vec<Value> = Floor::ALL
            .into_iter()
            .enumerate()
            .map(|(k, f)| {
                let (min, max) = f.range();
                let free_at_max = f == Floor::Density;
                let us_val = q.limit(f).unwrap_or(if free_at_max { max } else { min });
                if si {
                    let u = crate::units::named(f.unit()).expect("floor unit");
                    json!({
                        "id": k, "label": f.label(), "unit": u.si,
                        "min": u.si_value(min, false), "max": u.si_value(max, false),
                        "step": f.step() * u.si_value(1.0, false), "decimals": 0,
                        "free_at_max": free_at_max, "value": u.si_value(us_val, false),
                        "active": q.limit(f).is_some()
                    })
                } else {
                    json!({
                        "id": k, "label": f.label(), "unit": f.unit(),
                        "min": min, "max": max, "step": f.step(), "decimals": f.decimals(),
                        "free_at_max": free_at_max, "value": us_val,
                        "active": q.limit(f).is_some()
                    })
                }
            })
            .collect();
        let mut chips: Vec<Value> = Vec::new();
        if let Some(g) = model::groups().get(q.group).filter(|_| q.group != 0) {
            chips.push(json!({"label": short_group(g), "op": "group", "arg": q.group}));
        }
        if q.basis != Basis::Any {
            chips.push(json!({"label": q.basis.label(), "op": "basis", "arg": basis_name(q.basis)}));
        }
        for &f in &q.forms {
            chips.push(json!({"label": model::FORMS[f], "op": "form", "arg": f}));
        }
        for (k, f) in Floor::ALL.into_iter().enumerate() {
            if let Some(v) = q.limit(f) {
                let (op, name) = match f {
                    Floor::Fty => (">=", "Fty"),
                    Floor::Density => ("<=", "Density"),
                    Floor::SpecificYield => (">=", "Fty/density"),
                };
                let (shown_v, decimals, unit) = if si {
                    let u = crate::units::named(f.unit()).expect("floor unit");
                    (u.si_value(v, false), 0, u.si)
                } else {
                    (v, f.decimals(), f.unit())
                };
                chips.push(json!({"label": format!("{name} {op} {shown_v:.decimals$} {unit}"), "op": "floor", "arg": k}));
            }
        }
        let marked: Vec<Value> = self
            .st
            .marked
            .iter()
            .map(|&i| {
                let m = cat[i];
                let fty_s = si_pos(m.sy_ksi, 0, "ksi", si);
                let dens_s = si_opt(model::density(m), 3, "lb/in^3", si);
                let (fty_u, dens_u) = if si { ("MPa", "kg/m^3") } else { ("ksi", "lb/in^3") };
                json!({"i": i, "name": m.name, "detail": format!("{fty_s} {fty_u} Fty  ·  {dens_s} {dens_u}")})
            })
            .collect();
        let comparing = self.comparing();
        let detail = if comparing {
            let ms: Vec<&Material> = self.st.marked.iter().map(|&i| cat[i]).collect();
            let subtitle = ms.iter().enumerate().map(|(k, m)| format!("#{} {}", k + 1, m.name)).collect::<Vec<_>>().join("  ·  ");
            json!({"kind": "compare", "title": format!("Compare  ·  {} marked", ms.len()), "subtitle": subtitle, "grid": compare_grid_in(&ms, si)})
        } else if let Some(i) = self.st.current() {
            let m = cat[i];
            let subtitle = match material_detail::facts(m) {
                Some(f) => format!("{}  ·  {}", f.heading, f.source),
                None => format!("{}  ·  typical values, no handbook record", model::CURATED_GROUP),
            };
            json!({"kind": "properties", "i": i, "title": m.name, "subtitle": subtitle, "grid": property_grid_in(m, si), "marked": self.st.marked.contains(&i)})
        } else {
            Value::Null
        };
        json!({
            "si": si,
            "units": if si { "SI: mm \u{b7} MPa \u{b7} kg/m^3 \u{b7} \u{b0}C" } else { "US: in \u{b7} ksi \u{b7} lb/in^3 \u{b7} \u{b0}F" },
            "query": {"text": q.text, "sort": sort_name(q.sort), "desc": q.descending, "has_facets": q.has_facets()},
            "shown": self.st.hits.len(), "total": cat.len(), "max_compare": MAX_COMPARE,
            "bases": bases, "forms": forms, "groups": groups, "floors": floors, "chips": chips,
            "cursor": (!self.st.hits.is_empty()).then_some(self.st.cursor),
            "marked": marked, "compare": comparing, "can_compare": !self.st.marked.is_empty(),
            "step_done": {"browse": true, "compare": self.st.marked.len() >= 2},
            "detail": detail, "status": self.status(),
        })
    }
}
