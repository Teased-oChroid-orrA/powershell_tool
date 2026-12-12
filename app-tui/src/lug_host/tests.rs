//! The Lug Analysis page's host tests: the generic `page_host::Bridge` over a real `LugSession`, the snapshot the page
//! gets and every inventory feature (LU-01..56, `docs/lug-workbench-redesign.md`) reachable through it.

use crate::gpu_viewer::editor::lug::LugSession;
use crate::page_host::bridge::Bridge;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

type B = Bridge<LugSession>;

fn bridge() -> (B, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let session = LugSession::open(&dir.path().join("lug.json")).unwrap();
    (Bridge::new(session), dir)
}

fn snap(b: &mut B) -> Value {
    b.tick().into_iter().find(|m| m["t"] == "snap").expect("a snapshot")
}

fn snap_or_none(b: &mut B) -> Option<Value> {
    b.tick().into_iter().find(|m| m["t"] == "snap")
}

fn items(cards: &Value) -> impl Iterator<Item = &Value> {
    cards.as_array().unwrap().iter().flat_map(|c| c["items"].as_array().unwrap())
}

/// The input row labelled exactly `label` (a row can be one word of another's label: "Bushing", "Bushing Material").
fn input<'a>(s: &'a Value, label: &str) -> &'a Value {
    items(&s["inputs"]).find(|i| i["label"] == label).unwrap_or_else(|| panic!("no input {label}"))
}

fn has_input(s: &Value, label: &str) -> bool {
    items(&s["inputs"]).any(|i| i["label"] == label)
}

fn result<'a>(s: &'a Value, id: &str) -> Option<&'a Value> {
    s["results"].as_array().unwrap().iter().find(|c| c["id"] == id)
}

/// A header action (Undo, Redo, Save, Export report) by its label.
fn button(s: &Value, label: &str) -> Value {
    s["actions"].as_array().unwrap().iter().find(|e| e["label"] == label).unwrap_or_else(|| panic!("no button {label}")).clone()
}

fn click(b: &mut B, s: &Value, action: &Value) {
    b.handle(&json!({"op": "act", "g": s["g"], "i": action}));
}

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

/// Click the input (a cycle, a switch, a fold or a picker) labelled `label` and return the new snapshot.
fn click_input(b: &mut B, label: &str) -> Value {
    let s = fresh(b);
    click(b, &s, &input(&s, label)["action"]);
    fresh(b)
}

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

fn dirty(s: &Value) -> bool {
    s["title"].as_str().unwrap().ends_with(" *")
}

/// Tick until `done` holds for a snapshot (the analysis is on a thread).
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
        std::thread::sleep(Duration::from_millis(20));
        if let Some(s) = snap_or_none(b) {
            last = Some(s);
        }
    }
}

/// The analysis of the inputs shown is in (the verdict card is current).
fn solved(b: &mut B) -> Value {
    until(b, "the analysis", |s| result(s, "lug-verdict").is_some_and(|c| c["tag"] == "current"))
}

fn lines(card: &Value) -> String {
    card["items"].as_array().unwrap().iter().filter_map(|i| i["text"].as_str()).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_page_assets_are_built_in_and_forbid_the_network() {
    crate::html_kit::assets::check_page(super::ui::asset, "Lug Analysis");
    assert!(super::ui::asset("view.js").is_some() && super::ui::asset("panes.js").is_some());
}

#[test]
fn the_first_tick_sends_the_whole_case_and_a_quiet_one_nothing_and_every_card_id_is_one_only() {
    let (mut b, _dir) = bridge();
    let first = b.tick();
    assert_eq!(first.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["snap", "scene", "sketch", "view"]);
    // LU-49: the page starts looking straight at the flat lug.
    assert_eq!(first[3]["name"], "front");
    let s = &first[0];
    assert_eq!(s["title"], "Lug Analysis | lug");
    // LU-49: the picture of the inputs is coloured by part, with its four keys, until the kernel's field is in.
    assert_eq!(first[1]["parts"], true);
    assert_eq!(first[1]["keys"], json!(["Lug", "Bushing", "Pin", "Clamped end"]));
    // LU-50 / 51 / 55: three panes and no tree, ribbon or step bar.
    assert_eq!(s["show"], "model");
    assert!(s["views"].as_array().unwrap().is_empty());
    let all = solved(&mut b);
    let ids: Vec<&str> = all["inputs"].as_array().unwrap().iter().chain(all["results"].as_array().unwrap()).chain(all["under"].as_array().unwrap()).map(|c| c["id"].as_str().unwrap()).collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len(), "a card id appears twice: {ids:?}");
    b.tick();
    assert!(b.tick().is_empty(), "nothing changed");
    b.handle(&json!({"op": "ready"}));
    assert_eq!(b.tick().iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>()[0], "snap", "a reloaded page gets everything again");
}

