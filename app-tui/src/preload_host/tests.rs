//! The Preload Analysis page's host tests: the generic `page_host::Bridge` over a real `PreloadSession`, the snapshot
//! the page gets and every inventory feature (PR-01..56, `docs/preload-workbench-redesign.md`) reachable through it.

use crate::gpu_viewer::editor::preload::PreloadSession;
use crate::page_host::bridge::Bridge;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

type B = Bridge<PreloadSession>;

fn open(path: &std::path::Path) -> B {
    Bridge::new(PreloadSession::open(path).unwrap())
}
fn bridge() -> (B, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    (open(&dir.path().join("case.json")), dir)
}
fn snap_or_none(b: &mut B) -> Option<Value> {
    b.tick().into_iter().find(|m| m["t"] == "snap")
}
/// The page as it is now (a quiet tick keeps the last one).
fn snap(b: &mut B) -> Value {
    b.handle(&json!({"op": "ready"}));
    snap_or_none(b).expect("a snapshot")
}
/// Every card of the page but the report's text.
fn cards(s: &Value) -> impl Iterator<Item = &Value> {
    ["inputs", "results", "under"].iter().flat_map(|k| s[*k].as_array().unwrap()).filter(|c| c["id"] != "preload-report")
}
fn card<'a>(s: &'a Value, id: &str) -> Option<&'a Value> {
    ["inputs", "results", "under"].iter().flat_map(|k| s[*k].as_array().unwrap()).find(|c| c["id"] == id)
}
fn items(s: &Value) -> impl Iterator<Item = &Value> {
    cards(s).flat_map(|c| c["items"].as_array().unwrap())
}
/// The field (input or result) with exactly this label.
fn field<'a>(s: &'a Value, label: &str) -> &'a Value {
    items(s).find(|i| i["label"] == label).unwrap_or_else(|| panic!("no row {label:?}"))
}
fn has(s: &Value, label: &str) -> bool {
    items(s).any(|i| i["label"] == label)
}
fn value(s: &Value, label: &str) -> String {
    field(s, label)["value"].as_str().unwrap().to_string()
}
fn click(b: &mut B, s: &Value, action: &Value) {
    b.handle(&json!({"op": "act", "g": s["g"], "i": action}));
}
/// Click the row labelled `label`, as the page does, and return the page after it.
fn press(b: &mut B, s: &Value, label: &str) -> Value {
    click(b, s, &field(s, label)["action"]);
    snap(b)
}
/// Type `text` into the box of the row labelled `label`.
fn type_into(b: &mut B, s: &Value, label: &str, text: &str) -> Value {
    b.handle(&json!({"op": "field", "g": s["g"], "i": field(s, label)["action"], "text": text}));
    snap(b)
}
/// An entry of the header actions, the views, a chip row or a menu, by its label.
fn entry(s: &Value, label: &str) -> Value {
    let chips = items(s).filter(|i| i["k"] == "chips").flat_map(|i| i["chips"].as_array().unwrap().iter());
    let menus = s["menus"].as_array().unwrap().iter().flat_map(|m| m["items"].as_array().unwrap().iter());
    let found = s["actions"].as_array().unwrap().iter().chain(s["views"].as_array().unwrap()).chain(chips).chain(menus).find(|e| e["label"] == label);
    found.unwrap_or_else(|| panic!("no entry {label}")).clone()
}
fn run(b: &mut B, s: &Value, label: &str) -> Value {
    let e = entry(s, label);
    assert_eq!(e["enabled"], true, "{label}: {e}");
    click(b, s, &e["action"]);
    snap(b)
}
fn chips(s: &Value) -> Vec<String> {
    s["chips"].as_array().unwrap().iter().map(|c| c["text"].as_str().unwrap().to_string()).collect()
}
fn verdict(s: &Value) -> (String, String) {
    let v = items(s).find(|i| i["k"] == "verdict").expect("a verdict");
    (v["headline"].as_str().unwrap().into(), v["detail"].as_str().unwrap().into())
}
/// Tick until `done` holds (the member finite-element model is on a thread).
fn until(b: &mut B, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let t = Instant::now();
    let mut last = snap(b);
    while !done(&last) {
        assert!(t.elapsed() < Duration::from_secs(120), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
        if let Some(s) = snap_or_none(b) {
            last = s;
        }
    }
    last
}

#[test]
fn the_page_assets_are_built_in_and_forbid_the_network() {
    crate::html_kit::assets::check_page(super::ui::asset, "Preload Analysis");
    assert!(super::ui::asset("view.js").is_some() && super::ui::asset("panes.js").is_some());
}

#[test]
fn the_first_tick_sends_the_case_the_see_through_joint_and_the_section_then_nothing() {
    let (mut b, _dir) = bridge();
    let first = b.tick();
    assert_eq!(first.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["snap", "scene", "sketch", "view"]);
    let (s, scene) = (&first[0], &first[1]);
    assert_eq!(s["title"], "Preload Analysis | case");
    assert_eq!(first[3]["name"], "isometric");
    assert!(scene["translucent"]["first"].as_u64().unwrap() < scene["triangles"].as_u64().unwrap(), "the members are see-through (PR-49)");
    assert_eq!(scene["translucent"]["opacity"].as_f64().map(|o| (o * 100.0).round()), Some(35.0));
    assert_eq!(s["views"].as_array().unwrap().iter().map(|v| v["label"].as_str().unwrap()).collect::<Vec<_>>(), ["3D joint", "Section"]);
    assert_eq!(s["show"], "model");
    assert_eq!(chips(s)[..3], ["in \u{b7} lbf \u{b7} psi".to_string(), "PASS".into(), "not saved yet".into()]);
    // Hints travel by row label (PR-36).
    assert!(s["hints"]["Applied Torque"].as_str().unwrap().starts_with("Installation torque"));
    // Once the member model has answered, the joint is coloured by stress, then nothing more is sent.
    until(&mut b, "the member FE", |s| items(s).any(|i| i["label"] == "FE C_m"));
    b.tick();
    assert!(b.tick().is_empty(), "nothing changed");
    b.handle(&json!({"op": "ready"}));
    let again = b.tick();
    assert_eq!(again.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["snap", "scene", "sketch", "view"], "a reloaded page gets everything");
    assert!(!again[1]["parts"].as_bool().unwrap(), "coloured by stress (PR-47, PR-49)");
    assert_eq!(again[1]["unit"], "psi");
    assert_eq!(again[1]["fields"].as_array().unwrap().len(), 3, "four stress fields: the scene's own and three more");
}

#[test]
fn modes_switch_their_own_number_and_every_tightening_input() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    // PR-01..07: the mode cycles through its three numbers.
    assert_eq!(value(&s, "Analysis Mode"), "Torque Controlled");
    assert_eq!(field(&s, "Analysis Mode")["kind"], "cycle");
    assert!(has(&s, "Applied Torque") && !has(&s, "Target Preload"));
    let s = press(&mut b, &s, "Analysis Mode");
    assert!(has(&s, "Target Preload") && !has(&s, "Applied Torque"));
    let s = press(&mut b, &s, "Analysis Mode");
    assert!(has(&s, "Turns After Snug") && has(&s, "Snug Reference Preload") && has(&s, "Embedment / Settlement (delta_embed)"), "{:?}", value(&s, "Analysis Mode"));
    let s = press(&mut b, &s, "Analysis Mode");
    assert_eq!(value(&s, "Analysis Mode"), "Torque Controlled");
    // PR-07/08: turning the head shows its own bearing radii.
    assert!(!has(&s, "Head Bearing Inner Radius (0 = same as nut)"));
    let s = press(&mut b, &s, "Tightening From");
    assert!(has(&s, "Head Bearing Inner Radius (0 = same as nut)") && has(&s, "Head Bearing Outer Radius (0 = same as nut)"));
    // PR-09..12, 14..16: friction, bearing and shank numbers are typed boxes.
    for label in ["Thread Friction (mu_thread)", "Bearing Friction (mu_bearing)", "Bearing Contact Inner Radius", "Bearing Contact Outer Radius", "Major Diameter (d)", "Shank Length", "Shank Diameter"] {
        assert_eq!(field(&s, label)["kind"], "number", "{label}");
    }
}

