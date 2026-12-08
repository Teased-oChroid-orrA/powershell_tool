//! The Eccentric Bushing page's host tests: the generic `page_host::Bridge` over a real `EccentricSession`, the snapshot
//! the page gets and every inventory feature (EC-01..47, `docs/eccentric-workbench-redesign.md`) reachable through it.

use crate::gpu_viewer::editor::eccentric::EccentricSession;
use crate::page_host::bridge::Bridge;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

type B = Bridge<EccentricSession>;

fn bridge() -> (B, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let session = EccentricSession::open(&dir.path().join("ecc.json")).unwrap();
    (Bridge::new(session), dir)
}

fn snap(b: &mut B) -> Value {
    b.tick().into_iter().find(|m| m["t"] == "snap").expect("a snapshot")
}

fn items(cards: &Value) -> impl Iterator<Item = &Value> {
    cards.as_array().unwrap().iter().flat_map(|c| c["items"].as_array().unwrap())
}

/// The first input item whose label contains `label`.
fn input<'a>(s: &'a Value, label: &str) -> &'a Value {
    items(&s["inputs"]).find(|i| i["label"].as_str().is_some_and(|l| l.contains(label))).unwrap_or_else(|| panic!("no input {label}"))
}

fn card<'a>(s: &'a Value, id: &str) -> Option<&'a Value> {
    s["results"].as_array().unwrap().iter().chain(s["under"].as_array().unwrap()).find(|c| c["id"] == id)
}

/// A button (`Chips` entry or header action) by its label.
fn button(s: &Value, label: &str) -> Value {
    let chips = items(&s["results"]).filter(|i| i["k"] == "chips").flat_map(|i| i["chips"].as_array().unwrap().iter());
    s["actions"].as_array().unwrap().iter().chain(chips).find(|e| e["label"] == label).unwrap_or_else(|| panic!("no button {label}")).clone()
}

fn click(b: &mut B, s: &Value, action: &Value) {
    b.handle(&json!({"op": "act", "g": s["g"], "i": action}));
}

/// Tick until `done` holds for a snapshot (a solve is on a thread).
fn until(b: &mut B, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let t = Instant::now();
    let mut last = snap_or_none(b);
    loop {
        if let Some(s) = &last {
            if done(s) {
                return s.clone();
            }
        }
        assert!(t.elapsed() < Duration::from_secs(300), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
        if let Some(s) = snap_or_none(b) {
            last = Some(s);
        }
    }
}

fn snap_or_none(b: &mut B) -> Option<Value> {
    b.tick().into_iter().find(|m| m["t"] == "snap")
}

#[test]
fn the_page_assets_are_built_in_and_forbid_the_network() {
    crate::html_kit::assets::check_page(super::ui::asset, "Eccentric Bushing");
    assert!(super::ui::asset("view.js").is_some() && super::ui::asset("panes.js").is_some());
}

#[test]
fn the_first_tick_sends_the_whole_case_and_a_quiet_one_nothing() {
    let (mut b, _dir) = bridge();
    let first = b.tick();
    assert_eq!(first.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["snap", "scene", "sketch"]);
    let s = &first[0];
    assert_eq!(s["title"], "Eccentric bushing | ecc");
    assert_eq!(s["views"].as_array().unwrap().iter().map(|v| v["label"].as_str().unwrap()).collect::<Vec<_>>(), ["Inputs picture", "Solved model"]);
    assert_eq!(s["views"][1]["enabled"], false, "the solved model needs an analysis first");
    assert!(card(s, "eccentric-actions").is_some() && card(s, "eccentric-verdict").is_none());
    assert!(first[1]["parts"].is_boolean(), "the scene says whether it is coloured by part");
    // The mesh is built on a thread; once it is, the picture of the inputs is coloured by part (a key the page can recolour).
    let t = Instant::now();
    let mut parts = first[1]["parts"] == true;
    while !parts && t.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(50));
        parts = b.tick().iter().any(|m| m["t"] == "scene" && m["parts"] == true);
    }
    assert!(parts, "the picture of the inputs is coloured by part once the mesh exists");
    b.tick();
    assert!(b.tick().is_empty(), "nothing changed");
    b.handle(&json!({"op": "ready"}));
    assert_eq!(b.tick().iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["snap", "scene", "sketch"], "a reloaded page gets everything again");
}

