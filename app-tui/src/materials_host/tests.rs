//! Bridge tests over a real session, and the page's files. `ml01_...` to `ml15_...` walk the inventory ids ML-01..15
//! (`docs/materials-workbench-redesign.md`, "Reachability") through the messages the page posts and the snapshot the
//! program answers with. A new feature needs an id there and a test here.

use super::bridge::Bridge;
use super::session::MaterialsSession;
use crate::toolboxes::material_lookup::model;
use serde_json::{json, Value};

fn bridge() -> Bridge {
    Bridge::new(MaterialsSession::default())
}

/// The whole page state as a freshly loaded page would get it: `(rows, snapshot)`.
fn page(b: &mut Bridge) -> (Vec<Value>, Value) {
    b.reset();
    let out = b.tick();
    let rows = out.iter().find(|m| m["t"] == "rows").map(|m| m["rows"].as_array().unwrap().clone()).expect("rows");
    let snap = out.into_iter().find(|m| m["t"] == "snap").expect("snap");
    (rows, snap)
}

fn send(b: &mut Bridge, message: Value) -> (Vec<Value>, Value) {
    b.handle(&message);
    page(b)
}

fn names(rows: &[Value]) -> Vec<String> {
    rows.iter().map(|r| r[1].as_str().unwrap().to_string()).collect()
}

fn on(list: &Value) -> Vec<usize> {
    list.as_array().unwrap().iter().enumerate().filter(|(_, o)| o["on"] == true).map(|(k, _)| k).collect()
}

#[test]
fn the_page_assets_are_built_in_and_forbid_the_network() {
    crate::html_kit::assets::check_page(super::ui::asset, "Material Lookup");
}

#[test]
fn a_loaded_page_gets_the_rows_once_and_then_only_what_changed() {
    let mut b = bridge();
    let first = b.tick();
    assert_eq!(first.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["rows", "snap"]);
    assert_eq!(first[0]["rows"].as_array().unwrap().len(), model::catalog().len());
    assert!(b.tick().is_empty(), "nothing changed, nothing sent");
    // The highlight moves: a snapshot, but the list is the same, so no rows again.
    b.handle(&json!({"op": "move", "delta": 1}));
    let out = b.tick();
    assert_eq!(out.iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["snap"]);
    // A new search changes the list.
    b.handle(&json!({"op": "search", "text": "4340"}));
    assert_eq!(b.tick().iter().map(|m| m["t"].as_str().unwrap()).collect::<Vec<_>>(), ["rows", "snap"]);
    // A reloaded page says `ready` and gets everything again.
    b.handle(&json!({"op": "ready"}));
    assert_eq!(b.tick().len(), 2);
}

#[test]
fn ml01_search_narrows_best_match_first_and_escape_clears_it() {
    let mut b = bridge();
    let (all, _) = page(&mut b);
    let (rows, snap) = send(&mut b, json!({"op": "search", "text": "7075 t6"}));
    assert!(!rows.is_empty() && rows.len() < all.len());
    assert!(names(&rows).iter().all(|n| n.contains("7075")), "{:?}", &names(&rows)[..3]);
    assert_eq!((snap["query"]["text"].as_str(), snap["cursor"].as_u64()), (Some("7075 t6"), Some(0)), "a new search starts at the best match");
    // The same text again changes nothing; Escape clears.
    let (_, again) = send(&mut b, json!({"op": "search", "text": "7075 t6"}));
    assert_eq!(again["shown"], snap["shown"]);
    let (rows, snap) = send(&mut b, json!({"op": "esc"}));
    assert_eq!((rows.len(), snap["query"]["text"].as_str()), (all.len(), Some("")));
    // A search nothing matches is an empty list with no highlight and no detail card.
    let (rows, snap) = send(&mut b, json!({"op": "search", "text": "zzzz-nothing"}));
    assert!(rows.is_empty() && snap["cursor"].is_null() && snap["detail"].is_null());
    // The clear button is the same as Escape.
    let (rows, _) = send(&mut b, json!({"op": "clearSearch"}));
    assert_eq!(rows.len(), all.len());
}

