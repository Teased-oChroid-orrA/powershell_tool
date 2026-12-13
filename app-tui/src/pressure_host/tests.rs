//! The Pressure Vessel page's host tests: the generic `page_host::Bridge` over a real `VesselSession`, the snapshot the
//! page gets, and every inventory feature (VE-01..49, `docs/pressure-vessel-workbench-redesign.md`) reached through it.
//! The tree, ribbon and step states (VE-44, VE-45, VE-49) are the page's panes, header actions and step marks.

use crate::gpu_viewer::editor::vessel::VesselSession;
use crate::page_host::bridge::Bridge;
use crate::toolboxes::pressure_vessel::model::{self, FieldRow, NumberTarget};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

type B = Bridge<VesselSession>;

fn bridge() -> (B, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let session = VesselSession::open(&dir.path().join("vessel.json")).unwrap();
    (Bridge::new(session), dir)
}

/// The whole snapshot again (a page that has just loaded gets everything), whatever changed or not.
fn fresh(b: &mut B) -> Value {
    b.handle(&json!({"op": "ready"}));
    b.tick().into_iter().find(|m| m["t"] == "snap").expect("a snapshot")
}

fn picture(b: &mut B) -> Value {
    b.handle(&json!({"op": "ready"}));
    b.tick().into_iter().find(|m| m["t"] == "scene").expect("a picture")
}

fn items(cards: &Value) -> Vec<&Value> {
    cards.as_array().unwrap().iter().flat_map(|c| c["items"].as_array().unwrap()).collect()
}

/// The first input row labelled exactly `label`.
fn input<'a>(s: &'a Value, label: &str) -> &'a Value {
    items(&s["inputs"]).into_iter().find(|i| i["label"] == label).unwrap_or_else(|| panic!("no input {label}"))
}

fn value(s: &Value, label: &str) -> String {
    input(s, label)["value"].as_str().unwrap().to_string()
}

fn card<'a>(s: &'a Value, pane: &str, id: &str) -> Option<&'a Value> {
    s[pane].as_array().unwrap().iter().find(|c| c["id"] == id)
}

/// Every text of a card, joined: labels, values, lines and verdicts.
fn text(s: &Value, pane: &str, id: &str) -> String {
    let c = card(s, pane, id).unwrap_or_else(|| panic!("no {pane} card {id}"));
    c["items"].as_array().unwrap().iter().map(|i| ["label", "value", "text", "headline", "detail"].iter().filter_map(|k| i[*k].as_str()).collect::<Vec<_>>().join("  ")).collect::<Vec<_>>().join("\n")
}

fn click(b: &mut B, s: &Value, action: &Value) {
    b.handle(&json!({"op": "act", "g": s["g"], "i": action}));
}

/// Click the `nth` input row (or row button) labelled `label` and return the new snapshot.
fn click_row(b: &mut B, label: &str, nth: usize) -> Value {
    let s = fresh(b);
    let i = items(&s["inputs"]).into_iter().filter(|i| i["label"] == label || i["text"] == label).nth(nth).unwrap_or_else(|| panic!("no row {label} #{nth}")).clone();
    click(b, &s, &i["action"]);
    fresh(b)
}

fn type_into(b: &mut B, label: &str, typed: &str) -> Value {
    let s = fresh(b);
    b.handle(&json!({"op": "field", "g": s["g"], "i": input(&s, label)["action"], "text": typed}));
    fresh(b)
}

/// A header action or menu entry by its label.
fn entry(s: &Value, menu: Option<&str>, label: &str) -> Value {
    let list = match menu {
        None => &s["actions"],
        Some(m) => &s["menus"].as_array().unwrap().iter().find(|x| x["title"] == m).unwrap_or_else(|| panic!("no menu {m}"))["items"],
    };
    list.as_array().unwrap().iter().find(|e| e["label"] == label).unwrap_or_else(|| panic!("no entry {label}")).clone()
}

fn press(b: &mut B, menu: Option<&str>, label: &str) -> Value {
    let s = fresh(b);
    click(b, &s, &entry(&s, menu, label)["action"]);
    fresh(b)
}

