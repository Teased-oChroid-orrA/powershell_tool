//! The Bushing page's host tests: the generic `page_host::Bridge` over a real `BushingSession`, the snapshot the page gets
//! and every inventory feature reachable through it (`docs/bushing-workbench-redesign.md`).

use crate::gpu_viewer::editor::bushing::BushingSession;
use crate::page_host::bridge::Bridge;
use crate::page_host::draw;
use serde_json::{json, Value};

fn bridge() -> (Bridge<BushingSession>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut session = BushingSession::open(&dir.path().join("case.json")).unwrap();
    // Never read or write the real library folders.
    session.set_library_dir(dir.path().join("lib"));
    (Bridge::new(session), dir)
}

fn snap(b: &mut Bridge<BushingSession>) -> Value {
    b.tick().into_iter().find(|m| m["t"] == "snap").expect("a snapshot")
}

/// The first input item whose label contains `label`, in the snapshot.
fn input<'a>(s: &'a Value, label: &str) -> &'a Value {
    s["inputs"].as_array().unwrap().iter().flat_map(|c| c["items"].as_array().unwrap()).find(|i| i["label"].as_str().is_some_and(|l| l.contains(label))).unwrap_or_else(|| panic!("no input {label}"))
}

fn click(b: &mut Bridge<BushingSession>, s: &Value, action: &Value) {
    b.handle(&json!({"op": "act", "g": s["g"], "i": action}));
}

#[test]
fn the_first_tick_sends_the_whole_case_and_a_quiet_one_nothing() {
    let (mut b, _dir) = bridge();
    let first = b.tick();
    assert_eq!(first.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["snap", "scene", "sketch"]);
    let s = first[0].clone();
    assert!(s["title"].as_str().unwrap().starts_with("Bushing | "));
    assert_eq!(s["views"].as_array().unwrap().len(), 4);
    assert!(s["results"].as_array().unwrap().iter().any(|c| c["id"] == "bushing-verdict"));
    assert!(s["chips"].as_array().unwrap().iter().any(|c| c["text"].as_str().unwrap().starts_with("REVIEW")), "the default case fails edge sequencing");
    assert!(b.tick().is_empty(), "nothing changed");
    b.handle(&json!({"op": "ready"}));
    let again = b.tick();
    assert_eq!(again.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["snap", "scene", "sketch"], "a reloaded page gets everything again");
}

#[test]
fn typing_into_an_input_is_one_undoable_edit_and_changes_the_verdict() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let edge = input(&s, "Edge Distance");
    assert_eq!(edge["value"], "0.7500 in");
    b.handle(&json!({"op": "field", "g": s["g"], "i": edge["action"], "text": "1.2"}));
    let s2 = snap(&mut b);
    assert_eq!(input(&s2, "Edge Distance")["value"], "1.2000 in");
    assert!(s2["chips"].as_array().unwrap().iter().any(|c| c["text"] == "PASS"), "{:?}", s2["chips"]);
    assert!(s2["title"].as_str().unwrap().ends_with(" *"), "the case is unsaved now");
    // Undo is in the actions and brings the old value back.
    let undo = s2["actions"].as_array().unwrap().iter().find(|e| e["label"] == "Undo").unwrap();
    assert_eq!(undo["enabled"], true);
    click(&mut b, &s2, &undo["action"]);
    assert_eq!(input(&snap(&mut b), "Edge Distance")["value"], "0.7500 in");
}

#[test]
fn typing_into_the_bore_goes_to_the_number_and_does_not_open_the_picker() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let bore = input(&s, "Bore Diameter");
    b.handle(&json!({"op": "field", "g": s["g"], "i": bore["action"], "text": "0.5100"}));
    let s2 = snap(&mut b);
    assert_eq!(input(&s2, "Bore Diameter")["value"], "0.5100 in");
    assert!(s2["valueCard"].is_null(), "no picker opened");
}

#[test]
fn a_value_that_is_not_a_number_changes_nothing_and_says_so() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let load = input(&s, "Load");
    b.handle(&json!({"op": "field", "g": s["g"], "i": load["action"], "text": "abc"}));
    let s2 = snap(&mut b);
    assert_eq!(input(&s2, "Load")["value"], input(&s, "Load")["value"]);
    assert!(s2["status"].as_str().unwrap().contains("not changed"), "{}", s2["status"]);
}