#[test]
fn typing_an_offset_is_one_undoable_edit_and_a_non_number_changes_nothing() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let offset = input(&s, "Offset e");
    let before = offset["value"].clone();
    assert_eq!(offset["kind"], "number");
    b.handle(&json!({"op": "field", "g": s["g"], "i": offset["action"], "text": "0.031"}));
    let s2 = snap(&mut b);
    assert_eq!(input(&s2, "Offset e")["value"], "0.0310 in");
    assert!(s2["title"].as_str().unwrap().ends_with(" *"), "unsaved now");
    let undo = button(&s2, "Undo");
    assert_eq!(undo["enabled"], true);
    click(&mut b, &s2, &undo["action"]);
    let s3 = snap(&mut b);
    assert_eq!(input(&s3, "Offset e")["value"], before);
    // "1e" is not a number: the value stays, the status says so.
    b.handle(&json!({"op": "field", "g": s3["g"], "i": input(&s3, "Offset e")["action"], "text": "1e"}));
    let s4 = snap(&mut b);
    assert_eq!(input(&s4, "Offset e")["value"], before);
}

#[test]
fn an_analysis_gives_the_verdict_the_solved_model_and_goes_stale_when_an_input_changes() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    click(&mut b, &s, &button(&s, "Analyse")["action"]);
    let s = until(&mut b, "the spin check", |s| card(s, "eccentric-verdict").is_some());
    let verdict = items(&json!([card(&s, "eccentric-verdict").unwrap()])).find(|i| i["k"] == "verdict").unwrap().clone();
    assert!(["HOLDS", "SPINS", "THIN WALL", "NO SPIN TORQUE"].contains(&verdict["headline"].as_str().unwrap()), "{verdict}");
    assert_eq!(card(&s, "eccentric-verdict").unwrap()["tag"], "current");
    assert_eq!(s["views"][1]["enabled"], true, "the solved model is offered");
    assert!(s["chips"].as_array().unwrap().iter().any(|c| ["HOLDS", "SPINS", "THIN WALL", "NO SPIN TORQUE"].contains(&c["text"].as_str().unwrap())));
    // The pressure profile is a plot under the views once its switch is on.
    let on = button(&s, "Pressure profile");
    click(&mut b, &s, &on["action"]);
    let s = snap(&mut b);
    let plot = items(&s["under"]).find(|i| i["k"] == "plot").expect("the profile plot");
    assert_eq!(plot["series"].as_array().unwrap().len(), 2);
    // An edit makes it stale.
    b.handle(&json!({"op": "field", "g": s["g"], "i": input(&s, "Offset e")["action"], "text": "0.033"}));
    let s = snap(&mut b);
    assert_eq!(card(&s, "eccentric-verdict").unwrap()["tag"], "stale");
    assert_eq!(s["views"][1]["enabled"], false);
}

// ------------------------------------------------------------------ the inventory (EC-01..47), walked through the page's bridge

/// The whole snapshot again (a page that has just loaded gets everything), whatever changed or not.
fn fresh(b: &mut B) -> Value {
    b.handle(&json!({"op": "ready"}));
    snap(b)
}

/// Type `text` into the input labelled `label` and return the new snapshot.
fn type_into(b: &mut B, label: &str, text: &str) -> Value {
    let s = fresh(b);
    b.handle(&json!({"op": "field", "g": s["g"], "i": input(&s, label)["action"], "text": text}));
    fresh(b)
}

/// Click the input (a cycle or a fold) labelled `label` and return the new snapshot.
fn click_input(b: &mut B, label: &str) -> Value {
    let s = fresh(b);
    click(b, &s, &input(&s, label)["action"]);
    fresh(b)
}

/// The action of a text row (`line`) in the cards.
fn line_action(s: &Value, text: &str) -> Value {
    items(&s["inputs"]).chain(items(&s["results"])).find(|i| i["k"] == "line" && i["text"] == text).unwrap_or_else(|| panic!("no row {text}"))["action"].clone()
}

/// A row of the "From the Bushing case" card by its exact label.
fn case_row<'a>(s: &'a Value, label: &str) -> &'a Value {
    let card = s["inputs"].as_array().unwrap().iter().find(|c| c["id"] == "eccentric-bushing-case").expect("the case card");
    card["items"].as_array().unwrap().iter().find(|i| i["label"] == label).unwrap_or_else(|| panic!("no case row {label}"))
}

/// A menu entry by menu and label.
fn menu_entry(s: &Value, menu: &str, label: &str) -> Value {
    let m = s["menus"].as_array().unwrap().iter().find(|m| m["title"] == menu).unwrap_or_else(|| panic!("no menu {menu}"));
    m["items"].as_array().unwrap().iter().find(|e| e["label"] == label).unwrap_or_else(|| panic!("no {menu} > {label}")).clone()
}