#[test]
fn typing_is_one_undoable_edit_and_a_non_number_changes_nothing() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let (before, answer) = (value(&s, "Applied Torque"), verdict(&s).1);
    let s2 = type_into(&mut b, &s, "Applied Torque", "480");
    assert_eq!(value(&s2, "Applied Torque"), "480.00 in-lbf");
    assert_ne!(verdict(&s2).1, answer, "the results follow (PR-37, PR-55)");
    assert!(chips(&s2).contains(&"unsaved".to_string()) && s2["title"].as_str().unwrap().ends_with(" *"));
    // PR-35: the same value again is no new undo step; text that is not a number is refused, not filtered.
    let s3 = type_into(&mut b, &s2, "Applied Torque", "480");
    for bad in ["1/4", "1,5", "abc", "", "inf"] {
        let s4 = type_into(&mut b, &s3, "Applied Torque", bad);
        assert_eq!(value(&s4, "Applied Torque"), "480.00 in-lbf", "{bad:?}");
        assert!(s4["status"].as_str().unwrap().contains("is not a number"), "{bad:?}: {}", s4["status"]);
    }
    // PR-54: undo and redo.
    let s5 = run(&mut b, &s3, "Undo");
    assert_eq!(value(&s5, "Applied Torque"), before);
    assert_eq!(entry(&s5, "Undo")["enabled"], false);
    let s6 = run(&mut b, &s5, "Redo");
    assert_eq!(value(&s6, "Applied Torque"), "480.00 in-lbf");
    // Keys go to the same session.
    b.handle(&json!({"op": "key", "key": "z", "ctrl": true, "shift": false}));
    assert_eq!(value(&snap(&mut b), "Applied Torque"), before);
}