#[test]
fn clicking_the_bore_row_opens_the_picker_as_a_value_card_and_escape_closes_it() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    click(&mut b, &s, &input(&s, "Bore Diameter")["action"]);
    let s2 = snap(&mut b);
    assert!(!s2["valueCard"].is_null());
    assert!(s2["valueCard"]["rows"].as_array().unwrap().iter().any(|r| r["k"] == "choice"));
    b.handle(&json!({"op": "key", "key": "Escape"}));
    assert!(snap(&mut b)["valueCard"].is_null());
}

#[test]
fn a_stale_or_unknown_action_number_is_ignored() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let before = s.clone();
    b.handle(&json!({"op": "act", "g": 9999, "i": 0}));
    b.handle(&json!({"op": "act", "g": s["g"], "i": 99999}));
    b.handle(&json!({"op": "nonsense"}));
    assert!(b.tick().is_empty(), "{before:?}");
}

#[test]
fn the_action_tables_of_older_snapshots_still_answer() {
    let (mut b, _dir) = bridge();
    let old = snap(&mut b);
    let bore_action = input(&old, "Edge Distance")["action"].clone();
    // The page edits twice from the same snapshot (the second message was sent before the host's reply arrived).
    b.handle(&json!({"op": "field", "g": old["g"], "i": bore_action, "text": "0.9"}));
    b.handle(&json!({"op": "field", "g": old["g"], "i": bore_action, "text": "1.1"}));
    assert_eq!(input(&snap(&mut b), "Edge Distance")["value"], "1.1000 in");
}

fn sketch_of(b: &mut Bridge<BushingSession>) -> Value {
    b.tick().into_iter().find(|m| m["t"] == "sketch").expect("a sketch message")
}

#[test]
fn the_page_size_message_lays_each_drawing_out_in_its_room() {
    let (mut b, _dir) = bridge();
    assert!(b.tick().iter().any(|m| m["t"] == "sketch"));
    b.handle(&json!({"op": "size", "panes": [{"w": 420.0, "h": 360.0}, {"w": 420.0, "h": 360.0}], "charW": 6.0, "lineH": 13.0}));
    let m = sketch_of(&mut b);
    assert_eq!(m["any"], true);
    let panes = m["panes"].as_array().unwrap();
    assert_eq!(panes.len(), 2);
    for p in panes {
        assert_eq!((p["w"].as_f64(), p["h"].as_f64()), (Some(420.0), Some(360.0)));
        assert!(!p["labels"].as_array().unwrap().is_empty(), "a drawing carries its labels");
        assert!(!p["strokes"].as_array().unwrap().is_empty());
        assert!(p["title"].as_str().is_some());
    }
    assert!(b.tick().iter().all(|m| m["t"] != "sketch"), "the same room lays nothing out again");
}

#[test]
fn a_drawing_that_is_not_on_show_has_no_room_and_no_layout() {
    let (mut b, _dir) = bridge();
    b.tick();
    b.handle(&json!({"op": "size", "panes": [{"w": 420.0, "h": 360.0}, {}], "charW": 6.0, "lineH": 13.0}));
    let panes = sketch_of(&mut b)["panes"].clone();
    assert!(panes[0].is_object() && panes[1].is_null());
    // A room too small to draw in is no room.
    b.handle(&json!({"op": "size", "panes": [{"w": 10.0, "h": 10.0}, {}], "charW": 6.0, "lineH": 13.0}));
    assert!(sketch_of(&mut b)["panes"][0].is_null());
}

#[test]
fn an_absurd_text_size_is_ignored() {
    let (mut b, _dir) = bridge();
    b.tick();
    b.handle(&json!({"op": "size", "panes": [{"w": 420.0, "h": 360.0}, {}], "charW": 0.0, "lineH": 1e9}));
    assert_eq!(b.text(), draw::Text::default());
}

#[test]
fn the_scene_is_sent_once_with_its_colour_key_labels_and_reset_view_asks_for_isometric() {
    let (mut b, _dir) = bridge();
    let first = b.tick();
    let scene = first.iter().find(|m| m["t"] == "scene").unwrap();
    assert!(scene["triangles"].as_u64().unwrap() > 0);
    assert_eq!(scene["pos"].as_str().unwrap().len(), scene["n"].as_u64().unwrap() as usize * 16, "12 bytes a vertex in base64");
    assert!(scene["keys"].is_array());
    let s = first.iter().find(|m| m["t"] == "snap").unwrap().clone();
    let reset = s["switches"].as_array().unwrap().iter().find(|e| e["label"] == "Reset view").unwrap();
    click(&mut b, &s, &reset["action"]);
    let out = b.tick();
    let view = out.iter().find(|m| m["t"] == "view").expect("a view message");
    assert_eq!(view["name"], "isometric");
    assert!(out.iter().all(|m| m["t"] != "scene"), "a view change is not a new scene");
}