#[test]
fn ml02_basis_is_one_choice_and_the_chosen_one_again_goes_back_to_any() {
    let mut b = bridge();
    let (all, _) = page(&mut b);
    let (rows, snap) = send(&mut b, json!({"op": "basis", "key": "A"}));
    assert!(rows.len() < all.len() && rows.iter().all(|r| r[2] == "A"));
    assert_eq!(on(&snap["bases"]), [0]);
    let (_, snap) = send(&mut b, json!({"op": "basis", "key": "S"}));
    assert_eq!(on(&snap["bases"]), [2], "one choice at a time");
    let (rows, snap) = send(&mut b, json!({"op": "basis", "key": "S"}));
    assert_eq!((rows.len(), on(&snap["bases"])), (all.len(), vec![]));
    // An unknown basis is ignored.
    let (rows, _) = send(&mut b, json!({"op": "basis", "key": "Z"}));
    assert_eq!(rows.len(), all.len());
}

#[test]
fn ml03_groups_come_with_counts_and_the_chosen_one_again_goes_back_to_all() {
    let mut b = bridge();
    let (all, snap) = page(&mut b);
    let groups = snap["groups"].as_array().unwrap();
    assert_eq!(groups.len(), model::groups().len() - 1, "All is not a row of the list");
    assert_eq!(groups[0]["label"], "Curated (typical values)");
    assert!(groups.iter().any(|g| g["label"] == "Beta Titanium" && g["full"].as_str().unwrap().contains("Near-Beta")), "the rail shortens the long name, the title keeps it");
    assert_eq!(groups.iter().map(|g| g["count"].as_u64().unwrap()).sum::<u64>() as usize, all.len(), "the counts add up to the catalog");
    let al = groups.iter().find(|g| g["label"] == "Aluminum").expect("aluminum")["i"].as_u64().unwrap();
    let (rows, snap) = send(&mut b, json!({"op": "group", "i": al}));
    assert!(rows.len() < all.len());
    assert_eq!(snap["groups"].as_array().unwrap().iter().filter(|g| g["on"] == true).count(), 1);
    assert_eq!(snap["chips"][0]["label"], "Aluminum");
    let (rows, _) = send(&mut b, json!({"op": "group", "i": al}));
    assert_eq!(rows.len(), all.len());
    let (rows, _) = send(&mut b, json!({"op": "group", "i": 10_000}));
    assert_eq!(rows.len(), all.len(), "an unknown group is ignored");
}

#[test]
fn ml04_forms_are_many_and_each_count_is_what_choosing_it_would_show() {
    let mut b = bridge();
    let (all, snap) = page(&mut b);
    assert_eq!(snap["forms"].as_array().unwrap().len(), model::FORMS.len());
    let plate = snap["forms"][1]["count"].as_u64().unwrap() as usize;
    let forging = snap["forms"][5]["count"].as_u64().unwrap() as usize;
    let (rows, snap) = send(&mut b, json!({"op": "form", "i": 1}));
    assert_eq!((rows.len(), on(&snap["forms"])), (plate, vec![1]));
    let (rows, snap) = send(&mut b, json!({"op": "form", "i": 5}));
    assert_eq!((rows.len(), on(&snap["forms"])), (plate + forging, vec![1, 5]), "forms add up");
    let (rows, _) = send(&mut b, json!({"op": "form", "i": 1}));
    assert_eq!(rows.len(), forging);
    let (rows, _) = send(&mut b, json!({"op": "form", "i": 99}));
    assert_eq!(rows.len(), forging, "an unknown form is ignored");
    assert!(forging < all.len());
}