#[test]
fn members_the_advanced_rows_and_every_analysis_switch_reach_the_solver() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    // PR-18..20: up to six members, never fewer than one.
    assert_eq!(entry(&s, "Remove last")["enabled"], false);
    let mut s = s;
    for n in 2..=6 {
        s = run(&mut b, &s, "Add");
        for name in ["Thickness", "Modulus (E)", "Poisson's Ratio", "Hole Diameter"] {
            assert!(has(&s, &format!("Member {n} {name}")), "member {n} {name}");
        }
    }
    assert_eq!(entry(&s, "Add")["enabled"], false);
    s = run(&mut b, &s, "Remove last");
    assert_eq!(entry(&s, "Add")["enabled"], true);
    // PR-21..23: service load, slip and strength switches add their numbers and their result cards.
    s = press(&mut b, &s, "External Service Load");
    assert!(card(&s, "preload-service").is_some());
    s = press(&mut b, &s, "Transverse Load / Slip Check");
    assert!(card(&s, "preload-slip").is_some());
    s = press(&mut b, &s, "Material Strength Limits");
    assert!(items(&s).any(|i| i["label"].as_str().is_some_and(|l| l.ends_with(" MS"))), "stress margins (PR-40)");
    // PR-46: a preload above the proof load warns.
    s = type_into(&mut b, &s, "Proof Load", "100");
    let warnings = card(&s, "preload-warnings").expect("a warnings card (PR-46)");
    assert!(warnings.to_string().contains("Preload exceeds proof load"), "{warnings}");
    // PR-24: opening the advanced rows is not an edit.
    let undo_on = entry(&s, "Undo")["enabled"].clone();
    assert_eq!(field(&s, "Advanced settings")["kind"], "advanced");
    s = press(&mut b, &s, "Advanced settings");
    assert_eq!(value(&s, "Advanced settings"), "Hide");
    assert_eq!(entry(&s, "Undo")["enabled"], undo_on);
    // PR-25..34.
    for label in ["Bearing Pressure Model", "Member Stiffness", "Uncertainty Analysis", "Thread Load Distribution"] {
        assert!(has(&s, label), "{label}");
    }
    s = press(&mut b, &s, "Uncertainty Analysis");
    s = press(&mut b, &s, "Monte Carlo Sampling");
    s = press(&mut b, &s, "Thread Load Distribution");
    for label in ["Thread Friction Tolerance (\u{b1})", "Bearing Radius Tolerance (\u{b1})"] {
        assert!(value(&s, label).split(' ').count() == 2, "{label}: a number and its unit, {}", value(&s, label));
    }
    assert!(card(&s, "preload-uncertainty").is_some(), "PR-44");
    assert!(card(&s, "preload-threads").is_some(), "PR-45");
    for id in ["preload-joint", "preload-torque", "preload-stress", "preload-deformation", "preload-rotation", "preload-drawing"] {
        assert!(card(&s, id).is_some(), "{id} (PR-38..43, PR-48)");
    }
    // PR-27: finite-element member stiffness, once it answers.
    press(&mut b, &s, "Member Stiffness");
    until(&mut b, "the FE cone angle", |s| value(s, "Member Stiffness").starts_with("Finite Element (cone "));
}