#[test]
fn the_send_dialog_and_the_cross_check_are_in_the_snapshot() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let send = s["actions"].as_array().unwrap().iter().find(|e| e["label"].as_str().unwrap() == "Send to FEA Workbench").unwrap();
    click(&mut b, &s, &send["action"]);
    let s2 = snap(&mut b);
    assert_eq!(s2["dialog"]["options"].as_array().unwrap().len(), 2);
    assert!(s2["dialog"]["note"].as_str().unwrap().contains("linked"));
    assert!(s["results"].as_array().unwrap().iter().any(|c| c["id"] == "bushing-edge-check"));
    b.handle(&json!({"op": "key", "key": "Escape"}));
    assert!(snap(&mut b)["dialog"].is_null());
}

// ---- P3: every feature of the inventory is reachable through the snapshot -------------------------------------

/// The card `id` in `list` (`results` or `inputs`) of a snapshot.
fn card_of<'a>(s: &'a Value, list: &str, id: &str) -> &'a Value {
    s[list].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("no card {id}"))
}
/// The first item of a card (or a value card) for which `pick` is true.
fn item_of<'a>(card: &'a Value, key: &str, pick: impl Fn(&Value) -> bool) -> Option<&'a Value> {
    card[key].as_array().unwrap().iter().find(|i| pick(i))
}
fn has_text(v: &Value, text: &str) -> bool {
    ["text", "label"].iter().any(|k| v[*k].as_str().is_some_and(|t| t.contains(text)))
}

#[test]
fn the_cross_check_cv_fields_are_typed_numbers_that_are_not_part_of_the_case() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let cv = item_of(card_of(&s, "results", "bushing-edge-check"), "items", |i| i["k"] == "field" && has_text(i, "CV")).expect("a CV field");
    assert_eq!((cv["kind"].as_str(), cv["pick"].as_bool()), (Some("number"), Some(false)));
    b.handle(&json!({"op": "field", "g": s["g"], "i": cv["action"], "text": "15"}));
    let s2 = snap(&mut b);
    let after = item_of(card_of(&s2, "results", "bushing-edge-check"), "items", |i| i["k"] == "field" && i["label"] == cv["label"]).unwrap();
    assert_eq!(after["value"], "15", "{after}");
    assert!(!s2["title"].as_str().unwrap().ends_with(" *"), "a CV is session only: the case stays clean");
}

#[test]
fn a_picker_reaches_its_library_and_back_and_the_forms_are_fields_toggles_and_choices() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    click(&mut b, &s, &input(&s, "Bore Diameter")["action"]);
    let s = snap(&mut b);
    let manage = item_of(&s["valueCard"], "rows", |r| r["k"] == "choice" && r["label"] == "Manage library").expect("Manage library");
    click(&mut b, &s, &manage["action"]);
    let s = snap(&mut b);
    let rows = |s: &Value| s["valueCard"]["rows"].as_array().unwrap().clone();
    for want in ["Add an entry", "Import file", "Import", "Export"] {
        assert!(rows(&s).iter().any(|r| r["label"] == want), "list has {want}");
    }
    assert!(rows(&s).iter().any(|r| r["k"] == "field" && r["label"] == "Search"));
    // Add an entry: the library's form (a field per column, Preferred) and Back to the list.
    let add = rows(&s).into_iter().find(|r| r["label"] == "Add an entry").unwrap();
    click(&mut b, &s, &add["action"]);
    let s = snap(&mut b);
    assert_eq!(s["valueCard"]["title"], "New entry");
    assert!(rows(&s).iter().filter(|r| r["k"] == "field").count() >= 3, "a field per reamer column");
    assert!(rows(&s).iter().any(|r| r["k"] == "toggle" && r["label"] == "Preferred"));
    // A typed field goes to the card, and a bad entry says why instead of saving.
    let first = rows(&s).into_iter().find(|r| r["k"] == "field").unwrap();
    b.handle(&json!({"op": "card", "index": first["index"], "text": "X-test"}));
    assert_eq!(rows(&snap(&mut b)).iter().find(|r| r["k"] == "field").unwrap()["text"], "X-test");
    b.handle(&json!({"op": "key", "key": "Escape"}));
    assert_eq!(snap(&mut b)["valueCard"]["tag"], "saved", "Escape steps back from the form to the list");
    b.handle(&json!({"op": "key", "key": "Escape"}));
    assert_eq!(snap(&mut b)["valueCard"]["title"], "Bore diameter", "and from the list to the picker");
}