fn value(s: &Value, label: &str) -> String {
    input(s, label)["value"].as_str().unwrap().to_string()
}

fn status(s: &Value) -> String {
    s["status"].as_str().unwrap_or_default().to_string()
}

#[test]
fn ec01_to_ec13_every_input_takes_a_typed_value_with_the_same_clamps_and_the_advanced_rows_cycle() {
    let (mut b, _dir) = bridge();
    // EC-01..05: the five numbers, each with its unit and the session's own clamps.
    assert_eq!(value(&type_into(&mut b, "Offset e", "0.031"), "Offset e"), "0.0310 in");
    assert_eq!(value(&type_into(&mut b, "Load Angle", "450"), "Load Angle"), "90.0 deg", "an angle wraps into 0..360");
    assert_eq!(value(&type_into(&mut b, "Boss OD / Bore", "1"), "Boss OD / Bore"), "1.50 x", "a boss thinner than 1.5 bores is raised to it");
    assert_eq!(value(&type_into(&mut b, "Pin Clearance", "0.002"), "Pin Clearance"), "0.0020 in");
    assert_eq!(value(&type_into(&mut b, "Pin Friction", "5"), "Pin Friction"), "2.00", "friction is at most 2");
    // EC-13: a typed non-number keeps the value and says so.
    let kept = type_into(&mut b, "Pin Friction", "abc");
    assert_eq!(value(&kept, "Pin Friction"), "2.00");
    assert!(status(&kept).contains("not changed") && status(&kept).contains("is not a number"), "EC-47: {}", status(&kept));
    // EC-06: the advanced rows are folded until asked for, and the fold is one click.
    let s = fresh(&mut b);
    assert_eq!(input(&s, "Advanced settings")["kind"], "advanced");
    assert_eq!(input(&s, "Advanced settings")["value"], "hidden");
    assert!(!items(&s["inputs"]).any(|i| i["label"].as_str().is_some_and(|l| l.contains("Axial"))), "folded: no advanced row yet");
    let open = click_input(&mut b, "Advanced settings");
    assert_eq!(input(&open, "Advanced settings")["value"], "shown");
    // EC-07..12: the cycles change on a click, the two numbers take typed values.
    for label in ["Axial Condition", "Housing", "Capacity Basis", "Direct Spin Check"] {
        let before = value(&open, label);
        assert_eq!(input(&open, label)["kind"], "cycle", "{label}");
        assert_ne!(value(&click_input(&mut b, label), label), before, "{label} flips on a click");
    }
    assert_eq!(value(&type_into(&mut b, "Pin Poisson", "0.9"), "Pin Poisson"), "0.49", "Poisson's ratio stays below 0.5");
    let modulus = value(&fresh(&mut b), "Pin Modulus");
    let moved = value(&type_into(&mut b, "Pin Modulus", "20"), "Pin Modulus");
    assert_ne!(moved, modulus, "the pin modulus took the typed value");
    // The fold closes again and the values stay: the switches work shut.
    let shut = click_input(&mut b, "Advanced settings");
    assert_eq!(input(&shut, "Advanced settings")["value"], "hidden");
}

#[test]
fn ec14_to_ec19_the_bushing_case_card_the_picker_reload_and_the_fea_link() {
    let (mut b, dir) = bridge();
    let s = fresh(&mut b);
    // EC-14: the read-only rows of the Bushing case, the file and its note.
    for label in ["Case file", "Bore", "Bushing ID", "Interference (dia)", "Friction", "Length", "Pin load", "Housing", "Bushing", "Edge distance", "Minimum wall"] {
        assert_eq!(case_row(&s, label)["kind"], "static", "{label} is shown, not edited here");
    }
    assert!(case_row(&s, "Case file")["value"].as_str().unwrap().contains("not found"), "no case beside the file: the default stands, and it says so");
    // EC-15: the picker is a value card over the page; Esc closes it.
    click(&mut b, &s, &line_action(&s, "Choose the Bushing case"));
    let open = snap(&mut b);
    assert!(!open["valueCard"].is_null(), "the case picker opens as a card");
    b.handle(&json!({"op": "key", "key": "Escape"}));
    assert!(fresh(&mut b)["valueCard"].is_null(), "Esc closes the picker");
    // EC-16: a case written beside the file is taken in by Reload.
    let mut m = crate::toolboxes::bushing::model::BushingModel::default();
    m.commit_number(crate::toolboxes::bushing::model::NumberTarget::Load, 2222.0);
    std::fs::write(dir.path().join("bushing-case.json"), crate::gpu_viewer::editor::bushing::file::BushingFile::capture(&m, "wing").to_json()).unwrap();
    let s = fresh(&mut b);
    click(&mut b, &s, &line_action(&s, "Reload the Bushing case"));
    assert_eq!(case_row(&fresh(&mut b), "Pin load")["value"], "2222 lbf");
    // EC-17: the Bushing workbench is a process of its own, so the row is there and nothing here starts it.
    assert!(line_action(&fresh(&mut b), "Edit it in the Bushing workbench").is_number());
    // EC-19: the File menu sends the model to the FEA workbench and the page then says it is linked.
    let s = fresh(&mut b);
    assert!(!s["chips"].as_array().unwrap().iter().any(|c| c["text"].as_str().unwrap().contains("linked")));
    let fea = menu_entry(&s, "File", "Edit in the FEA workbench");
    assert_eq!(fea["enabled"], true);
    click(&mut b, &s, &fea["action"]);
    let s = fresh(&mut b);
    assert!(s["chips"].as_array().unwrap().iter().any(|c| c["text"].as_str().unwrap().contains("linked to the FEA Workbench")), "{}", status(&s));
}