#[test]
fn the_pickers_are_cards_of_the_page() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    // PR-13: the bolt picker searches, picks and closes; Escape closes it without an edit.
    let s = press(&mut b, &s, "Bolt (AN Standard)");
    let card = s["valueCard"].clone();
    assert_eq!(card["title"], "Bolt");
    let search = card["rows"].as_array().unwrap().iter().find(|r| r["k"] == "field").expect("a search box");
    b.handle(&json!({"op": "card", "index": search["index"], "text": "AN8"}));
    let s = snap(&mut b);
    let choice = s["valueCard"]["rows"].as_array().unwrap().iter().find(|r| r["k"] == "choice").expect("a hit").clone();
    click(&mut b, &s, &choice["action"]);
    let s = snap(&mut b);
    assert!(s["valueCard"].is_null() && value(&s, "Bolt (AN Standard)").starts_with("AN8 "), "{}", value(&s, "Bolt (AN Standard)"));
    // PR-17: a random joint applies and keeps the picker open.
    let s = press(&mut b, &s, "Joint Template");
    let random = s["valueCard"]["rows"].as_array().unwrap().iter().find(|r| r["k"] == "choice" && r["label"].as_str().is_some_and(|l| l.contains("Random"))).expect("a random joint").clone();
    click(&mut b, &s, &random["action"]);
    let s = snap(&mut b);
    assert!(!s["valueCard"].is_null());
    b.handle(&json!({"op": "key", "key": "Escape", "ctrl": false, "shift": false}));
    assert!(snap(&mut b)["valueCard"].is_null());
    // PR-52: the Tools menu opens the same pickers.
    let s = snap(&mut b);
    assert_eq!(s["menus"].as_array().unwrap().iter().map(|m| m["title"].as_str().unwrap()).collect::<Vec<_>>(), ["File", "Edit", "Tools"]);
    let s = run(&mut b, &s, "Bolt");
    assert_eq!(s["valueCard"]["title"], "Bolt");
}

#[test]
fn the_section_view_the_curves_and_the_report_are_on_the_page() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let s = run(&mut b, &s, "Section");
    assert_eq!(s["show"], "sketch0");
    b.handle(&json!({"op": "size", "panes": [{"w": 620, "h": 460}], "charW": 6.2, "lineH": 13}));
    let sketch = b.tick().into_iter().find(|m| m["t"] == "sketch").expect("the section, laid out for the room");
    assert_eq!(sketch["panes"][0]["title"], "SECTION");
    assert!(sketch["panes"][0]["labels"].as_array().unwrap().len() >= 3);
    let curves = card(&s, "preload-curves").expect("curves");
    let plots = curves["items"].as_array().unwrap();
    assert_eq!(plots.len(), 2);
    assert!(plots.iter().all(|p| p["k"] == "plot" && !p["series"][0]["points"].as_array().unwrap().is_empty()));
    // PR-53: the report's text is on the page before it is written.
    let report = card(&s, "preload-report").expect("report");
    let text: Vec<&str> = report["items"].as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap()).collect();
    assert_eq!(text[0], "Preload Analysis Report");
    assert!(text.iter().any(|l| l.starts_with("Result: ")));
}

#[test]
fn a_joint_that_cannot_be_solved_says_why_on_the_page() {
    let (mut b, _dir) = bridge();
    let s = snap(&mut b);
    let s = type_into(&mut b, &s, "Bearing Contact Outer Radius", "0");
    let (headline, detail) = verdict(&s);
    assert_eq!(headline, "INVALID INPUT");
    assert!(!detail.is_empty() && !detail.contains("::"), "a sentence, not a debug print: {detail}");
    assert!(chips(&s).contains(&"INVALID".to_string()));
    assert!(card(&s, "preload-curves").is_none());
    assert_eq!(entry(&s, "Section")["enabled"], false);
}

