//! The Material Lookup page.
use super::*;

#[test]
fn the_materials_page_searches_sorts_marks_on_double_click_and_compares() {
    use crate::gpu_viewer::editor::materials::MaterialsSession;
    use crate::toolboxes::material_lookup::model;
    let mut v = viewer(Some(Box::new(MaterialsSession::with_report(None))));
    assert!(v.page_mode());
    let doc = |v: &Viewer| v.editor.as_ref().unwrap().document().unwrap();
    let input = target(&v, "Search input");
    click(&mut v, input);
    type_text(&mut v, "7075");
    let want = model::filter_sort(&model::Query {
        text: "7075".into(),
        ..model::Query::default()
    });
    assert!(!want.is_empty());
    assert_eq!(
        doc(&v).table.rows.len(),
        want.len(),
        "typing filters with the toolbox's own query"
    );
    // A header click sorts by that column, largest first.
    let fty = target(&v, "Fty ksi column");
    click(&mut v, fty);
    let d = doc(&v);
    assert_eq!(
        d.table
            .columns
            .iter()
            .find(|c| c.title == "Fty ksi")
            .unwrap()
            .sorted,
        Some(false)
    );
    // Double-click two rows on screen (the sort keeps the highlighted material in view, and a click on a row cut by
    // the list's edge scrolls it in, so look again each time and skip the edge row): both are marked, in order.
    let mut marked: Vec<String> = Vec::new();
    for _ in 0..2 {
        let shown: Vec<String> = labels(&v)
            .into_iter()
            .filter_map(|l| l.strip_prefix("row ").map(str::to_string))
            .collect();
        let name = shown
            .iter()
            .skip(1)
            .find(|n| !marked.contains(n))
            .unwrap_or_else(|| panic!("{shown:?}"))
            .clone();
        let row = target(&v, &format!("row {name}"));
        double_click(&mut v, row);
        // The clicked row is the one highlighted, and a row in view does not move (egui's row positions match the
        // painted ones).
        assert_eq!(
            target(&v, &format!("row {name}")),
            row,
            "a click on a row in view does not scroll the list"
        );
        assert!(
            doc(&v)
                .table
                .rows
                .iter()
                .any(|r| r.selected && r.cells[0] == name),
            "the clicked row is highlighted"
        );
        marked.push(name);
    }
    let d = doc(&v);
    let badge = |name: &str| {
        d.table
            .rows
            .iter()
            .find(|r| r.cells[0] == name)
            .and_then(|r| r.badge.clone())
    };
    assert_eq!(
        (badge(&marked[0]), badge(&marked[1])),
        (Some("#1".into()), Some("#2".into()))
    );
    assert_eq!(d.chips[0].label, "Compare (2)");
    let compare = target(&v, "Compare (2)");
    click(&mut v, compare);
    let detail = doc(&v).detail.unwrap();
    assert!(detail.title.starts_with("Compare"), "{}", detail.title);
    assert_eq!(
        detail.grid.unwrap().columns,
        ["Property", "Unit", "#1", "#2"]
    );
    // Keys typed into the page never reach the viewer.
    let before = v.view.show_mesh;
    v.input(Input::Key(Key::Character("m".into())));
    assert_eq!(v.view.show_mesh, before);
}

#[test]
fn the_materials_rail_and_basket_answer_clicks() {
    use crate::gpu_viewer::editor::materials::MaterialsSession;
    let mut v = viewer(Some(Box::new(MaterialsSession::with_report(None))));
    let doc = |v: &Viewer| v.editor.as_ref().unwrap().document().unwrap();
    let all = doc(&v).table.rows.len();
    // A form checkbox in the rail narrows the table and puts a chip over it; the chip takes it back.
    let plate = target(&v, "FORM: Plate");
    click(&mut v, plate);
    let narrowed = doc(&v).table.rows.len();
    assert!(narrowed > 0 && narrowed < all);
    assert_eq!(doc(&v).table.chips.len(), 1);
    // Counts changed, so the rail may have been laid out again: look the control up afresh.
    let plate = target(&v, "FORM: Plate");
    click(&mut v, plate);
    assert_eq!(doc(&v).table.rows.len(), all);
    // A basis pill and Clear all.
    let basis = labels(&v)
        .into_iter()
        .find(|l| l.starts_with("BASIS: A-basis"))
        .expect("the A-basis pill");
    let pill = target(&v, &basis);
    click(&mut v, pill);
    assert!(doc(&v).table.rows.len() < all);
    let clear = target(&v, "Clear narrowing");
    click(&mut v, clear);
    assert_eq!(doc(&v).table.rows.len(), all);
    // A row's box fills a basket slot; the slot's cross empties it. Neither moves the highlight.
    // The restored list scrolls the highlighted row into view on the next frame: let it settle before aiming.
    frame(&mut v);
    // (Skip the first: the list's edge may cut it, and a click there lands on the header.)
    let first = labels(&v)
        .into_iter()
        .filter_map(|l| l.strip_prefix("Basket ").map(str::to_string))
        .nth(1)
        .expect("a row box in view");
    let at = |v: &Viewer| {
        doc(v)
            .table
            .rows
            .iter()
            .position(|r| r.cells[0] == first)
            .unwrap()
    };
    let highlighted = doc(&v).table.rows.iter().position(|r| r.selected);
    let boxed = target(&v, &format!("Basket {first}"));
    click(&mut v, boxed);
    let d = doc(&v);
    assert_eq!(
        d.basket
            .as_ref()
            .unwrap()
            .slots
            .iter()
            .flatten()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        [first.as_str()]
    );
    assert!(d.table.rows[at(&v)].mark.unwrap().on);
    // ToggleMark moves the cursor onto the row it marks: the row's box and its highlight agree.
    assert!(d.table.rows[at(&v)].selected && highlighted.is_some());
    let remove = target(&v, &format!("Remove {first} from the basket"));
    click(&mut v, remove);
    assert!(doc(&v).basket.unwrap().slots.iter().all(Option::is_none));
}

