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