#[test]
fn lu33_a_typed_value_is_one_undoable_edit_a_refused_one_and_an_equal_one_are_none() {
    let (mut b, _dir) = bridge();
    let s = fresh(&mut b);
    let before = value(&s, "Hole Diameter D");
    assert_eq!(input(&s, "Hole Diameter D")["kind"], "number");
    assert_eq!(button(&s, "Undo")["enabled"], false);
    // A refused value (not positive), a non-number and the value it already has: no edit, no undo step.
    let s = type_into(&mut b, "Hole Diameter D", "-1");
    assert_eq!(value(&s, "Hole Diameter D"), before);
    assert!(status(&s).contains("not changed") && status(&s).contains("out of range"), "{}", status(&s));
    let s = type_into(&mut b, "Hole Diameter D", "1e");
    assert!(status(&s).contains("is not a number"), "{}", status(&s));
    let s = type_into(&mut b, "Hole Diameter D", "0.5");
    assert_eq!(button(&s, "Undo")["enabled"], false, "the value it has is not an edit");
    assert!(!dirty(&s));
    // A good value is one edit: the title is marked, Undo returns it and Redo takes it again.
    let s = type_into(&mut b, "Hole Diameter D", "0.6");
    assert_eq!(value(&s, "Hole Diameter D"), "0.6000 in");
    assert!(dirty(&s));
    click(&mut b, &s, &button(&s, "Undo")["action"]);
    let s = fresh(&mut b);
    assert_eq!(value(&s, "Hole Diameter D"), before);
    click(&mut b, &s, &button(&s, "Redo")["action"]);
    assert_eq!(value(&fresh(&mut b), "Hole Diameter D"), "0.6000 in");
}