#[test]
fn ec20_to_ec26_the_runs_start_show_their_card_and_cancel() {
    let (mut b, _dir) = bridge();
    let s = fresh(&mut b);
    // EC-20..23: all four runs are offered as chips and in the Analysis menu.
    for label in ["Analyse", "Maximum offset", "Maximum load", "Sweep"] {
        assert_eq!(button(&s, label)["enabled"], true, "{label}");
        assert_eq!(menu_entry(&s, "Analysis", label)["enabled"], true, "{label}");
    }
    assert_eq!(menu_entry(&s, "Analysis", "Cancel")["reason"], "nothing is running");
    for run in ["Sweep", "Maximum offset", "Maximum load"] {
        let s = fresh(&mut b);
        click(&mut b, &s, &button(&s, run)["action"]);
        // EC-26: the run card names the task, and the header's primary button is Cancel (EC-24).
        let running = until(&mut b, "the run card", |s| card(s, "eccentric-run").is_some());
        assert!(items(&json!([card(&running, "eccentric-run").unwrap()])).any(|i| i["text"].as_str().is_some_and(|t| t.contains("s)"))), "{run}: the card shows the seconds");
        let cancel = running["actions"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(cancel["label"], "Cancel", "{run}");
        if run == "Maximum load" {
            b.handle(&json!({"op": "key", "key": "Escape"})); // EC-47: Esc cancels as well
        } else {
            click(&mut b, &running, &cancel["action"]);
        }
        let stopped = until(&mut b, "the run to stop", |s| s["actions"].as_array().unwrap().last().unwrap()["label"] == "Analyse");
        // A run stopped before it solved anything leaves no message (the session test `a_cancelled_run_stops...` says the same);
        // what matters is that the Cancel button and the run card's own Cancel row are gone.
        assert!(card(&stopped, "eccentric-run").is_none_or(|c| !c.to_string().contains("\"Cancel\"")), "{run}: the run card still offers Cancel");
    }
}

#[test]
fn ec27_to_ec40_the_results_the_exports_the_pictures_and_the_messages() {
    let (mut b, dir) = bridge();
    // EC-37..40: the picture of the inputs first; its keys are the four parts.
    let first = b.tick();
    let scene = first.iter().find(|m| m["t"] == "scene").unwrap();
    assert_eq!(scene["keys"], json!(["Housing", "Support", "Load", "Bushing"]));
    let s = first[0].clone();
    assert_eq!(s["views"][0]["checked"], true, "the picture of the inputs is on show");
    // EC-27: two analyses at different offsets give the verdict, then the earlier one in the history (EC-32).
    click(&mut b, &s, &button(&s, "Analyse")["action"]);
    until(&mut b, "the first spin check", |s| card(s, "eccentric-verdict").is_some() && card(s, "eccentric-run").is_none());
    type_into(&mut b, "Offset e", "0.025");
    let s = fresh(&mut b);
    click(&mut b, &s, &button(&s, "Analyse")["action"]);
    let s = until(&mut b, "the second spin check", |s| card(s, "eccentric-history").is_some() && card(s, "eccentric-run").is_none() && card(s, "eccentric-verdict").is_some_and(|c| c["tag"] == "current"));
    // EC-33 / 34: the basis note is always there.
    assert!(card(&s, "eccentric-note").is_some());
    // EC-37 / 38: the solved model is offered once it is current, and the page can switch to it.
    assert_eq!(s["views"][1]["enabled"], true);
    click(&mut b, &s, &s["views"][1]["action"]);
    let shown = fresh(&mut b);
    assert_eq!(shown["views"][1]["checked"], true);
    assert_eq!(shown["modelTitle"], "solved model");
    // EC-36 / 28: the profile switch is pressed and the plot is in the drawer.
    click(&mut b, &shown, &button(&shown, "Pressure profile")["action"]);
    let s = fresh(&mut b);
    assert_eq!(button(&s, "Pressure profile")["checked"], true);
    assert!(card(&s, "eccentric-profile").is_some());
    // EC-35: the report, the CSV and the fields land beside the case file (the `.vtu` only for the run asked for).
    assert!(!dir.path().join("ecc.vtu").exists(), "no fields were asked for");
    for (label, ext) in [("Report", "report.txt"), ("CSV", "csv")] {
        let s = fresh(&mut b);
        click(&mut b, &s, &button(&s, label)["action"]);
        let _ = fresh(&mut b);
        assert!(dir.path().join(format!("ecc.{ext}")).exists(), "{label} was written");
    }
    let s = fresh(&mut b);
    click(&mut b, &s, &button(&s, "FE fields (.vtu)")["action"]);
    let t = Instant::now();
    while !dir.path().join("ecc.vtu").exists() && t.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_millis(50));
        b.tick();
    }
    assert!(dir.path().join("ecc.vtu").exists(), "the fields were written once the run finished");
}