#[test]
fn ml05_property_limits_filter_and_an_empty_text_drops_them() {
    let mut b = bridge();
    let (all, snap) = page(&mut b);
    let fl = snap["floors"].as_array().unwrap();
    assert_eq!(fl.iter().map(|f| f["label"].as_str().unwrap()).collect::<Vec<_>>(), ["Fty at least", "Density at most", "Fty / density at least"]);
    assert!(fl.iter().all(|f| f["active"] == false));
    assert_eq!(fl[1]["free_at_max"], true, "density's free end is the maximum");
    let (rows, snap) = send(&mut b, json!({"op": "floor", "id": 0, "text": "100"}));
    assert!(!rows.is_empty() && rows.len() < all.len() && rows.iter().all(|r| r[4].as_str().unwrap().parse::<f64>().unwrap() >= 100.0));
    assert_eq!((snap["floors"][0]["active"].clone(), snap["floors"][0]["value"].as_f64()), (json!(true), Some(100.0)));
    assert_eq!(snap["chips"][0]["label"], "Fty >= 100 ksi");
    // Density at most: a material with no density never passes (the curated typicals drop out).
    let (rows, _) = send(&mut b, json!({"op": "floor", "id": 1, "text": "0.1"}));
    assert!(rows.iter().all(|r| r[7].as_str().unwrap() != "-"));
    // Garbage and the free end drop the limit; clearFloor takes one back.
    let (_, snap) = send(&mut b, json!({"op": "floor", "id": 1, "text": "abc"}));
    assert_eq!(snap["floors"][1]["active"], false);
    let (_, snap) = send(&mut b, json!({"op": "clearFloor", "id": 0}));
    assert_eq!(snap["floors"][0]["active"], false);
    let (rows, _) = send(&mut b, json!({"op": "floor", "id": 7, "text": "1"}));
    assert_eq!(rows.len(), all.len(), "an unknown limit is ignored");
}

#[test]
fn ml06_clear_all_takes_the_choices_back_and_keeps_the_text_and_the_sort() {
    let mut b = bridge();
    let (all, _) = page(&mut b);
    send(&mut b, json!({"op": "search", "text": "aluminum"}));
    send(&mut b, json!({"op": "sort", "key": "fty"}));
    send(&mut b, json!({"op": "basis", "key": "B"}));
    send(&mut b, json!({"op": "form", "i": 1}));
    let (_, snap) = send(&mut b, json!({"op": "floor", "id": 0, "text": "30"}));
    assert_eq!(snap["query"]["has_facets"], true);
    let (rows, snap) = send(&mut b, json!({"op": "clearFacets"}));
    assert_eq!(snap["query"]["has_facets"], false);
    assert_eq!((snap["query"]["text"].as_str(), snap["query"]["sort"].as_str(), snap["query"]["desc"].clone()), (Some("aluminum"), Some("fty"), json!(true)));
    assert!(rows.len() < all.len(), "the search text still narrows");
    assert!(snap["chips"].as_array().unwrap().is_empty());
}

#[test]
fn ml07_a_chip_per_choice_each_takes_its_choice_back() {
    let mut b = bridge();
    page(&mut b);
    let al = model::groups().iter().position(|g| g.starts_with("Aluminum")).unwrap();
    send(&mut b, json!({"op": "group", "i": al}));
    send(&mut b, json!({"op": "basis", "key": "A"}));
    send(&mut b, json!({"op": "form", "i": 1}));
    let (_, snap) = send(&mut b, json!({"op": "floor", "id": 2, "text": "500000"}));
    let chips: Vec<(String, String)> = snap["chips"].as_array().unwrap().iter().map(|c| (c["op"].as_str().unwrap().into(), c["label"].as_str().unwrap().into())).collect();
    assert_eq!(chips.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["group", "basis", "form", "floor"], "in the rail's order");
    assert_eq!(chips[3].1, "Fty/density >= 500000 in");
    // What each chip's x posts takes that one choice back.
    for c in snap["chips"].as_array().unwrap().clone() {
        let message = match c["op"].as_str().unwrap() {
            "group" => json!({"op": "group", "i": c["arg"]}),
            "basis" => json!({"op": "basis", "key": c["arg"]}),
            "form" => json!({"op": "form", "i": c["arg"]}),
            _ => json!({"op": "clearFloor", "id": c["arg"]}),
        };
        b.handle(&message);
    }
    assert!(page(&mut b).1["chips"].as_array().unwrap().is_empty());
}

