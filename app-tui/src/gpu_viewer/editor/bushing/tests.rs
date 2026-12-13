use super::*;
use crate::gpu_viewer::controller::UiAction;
use crate::gpu_viewer::controller::Command;
use crate::gpu_viewer::editor::authoring::Authoring;
use crate::gpu_viewer::editor::session::{EditorAction, Key, Mods, Tone};
use crate::gpu_viewer::ui::{CardRow, DockItem, Look};
use crate::toolboxes::bushing::model::{BushingModel, NumberTarget};
use std::time::{Duration, Instant};

fn session() -> BushingSession {
    let dir = std::env::temp_dir().join(format!("bushing-session-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    BushingSession::new(&BushingFile::capture(&BushingModel::default(), "wing fitting"), dir.join(format!("case-{:?}.json", std::thread::current().id()).replace(['(', ')'], "")))
}
fn act(s: &mut BushingSession, a: BushingAct) {
    s.act(EditorAction::Bushing(a));
}
fn type_text(s: &mut BushingSession, text: &str) {
    for c in text.chars() {
        s.key(Key::Char(c), Mods::default());
    }
}
fn edit(s: &mut BushingSession, t: NumberTarget, value: &str) {
    act(s, BushingAct::Row(FieldRow::Number(t)));
    assert!(s.prompting(), "{t:?} opens a typed edit");
    type_text(s, value);
    s.key(Key::Enter, Mods::default());
    assert!(!s.prompting());
}
fn wait(s: &mut BushingSession, what: &str, done: impl Fn(&BushingSession) -> bool) {
    let t = Instant::now();
    while !done(s) {
        s.poll();
        // A hang guard, not a speed check: the full suite runs many FE solves at once and starves this one.
        assert!(t.elapsed() < Duration::from_secs(300), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn texts(cards: &[Card]) -> String {
    cards.iter().flat_map(|c| c.items.iter()).filter_map(|i| i.plain_text()).collect::<Vec<_>>().join("\n")
}
fn inputs(s: &BushingSession) -> String {
    texts(&s.input_cards())
}
fn results(s: &BushingSession) -> String {
    texts(&s.result_cards())
}
fn card(cards: &[Card], id: &str) -> Card {
    cards.iter().find(|c| c.id == id).cloned().unwrap_or_else(|| panic!("no card {id} among {:?}", cards.iter().map(|c| &c.id).collect::<Vec<_>>()))
}
fn labels(items: Vec<Item>) -> Vec<String> {
    items.into_iter().filter_map(|i| if let Item::Entry(e) = i { Some(e.label) } else { None }).collect()
}
fn verdict_actions(s: &BushingSession) -> Vec<String> {
    card(&s.result_cards(), "bushing-verdict").items.iter().flat_map(|i| if let DockItem::Verdict { actions, .. } = i { actions.iter().map(|e| e.label.clone()).collect() } else { Vec::new() }).collect()
}

#[test]
fn it_opens_on_three_panes_with_governing_margin_first_and_no_tree_ribbon_or_inspector() {
    let s = session();
    assert_eq!(s.title(), "Bushing | wing fitting");
    assert!(s.benches().is_empty() && s.tree().is_empty() && s.ribbon().is_empty() && s.inspector().is_empty());
    assert!(s.has_workbench());
    let w = s.workbench().expect("the three panes");
    assert_eq!(w.chips[0].0, cards::UNITS_CHIP);
    assert!(w.chips.iter().any(|(c, _)| c.starts_with("REVIEW")), "the default case fails edge sequencing: {:?}", w.chips);
    assert_eq!(w.look, Look::BoxedTwoRow);
    assert!(w.view_status.as_ref().is_some_and(|(text, tone)| text.contains("governing") && *tone == Tone::Warn));
    // Every section of the input form is a card of the inputs pane.
    for id in ["bushing-bore-fit", "bushing-housing-geometry", "bushing-materials-friction", "bushing-load"] {
        card(&w.inputs, id);
    }
    assert!(texts(&w.inputs).contains("Bore Diameter  0.5000 in"));
    // Results: decision, repair, governing margins, then the install load.
    let ids: Vec<_> = w.results.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(&ids[..4], ["bushing-verdict", "bushing-fixes", "bushing-margins", "bushing-install"]);
    for id in ["bushing-fit", "bushing-edge", "bushing-stress", "bushing-through-wall", "bushing-edge-check", "bushing-quick-fe"] {
        card(&w.results, id);
    }
    assert!(w.switches.iter().any(|e| e.label == "Mesh edges" && e.action == UiAction::Command(Command::ToggleMesh)));
    assert_eq!(w.sketches.len(), 2, "the axial section and the cross-section");
    assert_eq!(w.show, WorkbenchView::Split);
    assert!(w.dialog.is_none());
    assert_eq!(w.actions.last().unwrap().label, "Send joint to FEM...", "the main action is last");
    // Nothing is meshed while the inputs are only shown.
    assert!(!s.fea().meshing() && s.fea().preview_summary().is_err());
    let titles: Vec<_> = s.menus().into_iter().map(|m| m.title).collect();
    assert_eq!(titles, ["File", "Edit", "View", "Tools"]);
}

#[test]
fn three_d_view_keeps_the_stress_plot_beside_the_model() {
    let mut s = session();
    act(&mut s, BushingAct::View(WorkbenchView::Model));
    let w = s.workbench().unwrap();
    card(&w.under, "bushing-through-wall");
    assert!(!w.results.iter().any(|c| c.id == "bushing-through-wall"));
    assert!(w.fields.iter().any(|e| e.label == "Hoop stress"));
    assert!(w.fields.iter().any(|e| e.label == "Radial stress"));
    assert!(w.fields.iter().any(|e| e.label == "Parts"));
}

#[test]
fn the_default_install_force_is_shown_grouped_with_the_formula_that_reproduces_it() {
    let s = session();
    let out = &s.model().output;
    let f = s.model().friction * out.install_pressure * std::f64::consts::PI * s.model().bore_dia * s.model().housing_len;
    assert!((f - out.install_force).abs() / out.install_force < 0.005, "the formula reproduces the solver: {f} vs {}", out.install_force);
    let install = texts(&[card(&s.result_cards(), "bushing-install")]);
    assert!(install.contains("Install force  1,036 lbf"), "{install}");
    assert!(install.contains("F = \u{3bc} \u{b7} p \u{b7} \u{3c0} \u{b7} D \u{b7} L = 0.15 \u{b7} ") && install.contains("= 1,036.0 lbf"), "{install}");
}

#[test]
fn grouped_puts_commas_in_the_thousands_and_keeps_the_sign() {
    assert_eq!(cards::grouped(1036.04, 1), "1,036.0");
    assert_eq!(cards::grouped(1036.04, 0), "1,036");
    assert_eq!(cards::grouped(999.0, 0), "999");
    assert_eq!(cards::grouped(1_234_567.891, 2), "1,234,567.89");
    assert_eq!(cards::grouped(-12_500.0, 0), "-12,500");
    assert_eq!(cards::grouped(-0.0001, 1), "0.0", "a negative that rounds to zero has no sign");
}

#[test]
fn clicking_a_number_row_types_a_value_that_the_solver_and_the_fe_model_follow_and_undo_returns() {
    let mut s = session();
    let before = s.model().output.pressure;
    let key_before = s.fe_key.clone();
    edit(&mut s, NumberTarget::Interference, "0.003");
    assert_eq!(s.model().interference, 0.003);
    assert!(s.model().output.pressure > 1.5 * before, "the solver recomputed: {before} -> {}", s.model().output.pressure);
    assert!(s.dirty() && s.title().ends_with('*'));
    assert!(s.needs_scene(), "the 3D picture follows the inputs");
    let p = s.fe_key.clone().unwrap();
    assert_ne!(Some(&p), key_before.as_ref(), "the FE problem follows the inputs");
    assert!((p.bushings[0].interference - s.model().output.delta_total).abs() < 1e-12);
    assert!(s.fea().preview_summary().is_err(), "an edit meshes nothing");
    // Typing replaces the old value; a non-number is refused and nothing changes.
    act(&mut s, BushingAct::Row(FieldRow::Number(NumberTarget::Load)));
    assert!(inputs(&s).contains("Applied Edge Load  1000"), "{}", inputs(&s));
    type_text(&mut s, "abc");
    s.key(Key::Enter, Mods::default());
    assert_eq!(s.model().load, 1000.0);
    // Undo and redo walk the history.
    act(&mut s, BushingAct::Undo);
    assert_eq!(s.model().interference, 0.0015);
    assert_eq!(s.model().output.pressure, before);
    act(&mut s, BushingAct::Redo);
    assert_eq!(s.model().interference, 0.003);
}

#[test]
fn escape_cancels_a_typed_edit_and_a_choice_row_cycles_in_one_click() {
    let mut s = session();
    act(&mut s, BushingAct::Row(FieldRow::Number(NumberTarget::HousingWidth)));
    type_text(&mut s, "9");
    s.key(Key::Escape, Mods::default());
    assert!(!s.prompting());
    assert_eq!(s.model().housing_width, 1.5);
    act(&mut s, BushingAct::Row(FieldRow::ToggleFitType));
    assert_eq!(s.model().fit_type, crate::toolboxes::bushing::model::FitType::Shrink);
    act(&mut s, BushingAct::Row(FieldRow::AdvancedSection));
    assert!(inputs(&s).contains("Tolerance Entry"), "the advanced rows appear");
}

#[test]
fn fit_presets_can_be_selected_directly_and_undone() {
    use crate::toolboxes::bushing::model::FitType;
    let mut s = session();
    let fit = card(&s.input_cards(), "bushing-bore-fit");
    let DockItem::Segmented(choices) = &fit.items[0] else { panic!("fit presets should be visible") };
    assert_eq!(choices.len(), 4);
    assert_eq!(choices[0].checked, Some(true));
    act(&mut s, BushingAct::FitType(FitType::Shrink));
    assert_eq!(s.model().fit_type, FitType::Shrink);
    assert!(s.model().assembly_thermal_enabled);
    act(&mut s, BushingAct::FitType(FitType::Slip));
    assert_eq!(s.model().fit_type, FitType::Slip);
    assert!(s.model().interference < 0.0);
    assert!(!s.model().assembly_thermal_enabled);
    act(&mut s, BushingAct::Undo);
    assert_eq!(s.model().fit_type, FitType::Shrink);
    assert!(s.model().assembly_thermal_enabled);
}

#[test]
fn the_bore_row_opens_a_reamer_picker_whose_choice_sets_the_bore_and_its_tolerance() {
    let mut s = session();
    act(&mut s, BushingAct::Row(FieldRow::Number(NumberTarget::BoreDia)));
    let c = s.value_card().expect("a picker card");
    assert_eq!(c.title, "Bore diameter");
    let choices: Vec<_> = c.rows.iter().filter_map(|r| if let CardRow::Choice { label, action, .. } = r { Some((label.clone(), *action)) } else { None }).collect();
    assert!(!choices.is_empty() && !choices.iter().any(|(l, _)| l == "Type a value"));
    // Searching by a size narrows it to sizes that contain it.
    s.card_field(0, "0.3".into());
    let c = s.value_card().unwrap();
    let narrowed = c.rows.iter().filter(|r| matches!(r, CardRow::Choice { label, .. } if label != "Manage library")).count();
    assert!(narrowed > 0 && narrowed <= 12, "{narrowed} sizes near 0.3");
    let (label, action) = c.rows.iter().find_map(|r| if let CardRow::Choice { label, action, .. } = r { Some((label.clone(), *action)) } else { None }).unwrap();
    assert!(label.contains("in"), "{label}");
    let UiAction::Editor(a) = action else { panic!("an editor action") };
    s.act(a);
    assert!(s.value_card().is_none(), "choosing closes the card");
    assert!((s.model().bore_dia - 0.3).abs() < 0.05, "bore {}", s.model().bore_dia);
    assert!(s.model().bore_tol_plus > 0.0 || s.model().bore_tol_minus > 0.0, "the reamer's tolerance came with it");
}

#[test]
fn the_material_picker_lists_matches_and_choosing_changes_the_solver() {
    let mut s = session();
    act(&mut s, BushingAct::Row(FieldRow::OpenHousingMaterialPicker));
    s.card_field(0, "7075".into());
    let c = s.value_card().unwrap();
    let rows: Vec<_> = c.rows.iter().filter_map(|r| if let CardRow::Choice { label, action, current, .. } = r { Some((label.clone(), *action, *current)) } else { None }).filter(|(l, _, _)| l != "Manage library").collect();
    assert!(!rows.is_empty() && rows.len() <= 12 && rows.iter().all(|(l, _, _)| l.contains("7075")), "{rows:?}");
    let (_, action, _) = rows.iter().find(|(_, _, cur)| !cur).cloned().unwrap_or_else(|| rows[0].clone());
    let UiAction::Editor(a) = action else { panic!() };
    s.act(a);
    assert!(s.value_card().is_none());
    assert!(s.model().housing_material().name.contains("7075"));
}

#[test]
fn why_lists_the_checks_behind_the_verdict_and_hides_them_again() {
    let mut s = session();
    let failing: Vec<_> = s.model().checks.iter().filter(|c| c.severity != Severity::Pass).map(|c| c.kind.label().to_string()).collect();
    assert!(!failing.is_empty(), "the default case needs attention");
    let rows = |s: &BushingSession| card(&s.result_cards(), "bushing-verdict").items.len();
    assert_eq!(rows(&s), 1, "the verdict alone");
    assert!(verdict_actions(&s).contains(&"Why?".to_string()));
    act(&mut s, BushingAct::Why);
    let verdict = texts(&[card(&s.result_cards(), "bushing-verdict")]);
    for f in &failing {
        assert!(verdict.contains(f.as_str()), "{f} listed: {verdict}");
    }
    assert!(verdict_actions(&s).contains(&"Hide checks".to_string()));
    act(&mut s, BushingAct::Why);
    assert_eq!(rows(&s), 1);
}

#[test]
fn a_fixes_link_unfolds_the_fixes_card_and_applying_a_fix_clears_that_failure() {
    let mut s = session();
    edit(&mut s, NumberTarget::EdgeDist, "0.32");
    let n_before = s.failing();
    assert!(n_before > 0, "an edge distance this small fails: {:?}", s.model().checks);
    assert!(texts(&[card(&s.result_cards(), "bushing-verdict")]).starts_with("REVIEW"));
    assert!(!card(&s.result_cards(), "bushing-fixes").folded, "open as soon as something fails, nothing to switch on");
    let kind = s.model().recommendations.first().map(|r| r.fixes).expect("a fix is offered");
    act(&mut s, BushingAct::ShowFixes(kind));
    let fixes = card(&s.result_cards(), "bushing-fixes");
    assert!(!fixes.folded && fixes.title == format!("Ways to fix {}", kind.label()));
    let apply = fixes.items.iter().find_map(|i| if let DockItem::Line { text, action: Some(UiAction::Editor(EditorAction::Bushing(a @ BushingAct::ApplyFix(_)))), .. } = i { (text == "Apply this option").then_some(*a) } else { None }).expect("an Apply row");
    s.do_act(apply);
    assert!(s.failing() < n_before, "the fix reduced the failures: {n_before} -> {}", s.failing());
    assert!(results(&s).contains("ok Applied:"));
    act(&mut s, BushingAct::Undo);
    assert_eq!(s.failing(), n_before, "undo takes the fix back");
}

#[test]
fn the_edge_check_runs_off_the_ui_thread_and_fills_the_folded_cross_checks_card() {
    let mut s = session();
    let c = card(&s.result_cards(), "bushing-edge-check");
    assert!(c.folded && c.tag == "not run" && texts(&[c]).contains("Not run."));
    act(&mut s, BushingAct::EdgeCheck(false));
    assert!(s.st.edge_job.is_some(), "running");
    assert_eq!(card(&s.result_cards(), "bushing-edge-check").tag, "running");
    wait(&mut s, "the edge check", |s| s.st.edge_check.is_some());
    let c = card(&s.result_cards(), "bushing-edge-check");
    let t = texts(&[c.clone()]);
    assert!(t.contains("Superposition") && t.contains("Legacy"), "{t}");
    assert_eq!(c.tag, "current");
    act(&mut s, BushingAct::EdgeCheck(false));
    s.do_act(BushingAct::CancelEdgeCheck);
    assert!(s.st.edge_job.is_none());
}

/// The cards whose numbers are the solver's own verdict, as items (they must not move when an edge check runs).
fn verdict_items(s: &BushingSession) -> Vec<(String, Vec<DockItem>)> {
    let cards = s.result_cards();
    ["bushing-verdict", "bushing-edge", "bushing-margins"].iter().map(|id| (id.to_string(), card(&cards, id).items)).collect()
}

fn tables(c: &Card) -> Vec<crate::gpu_viewer::page::DockTable> {
    c.items.iter().filter_map(|i| if let DockItem::Table(t) = i { Some((**t).clone()) } else { None }).collect()
}

#[test]
fn the_quick_check_shows_a_matrix_per_target_with_legacy_governing_and_no_best_estimate() {
    let mut s = session();
    let before = verdict_items(&s);
    act(&mut s, BushingAct::EdgeCheck(false));
    wait(&mut s, "the edge check", |s| s.st.edge_check.is_some());
    let c = card(&s.result_cards(), "bushing-edge-check");
    assert!(!c.folded, "a finished run opens the card");
    let ts = tables(&c);
    assert_eq!(ts.len(), 2, "one table per target");
    for t in &ts {
        let titles: Vec<_> = t.columns.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(titles, ["Model", "Nominal", "P90", "P95", "P99"]);
        let names: Vec<String> = t.rows.iter().map(|r| if let crate::gpu_viewer::page::Cell::Text { text, .. } = &r.cells[0] { text.clone() } else { String::new() }).collect();
        assert!(names.iter().any(|n| n == "Legacy \u{b7} governing"), "{names:?}");
        assert!(!names.iter().any(|n| n.contains("best estimate")), "the contact FE did not run: {names:?}");
        assert_eq!(t.rows.iter().filter(|r| r.governing).count(), 1, "exactly the legacy row is tinted");
        let legacy = t.rows.iter().find(|r| r.governing).unwrap();
        assert!(matches!(legacy.cells[2], crate::gpu_viewer::page::Cell::Text { ref text, .. } if text == "-"), "the legacy check has no P90");
    }
    let t = texts(&[c]);
    assert!(t.contains("Best estimate: not run"), "{t}");
    assert!(t.contains("Governing: the legacy solver check decides PASS / REVIEW"), "{t}");
    assert!(t.contains("0.6 to 20 % low, mean -9.9 %, sd 6.9 %"), "the validation numbers are quoted: {t}");
    assert!(t.contains("Not validated: the interference fit and the bushing"), "{t}");
    assert_eq!(verdict_items(&s), before, "the matrix leaves the solver's verdict, edge numbers and margins untouched");
}

#[test]
fn the_contact_fe_row_is_marked_best_estimate_first_and_the_legacy_verdict_does_not_move() {
    let mut s = session();
    let before = verdict_items(&s);
    let (verdict_before, gov_before) = (s.failing(), s.st.model.output.governing.name);
    act(&mut s, BushingAct::EdgeCheck(true));
    wait(&mut s, "the contact FE check", |s| s.st.edge_check.as_ref().is_some_and(|r| r.deep));
    let c = card(&s.result_cards(), "bushing-edge-check");
    for t in tables(&c) {
        let first = if let crate::gpu_viewer::page::Cell::Text { text, .. } = &t.rows[0].cells[0] { text.clone() } else { String::new() };
        assert_eq!(first, "Contact FE \u{b7} best estimate");
        assert!(!t.rows[0].governing && t.rows.iter().filter(|r| r.governing).count() == 1, "legacy, not the best estimate, is the tinted governing row");
    }
    assert!(texts(&[c]).contains("Best estimate (contact FE): bearing limit needs e/D"));
    assert_eq!(verdict_items(&s), before, "PASS / REVIEW, the legacy edge numbers and the margins are the solver's, unchanged");
    assert_eq!((s.failing(), s.st.model.output.governing.name), (verdict_before, gov_before), "the governing check is the same");
}

#[test]
fn quick_fe_meshes_and_solves_on_demand_beside_the_closed_form_and_an_edit_makes_it_stale() {
    let mut s = session();
    assert!(card(&s.result_cards(), "bushing-quick-fe").folded, "folded until run");
    act(&mut s, BushingAct::QuickFe);
    assert!(s.solving(), "the solve starts at once, meshing what it needs");
    wait(&mut s, "the solve", |s| s.fea().current_solution().is_some() && !s.solving());
    let c = card(&s.result_cards(), "bushing-quick-fe");
    assert!(!c.folded && c.tag == "current");
    let fe = texts(&[c]);
    assert!(fe.contains("FE mean / peak") && fe.contains("Lam\u{e9} closed form") && fe.contains("FE minus Lam\u{e9}") && fe.contains("Max von Mises"), "{fe}");
    edit(&mut s, NumberTarget::EdgeDist, "0.2");
    let c = card(&s.result_cards(), "bushing-quick-fe");
    assert_eq!(c.tag, "stale");
    let stale = texts(&[c]);
    assert!(stale.contains("Inputs changed since this solve"));
    assert!(!stale.contains("FE minus Lam\u{e9}"), "stale FE pressure must not be compared with new inputs");
    edit(&mut s, NumberTarget::EdgeDist, "0.9");
    edit(&mut s, NumberTarget::Load, "2000");
    let c = card(&s.result_cards(), "bushing-quick-fe");
    assert_eq!(c.tag, "stale");
    assert!(!texts(&[c]).contains("FE minus Lam\u{e9}"));
}

#[test]
fn the_send_dialog_shows_what_goes_and_closes_on_escape() {
    let mut s = session();
    act(&mut s, BushingAct::Row(FieldRow::OpenHousingMaterialPicker));
    assert!(s.picker.is_some());
    act(&mut s, BushingAct::SendDialog);
    assert!(s.picker.is_none());
    let d = s.workbench().unwrap().dialog.expect("the dialog is open");
    assert!(d.rows.iter().any(|(l, _)| l == "Housing") && d.rows.iter().any(|(l, _)| l == "Load"));
    let opt = |label: &str| d.options.iter().find(|o| o.label == label).unwrap_or_else(|| panic!("no option {label}"));
    let solid = opt("3D solid");
    assert!(solid.enabled && !solid.on, "plane stress is the default");
    act(&mut s, BushingAct::SendSolid(true));
    let d = s.workbench().unwrap().dialog.expect("still open");
    assert!(d.options.iter().find(|o| o.label == "3D solid").unwrap().on);
    assert!(!d.options.iter().find(|o| o.label.starts_with("Plane stress")).unwrap().on);
    act(&mut s, BushingAct::SendSolid(false));
    let d = s.workbench().unwrap().dialog.expect("still open");
    let linked = opt("Keep linked");
    assert!(linked.on && !linked.enabled, "the link is how the FEA Send finds the case");
    assert!(d.confirm.enabled);
    // The dialog is modal: keys go to it, and Esc closes it.
    assert_eq!(s.key(Key::Char('z'), Mods { command: true, ..Mods::default() }), KeyResult::Handled);
    s.key(Key::Escape, Mods::default());
    assert!(s.workbench().unwrap().dialog.is_none());
    act(&mut s, BushingAct::SendDialog);
    act(&mut s, BushingAct::CloseDialog);
    assert!(s.workbench().unwrap().dialog.is_none());
    act(&mut s, BushingAct::Row(FieldRow::Number(NumberTarget::Load)));
    assert!(s.prompting());
    act(&mut s, BushingAct::SendDialog);
    assert!(!s.prompting());
    s.key(Key::Escape, Mods::default());
    assert!(s.workbench().unwrap().dialog.is_none());
}

#[test]
fn send_dialog_reports_the_overlap_that_fea_receives_for_clearance() {
    let mut s = session();
    edit(&mut s, NumberTarget::Interference, "-0.002");
    assert!(s.model().output.delta_total < 0.0);
    act(&mut s, BushingAct::SendDialog);
    let dialog = s.workbench().unwrap().dialog.expect("clearance case can be sent");
    let bushing = dialog.rows.iter().find(|(label, _)| label == "Bushing").unwrap();
    assert!(bushing.1.contains("FE overlap 0.00000 in"), "{}", bushing.1);
}

#[test]
fn old_edge_worker_disconnect_does_not_clear_the_new_job() {
    let mut s = session();
    let old = s.st.start_edge_check(false).remove(0).id;
    s.st.cancel_edge_check();
    let new = s.st.start_edge_check(false).remove(0).id;
    let (tx, rx) = std::sync::mpsc::channel();
    drop(tx);
    s.edge_jobs.push((old, rx));
    s.poll();
    assert_eq!(s.st.edge_job.as_ref().map(|job| job.id), Some(new));
    assert_ne!(s.status(), "The edge check stopped unexpectedly.");
}

#[test]
fn inputs_that_describe_no_bushing_in_a_housing_block_send_and_quick_fe_and_say_why() {
    let mut s = session();
    edit(&mut s, NumberTarget::EdgeDist, "0.2");
    assert!(s.fe_note.is_some());
    assert!(s.status().contains("Nothing to draw yet") && s.status().contains("edge distance"), "{}", s.status());
    let send = s.workbench().unwrap().actions.into_iter().find(|e| e.label == "Send joint to FEM...").unwrap();
    assert!(!send.enabled && send.reason.as_deref().is_some_and(|r| r.contains("edge distance")));
    act(&mut s, BushingAct::SendDialog);
    assert!(s.workbench().unwrap().dialog.is_none(), "no dialog without an FE model");
    assert!(s.status().starts_with("Cannot send to the FEA Workbench"), "{}", s.status());
    act(&mut s, BushingAct::QuickFe);
    assert!(!s.solving() && s.status().starts_with("Quick FE check not run"), "{}", s.status());
    edit(&mut s, NumberTarget::EdgeDist, "0.9");
    assert!(s.fe_note.is_none() && s.send_availability().is_ok());
}

#[test]
fn the_view_controls_choose_panes_colouring_and_the_standard_view() {
    let mut s = session();
    s.scene().unwrap();
    assert!(!s.needs_scene() && !s.geometry_view() && s.shows_result() && s.field_unit("") == "psi");
    act(&mut s, BushingAct::Field(drawing::Field::Parts));
    assert!(s.needs_scene() && s.geometry_view() && !s.shows_result() && s.field_unit("").is_empty());
    s.scene().unwrap();
    act(&mut s, BushingAct::QuarterCut);
    assert!(s.needs_scene() && !s.quarter_cut);
    assert_eq!(s.workbench().unwrap().model_title, "whole joint");
    act(&mut s, BushingAct::View(WorkbenchView::Sketch(1)));
    assert_eq!(s.workbench().unwrap().show, WorkbenchView::Sketch(1));
    assert!(s.take_view().is_none());
    act(&mut s, BushingAct::ResetView);
    assert_eq!(s.take_view(), Some(StandardView::Isometric));
    assert!(s.take_view().is_none(), "taken once");
    // The picture is read-only: a click picks nothing.
    let cam = Camera { yaw: 0.0, pitch: 0.0, zoom: 1.0, aspect: 1.0, pan: [0.0, 0.0] };
    assert!(!s.click([100.0, 100.0], [800.0, 600.0], &cam));
    assert!(s.take_popup().is_none());
}

#[test]
fn a_saved_case_reopens_with_the_same_inputs_and_the_report_is_written_beside_it() {
    let mut s = session();
    edit(&mut s, NumberTarget::HousingWidth, "2.25");
    act(&mut s, BushingAct::Save);
    assert!(!s.dirty());
    let again = BushingSession::open(s.path()).unwrap();
    assert_eq!(again.model().housing_width, 2.25);
    assert_eq!(again.model().output.pressure, s.model().output.pressure);
    act(&mut s, BushingAct::Export);
    let report = std::fs::read_to_string(s.path().with_extension("report.txt")).unwrap();
    assert!(report.contains("Bore"), "{report}");
    assert!(BushingSession::open(std::path::Path::new("/nonexistent-dir/none.json")).is_ok(), "a missing file starts from the defaults");
    let _ = std::fs::remove_file(s.path());
    let _ = std::fs::remove_file(s.path().with_extension("report.txt"));
}

#[test]
fn the_menus_say_why_something_is_unavailable() {
    let mut s = session();
    let undo = |s: &BushingSession| s.menus()[1].items.iter().find_map(|i| if let Item::Entry(e) = i { (e.label == "Undo").then(|| e.clone()) } else { None }).unwrap();
    assert!(!undo(&s).enabled && undo(&s).reason.as_deref() == Some("nothing to undo"));
    edit(&mut s, NumberTarget::HousingWidth, "2.0");
    assert!(undo(&s).enabled, "there is something to undo after the edit");
    let tools = labels(s.menus()[3].items.clone());
    assert!(tools.contains(&"Quick FE check".to_string()) && tools.contains(&"Edge check".to_string()));
    let view = labels(s.context_menu());
    assert!(view.contains(&"Reset view".to_string()) && view.contains(&"Parts".to_string()));
}

#[test]
fn uncertainty_rows_edit_both_cvs_without_changing_the_case_inputs() {
    let mut s = session();
    let inputs = BushingFile::capture(&s.st.model, "test");
    let rows = s.st.edge_settings.rows(&s.st.model);
    let actions: Vec<_> = card(&s.result_cards(), "bushing-edge-check")
        .items
        .iter()
        .filter_map(|item| if let DockItem::Field { action: Some(UiAction::Editor(EditorAction::Bushing(BushingAct::EdgeCv(id)))), .. } = item { Some(*id) } else { None })
        .collect();
    assert_eq!(actions, rows.iter().map(|(id, _, _)| *id).collect::<Vec<_>>());
    for (id, _, _) in &rows {
        act(&mut s, BushingAct::EdgeCv(*id));
        assert!(s.prompting());
        type_text(&mut s, "12.5");
        s.key(Key::Enter, Mods::default());
        assert!(!s.prompting());
        assert_eq!(s.st.edge_settings.rows(&s.st.model).iter().find(|(row, _, _)| row == id).unwrap().2, 0.125);
    }
    act(&mut s, BushingAct::EdgeCv(None));
    type_text(&mut s, "101");
    s.key(Key::Enter, Mods::default());
    assert!(s.status.contains("between 0 and 100"));
    assert_eq!(s.st.edge_settings.strength_cv, 0.125);
    act(&mut s, BushingAct::EdgeCv(None));
    type_text(&mut s, "3");
    s.key(Key::Escape, Mods::default());
    assert_eq!(s.st.edge_settings.strength_cv, 0.125);
    assert_eq!(serde_json::to_value(BushingFile::capture(&s.st.model, "test")).unwrap(), serde_json::to_value(inputs).unwrap());
    assert!(s.undo.is_empty(), "uncertainty does not edit the engineering case");
    s.poll();
    assert!(s.st.edge_job.is_none(), "debounce waits");
    wait(&mut s, "updated uncertainty", |s| s.st.edge_check.as_ref().is_some_and(|r| r.report.strength_cv == 0.125));
    assert!(s.st.report_text().contains("Strength CV 12.5 %"));
}

// ------------------------------------------------------------------ library management (#242)

use super::library::ManageAct;
fn lib_session(dir: &std::path::Path) -> BushingSession {
    let mut s = session();
    s.library_dir = Some(dir.to_path_buf());
    s.path = dir.join("case.json");
    s
}
fn manage(s: &mut BushingSession, a: ManageAct) {
    act(s, BushingAct::Manage(a));
}
fn open_lib(s: &mut BushingSession, row: FieldRow) {
    act(s, BushingAct::Row(row));
    act(s, BushingAct::ManageLibrary);
    assert!(s.manager.is_some(), "the library card is open");
}
fn card_text(s: &BushingSession) -> String {
    s.value_card().unwrap().rows.iter().map(|r| match r {
        CardRow::Text(t) => t.clone(),
        CardRow::Choice { label, detail, .. } => format!("{label} {detail}"),
        CardRow::Field { label, text, .. } => format!("{label}={text}"),
        CardRow::Toggle { label, on, .. } => format!("{label}:{on}"),
        CardRow::Select { label, .. } => label.clone(),
    }).collect::<Vec<_>>().join("\n")
}
fn fill(s: &mut BushingSession, values: &[&str]) {
    for (i, v) in values.iter().enumerate() {
        s.card_field(i + 1, (*v).into());
    }
}

#[test]
fn a_saved_reamer_persists_reaches_the_model_and_survives_a_new_window() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = lib_session(dir.path());
    open_lib(&mut s, FieldRow::Number(NumberTarget::BoreDia));
    manage(&mut s, ManageAct::New);
    fill(&mut s, &["ZZ-custom", "0.4321", "0.0004", "0", "shop reamer"]);
    manage(&mut s, ManageAct::Save);
    assert!(card_text(&s).contains("Saved ZZ-custom"), "{}", card_text(&s));
    let saved = crate::toolboxes::bushing::reamer_persistence::load_from(&dir.path().join("reamer-library.json")).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].item.nominal_in, 0.4321);
    assert!(s.st.model.catalog_sizes().iter().any(|c| c.label == "ZZ-custom"), "fixes may now snap to it");
    manage(&mut s, ManageAct::Back); // close: back to the bore picker, which lists it
    assert!(s.manager.is_none() && s.picker.is_some());
    s.picker_field(0, "ZZ".into());
    assert!(s.picker_card().unwrap().rows.iter().any(|r| matches!(r, CardRow::Choice { label, .. } if label.starts_with("ZZ-custom"))));
}

#[test]
fn a_bad_field_or_a_taken_name_is_refused_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = lib_session(dir.path());
    open_lib(&mut s, FieldRow::Number(NumberTarget::BoreDia));
    manage(&mut s, ManageAct::New);
    fill(&mut s, &["Q9", "abc", "0", "0", ""]);
    manage(&mut s, ManageAct::Save);
    assert!(card_text(&s).contains("not a number"));
    fill(&mut s, &["Q9", "-1", "0", "0", ""]);
    manage(&mut s, ManageAct::Save);
    assert!(card_text(&s).contains("positive"));
    let taken = bushing_solver::reamers::all_reamers()[0].size_label.clone();
    fill(&mut s, &[&taken, "0.3", "0", "0", ""]);
    manage(&mut s, ManageAct::Save);
    assert!(card_text(&s).contains("already in the library"));
    assert!(!dir.path().join("reamer-library.json").exists());
}

#[test]
fn preferred_on_a_shipped_reamer_is_a_tag_that_persists_and_clears() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = lib_session(dir.path());
    open_lib(&mut s, FieldRow::Number(NumberTarget::BoreDia));
    let first = bushing_solver::reamers::all_reamers()[0].size_label.clone();
    s.card_field(0, first.clone());
    manage(&mut s, ManageAct::Edit(0));
    manage(&mut s, ManageAct::Preferred);
    let file = dir.path().join("reamer-library.json");
    let items = crate::toolboxes::bushing::reamer_persistence::load_from(&file).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].labels, vec!["Preferred".to_string()]);
    manage(&mut s, ManageAct::Edit(0));
    assert!(card_text(&s).contains("Preferred:true"));
    manage(&mut s, ManageAct::Preferred);
    assert!(crate::toolboxes::bushing::reamer_persistence::load_from(&file).unwrap().is_empty(), "the tag-only copy is dropped");
}