#[test]
fn lu01_to_lu19_every_input_takes_a_typed_value_with_the_models_clamps() {
    let (mut b, _dir) = bridge();
    // LU-01, 02, 06, 07: the geometry numbers; LU-15..19 the pin and load numbers. Hole first: the pin must fit it.
    for (label, text, shown) in [
        ("Hole Diameter D", "0.6", "0.6000 in"),
        ("Lug Width W", "2", "2.0000 in"),
        ("Thickness t", "0.3", "0.3000 in"),
        ("Model Length L", "5", "5.0000 in"),
        ("Pin Diameter", "0.59", "0.5900 in"),
        ("Friction Coefficient", "0.2", "0.200"),
        ("Pin Load P", "3000", "3000.0 lbf"),
        ("Load Angle", "30", "30.0 deg"),
    ] {
        assert_eq!(value(&type_into(&mut b, label, text), label), shown, "{label}");
    }
    assert_eq!(value(&type_into(&mut b, "Load Angle", "270"), "Load Angle"), "180.0 deg", "an angle is held to 0..180");
    assert_eq!(value(&type_into(&mut b, "Friction Coefficient", "5"), "Friction Coefficient"), "0.200", "friction is at most 2");
    let hot = value(&type_into(&mut b, "Temperature Change", "100"), "Temperature Change");
    assert!(hot.contains("100"), "{hot}");
    // LU-03 / 04 / 05: a custom head shows the edge distance and the corner radius; the round one has neither.
    let s = fresh(&mut b);
    assert!(!has_input(&s, "Edge Distance e") && !has_input(&s, "Head Corner Radius"));
    assert_eq!(input(&s, "Head Shape")["kind"], "cycle");
    let s = click_input(&mut b, "Head Shape");
    assert_eq!(value(&s, "Head Shape"), "Custom");
    assert_eq!(value(&type_into(&mut b, "Edge Distance e", "1.2"), "Edge Distance e"), "1.2000 in");
    assert_eq!(value(&type_into(&mut b, "Head Corner Radius", "0.3"), "Head Corner Radius"), "0.3000 in");
    let s = click_input(&mut b, "Head Shape");
    assert!(value(&s, "Head Shape").starts_with("Round") && !has_input(&s, "Edge Distance e"));
    // LU-09..13: the bushing switch brings its four rows (the bushing ID is set just over the pin).
    let s = fresh(&mut b);
    assert!(!has_input(&s, "Bushing Inner Dia") && value(&s, "Bushing").starts_with("Off"));
    let s = click_input(&mut b, "Bushing");
    assert!(value(&s, "Bushing").starts_with("On"));
    for label in ["Bushing Inner Dia", "Bushing Interference", "Bushing Fit Friction"] {
        assert_eq!(input(&s, label)["kind"], "number", "{label}");
    }
    assert_eq!(input(&s, "Bushing Material")["kind"], "pick");
    assert!(value(&type_into(&mut b, "Bushing Interference", "0.001"), "Bushing Interference").contains("0.0010"));
    assert!(value(&type_into(&mut b, "Bushing Fit Friction", "0.3"), "Bushing Fit Friction").contains("0.3"));
    assert_eq!(value(&type_into(&mut b, "Bushing Interference", "0.5"), "Bushing Interference").contains("0.5"), false, "an interference over 0.02 is refused");
    click_input(&mut b, "Bushing");
    // LU-14: the pin body cycles through its choices and comes back.
    let first = value(&fresh(&mut b), "Pin Body");
    let second = value(&click_input(&mut b, "Pin Body"), "Pin Body");
    assert_ne!(first, second);
    let mut seen = vec![first.clone(), second];
    loop {
        let next = value(&click_input(&mut b, "Pin Body"), "Pin Body");
        if next == first {
            break;
        }
        assert!(!seen.contains(&next) && seen.len() < 8, "{seen:?} {next}");
        seen.push(next);
    }
    // Every input row has its tooltip (the hint of the model's row).
    let s = fresh(&mut b);
    for label in ["Hole Diameter D", "Pin Load P", "Lug Material", "Advanced settings"] {
        assert!(s["hints"][label].as_str().is_some_and(|h| !h.is_empty()), "no hint for {label}");
    }
}

