//! A page showing SI: the US snapshot, drawings and 3D picture the program built, converted on the way out, and what
//! the person types converted back on the way in. Built while `units::Si::showing()` is held (see `units`), so input
//! figures arrive with their extra digits. Nothing stored changes.

use crate::gpu_viewer::sketch::{Dim, Sketch};
use crate::gpu_viewer::Scene;
use crate::units::{self, Unit};
use serde_json::{json, Value};
use std::collections::HashMap;

/// The status line's units text while SI is on.
pub const UNITS_LINE: &str = "SI: mm \u{b7} N \u{b7} MPa \u{b7} \u{b0}C";

/// Keys whose strings are names the program or the page reads back, not text for the person.
const NOT_TEXT: [&str; 6] = ["id", "k", "kind", "action", "shortcut", "t"];

/// The unit each typed input of a snapshot is in, by action number: `true` when it is a temperature difference.
pub type Typed = HashMap<u64, (&'static Unit, bool)>;

/// Read from the US snapshot (before [`snapshot`] converts it).
pub fn typed_units(snapshot: &Value) -> Typed {
    let mut out = Typed::new();
    collect(snapshot, &mut out);
    out
}

fn collect(v: &Value, out: &mut Typed) {
    match v {
        Value::Array(a) => a.iter().for_each(|v| collect(v, out)),
        Value::Object(o) => {
            if v["k"] == "field" {
                if let (Some(action), Some(value)) = (v["action"].as_u64(), v["value"].as_str()) {
                    let label = v["label"].as_str().unwrap_or_default();
                    let delta = units::is_difference(label);
                    // A tolerance was written in millimetres already.
                    if let Some(unit) = units::to_si_with(value, delta)
                        .1
                        .or_else(|| units::by_si_suffix(value))
                        .or_else(|| units::header(label).map(|(_, u)| u))
                    {
                        out.insert(action, (unit, delta));
                    }
                }
            }
            o.values().for_each(|v| collect(v, out));
        }
        _ => {}
    }
}

fn text(s: &str, delta: bool) -> String {
    units::unit_list(s).unwrap_or_else(|| units::to_si(s, delta))
}

/// Convert a whole snapshot in place and say on it that the page shows SI.
pub fn snapshot(v: &mut Value) {
    let title = v["title"].take();
    walk(v, false);
    v["title"] = title;
    let note = v["inputsNote"].as_str().unwrap_or_default().to_string();
    let stripped = note
        .replace("US customary inputs only (in, lbf, psi, ksi, deg F).", "")
        .replace("US customary inputs only.", "");
    let trimmed = stripped.trim();
    let us = "Shown in SI; the case file and exported reports stay US customary.";
    v["inputsNote"] = json!(if trimmed.is_empty() { us.to_string() } else { format!("{us} {trimmed}") });
}

fn walk(v: &mut Value, delta: bool) {
    match v {
        Value::String(s) => *s = text(s, delta),
        Value::Array(a) => a.iter_mut().for_each(|v| walk(v, delta)),
        Value::Object(o) => {
            let named = |key: &str| o.get(key).and_then(Value::as_str).is_some_and(units::is_difference);
            let delta = delta || named("label") || named("title");
            let kind = o.get("k").and_then(Value::as_str).map(str::to_owned);
            match kind.as_deref() {
                Some("figures") => o.get_mut("items").and_then(Value::as_array_mut).into_iter().flatten().for_each(figure),
                Some("table") => table(v),
                Some("plot") => plot(v),
                Some("compare") => compare(v),
                Some("field") => field(v),
                _ => {}
            }
            if let Value::Object(o) = v {
                // The page looks a row's tooltip up by the row's (converted) label.
                if let Some(Value::Object(hints)) = o.get_mut("hints") {
                    *hints = std::mem::take(hints).into_iter().map(|(k, v)| (text(&k, false), v)).collect();
                }
                o.iter_mut().filter(|(k, _)| !NOT_TEXT.contains(&k.as_str())).for_each(|(_, v)| walk(v, delta));
            }
        }
        _ => {}
    }
}

/// A field whose unit is in its label (e.g. `Yield strength (ksi)`) and whose value is bare converts both.
fn field(f: &mut Value) {
    let Some((label, unit)) = f["label"].as_str().and_then(units::header) else { return };
    f["label"] = json!(label);
    if let Some(val) = f["value"].as_str() {
        if units::to_si_with(val, false).1.is_none() && units::by_si_suffix(val).is_none() {
            f["value"] = json!(units::bare_input(val, unit));
        }
    }
}

/// A large figure carries its unit beside the value; "range A to B" under it is in the same unit.
fn figure(f: &mut Value) {
    let Some(unit) = f["unit"].as_str().and_then(units::named) else { return };
    let delta = f["label"].as_str().is_some_and(units::is_difference);
    let value = units::bare(f["value"].as_str().unwrap_or_default(), unit);
    f["value"] = json!(value);
    f["unit"] = json!(unit.si);
    for line in f["detail"].as_array_mut().into_iter().flatten() {
        let Some(range) = line.as_str().and_then(|s| s.strip_prefix("range ")) else { continue };
        let with_unit = units::to_si(&format!("{range} {}", unit.us), delta);
        *line = json!(format!("range {}", with_unit.strip_suffix(&format!(" {}", unit.si)).unwrap_or(&with_unit)));
    }
}

/// A column titled with a unit converts the bare figures under it.
fn table(t: &mut Value) {
    let columns: Vec<Option<(String, &'static Unit)>> = t["columns"].as_array().into_iter().flatten().map(|c| units::header(c["title"].as_str().unwrap_or_default())).collect();
    for (i, column) in columns.iter().enumerate() {
        let Some((title, unit)) = column else { continue };
        t["columns"][i]["title"] = json!(title);
        for row in t["rows"].as_array_mut().into_iter().flatten() {
            if let Some(cell) = row["cells"].get_mut(i) {
                if let Some(s) = cell["text"].as_str() {
                    let s = units::bare(s, unit);
                    cell["text"] = json!(s);
                }
            }
        }
    }
}

/// The first head titles the names; value `i` of a row is under head `i + 1`.
fn compare(c: &mut Value) {
    let heads: Vec<Option<(String, &'static Unit)>> = c["heads"].as_array().into_iter().flatten().map(|h| units::header(h.as_str().unwrap_or_default())).collect();
    for (i, head) in heads.iter().enumerate().skip(1) {
        let Some((title, unit)) = head else { continue };
        c["heads"][i] = json!(title);
        for row in c["rows"].as_array_mut().into_iter().flatten() {
            if let Some(value) = row["values"].get_mut(i - 1) {
                if let Some(s) = value.as_str() {
                    let s = units::bare(s, unit);
                    *value = json!(s);
                }
            }
        }
    }
}

/// An axis titled with a unit converts every coordinate along it.
fn plot(p: &mut Value) {
    let axis = |key: &str| units::header(p[key].as_str().unwrap_or_default());
    let (x, y) = (axis("xLabel"), axis("yLabel"));
    let scale = |v: &mut Value, unit: &Unit| {
        if let Some(n) = v.as_f64() {
            *v = json!(unit.si_value(n, false));
        }
    };
    let point = |v: &mut Value| {
        for (i, axis) in [&x, &y].into_iter().enumerate() {
            if let (Some((_, unit)), Some(n)) = (axis, v.get_mut(i)) {
                scale(n, unit);
            }
        }
    };
    for series in p["series"].as_array_mut().into_iter().flatten() {
        series["points"].as_array_mut().into_iter().flatten().for_each(point);
    }
    for mark in p["marks"].as_array_mut().into_iter().flatten() {
        point(&mut mark["at"]);
    }
    if let Some((_, unit)) = &x {
        for band in p["bands"].as_array_mut().into_iter().flatten() {
            scale(&mut band["x0"], unit);
            scale(&mut band["x1"], unit);
        }
    }
    for (key, axis) in [("xLabel", &x), ("yLabel", &y)] {
        if let Some((title, _)) = axis {
            p[key] = json!(title);
        }
    }
}

/// The drawings with their words in SI (converted before layout: the labels' widths change).
pub fn sketches(list: &[Sketch]) -> Vec<Sketch> {
    let mut list = list.to_vec();
    for s in &mut list {
        s.title = text(&s.title, false);
        s.caption = text(&s.caption, false);
        for d in &mut s.dims {
            let (Dim::Linear { text: t, .. } | Dim::Leader { text: t, .. } | Dim::Note { text: t, .. }) = d;
            *t = text(t, false);
        }
    }
    list
}

/// The 3D picture with its values in SI; `unit_of` is the session's unit of a field by name.
pub fn scene(scene: &mut Scene, unit_of: impl Fn(&str) -> String) {
    scene.label = text(&scene.label, false);
    if let Some(unit) = units::named(&unit_of(&scene.field_label)) {
        let si = |v: &mut f32| *v = unit.si_value(f64::from(*v), false) as f32;
        scene.samples.iter_mut().for_each(|s| si(&mut s[3]));
        scene.range.iter_mut().for_each(si);
    }
    for field in &mut scene.fields {
        if let Some(unit) = units::named(&unit_of(&field.label)) {
            let si = |v: &mut f32| *v = unit.si_value(f64::from(*v), false) as f32;
            field.values.iter_mut().for_each(si);
            field.range.iter_mut().for_each(si);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_viewer::editor::authoring::Authoring;
    use crate::gpu_viewer::editor::{bushing::BushingSession, eccentric::EccentricSession, lug::LugSession, preload::PreloadSession};
    use crate::page_host::bridge::Bridge;
    use std::time::{Duration, Instant};

    /// Strings of a message that still read in US units, or still carry the extra digits meant for conversion. The value
    /// card (the pickers and library forms) stays US by design; the case's title is a file name.
    fn leftovers(v: &Value, key: &str, out: &mut Vec<String>) {
        match v {
            Value::String(s) => {
                let long = s.split('.').skip(1).any(|d| d.bytes().take_while(u8::is_ascii_digit).count() > 9);
                if units::to_si(s, false) != *s || units::header(s).is_some() || units::unit_list(s).is_some_and(|l| l != *s) || long {
                    out.push(format!("{key}: {s}"));
                }
            }
            Value::Array(a) => a.iter().for_each(|v| leftovers(v, key, out)),
            Value::Object(o) => {
                for (k, v) in o.iter().filter(|(k, _)| !["valueCard", "title", "pos", "val", "tri"].contains(&k.as_str()) && !NOT_TEXT.contains(&k.as_str())) {
                    leftovers(v, k, out);
                }
            }
            _ => {}
        }
    }

    fn items(snap: &Value) -> impl Iterator<Item = &Value> {
        ["inputs", "results", "under"].into_iter().flat_map(|k| snap[k].as_array().into_iter().flatten()).flat_map(|c| c["items"].as_array().into_iter().flatten())
    }

    /// Tick until nothing is computing; the last snapshot and every other message seen.
    fn settle<S: Authoring>(b: &mut Bridge<S>, last: &mut Value, others: &mut Vec<Value>) {
        let start = Instant::now();
        loop {
            let busy = b.session().solving();
            for m in b.tick() {
                if m["t"] == "snap" {
                    *last = m;
                } else {
                    others.push(m);
                }
            }
            if !busy && !b.session().solving() {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(600), "still computing");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The input values as the page shows them.
    fn inputs(snap: &Value) -> Vec<(String, String)> {
        snap["inputs"].as_array().into_iter().flatten().flat_map(|c| c["items"].as_array().into_iter().flatten()).filter(|i| i["k"] == "field").map(|i| (i["label"].as_str().unwrap_or_default().into(), i["value"].as_str().unwrap_or_default().into())).collect()
    }

    /// Show the workbench in SI (after running its analysis, the header's main action), find no US figure anywhere;
    /// retype every typed input as shown and find the US inputs unchanged.
    fn si_shows_no_us_figure_and_reads_back<S: Authoring>(name: &str, session: S) {
        let mut b = Bridge::new(session);
        let (mut snap, mut others) = (Value::Null, Vec::new());
        b.handle(&json!({"op": "size", "panes": [{"w": 700, "h": 500}, {"w": 700, "h": 500}], "charW": 6.5, "lineH": 14}));
        settle(&mut b, &mut snap, &mut others);
        let us = inputs(&snap);
        assert_eq!(snap["si"], false);
        b.handle(&json!({"op": "units", "si": true}));
        others.clear();
        settle(&mut b, &mut snap, &mut others);
        assert_eq!(snap["units"], UNITS_LINE, "{name}");
        if let Some(run) = snap["actions"].as_array().and_then(|a| a.iter().rev().find(|e| e["enabled"] == true && e["label"].as_str().is_some_and(|l| l.contains("Run") || l.contains("Analy") || l.contains("Solve") || l.contains("Check")))) {
            b.handle(&json!({"op": "act", "g": snap["g"], "i": run["action"]}));
            settle(&mut b, &mut snap, &mut others);
        }
        let mut found = Vec::new();
        leftovers(&snap, "snap", &mut found);
        others.iter().for_each(|m| leftovers(m, "message", &mut found));
        for m in others.iter().filter(|m| m["t"] == "scene") {
            found.extend(["psi", "in"].iter().filter(|u| m["unit"] == **u).map(|u| format!("scene unit {u}")));
        }
        assert!(found.is_empty(), "{name}: US or unrounded text on an SI page:\n{}", found.join("\n"));

        let numbers: Vec<String> = items(&snap).filter(|i| i["kind"] == "number" && !i["value"].as_str().unwrap_or_default().is_empty()).map(|i| i["label"].as_str().unwrap_or_default().to_string()).collect();
        assert!(numbers.len() > 3, "{name}: {numbers:?}");
        for label in &numbers {
            let Some(field) = items(&snap).find(|i| i["label"] == label.as_str() && i["kind"] == "number").cloned() else { continue };
            let shown = field["value"].as_str().unwrap().split_whitespace().next().unwrap_or_default().to_string();
            if shown.parse::<f64>().is_err() {
                continue;
            }
            b.handle(&json!({"op": "field", "g": snap["g"], "i": field["action"], "text": shown}));
            settle(&mut b, &mut snap, &mut others);
        }
        b.handle(&json!({"op": "units", "si": false}));
        settle(&mut b, &mut snap, &mut others);
        assert_eq!(inputs(&snap), us, "{name}: retyping the SI figures changed the case");
    }

    #[test]
    fn bushing_in_si() {
        let dir = tempfile::tempdir().unwrap();
        si_shows_no_us_figure_and_reads_back("bushing", BushingSession::open(&dir.path().join("b.json")).unwrap());
    }

    #[test]
    fn eccentric_in_si() {
        let dir = tempfile::tempdir().unwrap();
        si_shows_no_us_figure_and_reads_back("eccentric", EccentricSession::open(&dir.path().join("e.json")).unwrap());
    }

    #[test]
    fn lug_in_si() {
        let dir = tempfile::tempdir().unwrap();
        si_shows_no_us_figure_and_reads_back("lug", LugSession::open(&dir.path().join("l.json")).unwrap());
    }

    #[test]
    fn preload_in_si() {
        let dir = tempfile::tempdir().unwrap();
        si_shows_no_us_figure_and_reads_back("preload", PreloadSession::open(&dir.path().join("p.json")).unwrap());
    }

    #[test]
    fn pressure_vessel_in_si() {
        let dir = tempfile::tempdir().unwrap();
        si_shows_no_us_figure_and_reads_back("pressure_vessel", crate::gpu_viewer::editor::vessel::VesselSession::open(&dir.path().join("v.json")).unwrap());
    }

    #[test]
    fn a_table_compare_figure_and_plot_titled_in_us_convert_their_bare_numbers() {
        let mut snap = json!({"title": "case 5 in.json", "results": [{"items": [
            {"k": "table", "columns": [{"title": "Member"}, {"title": "Stress (psi)"}], "rows": [{"cells": [{"k": "text", "text": "1"}, {"k": "text", "text": "1,000"}]}]},
            {"k": "compare", "heads": ["Mode", "Load (lbf)"], "rows": [{"title": "Shear", "values": ["100"]}]},
            {"k": "figures", "items": [{"label": "Install force", "value": "1,000", "unit": "lbf", "detail": ["range 900 to 1,100"]}]},
            {"k": "plot", "xLabel": "r (in)", "yLabel": "load (lbf)", "series": [{"points": [[1.0, 2.0]]}], "bands": [{"x0": 1.0, "x1": 2.0}], "marks": [{"at": [1.0, 1.0], "text": "peak 2 lbf"}]},
        ]}]});
        snapshot(&mut snap);
        let items = &snap["results"][0]["items"];
        assert_eq!(snap["title"], "case 5 in.json");
        assert_eq!((items[0]["columns"][1]["title"].as_str(), items[0]["rows"][0]["cells"][1]["text"].as_str(), items[0]["rows"][0]["cells"][0]["text"].as_str()), (Some("Stress (MPa)"), Some("6.895"), Some("1")));
        assert_eq!((items[1]["heads"][1].as_str(), items[1]["rows"][0]["values"][0].as_str()), (Some("Load (N)"), Some("444.8")));
        assert_eq!(items[2]["items"][0]["value"], "4,448.2");
        assert_eq!((items[2]["items"][0]["unit"].as_str(), items[2]["items"][0]["detail"][0].as_str()), (Some("N"), Some("range 4003.4 to 4,893.0")));
        assert_eq!(items[3]["xLabel"], "r (mm)");
        assert_eq!(items[3]["series"][0]["points"][0][0], 25.4);
        assert!((items[3]["series"][0]["points"][0][1].as_f64().unwrap() - 8.896443230521).abs() < 1e-9);
        assert_eq!(items[3]["bands"][0]["x1"], 50.8);
    }
}