#[test]
fn an_edit_in_place_and_a_delete_keep_the_other_entries() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = lib_session(dir.path());
    open_lib(&mut s, FieldRow::Number(NumberTarget::IdBushing));
    for (label, id) in [("A-1", "0.31"), ("B-2", "0.42")] {
        manage(&mut s, ManageAct::New);
        fill(&mut s, &[label, id]);
        manage(&mut s, ManageAct::Save);
    }
    s.card_field(0, "A-1".into());
    manage(&mut s, ManageAct::Edit(0));
    fill(&mut s, &["A-1", "0.33"]);
    manage(&mut s, ManageAct::Preferred);
    manage(&mut s, ManageAct::Save);
    let file = dir.path().join("bushing-id-library.json");
    let items = crate::toolboxes::bushing::bushing_id_persistence::load_from(&file).unwrap();
    assert_eq!((items[0].item.id_in, items[0].labels.clone()), (0.33, vec!["Preferred".to_string()]));
    manage(&mut s, ManageAct::Edit(0));
    manage(&mut s, ManageAct::Delete);
    assert_eq!(crate::toolboxes::bushing::bushing_id_persistence::load_from(&file).unwrap().len(), 2, "first delete click asks confirmation");
    manage(&mut s, ManageAct::Delete);
    let items = crate::toolboxes::bushing::bushing_id_persistence::load_from(&file).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].item.label, "B-2");
}