#[test]
fn lu08_lu13_lu32_lu34_the_material_pickers_search_pick_and_close() {
    let (mut b, _dir) = bridge();
    let s = fresh(&mut b);
    assert!(s["valueCard"].is_null());
    let before = value(&s, "Lug Material");
    assert_eq!(input(&s, "Lug Material")["kind"], "pick");
    // The picker is a card over the page: the search box, the current material first, a note.
    let open = click_input(&mut b, "Lug Material");
    let vc = &open["valueCard"];
    assert_eq!(vc["title"], "Lug material");
    assert_eq!(vc["rows"][0]["k"], "field");
    assert_eq!(vc["rows"][1]["label"], before);
    assert_eq!(vc["rows"][1]["current"], true);
    // Typing in the search narrows the catalog (the card field).
    b.handle(&json!({"op": "card", "index": 0, "text": "2024"}));
    let narrowed = snap(&mut b);
    let choices: Vec<&Value> = narrowed["valueCard"]["rows"].as_array().unwrap().iter().filter(|r| r["k"] == "choice").collect();
    assert!(!choices.is_empty() && choices.iter().all(|c| c["label"].as_str().unwrap().contains("2024")), "{choices:?}");
    // Choosing one takes it in as one undoable edit and closes the card.
    click(&mut b, &narrowed, &choices[0]["action"]);
    let s = fresh(&mut b);
    assert!(s["valueCard"].is_null());
    assert_ne!(value(&s, "Lug Material"), before);
    assert!(dirty(&s));
    click(&mut b, &s, &button(&s, "Undo")["action"]);
    assert_eq!(value(&fresh(&mut b), "Lug Material"), before);
    // Esc closes the card without a choice; so does its own button.
    click_input(&mut b, "Lug Material");
    b.handle(&json!({"op": "key", "key": "Escape"}));
    assert!(fresh(&mut b)["valueCard"].is_null());
    let open = click_input(&mut b, "Lug Material");
    click(&mut b, &open, &open["valueCard"]["cancel"]);
    assert!(fresh(&mut b)["valueCard"].is_null());
    // LU-13 / 32: the bushing and the pin-strength pickers open the same card with their own title.
    click_input(&mut b, "Bushing");
    assert_eq!(click_input(&mut b, "Bushing Material")["valueCard"]["title"], "Bushing material");
    b.handle(&json!({"op": "key", "key": "Escape"}));
    click_input(&mut b, "Advanced settings");
    click_input(&mut b, "Pin Bending");
    assert_eq!(click_input(&mut b, "Pin strength material")["valueCard"]["title"], "Pin strength material");
}