#[test]
fn save_export_reload_conflict_and_recovery() {
    let (mut b, dir) = bridge();
    let case = dir.path().join("case.json");
    let s = snap(&mut b);
    assert_eq!(entry(&s, "Reload from file")["enabled"], false, "nothing on disk yet");
    let s = run(&mut b, &s, "Save");
    assert!(case.exists() && chips(&s).contains(&"saved".to_string()), "PR-56: the report step is done");
    let s = run(&mut b, &s, "Export report");
    assert!(dir.path().join("case.report.txt").exists(), "{}", s["status"]);
    // PR-54: a file another program changed is not overwritten, and can be reloaded.
    std::fs::write(&case, "{\"numbers\":{\"AppliedTorque\":222.0}}").unwrap();
    let s = type_into(&mut b, &s, "Applied Torque", "400");
    let s = run(&mut b, &s, "Save");
    assert!(s["status"].as_str().unwrap().starts_with("Save conflict"), "{}", s["status"]);
    let s = run(&mut b, &s, "Reload from file");
    assert!(s["status"].as_str().unwrap().starts_with("Reloaded") || s["status"].as_str().unwrap().starts_with("Not applied"), "{}", s["status"]);
    // PR-54: unsaved edits are snapshotted, and File > Restore brings them back.
    let s = type_into(&mut b, &s, "Applied Torque", "333");
    b.flush_recovery_now();
    drop(b);
    assert!(case.with_extension("recovery.json").exists(), "{}", s["status"]);
    let mut b = open(&case);
    let s = snap(&mut b);
    let s = run(&mut b, &s, "Restore recovery snapshot");
    assert_eq!(value(&s, "Applied Torque"), "333.00 in-lbf");
}

#[test]
fn a_click_from_a_snapshot_just_replaced_still_lands() {
    let (mut b, _dir) = bridge();
    let old = snap(&mut b);
    let _ = type_into(&mut b, &old, "Applied Torque", "480");
    click(&mut b, &old, &field(&old, "Analysis Mode")["action"]);
    assert_eq!(value(&snap(&mut b), "Analysis Mode"), "Preload Controlled");
    b.handle(&json!({"op": "act", "g": 9999, "i": 0}));
    b.handle(&json!({"op": "theme", "dark": true}));
    assert_eq!(b.dark, Some(true));
}

/// Dumps what the page receives (every message until the member FE has answered) as a JSON array for the browser render
/// harness: `PRELOAD_DUMP=/path/dump.json cargo test -p app-tui --lib dump_the_preload_messages -- --ignored`.
#[test]
#[ignore = "writes a file for the render harness; needs PRELOAD_DUMP"]
fn dump_the_preload_messages_for_the_render_harness() {
    let Ok(out) = std::env::var("PRELOAD_DUMP") else { return };
    // Figures for the design doc (run with `--nocapture`): session + first messages, then a typed edit to its snapshot.
    let t = Instant::now();
    let (mut b, _dir) = bridge();
    let first = b.tick();
    eprintln!("open and first tick: {:?}, {} messages", t.elapsed(), first.len());
    let s = first.iter().find(|m| m["t"] == "snap").expect("a snapshot").clone();
    let mut slowest = Duration::ZERO;
    for torque in ["300", "320", "340", "360", "380", "360"] {
        let now = snap(&mut b);
        let t = Instant::now();
        type_into(&mut b, &now, "Applied Torque", torque);
        slowest = slowest.max(t.elapsed());
    }
    eprintln!("slowest typed edit to snapshot: {slowest:?}; snapshot {} bytes", s.to_string().len());
    let (mut b, _dir) = bridge();
    let mut all = Vec::new();
    for _ in 0..200 {
        all.extend(b.tick());
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    // The section is sent only while it shows, laid out for the pane the page reports.
    b.handle(&json!({"op": "size", "panes": [{"w": 560, "h": 380}], "charW": 6.0, "lineH": 13}));
    let s = snap(&mut b);
    click(&mut b, &s, &entry(&s, "Section")["action"]);
    // `ready` makes the next tick send everything, the drawings included.
    b.handle(&json!({"op": "ready"}));
    all.extend(b.tick());
    std::fs::write(out, serde_json::to_string(&all).unwrap()).unwrap();
}