/// Wait for the line run's wall solve (the "solving walls" chip goes).
fn settle(b: &mut B) -> Value {
    let start = Instant::now();
    loop {
        b.tick();
        let s = fresh(b);
        if !s["chips"].as_array().unwrap().iter().any(|c| c["text"] == "solving walls") {
            return s;
        }
        assert!(start.elapsed() < Duration::from_secs(120), "the wall solve did not finish");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The line run view's items of one kind.
fn line_items<'a>(s: &'a Value, kind: &str) -> Vec<&'a Value> {
    card(s, "under", "vessel-line-page").map_or_else(Vec::new, |c| c["items"].as_array().unwrap().iter().filter(|i| i["k"] == kind).collect())
}

struct Inventory(BTreeSet<u8>);
impl Inventory {
    #[track_caller]
    fn check(&mut self, ids: &[u8], holds: bool, what: &str) {
        assert!(holds, "VE-{ids:?}: {what}");
        self.0.extend(ids);
    }
}

#[test]
fn the_page_and_the_files_it_names_are_served() {
    crate::html_kit::assets::check_page(super::ui::asset, "Pressure Vessel");
}

#[test]
fn every_inventory_feature_is_reached_through_the_page() {
    let (mut b, dir) = bridge();
    let mut ve = Inventory(BTreeSet::new());
    let s = fresh(&mut b);

    // Numbers: each is an edit box with its explanation as a tooltip, and a typed value reaches the model.
    let ids = [(NumberTarget::OuterDiameter, 1, 8.0), (NumberTarget::WallThickness, 2, 0.9), (NumberTarget::CorrosionAllowance, 3, 0.05), (NumberTarget::MillUndertolerance, 4, 5.0), (NumberTarget::InternalPressure, 5, 4000.0), (NumberTarget::ExternalPressure, 6, 50.0), (NumberTarget::RequiredMs, 8, 0.1), (NumberTarget::UnsupportedLength, 9, 24.0), (NumberTarget::TemperatureDifferential, 10, 10.0), (NumberTarget::HeadRadius, 12, 25.0), (NumberTarget::HeadCrownRadius, 13, 50.0), (NumberTarget::HeadKnuckleRadius, 14, 5.0), (NumberTarget::HeadAllowableStress, 15, 18000.0), (NumberTarget::HeadEfficiency, 16, 0.85), (NumberTarget::HeadPressure, 17, 250.0)];
    for (target, id, v) in ids {
        let label = model::row_label(FieldRow::Number(target));
        assert_eq!(input(&s, label)["kind"], "number", "{label}");
        assert!(s["hints"][label].as_str().is_some_and(|h| !h.is_empty()), "{label} has no tooltip");
        let after = type_into(&mut b, label, &v.to_string());
        let shown = value(&after, label);
        let number: f64 = shown.split_whitespace().next().unwrap().trim_end_matches('%').parse().unwrap_or_else(|_| panic!("{label}: {shown}"));
        ve.check(&[id], (number - v).abs() < 1e-9, &format!("{label} shows {shown}"));
    }
    // A refused value stays in its box with the reason and changes nothing; a non-number is refused at the bridge.
    let s = type_into(&mut b, "Outer Diameter", "-1");
    ve.check(&[1], value(&s, "Outer Diameter") == "-1" && s["status"].as_str().unwrap().contains("greater than zero"), "refused value");
    let s = type_into(&mut b, "Outer Diameter", "1/4");
    ve.check(&[1], s["status"].as_str().unwrap().contains("is not a number"), "non-number");
    b.handle(&json!({"op": "key", "key": "Escape"}));
    ve.check(&[1], value(&fresh(&mut b), "Outer Diameter").starts_with("8"), "Escape drops the refused text");

    let ends = value(&fresh(&mut b), "End Condition");
    let s = click_row(&mut b, "End Condition", 0);
    ve.check(&[7], value(&s, "End Condition") != ends, "end condition toggles");
    let component = value(&s, "Component");
    let s = click_row(&mut b, "Component", 0);
    ve.check(&[11], value(&s, "Component") != component, "code component cycles");
    click_row(&mut b, "Component", 0);

    // The material picker, the form for one's own material and Escape's order (form, list, closed).
    let s = click_row(&mut b, "Material", 0);
    let rows = s["valueCard"]["rows"].as_array().unwrap();
    ve.check(&[18], rows.iter().filter(|r| r["k"] == "choice").count() > 5 && rows.iter().any(|r| r["text"].as_str().is_some_and(|t| t.contains("more: type to narrow"))), "picker list");
    b.handle(&json!({"op": "card", "index": 0, "text": "4130"}));
    let s = fresh(&mut b);
    let hit = s["valueCard"]["rows"].as_array().unwrap().iter().find(|r| r["k"] == "choice").unwrap().clone();
    ve.check(&[18], hit["label"].as_str().unwrap().contains("4130"), "search narrows");
    click(&mut b, &s, &hit["action"]);
    let s = fresh(&mut b);
    ve.check(&[18], s["valueCard"].is_null() && value(&s, "Material") == hit["label"].as_str().unwrap(), "pick selects");
    let s = click_row(&mut b, "Material", 0);
    let add = s["valueCard"]["rows"].as_array().unwrap().iter().find(|r| r["label"] == "Add a material").unwrap().clone();
    click(&mut b, &s, &add["action"]);
    let s = fresh(&mut b);
    ve.check(&[19], s["valueCard"]["title"] == "New material", "form opens");
    b.handle(&json!({"op": "key", "key": "Escape"}));
    ve.check(&[18, 19], fresh(&mut b)["valueCard"]["title"] == "Material", "Escape leaves the form first");
    b.handle(&json!({"op": "key", "key": "Escape"}));
    ve.check(&[18], fresh(&mut b)["valueCard"].is_null(), "Escape then closes the list");

    // The requirement rows, the class and the allowables.
    let s = fresh(&mut b);
    let count = |s: &Value| items(&s["inputs"]).iter().filter(|i| i["label"] == "Factor").count();
    let had = count(&s);
    ve.check(&[21], had >= 3 && value(&s, "Label").len() > 0, "seeded rows");
    ve.check(&[24], text(&s, "inputs", "vessel-requirements").contains("Factors and required margins are yours"), "neutral seed hint");
    let s = click_row(&mut b, "+ Add requirement", 0);
    ve.check(&[21], count(&s) == had + 1, "row added");
    let criterion = value(&s, "Criterion");
    let s = click_row(&mut b, "Criterion", 0);
    ve.check(&[21], value(&s, "Criterion") != criterion, "criterion cycles");
    ve.check(&[21], value(&type_into(&mut b, "Label", "Proof"), "Label") == "Proof", "label typed");
    ve.check(&[21], value(&type_into(&mut b, "Factor", "1.5"), "Factor") == "1.5", "factor typed");
    ve.check(&[21], value(&type_into(&mut b, "Required MS", "0.25"), "Required MS") == "0.25", "required margin typed");
    let s = click_row(&mut b, "Remove requirement", had);
    ve.check(&[21], count(&s) == had, "row removed");
    let class = value(&s, "Material class");
    ve.check(&[22], value(&click_row(&mut b, "Material class", 0), "Material class") != class, "class toggles");
    click_row(&mut b, "Material class", 0);
    let s = type_into(&mut b, "Yield strength (ksi)", "33");
    ve.check(&[23], value(&s, "Yield strength (ksi)") == "33" && card(&s, "inputs", "vessel-allowables").unwrap()["folded"] == true, "override, folded card");

    // The result cards.
    let s = fresh(&mut b);
    ve.check(&[31, 48], text(&s, "results", "vessel-result").contains("Margin of safety") && text(&s, "results", "vessel-result").contains("Classification") && text(&s, "results", "vessel-verdict").contains("checks pass"), "result and verdict");
    ve.check(&[48], s["status"].as_str().unwrap().contains("governs") || s["status"].as_str().unwrap().len() > 0, "status line");
    let checks = text(&s, "results", "vessel-checks");
    ve.check(&[32], checks.contains("MS") && checks.contains("Buckling") && checks.contains("Thermal"), &checks);
    ve.check(&[33], text(&s, "results", "vessel-thickness").contains("Minimum remaining wall") && text(&s, "results", "vessel-thickness").contains("Minimum nominal wall"), "minimum wall");
    ve.check(&[34], text(&s, "results", "vessel-wall").contains("C1") && text(&s, "results", "vessel-wall").contains("von Mises / Tresca"), "surface stresses");
    ve.check(&[35], text(&s, "results", "vessel-heads").contains("MAWP"), "code check");
    ve.check(&[36], text(&s, "results", "vessel-drawing").contains("to scale"), "drawing card");
    let walls = items(&s["results"]).into_iter().find(|i| i["k"] == "table").expect("the walls table");
    ve.check(&[37], walls["rows"].as_array().unwrap().iter().any(|r| r["cells"][1]["k"] == "wall") && walls["footer"].as_str().unwrap().contains("Governing wall"), "walls table");
    let curves = items(&s["under"]).into_iter().find(|i| i["k"] == "plot").expect("the through-wall plot");
    ve.check(&[34], curves["series"].as_array().unwrap().len() == 4, "through-wall curves");

    // The 3D picture: five stresses, hoop first; nothing drawn for inputs that make no vessel.
    let scene = picture(&mut b);
    let fields: Vec<&str> = scene["fields"].as_array().unwrap().iter().filter_map(|f| f["label"].as_str()).collect();
    ve.check(&[43], scene["field"] == "Hoop stress" && fields.len() == 4 && scene["empty"] == false && scene["n"].as_u64().unwrap() > 100, "picture");
    let s = type_into(&mut b, "Wall Thickness", "40");
    ve.check(&[43], picture(&mut b)["empty"] == true && s["modelTitle"] == "nothing to draw" && text(&s, "results", "vessel-verdict").contains("INVALID"), "no vessel");
    press(&mut b, None, "Undo");

    // Menus and header actions (the ribbon), Undo / Redo / Save / Export, conflict, reload and recovery.
    let s = fresh(&mut b);
    let menus: Vec<&str> = s["menus"].as_array().unwrap().iter().filter_map(|m| m["title"].as_str()).collect();
    ve.check(&[45, 46], menus == ["File", "Edit", "Tools"] && ["End condition", "Code component", "Material", "Line run"].iter().all(|l| !entry(&s, Some("Tools"), l).is_null()), "menus");
    ve.check(&[44], ["vessel-geometry", "vessel-material", "vessel-requirements"].iter().all(|id| card(&s, "inputs", id).is_some()) && card(&s, "results", "vessel-checks").is_some(), "sections are cards");
    let s = press(&mut b, None, "Undo");
    ve.check(&[48], entry(&s, None, "Redo")["enabled"] == true, "undo then redo");
    press(&mut b, None, "Redo");
    ve.check(&[48], fresh(&mut b)["chips"].as_array().unwrap().iter().any(|c| c["text"] == "not saved yet" || c["text"] == "unsaved"), "dirty marker");
    b.flush_recovery_now();
    ve.check(&[48], dir.path().join("vessel.recovery.json").is_file(), "recovery snapshot");
    let s = press(&mut b, None, "Save");
    ve.check(&[48, 49], s["chips"].as_array().unwrap().iter().any(|c| c["text"] == "saved") && dir.path().join("vessel.json").is_file(), "saved");
    let report = card(&s, "results", "vessel-report").expect("the report text")["items"].as_array().unwrap().len();
    let s = press(&mut b, None, "Export report");
    ve.check(&[47], report > 10 && dir.path().join("vessel.report.txt").is_file() && s["status"].as_str().unwrap().contains("Report written"), "report");
    std::fs::write(dir.path().join("vessel.json"), "{\"version\":5,\"numbers\":{\"outer diameter\":7.0}}").unwrap();
    type_into(&mut b, "Outer Diameter", "9");
    let s = press(&mut b, Some("File"), "Save");
    ve.check(&[48], s["status"].as_str().unwrap().starts_with("Save conflict"), "conflict");
    ve.check(&[48], value(&press(&mut b, Some("File"), "Reload from file"), "Outer Diameter").starts_with("7"), "reload");

    // A material of one's own travels in the case file and is added and selected on open.
    std::fs::write(dir.path().join("vessel.json"), "{\"version\":5,\"material\":\"Case alloy\",\"custom_material\":{\"name\":\"Case alloy\",\"e_ksi\":29000.0,\"sy_ksi\":100.0,\"ftu_ksi\":120.0,\"nu\":0.3,\"alpha_u_f\":6.5}}").unwrap();
    ve.check(&[20], value(&press(&mut b, Some("File"), "Reload from file"), "Material") == "Case alloy", "a custom material travels with the case");

    // The line run.
    let s = press(&mut b, Some("Tools"), "Line run");
    ve.check(&[25, 42], s["show"] == "sketch0" && s["views"].as_array().unwrap().len() == 2, "line run view");
    ve.check(&[26], ["Run length (in)", "Contents weight (lbf/in)", "Tube weight density (lbf/in3)"].iter().all(|l| input(&s, l)["kind"] == "number"), "run fields");
    ve.check(&[26], value(&type_into(&mut b, "Run length (in)", "90"), "Run length (in)") == "90", "length typed");
    let supports = |s: &Value| items(&s["inputs"]).iter().filter(|i| i["text"] == "  Remove support").count();
    let had = supports(&fresh(&mut b));
    let s = click_row(&mut b, "+ Add support", 0);
    ve.check(&[27], supports(&s) == had + 1, "support added");
    let anchor = value(&s, "  Axial anchor");
    ve.check(&[27], value(&click_row(&mut b, "  Axial anchor", 0), "  Axial anchor") != anchor, "anchor toggles");
    let fixed = value(&fresh(&mut b), "  Rotation fixed");
    ve.check(&[27], value(&click_row(&mut b, "  Rotation fixed", 0), "  Rotation fixed") != fixed, "rotation toggles");
    ve.check(&[27], supports(&click_row(&mut b, "  Remove support", had)) == had, "support removed");
    let s = click_row(&mut b, "+ Add point load (a valve, a fitting)", 0);
    ve.check(&[28], value(&s, "Load 1 label").len() > 0 && value(&type_into(&mut b, "  Weight (lbf)", "25"), "  Weight (lbf)") == "25", "load added");
    let cases = |s: &Value| line_items(s, "pills")[1]["items"].as_array().unwrap().len();
    let had = cases(&fresh(&mut b));
    let s = click_row(&mut b, "+ Add case", 0);
    ve.check(&[29, 42], cases(&s) == had + 1, "case added");
    let pill = line_items(&s, "pills")[1]["items"][0].clone();
    click(&mut b, &s, &pill["action"]);
    ve.check(&[29], line_items(&fresh(&mut b), "pills")[1]["items"][0]["selected"] == true, "case selected");
    let ends = value(&fresh(&mut b), "  Ends");
    ve.check(&[29], value(&click_row(&mut b, "  Ends", 0), "  Ends") != ends, "case ends toggle");
    ve.check(&[29], cases(&click_row(&mut b, "  Remove case", 1)) == had, "case removed");

    let s = settle(&mut b);
    let run = line_items(&s, "run")[0];
    ve.check(&[42], run["curve"].as_array().unwrap().len() > 2 && !run["supports"].as_array().unwrap().is_empty() && run["loads"].as_array().unwrap().len() == 1, "drawing with margin curve");
    let table = line_items(&s, "table").into_iter().find(|t| !t["add"].is_null()).expect("the editable table").clone();
    ve.check(&[37, 42], table["rows"][0]["cells"][0]["k"] == "edit" && table["rows"][0]["cells"][4]["k"] == "wall", &format!("editable table on the run view: {table}"));
    let rows = table["rows"].as_array().unwrap().len();
    click(&mut b, &s, &table["add"]["action"]);
    let s = settle(&mut b);
    let added = line_items(&s, "table").into_iter().find(|t| !t["add"].is_null()).unwrap().clone();
    ve.check(&[37], added["rows"].as_array().unwrap().len() == rows + 1, "row added from the table");
    b.handle(&json!({"op": "field", "g": s["g"], "i": added["rows"][0]["cells"][0]["action"], "text": "Burst"}));
    let s = settle(&mut b);
    ve.check(&[37], line_items(&s, "table").iter().any(|t| t["rows"][0]["cells"][0]["text"] == "Burst"), "cell typed");
    ve.check(&[38, 39, 41], ["vessel-tube", "vessel-governing", "vessel-reactions"].iter().all(|id| card(&s, "results", id).is_some()), "run result cards");

    let s = click_row(&mut b, "Segment between two supports", 0);
    ve.check(&[30], value(&s, "Segment between two supports") == "On" && input(&s, "  Condition")["kind"] == "cycle", "segment on");
    let loads = |s: &Value| items(&s["inputs"]).iter().filter(|i| i["text"] == "  Remove load").count();
    let had = loads(&s);
    ve.check(&[30], loads(&click_row(&mut b, "  + Valve or fitting at this end", 1)) == had + 1, "valve at an end");
    click_row(&mut b, "Bound (pinned and clamped)", 0);
    let s = settle(&mut b);
    ve.check(
        &[30, 40, 42],
        card(&s, "results", "vessel-bound").is_some()
            && line_items(&s, "table").iter().any(|t| t["columns"].as_array().unwrap().iter().any(|c| c["title"] == "Clamped"))
            && line_items(&s, "line").iter().any(|l| l["text"].as_str().is_some_and(|t| t.contains("idealisation"))),
        &format!(
            "bound and note: vessel-bound={:?}, bounds={:?}, line_result={:?}, tables={:?}, lines={:?}",
            card(&s, "results", "vessel-bound").is_some(),
            b.session().model().bounds.is_some(),
            b.session().model().line_result.as_ref().map(|r| r.as_ref().map(|_| "Ok")),
            line_items(&s, "table").len(),
            line_items(&s, "line"),
        ),
    );
    let s = press(&mut b, None, "Export report");
    ve.check(&[47], s["status"].as_str().unwrap().contains("Report written"), "report with the run");

    // Another view does not lose the run; turning it off returns the cylinder.
    let s = fresh(&mut b);
    let model_view = s["views"][0]["action"].clone();
    click(&mut b, &s, &model_view);
    ve.check(&[42], fresh(&mut b)["show"] == "model", "3D view while the run is on");
    let s = press(&mut b, Some("Tools"), "Line run");
    ve.check(&[25], s["show"] == "model" && s["views"].as_array().unwrap().is_empty() && card(&s, "under", "vessel-line-page").is_none(), "run off");

    let all: BTreeSet<u8> = (1..=49).collect();
    assert_eq!(all.difference(&ve.0).collect::<Vec<_>>(), Vec::<&u8>::new(), "inventory ids not reached");
}

