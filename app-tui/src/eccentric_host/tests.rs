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
