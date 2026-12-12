//! Fastener Hole, Pressure Vessel and Preload workbenches by click and typing.
use super::*;

/// The Fastener Hole workbench through the real window: a click on a dimension starts a typed edit, the number reaches
/// the fit, a click on a choice switches to the countersink, and the drawing follows.
#[test]
fn the_fastener_hole_workbench_edits_by_click_and_typing_and_switches_hole_type() {
    let dir = std::env::temp_dir().join(format!("window-fastener-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let session =
        crate::gpu_viewer::editor::fastener::FastenerSession::open(&dir.join("case.json")).unwrap();
    let mut v = viewer(Some(Box::new(session)));
    frame(&mut v);
    assert!(
        property_text(&v).contains("TRANSITION"),
        "{}",
        property_text(&v)
    );
    let at = target(&v, "Hole 2 Diameter Nominal");
    click(&mut v, at);
    assert!(v.editor.as_ref().unwrap().prompting());
    for c in "0.26".chars() {
        v.input(Input::Key(Key::Character(c.to_string().into())));
    }
    v.input(Input::Key(Key::Named(NamedKey::Enter)));
    frame(&mut v);
    assert!(
        property_text(&v).contains("Fit  0.0100 -0.0000/+0.0000 in")
            && property_text(&v).contains("CLEARANCE"),
        "{}",
        property_text(&v)
    );
    let regular = v.scene().positions.len();
    let at = target(&v, "Hole Type");
    click(&mut v, at);
    frame(&mut v);
    assert!(
        property_text(&v).contains("Angle (calculated)  90.000"),
        "{}",
        property_text(&v)
    );
    assert_ne!(
        v.scene().positions.len(),
        regular,
        "the drawing follows the hole type"
    );
    assert!(
        tree_labels(&v).iter().any(|l| l == "Inputs (Countersunk)"),
        "{:?}",
        tree_labels(&v)
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// The Preload Analysis window: a click on Applied Torque types it and the preload follows; the Bolt row opens the
/// bolt picker card.
#[test]
fn the_preload_workbench_edits_the_torque_by_click_and_typing_and_opens_the_bolt_picker() {
    let dir = std::env::temp_dir().join(format!("window-preload-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let session =
        crate::gpu_viewer::editor::preload::PreloadSession::open(&dir.join("case.json")).unwrap();
    let mut v = viewer(Some(Box::new(session)));
    frame(&mut v);
    let before = property_text(&v);
    assert!(before.contains("Applied Torque  360.00 in-lbf"), "{before}");
    let at = target(&v, "Applied Torque");
    click(&mut v, at);
    assert!(v.editor.as_ref().unwrap().prompting());
    for c in "180".chars() {
        v.input(Input::Key(Key::Character(c.to_string().into())));
    }
    v.input(Input::Key(Key::Named(NamedKey::Enter)));
    frame(&mut v);
    assert!(!v.editor.as_ref().unwrap().prompting());
    let after = property_text(&v);
    assert!(after.contains("Applied Torque  180.00 in-lbf"), "{after}");
    let preload = |t: &str| {
        t.lines()
            .find(|l| l.starts_with("Preload  "))
            .map(str::to_string)
    };
    assert!(
        preload(&after).is_some() && preload(&after) != preload(&before),
        "half the torque, another preload: {:?} -> {:?}",
        preload(&before),
        preload(&after)
    );
    let at = target(&v, "Bolt (AN Standard)");
    click(&mut v, at);
    frame(&mut v);
    assert!(v
        .editor
        .as_ref()
        .unwrap()
        .value_card()
        .is_some_and(|c| c.title == "Bolt"));
    let _ = std::fs::remove_dir_all(dir);
}