#[test]
fn a_line_run_case_opens_and_undoes_without_repeating_its_work() {
    let (mut b, _dir) = bridge();
    press(&mut b, Some("Tools"), "Line run");
    settle(&mut b);
    type_into(&mut b, "Run length (in)", "100");
    let start = Instant::now();
    press(&mut b, None, "Undo");
    press(&mut b, None, "Redo");
    // One recompute each (it was fifteen): generous for a debug build.
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
}

/// Writes the messages a page would get (the 3D picture, then the line run) as JSON, for a browser render harness, and
/// prints the open / edit latency and the payload sizes:
/// `VESSEL_DUMP=/path/dump.json cargo test -p app-tui --lib dump_the_vessel_messages -- --ignored --nocapture`.
#[test]
#[ignore = "writes a file for the render harness; needs VESSEL_DUMP"]
fn dump_the_vessel_messages_for_the_render_harness() {
    let Ok(out) = std::env::var("VESSEL_DUMP") else { return };
    let t = Instant::now();
    let (mut b, _dir) = bridge();
    let first = b.tick();
    let open = t.elapsed();
    let bytes = |m: &[Value], kind: &str| m.iter().filter(|m| m["t"] == kind).map(|m| m.to_string().len()).sum::<usize>();
    eprintln!("open and first tick: {open:?}; snapshot {} bytes, scene {} bytes", bytes(&first, "snap"), bytes(&first, "scene"));
    let slowest = |b: &mut B, label: &str, values: &[&str]| {
        values.iter().map(|v| {
            let s = fresh(b);
            let i = input(&s, label)["action"].clone();
            let t = Instant::now();
            b.handle(&json!({"op": "field", "g": s["g"], "i": i, "text": v}));
            b.tick();
            t.elapsed()
        }).max().unwrap()
    };
    eprintln!("slowest typed edit to messages: {:?}", slowest(&mut b, "Outer Diameter", &["7", "8", "9", "6"]));
    let model = first;
    press(&mut b, Some("Tools"), "Line run");
    settle(&mut b);
    eprintln!("slowest typed edit with the line run on: {:?}", slowest(&mut b, "Run length (in)", &["90", "110", "100", "120"]));
    settle(&mut b);
    b.handle(&json!({"op": "ready"}));
    let line = b.tick();
    eprintln!("line run: snapshot {} bytes", bytes(&line, "snap"));
    std::fs::write(out, json!({"model": model, "line": line}).to_string()).unwrap();
}
