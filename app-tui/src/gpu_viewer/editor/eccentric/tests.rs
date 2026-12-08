use super::*;
use crate::gpu_viewer::editor::authoring::Authoring;
use crate::gpu_viewer::editor::bushing::file::BushingFile;
use crate::gpu_viewer::editor::session::{EditorAction, Key, Mods};
use crate::toolboxes::eccentric_bushing::model::{EccentricUi, NumberTarget};
use std::time::{Duration, Instant};

fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("eccentric-session-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn session(tag: &str) -> EccentricSession {
    EccentricSession::open(&dir(tag).join("ecc.json")).unwrap()
}
fn act(s: &mut EccentricSession, a: EccentricAct) {
    s.act(EditorAction::Eccentric(a));
}
fn type_text(s: &mut EccentricSession, text: &str) {
    for c in text.chars() {
        s.key(Key::Char(c), Mods::default());
    }
}
fn edit(s: &mut EccentricSession, t: NumberTarget, value: &str) {
    act(s, EccentricAct::Row(FieldRow::Number(t)));
    assert!(s.prompting());
    type_text(s, value);
    s.key(Key::Enter, Mods::default());
}
fn wait(s: &mut EccentricSession, what: &str, done: impl Fn(&EccentricSession) -> bool) {
    let t = Instant::now();
    while !done(s) {
        s.poll();
        // A hang guard, not a speed check: the full suite runs many FE solves at once and starves this one.
        assert!(t.elapsed() < Duration::from_secs(300), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn texts(s: &EccentricSession) -> String {
    s.properties().iter().filter_map(|i| i.plain_text()).collect::<Vec<_>>().join("\n")
}

#[test]
fn it_opens_with_inputs_the_bushing_case_and_two_steps() {
    let s = session("open");
    assert_eq!(s.title(), "Eccentric bushing | ecc");
    assert!(s.benches().is_empty());
    assert_eq!(s.key_labels()[3], "Bushing");
    assert!(s.ribbon().is_empty() && s.tree().is_empty() && s.has_workbench(), "three fixed panes, no ribbon or tree");
    assert_eq!(s.menus().into_iter().map(|m| m.title).collect::<Vec<_>>(), ["File", "Edit", "Analysis"]);
    let t = texts(&s);
    assert!(t.contains("Bore Offset e  0.0200 in") && t.contains("Boss OD / Bore  2.50 x"), "{t}");
    assert!(t.contains("no Bushing case at") && t.contains("Bore  0.5000 in"), "defaults stand, and it says so: {t}");
    assert!(!t.contains("Analyse this offset  Enter"), "the run rows are buttons of the results pane, not inputs");
    assert!(!s.analysis_is_current());
}

#[test]
fn a_typed_offset_reaches_the_inputs_and_the_picture_and_undo_returns() {
    let mut s = session("edit");
    wait(&mut s, "the mesh", |s| s.fea().preview_summary().is_ok());
    let before = s.fe_key.clone();
    edit(&mut s, NumberTarget::Offset, "0.035");
    assert_eq!(s.ui().offset, 0.035);
    assert!(s.dirty());
    assert_eq!(s.fe_key.as_ref().unwrap().bushings[0].offset, [0.035, 0.0]);
    assert_ne!(s.fe_key, before);
    // Typing what is already there is not an edit.
    edit(&mut s, NumberTarget::Offset, "0.035");
    act(&mut s, EccentricAct::Undo);
    assert_eq!(s.ui().offset, 0.02, "one undo step: the repeat was not an edit");
    act(&mut s, EccentricAct::Redo);
    assert_eq!(s.ui().offset, 0.035);
    // A range the field clamps: a negative offset is zero.
    edit(&mut s, NumberTarget::Offset, "-1");
    assert_eq!(s.ui().offset, 0.0);
    // Choices flip in one click and an offset the wall cannot take is refused with the solver's reason.
    act(&mut s, EccentricAct::Row(FieldRow::ToggleHousing));
    assert!(s.ui().edge_limited);
    edit(&mut s, NumberTarget::Offset, "0.5");
    assert!(s.status().contains("No picture") || s.status().to_lowercase().contains("wall") || s.status().to_lowercase().contains("offset"), "{}", s.status());
}

#[test]
fn the_inputs_come_from_the_bushing_case_file_and_reload_picks_up_a_change() {
    let d = dir("case");
    let mut m = BushingModel::default();
    m.commit_number(crate::toolboxes::bushing::model::NumberTarget::BoreDia, 0.625);
    m.commit_number(crate::toolboxes::bushing::model::NumberTarget::IdBushing, 0.5);
    std::fs::write(d.join("bushing-case.json"), BushingFile::capture(&m, "wing").to_json()).unwrap();
    let mut s = EccentricSession::open(&d.join("ecc.json")).unwrap();
    assert!(texts(&s).contains("Bore  0.6250 in") && texts(&s).contains("Bushing ID  0.5000 in"), "{}", texts(&s));
    assert_eq!(s.fe_key.as_ref().unwrap().bushings[0].inner_diameter, 0.5);
    m.commit_number(crate::toolboxes::bushing::model::NumberTarget::Load, 2222.0);
    std::fs::write(d.join("bushing-case.json"), BushingFile::capture(&m, "wing").to_json()).unwrap();
    assert!(texts(&s).contains("Pin load  1000 lbf"));
    act(&mut s, EccentricAct::ReloadBushing);
    assert!(texts(&s).contains("Pin load  2222 lbf"), "{}", texts(&s));
}

#[test]
fn an_analysis_runs_off_the_ui_thread_and_the_solved_housing_bushing_and_pin_are_drawn() {
    let mut s = session("analyse");
    wait(&mut s, "the mesh", |s| s.fea().preview_summary().is_ok());
    assert!(s.scene().is_ok() && !s.shows_result());
    act(&mut s, EccentricAct::Analyse);
    assert!(s.solving() && s.status().contains("field export"), "{}", s.status());
    wait(&mut s, "the analysis", |s| s.st.analysis.is_some() && !s.solving());
    let a = &s.st.analysis.as_ref().unwrap().1;
    assert!(a.margin.is_finite() && a.torque_required > 0.0);
    let t = texts(&s);
    assert!(t.contains("HOLDS") || t.contains("SPINS") || t.contains("THIN WALL"), "{t}");
    assert!(t.contains("Capacity, fit alone") && t.contains("Design capacity"), "{t}");
    assert!(s.result_is_current() && s.analysis_is_current());
    // The window rebuilds its scene: it is the solved model now, with the pin, in psi.
    assert!(s.needs_scene());
    let scene = s.scene().unwrap();
    assert!(s.shows_result() && !s.geometry_view());
    assert!(scene.range[1] > scene.range[0] && scene.range[1] > 1000.0, "von Mises in psi: {:?}", scene.range);
    assert_eq!(s.field_unit("von Mises stress"), "psi");
    assert_eq!(scene.gain, 1.0, "a fit result opens at its true size");
    // The picture of the inputs comes back on request, and a change makes the result stale.
    act(&mut s, EccentricAct::ToggleResult);
    s.scene().unwrap();
    assert!(!s.shows_result());
    act(&mut s, EccentricAct::ToggleResult);
    edit(&mut s, NumberTarget::Offset, "0.03");
    assert!(!s.result_is_current() && !s.analysis_is_current());
    assert!(texts(&s).contains("Inputs changed since this run"));
    s.scene().unwrap();
    assert!(!s.shows_result(), "a stale result is not drawn");
    // Exports of the (stale) run say so rather than writing a mismatch; the current kinds are written beside the case.
    act(&mut s, EccentricAct::ExportReport);
    assert!(s.status().contains("Nothing to export"), "{}", s.status());
}

#[test]
fn a_cancelled_run_stops_and_the_inputs_stay_editable() {
    let mut s = session("cancel");
    act(&mut s, EccentricAct::Analyse);
    assert!(s.solving());
    s.key(Key::Escape, Mods::default());
    wait(&mut s, "the cancelled run to end", |s| !s.solving());
    assert!(s.st.analysis.is_none());
    assert!(s.status().contains("cancelled") || s.st.error.as_deref().is_some_and(|e| e.contains("cancelled")) || s.status().is_empty(), "{}", s.status());
    edit(&mut s, NumberTarget::LoadAngle, "45");
    assert_eq!(s.ui().load_angle, 45.0);
}

#[test]
fn a_saved_case_reopens_with_its_inputs_and_the_report_and_fields_are_written_beside_it() {
    let mut s = session("save");
    edit(&mut s, NumberTarget::BossFactor, "3");
    act(&mut s, EccentricAct::Save);
    assert!(!s.dirty());
    assert_eq!(EccentricSession::open(s.path()).unwrap().ui().boss_factor, 3.0);
    act(&mut s, EccentricAct::ExportFields);
    wait(&mut s, "the analysis for the export", |s| s.st.analysis.is_some() && !s.solving());
    s.poll();
    let vtu = std::fs::read_to_string(s.path().with_extension("vtu")).expect("the fields were written");
    assert!(vtu.contains("von_mises"));
    act(&mut s, EccentricAct::ExportReport);
    assert!(std::fs::read_to_string(s.path().with_extension("report.txt")).unwrap().contains("ECCENTRIC BUSHING"));
    act(&mut s, EccentricAct::ExportCsv);
    assert!(std::fs::read_to_string(s.path().with_extension("csv")).unwrap().contains("angle_deg,fit_pressure_psi"));
}

// ------------------------------------------------------------------ the Bushing case picker (#242)

fn bushing_case(d: &Path, file: &str, load: f64) {
    let mut m = BushingModel::default();
    m.commit_number(crate::toolboxes::bushing::model::NumberTarget::Load, load);
    std::fs::write(d.join(file), BushingFile::capture(&m, file).to_json()).unwrap();
}
fn picker_text(s: &EccentricSession) -> String {
    s.value_card().unwrap().rows.iter().map(|r| match r {
        crate::gpu_viewer::ui::CardRow::Choice { label, detail, current, .. } => format!("{label} {detail}{}", if *current { " [current]" } else { "" }),
        crate::gpu_viewer::ui::CardRow::Text(t) => t.clone(),
        _ => String::new(),
    }).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_picker_lists_bushing_cases_beside_the_file_and_choosing_one_reloads_and_saves_the_link() {
    let d = dir("pick-case");
    bushing_case(&d, "bushing-case.json", 1000.0);
    bushing_case(&d, "wing-lug.json", 3333.0);
    std::fs::write(d.join("notes.json"), r#"{"hello": 1}"#).unwrap();
    let mut s = EccentricSession::open(&d.join("ecc.json")).unwrap();
    s.save();
    assert!(!s.bushing_default);
    act(&mut s, EccentricAct::PickCase);
    let list = picker_text(&s);
    assert!(list.contains("bushing-case.json") && list.contains("wing-lug.json"), "{list}");
    assert!(!list.contains("notes.json") && !list.contains("ecc.json"), "only Bushing cases are offered: {list}");
    assert!(list.contains("bushing-case.json") && list.contains("[current]"), "the case in use is marked: {list}");
    let i = s.case_picker.as_ref().unwrap().files.iter().position(|f| f.ends_with("wing-lug.json")).unwrap();
    act(&mut s, EccentricAct::UseCase(i));
    assert!(s.case_picker.is_none());
    assert_eq!(s.bushing_case, "wing-lug.json", "stored relative to the Eccentric file");
    assert!(s.dirty, "the link is part of the saved case");
    assert!(texts(&s).contains("Pin load  3333 lbf") && texts(&s).contains("wing-lug.json (saved "), "{}", texts(&s));
    s.save();
    let saved = EccentricFile::from_json(&std::fs::read_to_string(d.join("ecc.json")).unwrap()).unwrap();
    assert_eq!(saved.bushing_case, "wing-lug.json");
}

#[test]
fn a_typed_path_must_be_a_bushing_case_and_a_missing_case_shows_the_default_warning() {
    let d = dir("pick-typed");
    let mut s = EccentricSession::open(&d.join("ecc.json")).unwrap();
    assert!(s.bushing_default, "no case beside the file: the defaults stand");
    assert!(texts(&s).contains("no Bushing case at"));
    std::fs::write(d.join("junk.json"), "{}").unwrap();
    act(&mut s, EccentricAct::PickCase);
    s.card_field(0, "junk.json".into());
    act(&mut s, EccentricAct::UseTypedCase);
    assert!(s.status.contains("not a Bushing case file") && s.bushing_case == "bushing-case.json" && !s.dirty, "{}", s.status);
    s.card_field(0, "absent.json".into());
    act(&mut s, EccentricAct::UseTypedCase);
    assert!(s.status.contains("Could not read"), "{}", s.status);
    bushing_case(&d, "elsewhere.json", 4444.0);
    s.card_field(0, d.join("elsewhere.json").display().to_string());
    act(&mut s, EccentricAct::UseTypedCase);
    assert!(!s.bushing_default && s.bushing_case == "elsewhere.json");
    assert!(texts(&s).contains("Pin load  4444 lbf"));
    act(&mut s, EccentricAct::PickCase);
    s.key(Key::Escape, Mods::default());
    assert!(s.case_picker.is_none());
}

#[test]
fn a_case_file_that_changes_on_disk_while_there_are_unsaved_edits_does_not_overwrite_them() {
    let mut s = session("watch-dirty");
    edit(&mut s, NumberTarget::Offset, "0.031");
    assert!(s.dirty());
    let sent = EccentricFile::new("from the FEA workbench", "bushing-case.json", &EccentricUi { offset: 0.044, ..EccentricUi::default() });
    std::fs::write(s.path(), sent.to_json()).unwrap();
    s.watch_at = Instant::now() - Duration::from_secs(5);
    assert!(s.watch(), "the change is noticed");
    assert_eq!(s.ui().offset, 0.031, "the unsaved edit stays");
    assert!(s.dirty() && s.status().contains("unsaved edits"), "{}", s.status());
}

#[test]
fn a_case_outside_the_folder_is_kept_as_an_absolute_path_and_a_file_that_is_no_case_is_refused() {
    let mut s = session("case-outside");
    let other = dir("case-outside-elsewhere");
    let m = BushingModel::default();
    let case = other.join("wing.json");
    std::fs::write(&case, BushingFile::capture(&m, "wing").to_json()).unwrap();
    s.use_case(&case);
    assert!(Path::new(&s.bushing_case).is_absolute() && s.dirty(), "{}", s.bushing_case);
    assert_eq!(s.case_path(), case);
    let before = s.bushing_case.clone();
    let junk = other.join("junk.json");
    std::fs::write(&junk, "{\"hello\": 1}").unwrap();
    s.use_case(&junk);
    assert_eq!(s.bushing_case, before, "refused: nothing changed");
    assert!(s.status().contains("not a Bushing case"), "{}", s.status());
}