#[test]
fn the_inputs_hold_the_advanced_sections_and_the_ways_to_fix_apply_and_undo() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let titles = |s: &Value| s["inputs"].as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(!titles(&s).iter().any(|t| t.contains("Tolerances")), "advanced settings start hidden");
    click(&mut b, &s, &input(&s, "Advanced settings")["action"]);
    let s = snap(&mut b);
    for want in ["Tolerances", "Installation", "OD Geometry", "ID Geometry", "Install Thermal Assist"] {
        assert!(titles(&s).iter().any(|t| t.contains(want)), "{want} in {:?}", titles(&s));
    }
    // The default case fails edge sequencing: the fixes card lists options with the Keep chips and one to apply.
    let fixes = card_of(&s, "results", "bushing-fixes");
    let keep = item_of(fixes, "items", |i| i["k"] == "chips").expect("Keep chips");
    assert_eq!(keep["chips"].as_array().unwrap().len(), 4);
    let apply = item_of(fixes, "items", |i| i["k"] == "line" && has_text(i, "Apply this option")).expect("an option to apply");
    click(&mut b, &s, &apply["action"]);
    let s2 = snap(&mut b);
    let verdict = card_of(&s2, "results", "bushing-verdict");
    assert!(item_of(verdict, "items", |i| has_text(i, "Applied:")).is_some(), "the verdict says what was applied");
    let undo = s2["actions"].as_array().unwrap().iter().find(|e| e["label"] == "Undo").unwrap();
    assert_eq!(undo["enabled"], true, "a fix is one undo step");
    // Why? lists the checks behind the verdict, and hides them again.
    let why = item_of(card_of(&s2, "results", "bushing-verdict"), "items", |i| i["k"] == "verdict").unwrap()["actions"].as_array().unwrap().iter().find(|e| e["label"] == "Why?").cloned().unwrap();
    click(&mut b, &s2, &why["action"]);
    let s3 = snap(&mut b);
    assert!(item_of(card_of(&s3, "results", "bushing-verdict"), "items", |i| has_text(i, "Every check passes") || has_text(i, "x ") || has_text(i, "! ")).is_some());
}

#[test]
fn the_quick_check_runs_in_the_background_and_the_cross_check_card_shows_the_result() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let run = item_of(card_of(&s, "results", "bushing-edge-check"), "items", |i| i["k"] == "line" && has_text(i, "Run quick check")).expect("Run quick check");
    click(&mut b, &s, &run["action"]);
    let mut last = Value::Null;
    for _ in 0..600 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if let Some(m) = b.tick().into_iter().find(|m| m["t"] == "snap") {
            last = m;
        }
        if !last.is_null() && card_of(&last, "results", "bushing-edge-check")["tag"] == "current" {
            break;
        }
    }
    let card = card_of(&last, "results", "bushing-edge-check");
    assert_eq!(card["tag"], "current", "the check finished");
    assert!(item_of(card, "items", |i| i["k"] == "table" || i["k"] == "compare").is_some(), "the matrix is in the card");
}

#[test]
fn save_and_export_are_actions_whose_result_is_in_the_title_and_the_status() {
    let (mut b, dir) = bridge();
    let s = snap(&mut b);
    let edge = input(&s, "Edge Distance");
    b.handle(&json!({"op": "field", "g": s["g"], "i": edge["action"], "text": "1.1"}));
    let s = snap(&mut b);
    assert!(s["title"].as_str().unwrap().ends_with(" *"));
    let action = |s: &Value, label: &str| s["actions"].as_array().unwrap().iter().find(|e| e["label"] == label).unwrap()["action"].clone();
    click(&mut b, &s, &action(&s, "Save"));
    let s = snap(&mut b);
    assert!(!s["title"].as_str().unwrap().ends_with(" *"), "saved: {}", s["title"]);
    click(&mut b, &s, &action(&s, "Export report"));
    let s = snap(&mut b);
    assert!(s["status"].as_str().unwrap().contains("report"), "{}", s["status"]);
    assert!(std::fs::read_dir(dir.path()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".report.txt")));
}