#[test]
fn lu20_to_lu32_the_advanced_section_folds_its_rows_in_and_every_switch_and_number_works() {
    let (mut b, _dir) = bridge();
    let s = fresh(&mut b);
    // LU-20: the section is a fold (a row, not an edit); closed, none of its rows is there.
    assert_eq!(input(&s, "Advanced settings")["kind"], "advanced");
    assert!(!has_input(&s, "Solver") && !has_input(&s, "Mesh Density"));
    let open = click_input(&mut b, "Advanced settings");
    assert!(!dirty(&open), "showing more rows is not an edit");
    for label in ["Mesh Density", "Elements Around Bore", "Max Growth Ratio", "First Layer Aspect", "Contact Refinement", "Mesh Size Test", "Solver", "Plastic Limit Load", "Geometric Nonlinearity", "Pin Bending"] {
        assert!(has_input(&open, label), "{label}");
    }
    // LU-21 / 22: the density cycle; a typed element count overrides it and the next click clears the count.
    let d0 = value(&open, "Mesh Density");
    let d1 = value(&click_input(&mut b, "Mesh Density"), "Mesh Density");
    assert_ne!(d0, d1);
    assert_eq!(value(&type_into(&mut b, "Elements Around Bore", "60"), "Mesh Density"), "Custom (60 around)");
    assert!(!value(&click_input(&mut b, "Mesh Density"), "Mesh Density").starts_with("Custom"), "cycling the density clears the typed count");
    // LU-23 / 24: the mesh numbers keep the model's bounds.
    assert!(value(&type_into(&mut b, "Max Growth Ratio", "1.3"), "Max Growth Ratio").contains("1.3"));
    let kept = value(&type_into(&mut b, "Max Growth Ratio", "5"), "Max Growth Ratio");
    assert!(kept.contains("1.3"), "a growth ratio over 2 is refused: {kept}");
    assert!(value(&type_into(&mut b, "First Layer Aspect", "1.5"), "First Layer Aspect").contains("1.5"));
    // LU-25: contact refinement.
    let r0 = value(&fresh(&mut b), "Contact Refinement");
    assert_ne!(value(&click_input(&mut b, "Contact Refinement"), "Contact Refinement"), r0);
    // LU-27: the solver cycles through its three choices.
    let mut solvers = vec![value(&fresh(&mut b), "Solver")];
    for _ in 0..2 {
        solvers.push(value(&click_input(&mut b, "Solver"), "Solver"));
    }
    solvers.sort();
    solvers.dedup();
    assert_eq!(solvers.len(), 3);
    click_input(&mut b, "Solver"); // back to the first
    // LU-28 / 29 / 30: the plastic switch brings the flow rule and the ultimate model; the true-ultimate rule an elongation.
    let s = fresh(&mut b);
    assert!(value(&s, "Plastic Limit Load").starts_with("On") && has_input(&s, "Flow Stress Rule") && has_input(&s, "Ultimate Model"));
    assert!(!has_input(&s, "Elongation") && !has_input(&s, "Failure Strain"));
    let mut s = s;
    for _ in 0..3 {
        if has_input(&s, "Elongation") {
            break;
        }
        s = click_input(&mut b, "Flow Stress Rule");
    }
    assert!(has_input(&s, "Elongation"), "the true-ultimate rule has an elongation");
    let s = click_input(&mut b, "Ultimate Model");
    assert!(has_input(&s, "Failure Strain") && has_input(&s, "Elongation") && !has_input(&s, "Flow Stress Rule"));
    assert_eq!(value(&type_into(&mut b, "Failure Strain", "0.2"), "Failure Strain"), "20.0 %", "shown in percent, typed as a fraction");
    click_input(&mut b, "Ultimate Model");
    let s = click_input(&mut b, "Plastic Limit Load");
    assert!(value(&s, "Plastic Limit Load").starts_with("Off") && !has_input(&s, "Flow Stress Rule") && !has_input(&s, "Ultimate Model"));
    click_input(&mut b, "Plastic Limit Load");
    // LU-31: second order.
    let g0 = value(&fresh(&mut b), "Geometric Nonlinearity");
    assert_ne!(value(&click_input(&mut b, "Geometric Nonlinearity"), "Geometric Nonlinearity"), g0);
    click_input(&mut b, "Geometric Nonlinearity");
    // LU-32: pin bending brings the clevis offset, the pin-strength picker and its two overrides; a value that is no
    // override at all (not positive) is refused with the status the person sees. (With no pin-strength material the rows
    // read 0, so typing 0 is the value already shown: no edit and no message.)
    let s = click_input(&mut b, "Pin Bending");
    for label in ["Clevis Load Offset", "Pin strength material", "Pin Yield Strength Fty", "Pin Shear Ultimate Fsu"] {
        assert!(has_input(&s, label), "{label}");
    }
    assert!(value(&type_into(&mut b, "Clevis Load Offset", "0.1"), "Clevis Load Offset").contains("0.1"));
    let s = type_into(&mut b, "Pin Yield Strength Fty", "-5");
    assert!(status(&s).contains("not changed") && status(&s).contains("out of range"), "{}", status(&s));
    let s = type_into(&mut b, "Pin Shear Ultimate Fsu", "-4");
    assert!(status(&s).contains("not changed") && status(&s).contains("out of range"), "{}", status(&s));
    let fty0 = value(&fresh(&mut b), "Pin Yield Strength Fty");
    let fty = value(&type_into(&mut b, "Pin Yield Strength Fty", "90000"), "Pin Yield Strength Fty");
    assert_ne!(fty, fty0);
    let s = click_input(&mut b, "Pin Bending");
    assert!(!has_input(&s, "Clevis Load Offset"));
}

#[test]
fn lu26_the_mesh_test_row_starts_a_test_with_a_clock_and_a_second_click_starts_no_other() {
    let (mut b, _dir) = bridge();
    click_input(&mut b, "Advanced settings");
    let s = fresh(&mut b);
    assert!(value(&s, "Mesh Size Test").starts_with("Not run"), "{}", value(&s, "Mesh Size Test"));
    let s = click_input(&mut b, "Mesh Size Test");
    assert!(value(&s, "Mesh Size Test").starts_with("Testing mesh sizes"), "{}", value(&s, "Mesh Size Test"));
    let s = click_input(&mut b, "Mesh Size Test");
    assert!(value(&s, "Mesh Size Test").starts_with("Testing mesh sizes"));
    // The Tools menu offers the same row.
    assert_eq!(menu_entry(&s, "Tools", "Mesh size test")["enabled"], true);
}