#[test]
fn ml08_the_table_rows_sort_and_marks() {
    let mut b = bridge();
    let (rows, snap) = page(&mut b);
    // A row: catalog index, name, basis, Ftu, Fty, Fbru, E, density, Fty/density, group and spec.
    assert_eq!(rows[0].as_array().unwrap().len(), 10);
    let m = model::catalog()[rows[0][0].as_u64().unwrap() as usize];
    assert_eq!(rows[0][1], m.name);
    assert!(rows[0][9].as_str().unwrap().starts_with(model::group_of(m)));
    assert_eq!(snap["query"]["sort"], "name");
    // Properties start with the largest first, a name A-Z; the sorted column again reverses it.
    let (rows, snap) = send(&mut b, json!({"op": "sort", "key": "fty"}));
    assert_eq!((snap["query"]["sort"].as_str(), snap["query"]["desc"].clone()), (Some("fty"), json!(true)));
    let fty = |r: &Value| r[4].as_str().unwrap().parse::<f64>().unwrap_or(-1.0);
    assert!(fty(&rows[0]) >= fty(&rows[100]));
    let (rows2, snap) = send(&mut b, json!({"op": "sort", "key": "fty"}));
    assert_eq!(snap["query"]["desc"], false);
    assert!(fty(&rows2[0]) <= fty(&rows2[100]) || fty(&rows2[0]) < 0.0 || rows2[0][4] != rows[0][4]);
    let (_, snap) = send(&mut b, json!({"op": "sort", "key": "name"}));
    assert_eq!(snap["query"]["desc"], false, "a name starts A-Z");
    // All eight keys are named; an unknown one is ignored.
    for k in ["name", "ftu", "fty", "fbru", "modulus", "density", "specific_yield", "specific_modulus"] {
        assert_eq!(send(&mut b, json!({"op": "sort", "key": k})).1["query"]["sort"], k);
    }
    let (_, snap) = send(&mut b, json!({"op": "sort", "key": "nonsense"}));
    assert_eq!(snap["query"]["sort"], "specific_modulus");
    // Selecting a row highlights it; a double click / the row's box posts `mark` with the catalog index.
    let (rows, snap) = send(&mut b, json!({"op": "select", "row": 5}));
    assert_eq!(snap["cursor"], 5);
    let i = rows[7][0].as_u64().unwrap();
    let (_, snap) = send(&mut b, json!({"op": "mark", "i": i}));
    assert_eq!((snap["marked"][0]["i"].as_u64(), snap["cursor"].as_u64()), (Some(i), Some(7)), "marking moves the highlight to that row");
    // A select past the end is ignored.
    assert_eq!(send(&mut b, json!({"op": "select", "row": 1_000_000})).1["cursor"], 7);
}