#[test]
fn import_adds_new_entries_prunes_duplicates_and_asks_on_a_conflict() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = lib_session(dir.path());
    open_lib(&mut s, FieldRow::Number(NumberTarget::IdBushing));
    manage(&mut s, ManageAct::New);
    fill(&mut s, &["A-1", "0.31"]);
    manage(&mut s, ManageAct::Save);
    manage(&mut s, ManageAct::New);
    fill(&mut s, &["B-2", "0.42"]);
    manage(&mut s, ManageAct::Save);
    let incoming = dir.path().join("incoming.json");
    std::fs::write(&incoming, r#"{"items":[{"label":"A-1","id_in":0.31},{"label":"B-2","id_in":0.99},{"label":"C-3","id_in":0.5,"labels":["Preferred"]}]}"#).unwrap();
    s.card_field(99, incoming.display().to_string());
    manage(&mut s, ManageAct::Import);
    assert!(card_text(&s).contains("B-2 is already saved with different data"), "{}", card_text(&s));
    manage(&mut s, ManageAct::Resolve { overwrite: true, all: false });
    let file = dir.path().join("bushing-id-library.json");
    let items = crate::toolboxes::bushing::bushing_id_persistence::load_from(&file).unwrap();
    let by = |l: &str| items.iter().find(|i| i.item.label == l).cloned().unwrap();
    assert_eq!(items.len(), 3, "the duplicate A-1 was pruned");
    assert_eq!(by("B-2").item.id_in, 0.99, "overwrite replaced it");
    assert_eq!(by("C-3").labels, vec!["Preferred".to_string()]);
    // Keep saved: the same file again changes nothing.
    std::fs::write(&incoming, r#"{"items":[{"label":"B-2","id_in":0.11}]}"#).unwrap();
    manage(&mut s, ManageAct::Import);
    manage(&mut s, ManageAct::Resolve { overwrite: false, all: false });
    assert_eq!(crate::toolboxes::bushing::bushing_id_persistence::load_from(&file).unwrap().iter().find(|i| i.item.label == "B-2").unwrap().item.id_in, 0.99);
    s.card_field(99, dir.path().join("missing.json").display().to_string());
    manage(&mut s, ManageAct::Import);
    assert!(card_text(&s).contains("Could not read"));
}

#[test]
fn export_writes_the_shipped_reamers_plus_the_users() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = lib_session(dir.path());
    open_lib(&mut s, FieldRow::Number(NumberTarget::BoreDia));
    manage(&mut s, ManageAct::New);
    fill(&mut s, &["ZZ-custom", "0.4321", "0", "0", ""]);
    manage(&mut s, ManageAct::Save);
    manage(&mut s, ManageAct::Export);
    let out = crate::toolboxes::bushing::reamer_persistence::load_from(&dir.path().join("reamer-library-export.json")).unwrap();
    assert_eq!(out.len(), bushing_solver::reamers::all_reamers().len() + 1);
    assert!(out.iter().any(|i| i.item.size_label == "ZZ-custom"));
}