#[test]
fn lu35_to_lu49_the_analysis_gives_every_result_card_the_plots_and_the_field_and_goes_stale_on_an_edit() {
    let (mut b, dir) = bridge();
    let s = solved(&mut b);
    // LU-35 / 56: the verdict (hero, bars of the margins, one stat per check) and the status line and chip.
    let verdict = result(&s, "lug-verdict").unwrap();
    let kinds: Vec<&str> = verdict["items"].as_array().unwrap().iter().map(|i| i["k"].as_str().unwrap()).collect();
    assert_eq!(&kinds[..2], ["verdict", "bars"]);
    assert!(kinds[2..].iter().all(|k| *k == "stat") && kinds.len() > 4);
    let headline = verdict["items"][0]["headline"].as_str().unwrap();
    assert!(["PASS", "REVIEW", "FAIL"].contains(&headline), "{headline}");
    assert!(status(&s).starts_with(headline), "{}", status(&s));
    assert!(s["chips"].as_array().unwrap().iter().any(|c| c["text"] == headline));
    // LU-36..38, 43, 44..46: the cards of a kernel run with the plastic collapse; the tables are folded.
    for id in ["lug-contact", "lug-stress", "lug-ultimate", "lug-notes", "lug-bore", "lug-collapse-curve", "lug-model", "lug-drawing"] {
        assert!(result(&s, id).is_some(), "{id}");
    }
    assert!(result(&s, "lug-finite").is_none() && result(&s, "lug-bushing-fit").is_none() && result(&s, "lug-pin-bending").is_none() && result(&s, "lug-comparison").is_none());
    assert_eq!(result(&s, "lug-bore").unwrap()["folded"], true);
    assert_eq!(result(&s, "lug-collapse-curve").unwrap()["folded"], true);
    assert!(lines(result(&s, "lug-stress").unwrap()).is_empty() && items(&json!([result(&s, "lug-stress").unwrap()])).any(|i| i["label"] == "Peak hoop"));
    // LU-44 / 45: the plots are under the picture.
    for id in ["lug-bore-plot", "lug-collapse-plot"] {
        let c = s["under"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap_or_else(|| panic!("{id}"));
        assert!(items(&json!([c])).any(|i| i["k"] == "plot"));
    }
    // LU-49: the picture is the kernel's field: von Mises first, hoop and displacement on the legend; the keys are gone.
    // (A scene is sent only when it changed: ask again.)
    b.handle(&json!({"op": "ready"}));
    let again = b.tick();
    let scene = again.iter().find(|m| m["t"] == "scene").expect("a reloaded page gets the picture again");
    assert_eq!(scene["parts"], false);
    let labels: Vec<&str> = scene["fields"].as_array().unwrap().iter().map(|f| f["label"].as_str().unwrap()).collect();
    assert!(labels.contains(&"Hoop stress") && labels.contains(&"Displacement"), "{labels:?}");
    // LU-53: Export report writes the plain-text report beside the case and says where.
    assert!(!dir.path().join("lug.report.txt").exists());
    let s = fresh(&mut b);
    assert_eq!(button(&s, "Export report")["enabled"], true);
    click(&mut b, &s, &button(&s, "Export report")["action"]);
    let s = fresh(&mut b);
    assert!(status(&s).starts_with("Report written to "), "{}", status(&s));
    assert!(std::fs::read_to_string(dir.path().join("lug.report.txt")).unwrap().contains("Lug"));
    // An edit makes the analysis stale (the last one stays on show) and the report cannot be exported until the new one is in.
    let s = type_into(&mut b, "Pin Load P", "3500");
    assert_eq!(result(&s, "lug-verdict").unwrap()["tag"], "stale");
    assert_eq!(button(&s, "Export report")["enabled"], false);
    assert!(menu_entry(&s, "File", "Export report")["reason"].as_str().unwrap().contains("not finished"));
    let s = solved(&mut b);
    assert_eq!(button(&s, "Export report")["enabled"], true);
    assert_eq!(result(&s, "lug-verdict").unwrap()["tag"], "current");
}

#[test]
fn lu36_to_lu42_a_bushing_with_pin_bending_on_both_solvers_adds_its_cards() {
    let (mut b, _dir) = bridge();
    click_input(&mut b, "Bushing");
    click_input(&mut b, "Advanced settings");
    click_input(&mut b, "Pin Bending");
    let mut s = fresh(&mut b);
    while !value(&s, "Solver").contains("Compare") {
        s = click_input(&mut b, "Solver");
    }
    let s = solved(&mut b);
    for id in ["lug-bushing-fit", "lug-pin-bending", "lug-comparison"] {
        assert!(result(&s, id).is_some(), "{id}: {:?}", s["results"].as_array().unwrap().iter().map(|c| c["id"].clone()).collect::<Vec<_>>());
    }
    assert!(items(&json!([result(&s, "lug-comparison").unwrap()])).any(|i| i["k"] == "table" || i["k"] == "compare" || i["k"] == "field"));
    // The legacy solver gives no kernel field, so the picture stays coloured by part.
    while !value(&fresh(&mut b), "Solver").contains("Legacy") {
        click_input(&mut b, "Solver");
    }
    solved(&mut b);
    b.handle(&json!({"op": "ready"}));
    let again = b.tick();
    assert_eq!(again.iter().find(|m| m["t"] == "scene").expect("the picture")["parts"], true);
}

#[test]
fn lu39_the_finite_strain_ultimate_has_its_card() {
    let (mut b, _dir) = bridge();
    click_input(&mut b, "Advanced settings");
    click_input(&mut b, "Ultimate Model");
    let s = solved(&mut b);
    assert!(result(&s, "lug-finite").is_some(), "{:?}", s["results"].as_array().unwrap().iter().map(|c| c["id"].clone()).collect::<Vec<_>>());
}

#[test]
fn lu48_inputs_the_solver_refuses_show_the_reason_and_undo_returns_the_analysis() {
    let (mut b, _dir) = bridge();
    solved(&mut b);
    // A lug narrower than its hole makes no lug: the verdict card says why, in place of a verdict for the new inputs.
    let s = type_into(&mut b, "Lug Width W", "0.4");
    assert!(lines(result(&s, "lug-verdict").unwrap()).contains("Cannot analyse"), "{}", lines(result(&s, "lug-verdict").unwrap()));
    // The row says what is wrong with the number (the model's validation hint).
    assert!(items(&s["inputs"]).any(|i| i["k"] == "line" && i["text"].as_str().is_some_and(|t| t.starts_with("Lug Width W "))), "no hint line under the row");
    click(&mut b, &s, &button(&s, "Undo")["action"]);
    let s = solved(&mut b);
    assert!(!lines(result(&s, "lug-verdict").unwrap()).contains("Cannot analyse"));
}

#[test]
fn lu51_to_lu54_the_menus_save_and_conflict_undo_redo_and_the_recovery_snapshot() {
    let (mut b, dir) = bridge();
    let s = fresh(&mut b);
    // LU-52: the menus and the entries a refused step explains.
    assert_eq!(s["menus"].as_array().unwrap().iter().map(|m| m["title"].as_str().unwrap()).collect::<Vec<_>>(), ["File", "Edit", "Tools"]);
    for label in ["Lug material", "Head shape", "Bushing", "Solver", "Plastic limit load", "Mesh size test"] {
        assert_eq!(menu_entry(&s, "Tools", label)["enabled"], true, "{label}");
    }
    assert_eq!(menu_entry(&s, "Edit", "Redo")["reason"], "nothing to redo");
    assert_eq!(menu_entry(&s, "File", "Export report")["enabled"], false);
    // A Tools entry does what its row does.
    click(&mut b, &s, &menu_entry(&s, "Tools", "Head shape")["action"]);
    assert_eq!(value(&fresh(&mut b), "Head Shape"), "Custom");
    let s = fresh(&mut b);
    click(&mut b, &s, &button(&s, "Undo")["action"]);
    // LU-54: recovery. None yet; an edit is written after the 30 s (here at once) and File > Restore brings it back.
    let s = fresh(&mut b);
    let restore = menu_entry(&s, "File", "Restore recovery snapshot");
    assert_eq!((restore["enabled"].clone(), restore["reason"].clone()), (json!(false), json!("no recovery snapshot")));
    let s = type_into(&mut b, "Pin Load P", "3500");
    b.flush_recovery_now();
    assert!(dir.path().join("lug.recovery.json").is_file());
    let s2 = fresh(&mut b);
    assert_eq!(menu_entry(&s2, "File", "Restore recovery snapshot")["enabled"], true);
    assert_eq!(value(&s, "Pin Load P"), "3500.0 lbf");
    type_into(&mut b, "Pin Load P", "1000");
    let s = fresh(&mut b);
    click(&mut b, &s, &menu_entry(&s, "File", "Restore recovery snapshot")["action"]);
    let s = fresh(&mut b);
    assert_eq!(value(&s, "Pin Load P"), "3500.0 lbf");
    assert!(status(&s).starts_with("Recovered model"), "{}", status(&s));
    // Save writes the case and clears the mark (LU-54); the Ctrl+S key does the same.
    assert!(dirty(&s));
    click(&mut b, &s, &button(&s, "Save")["action"]);
    let s = fresh(&mut b);
    assert!(!dirty(&s) && status(&s).starts_with("Saved "), "{}", status(&s));
    assert!(std::fs::read_to_string(dir.path().join("lug.json")).unwrap().contains("3500"));
    type_into(&mut b, "Pin Load P", "2500");
    b.handle(&json!({"op": "key", "key": "s", "ctrl": true}));
    assert!(!dirty(&fresh(&mut b)));
    // A file changed by someone else is not overwritten: the status says to reopen.
    std::fs::write(dir.path().join("lug.json"), "{}").unwrap();
    let s = type_into(&mut b, "Pin Load P", "2000");
    click(&mut b, &s, &button(&s, "Save")["action"]);
    let s = fresh(&mut b);
    assert!(status(&s).starts_with("Save conflict"), "{}", status(&s));
    assert!(dirty(&s) && std::fs::read_to_string(dir.path().join("lug.json")).unwrap() == "{}");
}

/// Dumps what the page receives (the first tick, then everything once an analysis is in) as JSON for the browser render
/// harness and for reading the control labels: `LUG_DUMP=/path/dump.json cargo test -p app-tui --lib
/// dump_the_messages_for_the_render_harness -- --ignored`.
#[test]
#[ignore = "writes a file for the render harness; needs LUG_DUMP"]
fn dump_the_messages_for_the_render_harness() {
    let Ok(out) = std::env::var("LUG_DUMP") else { return };
    let (mut b, _dir) = bridge();
    let first = b.tick();
    let t = Instant::now();
    let mut solved = Vec::new();
    while t.elapsed() < Duration::from_secs(300) {
        std::thread::sleep(Duration::from_millis(100));
        let msgs = b.tick();
        if msgs.iter().any(|m| m["t"] == "snap" && m["results"].as_array().is_some_and(|r| r.iter().any(|c| c["id"] == "lug-verdict" && c["tag"] == "current"))) {
            solved = msgs;
            break;
        }
    }
    assert!(!solved.is_empty(), "the analysis finished");
    std::fs::write(out, serde_json::to_string(&json!({"first": first, "solved": solved})).unwrap()).unwrap();
}