#[test]
fn ml09_the_detail_card_shows_the_highlighted_material_handbook_or_curated() {
    let mut b = bridge();
    let (rows, snap) = send(&mut b, json!({"op": "search", "text": "7075 t6 plate"}));
    assert_eq!(snap["detail"]["kind"], "properties");
    assert_eq!(snap["detail"]["title"], rows[0][1]);
    assert!(snap["detail"]["subtitle"].as_str().unwrap().contains("MIL-HDBK-5J"));
    let grid = &snap["detail"]["grid"];
    let sections: Vec<&str> = grid["rows"].as_array().unwrap().iter().filter(|r| r["s"] == true).map(|r| r["c"][0].as_str().unwrap()).collect();
    assert_eq!(sections, ["Strength", "Stiffness and weight", "Derived"]);
    let labels: Vec<&str> = grid["rows"].as_array().unwrap().iter().filter(|r| r["s"] == false).map(|r| r["c"][0].as_str().unwrap()).collect();
    for want in ["Ftu", "Fty", "Fcy", "Fsu", "Poisson ratio", "Density", "Fty / density", "Thermal expansion"] {
        assert!(labels.contains(&want), "{want} in {labels:?}");
    }
    assert!(grid["note"].as_str().unwrap().contains("lowest of L/LT"));
    // A curated typical-value material has solver values, no weight. Group 1 is the curated table.
    send(&mut b, json!({"op": "search", "text": ""}));
    let (_, snap) = send(&mut b, json!({"op": "group", "i": 1}));
    let shown = snap["detail"]["i"].as_u64().expect("a curated material is highlighted") as usize;
    assert!(model::catalog()[shown].extra.is_none(), "the curated group lists curated materials only");
    assert!(snap["detail"]["subtitle"].as_str().unwrap().contains("typical values, no handbook record"));
    assert_eq!(snap["detail"]["grid"]["rows"][0]["c"][0], "Solver values");
    assert!(snap["detail"]["grid"]["note"].as_str().unwrap().contains("no density"));
    // Every material in the catalog builds a card.
    for i in 0..model::catalog().len() {
        let g = super::session::property_grid(model::catalog()[i]);
        assert!(g["rows"].as_array().unwrap().len() >= 6, "{}", model::catalog()[i].name);
    }
}

#[test]
fn ml10_the_comparison_stars_the_best_of_each_row_and_uses_the_lowest_grain() {
    let mut b = bridge();
    let (rows, _) = send(&mut b, json!({"op": "search", "text": "7075 t6"}));
    let (a, c) = (rows[0][0].as_u64().unwrap(), rows[3][0].as_u64().unwrap());
    send(&mut b, json!({"op": "mark", "i": a}));
    let (_, snap) = send(&mut b, json!({"op": "mark", "i": c}));
    assert_eq!(snap["compare"], false, "marking does not open the comparison");
    let (_, snap) = send(&mut b, json!({"op": "compare"}));
    assert_eq!((snap["compare"].clone(), snap["detail"]["kind"].clone()), (json!(true), json!("compare")));
    let g = &snap["detail"]["grid"];
    assert_eq!(g["columns"], json!(["Property", "Unit", "#1", "#2"]));
    let ms = [model::catalog()[a as usize], model::catalog()[c as usize]];
    let expect = model::compare_rows(&ms);
    let got = g["rows"].as_array().unwrap();
    assert_eq!(got.len(), expect.len());
    for (row, want) in got.iter().zip(&expect) {
        assert_eq!(row["c"][0], want.label);
        for (k, v) in want.values.iter().enumerate() {
            assert_eq!(row["c"][2 + k].as_str().unwrap(), model::format_value(*v, want.decimals));
        }
        // The page's star is on the model's best columns, shifted past Property and Unit.
        assert_eq!(row["b"], json!(want.best.iter().map(|c| c + 2).collect::<Vec<_>>()));
    }
    assert!(got.iter().any(|r| !r["b"].as_array().unwrap().is_empty()), "some row has a best");
    // Escape leaves the comparison (and keeps the search); the next one clears the search.
    let (_, snap) = send(&mut b, json!({"op": "esc"}));
    assert_eq!((snap["compare"].clone(), snap["query"]["text"].as_str()), (json!(false), Some("7075 t6")));
    let (_, snap) = send(&mut b, json!({"op": "esc"}));
    assert_eq!(snap["query"]["text"], "");
    // Selecting a row while comparing shows that material.
    send(&mut b, json!({"op": "compare"}));
    let (_, snap) = send(&mut b, json!({"op": "select", "row": 2}));
    assert_eq!(snap["detail"]["kind"], "properties");
}