#[test]
fn a_material_in_use_cannot_be_deleted_and_a_delete_shifts_the_selection() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = lib_session(dir.path());
    open_lib(&mut s, FieldRow::OpenHousingMaterialPicker);
    for n in ["M-one", "M-two"] {
        manage(&mut s, ManageAct::New);
        fill(&mut s, &[n, "10000", "40", "90", "0", "35", "60", "0.33", "12"]);
        manage(&mut s, ManageAct::Save);
    }
    let base = mechanics_core::materials::builtin_len();
    assert_eq!(s.st.model.material_catalog().len(), base + 2);
    s.st.model.housing_material_index = base; // M-one
    s.st.model.bushing_material_index = base + 1; // M-two
    s.card_field(0, "M-one".into());
    manage(&mut s, ManageAct::Edit(0));
    manage(&mut s, ManageAct::Delete);
    manage(&mut s, ManageAct::Delete);
    assert!(card_text(&s).contains("in use"), "{}", card_text(&s));
    assert_eq!(s.st.model.material_catalog().len(), base + 2);
    s.st.model.housing_material_index = 0;
    manage(&mut s, ManageAct::Delete);
    assert_eq!(s.st.model.material_catalog().len(), base + 1);
    assert_eq!(s.st.model.bushing_material().name, "M-two", "the bushing still points at its material");
}