#[test]
fn ec42_to_ec47_the_menus_say_why_a_step_is_refused_and_save_marks_the_case_clean() {
    let (mut b, dir) = bridge();
    let s = fresh(&mut b);
    // EC-43 / 45: three menus, the same entries as the header (the context menu is the Analysis menu).
    assert_eq!(s["menus"].as_array().unwrap().iter().map(|m| m["title"].as_str().unwrap()).collect::<Vec<_>>(), ["File", "Edit", "Analysis"]);
    // EC-42: a refused entry is sent with its reason; the page shows it as a toast on the click (`data-off`, selftest).
    let redo = menu_entry(&s, "Edit", "Redo");
    assert_eq!(redo["enabled"], false);
    assert_eq!(redo["reason"], "nothing to redo");
    assert_eq!(button(&s, "Redo")["reason"], "nothing to redo");
    assert_eq!(menu_entry(&s, "Analysis", "Cancel")["reason"], "nothing is running");
    // EC-46: an edit is unsaved (the title says so), Save writes the case and clears the mark, Undo and Redo walk back and forth.
    let s = type_into(&mut b, "Offset e", "0.033");
    assert!(s["title"].as_str().unwrap().ends_with(" *"));
    let save = menu_entry(&s, "File", "Save");
    click(&mut b, &s, &save["action"]);
    let s = fresh(&mut b);
    assert!(!s["title"].as_str().unwrap().ends_with(" *"), "saved: {}", status(&s));
    assert!(status(&s).starts_with("Saved "), "EC-47: {}", status(&s));
    assert!(std::fs::read_to_string(dir.path().join("ecc.json")).unwrap().contains("0.033"));
    click(&mut b, &s, &button(&s, "Undo")["action"]);
    let s = fresh(&mut b);
    assert_eq!(value(&s, "Offset e"), "0.0200 in");
    click(&mut b, &s, &button(&s, "Redo")["action"]);
    assert_eq!(value(&fresh(&mut b), "Offset e"), "0.0330 in");
}

/// Dumps what the page receives (the first tick, then everything once an analysis is solved) as JSON for the browser
/// render harness: `ECC_DUMP=/path/dump.json cargo test -p app-tui --lib dump_the_messages_for_the_render_harness -- --ignored`.
#[test]
#[ignore = "writes a file for the render harness; needs ECC_DUMP"]
fn dump_the_messages_for_the_render_harness() {
    let Ok(out) = std::env::var("ECC_DUMP") else { return };
    let (mut b, _dir) = bridge();
    let first = b.tick();
    let s = first[0].clone();
    click(&mut b, &s, &button(&s, "Analyse")["action"]);
    let t = Instant::now();
    let mut solved = Vec::new();
    while t.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_millis(100));
        let msgs = b.tick();
        if msgs.iter().any(|m| m["t"] == "snap" && card(m, "eccentric-verdict").is_some()) {
            solved = msgs;
            break;
        }
    }
    assert!(!solved.is_empty(), "the analysis finished");
    std::fs::write(out, serde_json::to_string(&json!({"first": first, "solved": solved})).unwrap()).unwrap();
}