#[test]
fn ml11_the_basket_holds_four_drops_the_oldest_and_clears() {
    let mut b = bridge();
    let (rows, snap) = page(&mut b);
    assert_eq!((snap["max_compare"].clone(), snap["can_compare"].clone()), (json!(4), json!(false)));
    // Compare with nothing marked stays off.
    assert_eq!(send(&mut b, json!({"op": "compare"})).1["compare"], false);
    let ids: Vec<u64> = rows.iter().take(6).map(|r| r[0].as_u64().unwrap()).collect();
    for &i in &ids[..4] {
        b.handle(&json!({"op": "mark", "i": i}));
    }
    let (_, snap) = page(&mut b);
    assert_eq!(snap["marked"].as_array().unwrap().iter().map(|m| m["i"].as_u64().unwrap()).collect::<Vec<_>>(), ids[..4]);
    assert!(snap["marked"][0]["detail"].as_str().unwrap().contains("ksi Fty"));
    let (_, snap) = send(&mut b, json!({"op": "mark", "i": ids[4]}));
    assert_eq!(snap["marked"].as_array().unwrap().iter().map(|m| m["i"].as_u64().unwrap()).collect::<Vec<_>>(), [ids[1], ids[2], ids[3], ids[4]], "the fifth drops the oldest");
    // A slot's cross removes just that one; marking the same row again unmarks it.
    let (_, snap) = send(&mut b, json!({"op": "mark", "i": ids[2]}));
    assert_eq!(snap["marked"].as_array().unwrap().len(), 3);
    // Unmarking a material the filter has hidden still works; marking a hidden one does not.
    send(&mut b, json!({"op": "search", "text": "zzzz-nothing"}));
    let (_, snap) = send(&mut b, json!({"op": "mark", "i": ids[5]}));
    assert_eq!(snap["marked"].as_array().unwrap().len(), 3, "a material that is not listed is not marked");
    let (_, snap) = send(&mut b, json!({"op": "mark", "i": ids[1]}));
    assert_eq!(snap["marked"].as_array().unwrap().len(), 2);
    // An index outside the catalog is ignored.
    assert_eq!(send(&mut b, json!({"op": "mark", "i": 99_999})).1["marked"].as_array().unwrap().len(), 2);
    // Compare, then clearing the marks turns it off by itself.
    send(&mut b, json!({"op": "compare"}));
    assert_eq!(page(&mut b).1["compare"], true);
    let (_, snap) = send(&mut b, json!({"op": "clearMarks"}));
    assert_eq!((snap["marked"].as_array().unwrap().len(), snap["compare"].clone()), (0, json!(false)));
    // Unmarking the last one while comparing also leaves Compare.
    send(&mut b, json!({"op": "search", "text": ""}));
    send(&mut b, json!({"op": "markCurrent"}));
    send(&mut b, json!({"op": "compare"}));
    let (_, snap) = send(&mut b, json!({"op": "markCurrent"}));
    assert_eq!((snap["marked"].as_array().unwrap().len(), snap["compare"].clone()), (0, json!(false)));
}

#[test]
fn ml12_export_writes_the_report_and_says_where() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = bridge();
    send(&mut b, json!({"op": "search", "text": "Ti-13V-11Cr-3Al"}));
    let first = b.session().state().hits[0];
    send(&mut b, json!({"op": "mark", "i": first}));
    // The window owns the file dialog; the bridge ignores `export` itself (and does not log it as unknown).
    b.handle(&json!({"op": "export"}));
    let path = dir.path().join("report.txt");
    b.session_mut().export_to(&path);
    let status = page(&mut b).1["status"].as_str().unwrap().to_string();
    assert!(status.starts_with("Report written to ") && status.contains("report.txt"), "{status}");
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, b.session().report_text());
    assert!(text.contains("Filter: text \"Ti-13V-11Cr-3Al\"") && text.contains("Comparison"));
    // The beta titanium rows keep seven columns (the group name has commas, so it is quoted).
    let beta = text.lines().find(|l| l.contains("Metastable-Beta")).expect("a beta row");
    assert!(beta.contains("\"Beta, Near-Beta and Metastable-Beta Titanium Alloys\""), "{beta}");
    // A failing write is the status line, not a crash; the next thing the person does clears it.
    b.session_mut().export_to(&dir.path().join("no-folder").join("a").join("\0bad"));
    assert!(page(&mut b).1["status"].as_str().unwrap().starts_with("Cannot write the report"));
    assert!(send(&mut b, json!({"op": "move", "delta": 1})).1["status"].as_str().unwrap().starts_with("Type to search"));
}