#[test]
fn escape_steps_back_from_the_form_then_closes_to_the_picker() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = lib_session(dir.path());
    open_lib(&mut s, FieldRow::Number(NumberTarget::IdBushing));
    manage(&mut s, ManageAct::New);
    s.key(Key::Escape, Mods::default());
    assert!(s.manager.is_some() && card_text(&s).contains("Add an entry"));
    s.key(Key::Escape, Mods::default());
    assert!(s.manager.is_none() && s.picker.is_some());
}

fn tolerance_case() -> BushingSession {
    // A bore band (0.0010) wider than the interference band (0.0006): the three routes of a tolerance failure.
    let mut m = BushingModel::default();
    m.commit_number(NumberTarget::BoreTolPlus, 0.0010);
    m.commit_number(NumberTarget::BoreTolMinus, 0.0);
    m.commit_number(NumberTarget::InterferenceTolPlus, 0.0003);
    m.commit_number(NumberTarget::InterferenceTolMinus, 0.0003);
    let dir = std::env::temp_dir().join(format!("bushing-session-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    BushingSession::new(&BushingFile::capture(&m, "fit"), dir.join(format!("keep-{:?}.json", std::thread::current().id()).replace(['(', ')'], "")))
}
fn offered(s: &BushingSession) -> String {
    texts(&[card(&s.result_cards(), "bushing-fixes")])
}

#[test]
fn keeping_the_interference_or_the_bore_offers_the_options_that_leave_it_alone() {
    use crate::toolboxes::bushing::advice::Keep;
    let mut s = tolerance_case();
    let all = offered(&s);
    assert!(all.contains("Tighten the bore band") && all.contains("Widen the interference band"), "every route is open at first: {all}");
    assert!(!card(&s.result_cards(), "bushing-fixes").folded);
    act(&mut s, BushingAct::ToggleKeep(Keep::Interference));
    let keep_int = offered(&s);
    assert!(!keep_int.contains("Widen the interference band") && keep_int.contains("Tighten the bore band") && keep_int.contains("changes Bore"), "{keep_int}");
    act(&mut s, BushingAct::ToggleKeep(Keep::Interference));
    act(&mut s, BushingAct::ToggleKeep(Keep::Bore));
    let keep_bore = offered(&s);
    assert!(keep_bore.contains("Widen the interference band") && !keep_bore.contains("Tighten the bore band") && !keep_bore.contains("different reamer"), "{keep_bore}");
}

#[test]
fn when_no_option_keeps_everything_critical_the_card_says_what_each_gives_up() {
    use crate::toolboxes::bushing::advice::Keep;
    let mut s = tolerance_case();
    act(&mut s, BushingAct::ToggleKeep(Keep::Bore));
    act(&mut s, BushingAct::ToggleKeep(Keep::Interference));
    let t = offered(&s);
    assert!(t.contains("Nothing here keeps Bore and Interference") && t.contains("(you keep Bore)"), "{t}");
}

#[test]
fn the_critical_values_are_saved_with_the_case() {
    use crate::toolboxes::bushing::advice::Keep;
    let mut s = tolerance_case();
    act(&mut s, BushingAct::ToggleKeep(Keep::Load));
    assert!(s.dirty, "marking a value critical is a change to the case");
    let back = BushingFile::from_json(&BushingFile::capture(s.model(), "x").to_json()).unwrap();
    let mut m = BushingModel::default();
    back.apply(&mut m);
    assert!(m.keep.load && !m.keep.bore);
}