#[test]
fn ml13_keys_move_the_highlight_mark_it_and_escape_steps_back() {
    let mut b = bridge();
    let (rows, _) = page(&mut b);
    let cursor = |b: &mut Bridge| page(b).1["cursor"].as_i64().unwrap();
    b.handle(&json!({"op": "move", "delta": -1}));
    assert_eq!(cursor(&mut b), 0, "Up stops at the first row");
    b.handle(&json!({"op": "move", "delta": 10}));
    assert_eq!(cursor(&mut b), 10, "PageDown");
    b.handle(&json!({"op": "move", "delta": 1_000_000}));
    assert_eq!(cursor(&mut b), rows.len() as i64 - 1, "End stops at the last row");
    b.handle(&json!({"op": "move", "delta": 1}));
    assert_eq!(cursor(&mut b), rows.len() as i64 - 1);
    b.handle(&json!({"op": "move", "delta": -1_000_000}));
    assert_eq!(cursor(&mut b), 0, "Home");
    // Enter marks the highlighted row, again unmarks.
    send(&mut b, json!({"op": "markCurrent"}));
    assert_eq!(page(&mut b).1["marked"].as_array().unwrap().len(), 1);
    send(&mut b, json!({"op": "markCurrent"}));
    assert_eq!(page(&mut b).1["marked"].as_array().unwrap().len(), 0);
    // Enter with an empty list does nothing; Escape with nothing to leave or clear does nothing.
    send(&mut b, json!({"op": "search", "text": "zzzz-nothing"}));
    let (_, snap) = send(&mut b, json!({"op": "markCurrent"}));
    assert!(snap["marked"].as_array().unwrap().is_empty());
    send(&mut b, json!({"op": "clearSearch"}));
    let before = page(&mut b).1;
    assert_eq!(send(&mut b, json!({"op": "esc"})).1, before);
}

#[test]
fn ml14_the_steps_the_counts_and_the_status_line() {
    let mut b = bridge();
    let (rows, snap) = page(&mut b);
    assert_eq!((snap["shown"].as_u64(), snap["total"].as_u64()), (Some(rows.len() as u64), Some(model::catalog().len() as u64)));
    assert_eq!(snap["step_done"], json!({"browse": true, "compare": false}));
    assert_eq!(snap["status"], "Type to search; click a column to sort; double-click a row to mark it for Compare.");
    send(&mut b, json!({"op": "markCurrent"}));
    assert_eq!(page(&mut b).1["step_done"]["compare"], false, "one mark is not a comparison");
    send(&mut b, json!({"op": "move", "delta": 1}));
    assert_eq!(send(&mut b, json!({"op": "markCurrent"})).1["step_done"]["compare"], true);
    // The theme choice is the page's to make; the program keeps it for the palette.
    b.handle(&json!({"op": "theme", "dark": false}));
    assert_eq!(b.dark, Some(false));
    // The counts shown in the header follow the choices.
    let (rows, snap) = send(&mut b, json!({"op": "basis", "key": "A"}));
    assert_eq!(snap["shown"].as_u64(), Some(rows.len() as u64));
}

#[test]
fn ml15_the_page_hides_the_rail_below_1080_px_behind_a_button() {
    // The layout is the page's; the program has nothing to answer. What the page promises is in its files.
    let css = std::str::from_utf8(super::ui::asset("style.css").unwrap().1).unwrap();
    let html = std::str::from_utf8(super::ui::asset("index.html").unwrap().1).unwrap();
    assert!(css.contains("@media(max-width:1080px)") && css.contains("aside.left{display:none}") && css.contains("body.rail aside.left"));
    assert!(css.contains("@media(min-width:1081px){#bRefine{display:none}}"));
    assert!(html.contains("id=\"bRefine\""));
    // The window cannot be made narrower than the page can lay out.
    let window = include_str!("window.rs");
    assert!(window.contains("min_size: (860.0, 560.0)"));
}

#[test]
fn every_message_the_page_posts_is_one_the_bridge_knows() {
    let app = std::str::from_utf8(super::ui::asset("app.js").unwrap().1).unwrap();
    let known = ["ready", "search", "clearSearch", "select", "move", "mark", "markCurrent", "clearMarks", "compare", "group", "basis", "form", "floor", "clearFloor", "clearFacets", "sort", "esc", "export", "units", "theme", "selftest"];
    let mut posted: Vec<&str> = app.split("op: '").skip(1).filter_map(|t| t.split('\'').next()).collect();
    posted.extend(app.split("data-act=\"").skip(1).filter_map(|t| t.split('"').next()));
    posted.sort_unstable();
    posted.dedup();
    for op in posted {
        assert!(known.contains(&op), "the page posts {op:?}, which the bridge does not know");
    }
}

#[test]
fn si_mode_converts_rows_grids_chips_and_round_trips_floors() {
    let mut b = bridge();
    let (_, us_snap) = send(&mut b, json!({"op": "search", "text": "7075 t6"}));
    assert_eq!(us_snap["si"], false);
    assert!(us_snap["units"].as_str().unwrap().starts_with("US:"));

    let (rows_us, _) = page(&mut b);
    let (a, c) = (rows_us[0][0].as_u64().unwrap(), rows_us[1][0].as_u64().unwrap());
    send(&mut b, json!({"op": "mark", "i": a}));
    send(&mut b, json!({"op": "mark", "i": c}));

    // Switch to SI and verify no US unit strings remain in rows, detail, marked, floors, or chips.
    let (rows_si, si_snap) = send(&mut b, json!({"op": "units", "si": true}));
    assert_eq!(si_snap["si"], true);
    assert!(si_snap["units"].as_str().unwrap().starts_with("SI:"));
    assert!(!rows_si.is_empty());

    let us_units = ["ksi", "lb/in^3", "microstrain/F", "uin/in/F"];
    let prop_text = si_snap["detail"].to_string();
    for u in us_units {
        assert!(!prop_text.contains(u), "property detail still contains {u}: {prop_text}");
    }
    assert!(prop_text.contains("\"LT 468.8\""), "tagged strength should convert to MPa: {prop_text}");
    let marked_detail = si_snap["marked"][0]["detail"].as_str().unwrap();
    assert!(marked_detail.contains("MPa") && marked_detail.contains("kg/m^3"), "{marked_detail}");
    assert!(!marked_detail.contains("ksi") && !marked_detail.contains("lb/in^3"), "{marked_detail}");

    // Compare grid in SI also converts every unit.
    let (_, cmp_snap) = send(&mut b, json!({"op": "compare"}));
    let cmp_text = cmp_snap["detail"]["grid"].to_string();
    for u in us_units {
        assert!(!cmp_text.contains(u), "compare grid still contains {u}: {cmp_text}");
    }

    // Set Fty floor in SI (689.4757293168361 MPa == 100.0 ksi) and verify US state does not drift.
    let fty_100_si = crate::units::named("ksi").unwrap().si_value(100.0, false).to_string();
    let (_, floor_si) = send(&mut b, json!({"op": "floor", "id": 0, "text": fty_100_si}));
    assert_eq!(floor_si["floors"][0]["active"], true);
    assert_eq!(floor_si["floors"][0]["unit"], "MPa");
    assert!(floor_si["chips"][0]["label"].as_str().unwrap().contains("MPa"));

    let (_, back_us) = send(&mut b, json!({"op": "units", "si": false}));
    let us_val = back_us["floors"][0]["value"].as_f64().unwrap();
    assert!((us_val - 100.0).abs() < 1e-9, "expected 100.0 ksi, got {us_val}");
    assert_eq!(back_us["chips"][0]["label"], "Fty >= 100 ksi");
}
