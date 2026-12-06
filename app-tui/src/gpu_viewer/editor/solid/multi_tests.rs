//! Multi-case analysis in the solid editor: all cases in one run, the result sources, combinations on a card, the envelope, the
//! probe and the section cut, as the window drives them (actions, cards, scenes, overlays).
use super::*;
use crate::gpu_viewer::{
    editor::{
        authoring::{Authoring, OverlayKind},
        camera::Camera,
    },
    ui::{CardRow, DockItem},
};
use super::multi::ProbeAt;
use fea_problem::{Load, MeshStrategy};
use std::time::Instant;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("solid-multi-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d.join("model.json")
}

/// The coarse plate with a hole and three cases: pull, pressure, a point load (cases: all, pull, pressure, point).
fn plate_cases() -> Problem {
    let mut p = fea_problem::templates::templates().remove(0).1;
    p.mesh.size = 1.0;
    p.loads.push(Load::Pressure { edge: "top".into(), p: 800.0 });
    p.loads.push(Load::Point { x: 12.0, y: 4.0, z: 0.0, fx: 0.0, fy: -300.0, fz: 0.0 });
    p.add_case("Pull");
    p.add_case("Pressure");
    p.add_case("Point");
    p.cases[1].set_factor(1, 0.0);
    p.cases[1].set_factor(2, 0.0);
    p.cases[2].set_factor(0, 0.0);
    p.cases[2].set_factor(2, 0.0);
    p.cases[3].set_factor(0, 0.0);
    p.cases[3].set_factor(1, 0.0);
    p
}

/// The extruded block (3D) with a pull and a pressure case.
fn block_cases() -> Problem {
    let mut p = fea_problem::templates::templates().remove(5).1;
    p.mesh.size = 0.8;
    p.mesh.strategy = MeshStrategy::Unstructured;
    p.loads.push(Load::Pressure { edge: "top".into(), p: 1500.0 });
    p.add_case("Pull");
    p.add_case("Pressure");
    p.cases[1].set_factor(1, 0.0);
    p.cases[2].set_factor(0, 0.0);
    p
}

fn all_solved(s: &mut SolidSession) {
    s.do_action(SolidAction::Multi(MultiAct::SolveAll));
    let t = Instant::now();
    while s.solving() {
        s.poll();
        assert!(t.elapsed().as_secs() < 300, "the cases did not finish: {}", s.status);
        std::thread::sleep(Duration::from_millis(5));
    }
    s.poll();
}

fn card_items(s: &SolidSession) -> Vec<DockItem> {
    s.multi_cards().into_iter().flat_map(|c| c.items).collect()
}

fn texts(s: &SolidSession) -> Vec<String> {
    card_items(s).iter().filter_map(DockItem::plain_text).collect()
}

fn set_field(s: &mut SolidSession, i: usize, text: &str) {
    s.card_set_field(i, text.into());
}

#[test]
fn every_case_solves_in_one_run_and_the_viewport_shows_the_chosen_source() {
    let mut s = SolidSession::new(plate_cases(), temp("sources"));
    assert!(s.multi_cards().len() == 1, "a model with cases offers the multi-case card");
    assert!(texts(&s).iter().any(|t| t.contains("Solve all cases")), "{:?}", texts(&s));
    all_solved(&mut s);
    let set = s.multi_current().expect("results belong to the model").clone();
    assert_eq!(set.entries.len(), 4);
    assert!(set.entries.iter().all(|e| e.data.is_ok()), "{}", s.status);
    s.build_scene().unwrap();
    assert!(s.multi_shown() && s.shows_result(), "the viewport shows the first case");
    let range_of = |s: &mut SolidSession| s.build_scene().unwrap().range;
    s.do_action(SolidAction::Multi(MultiAct::Show(1)));
    let pull = range_of(&mut s);
    s.do_action(SolidAction::Multi(MultiAct::Show(2)));
    let pressure = range_of(&mut s);
    assert_ne!(pull, pressure, "another case, another field");
    // the envelope maximum is at least every case's maximum at every node, so its range reaches the largest case maximum
    s.do_action(SolidAction::Multi(MultiAct::EnvView(EnvView::Max)));
    let scene = s.build_scene().unwrap();
    assert!(scene.label.contains("Envelope maximum"), "{}", scene.label);
    let biggest = (0..4).map(|i| set.extremes_table(fea_problem::Field::VonMises)[i].extremes.as_ref().unwrap().max).fold(0.0f64, f64::max);
    assert!((scene.range[1] as f64 - biggest).abs() <= 1e-5 * biggest, "{} vs {biggest}", scene.range[1]);
    s.do_action(SolidAction::Multi(MultiAct::EnvView(EnvView::Governing)));
    let gov = s.build_scene().unwrap();
    assert!(gov.range[0] >= 1.0 && gov.range[1] <= 4.0, "result numbers: {:?}", gov.range);
    assert_eq!(Authoring::field_unit(&s, &gov.field_label), "", "a result number has no unit");
    // the difference of two cases
    s.do_action(SolidAction::Multi(MultiAct::DiffA(1)));
    s.do_action(SolidAction::Multi(MultiAct::DiffB(2)));
    let diff = s.build_scene().unwrap();
    assert!(diff.label.contains("Pull - Pressure"), "{}", diff.label);
    // the comparison table names every result
    let table = card_items(&s).into_iter().find_map(|i| if let DockItem::Compare(c) = i { Some(c) } else { None }).expect("the table of results");
    assert_eq!(table.rows.len(), 4);
    assert!(table.rows.iter().any(|r| r.governing));
}

#[test]
fn a_combination_is_made_on_a_card_and_worked_out_again_without_a_new_solve() {
    let mut s = SolidSession::new(plate_cases(), temp("combo"));
    all_solved(&mut s);
    s.do_action(SolidAction::Multi(MultiAct::NewCombination));
    let card = s.card_view().expect("the combination card");
    assert_eq!(card.title, "New combination");
    let fields: Vec<String> = card.rows.iter().filter_map(|r| if let CardRow::Field { label, .. } = r { Some(label.clone()) } else { None }).collect();
    assert_eq!(fields, vec!["Name", "Case 1", "Pull", "Pressure", "Point"]);
    set_field(&mut s, 0, "1.4 Pull + 1.7 Pressure");
    set_field(&mut s, 1, "0");
    set_field(&mut s, 2, "1.4");
    set_field(&mut s, 3, "1.7");
    set_field(&mut s, 4, "0");
    s.do_action(SolidAction::CardApply);
    assert_eq!(s.problem.combinations.len(), 1);
    assert_eq!(s.problem.combinations[0].terms, vec![(1, 1.4), (2, 1.7)]);
    let before = Arc::as_ptr(s.mc.set.as_ref().unwrap());
    s.poll();
    let set = s.multi_current().expect("the combination was worked out from the solved cases").clone();
    assert!(!s.solving(), "no new solve");
    assert_ne!(before, Arc::as_ptr(&set), "the set was recombined");
    assert_eq!(set.entries.len(), 5);
    assert_eq!(set.entries[4].data.as_ref().unwrap().method(), fea_problem::case_set::Method::Superposed);
    assert!(texts(&s).iter().any(|t| t.contains("superposed")), "{:?}", texts(&s));
    // the tree lists it and its menu edits and removes it
    let labels: Vec<String> = Authoring::tree(&s).into_iter().map(|n| n.label).collect();
    assert!(labels.iter().any(|l| l == "Combinations (1)") && labels.iter().any(|l| l == "1.4 Pull + 1.7 Pressure"), "{labels:?}");
    // a different factor is a recombination, not a solve; zero everywhere is refused with the reason
    s.do_action(SolidAction::OpenCard(CardForm::Combination(0)));
    set_field(&mut s, 3, "0.5");
    s.do_action(SolidAction::CardApply);
    s.poll();
    assert_eq!(s.problem.combinations[0].terms, vec![(1, 1.4), (2, 0.5)]);
    assert!(s.multi_current().is_some() && !s.solving());
    s.do_action(SolidAction::Multi(MultiAct::NewCombination));
    for i in 1..=4 {
        set_field(&mut s, i, "0");
    }
    s.do_action(SolidAction::CardApply);
    assert!(s.status.contains("at least one case") && s.card_view().is_some(), "{}", s.status);
    s.do_action(SolidAction::CardCancel);
    s.do_action(SolidAction::Multi(MultiAct::RemoveCombination(0)));
    s.poll();
    assert!(s.problem.combinations.is_empty() && s.multi_current().unwrap().entries.len() == 4);
}

#[test]
fn an_edit_of_the_model_makes_the_results_stale_and_says_so() {
    let mut s = SolidSession::new(plate_cases(), temp("stale"));
    all_solved(&mut s);
    assert!(s.multi_shown());
    s.edit(|p| p.material.e *= 2.0);
    assert!(s.multi_current().is_none() && !s.multi_shown());
    assert!(texts(&s).iter().any(|t| t.contains("Solve all cases again")), "{:?}", texts(&s));
}

#[test]
fn the_probe_reads_every_result_and_a_click_places_it_on_the_nearest_node() {
    let mut s = SolidSession::new(plate_cases(), temp("probe"));
    all_solved(&mut s);
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Probe)));
    assert!(matches!(s.mc.probe, Some(ProbeAt::Node(_))), "the probe starts at the peak node");
    let table = card_items(&s).into_iter().find_map(|i| if let DockItem::Compare(c) = i { Some(c) } else { None }).expect("the probe table");
    assert_eq!(table.rows.len(), 4);
    // its values are the nodal values of each result
    let probe = s.multi_probe().unwrap();
    let node = probe.weights()[0].0;
    for (row, k) in table.rows.iter().zip(0..) {
        let want = s.mc.set.as_ref().unwrap().node_values(k, fea_problem::Field::VonMises).unwrap()[node];
        assert_eq!(row.values[0], super::multi::sig(want), "{}", row.title);
    }
    // a marker is drawn on the model
    s.build_scene().unwrap();
    let cam = Camera { yaw: 0.0, pitch: 0.0, zoom: 1.0, aspect: 1.0, pan: [0.0, 0.0] };
    let size = [800.0, 800.0];
    let overlay = Authoring::overlay(&s, &cam, size);
    assert!(overlay.iter().any(|o| o.kind == OverlayKind::Disc) && overlay.iter().any(|o| o.text.starts_with("P1")), "{overlay:?}");
    // clicking where node 40 projects to places the probe on that node (the nearest one)
    let (lo, hi) = s.mc.bbox.unwrap();
    let span = (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f64::max);
    let mesh = s.mc.set.as_ref().unwrap().mesh().unwrap().clone();
    let target = 40.min(mesh.nodes.len() - 1);
    let scene_pos: [f32; 3] = std::array::from_fn(|a| ((mesh.nodes[target][a] - lo[a] - (hi[a] - lo[a]) / 2.0) / span) as f32);
    let px = Camera::pixel(cam.project(scene_pos).0, size[0], size[1]);
    s.do_action(SolidAction::Multi(MultiAct::ProbePick));
    assert!(s.mc.pick_armed);
    assert!(Authoring::click(&mut s, px, size, &cam));
    assert_eq!(s.mc.probe, Some(ProbeAt::Node(target)));
    assert!(!s.mc.pick_armed);
    // the card edits it: a point in a model coordinate system, read with the shape functions
    s.do_action(SolidAction::Multi(MultiAct::ProbeKind(ProbeKind::Point)));
    s.do_action(SolidAction::OpenCard(CardForm::Probe));
    set_field(&mut s, 0, "6.5");
    set_field(&mut s, 1, "2.5");
    s.do_action(SolidAction::CardApply);
    assert_eq!(s.mc.probe, Some(ProbeAt::Point([6.5, 2.5, 0.0])));
    assert!(s.multi_probe().is_some());
    s.do_action(SolidAction::OpenCard(CardForm::Probe));
    set_field(&mut s, 0, "99");
    s.do_action(SolidAction::CardApply);
    assert!(s.multi_probe().is_none() || s.mc.probe == Some(ProbeAt::Point([99.0, 2.5, 0.0])));
}

#[test]
fn the_section_cut_clips_the_model_caps_it_with_the_result_and_plots_a_line() {
    let mut s = SolidSession::new(block_cases(), temp("section"));
    all_solved(&mut s);
    let full = s.build_scene().unwrap();
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Section)));
    s.do_action(SolidAction::Multi(MultiAct::SectionAxis(SectionAxis::X)));
    s.do_action(SolidAction::OpenCard(CardForm::Section));
    set_field(&mut s, 0, "1");
    s.do_action(SolidAction::CardApply);
    assert_eq!(s.mc.section.position, Some(1.0));
    let cut = s.build_scene().unwrap();
    // every triangle lies on the kept side of the plane x = 1 (scene units are the box normalised by its longest side)
    let (lo, hi) = s.mc.bbox.unwrap();
    let span = (0..3).map(|a| hi[a] - lo[a]).fold(0.0, f64::max);
    let plane_x = ((1.0 - lo[0] - (hi[0] - lo[0]) / 2.0) / span) as f32;
    let used: std::collections::BTreeSet<u32> = cut.triangles.iter().copied().collect();
    assert!(used.iter().all(|v| cut.positions[*v as usize][0] <= plane_x + 1e-5), "something of the model stayed in front of the plane");
    let kept = cut.triangles.chunks_exact(3).filter(|t| t.iter().all(|v| cut.positions[*v as usize][0] < plane_x - 1e-4)).count();
    assert!(kept > 20, "{kept} triangles of the kept part are drawn");
    // a cap lies in the plane and carries the field
    let cap: Vec<_> = cut.triangles.chunks_exact(3).filter(|t| t.iter().all(|v| (cut.positions[*v as usize][0] - plane_x).abs() < 1e-5)).collect();
    assert!(cap.len() > 10, "{} triangles in the plane", cap.len());
    assert!(cut.validate().is_ok());
    // the plane is drawn dashed, four sides, and labelled
    let cam = Camera { yaw: 0.4, pitch: 0.3, zoom: 1.0, aspect: 1.0, pan: [0.0, 0.0] };
    let overlay = Authoring::overlay(&s, &cam, [800.0, 800.0]);
    assert_eq!(overlay.iter().filter(|o| o.kind == OverlayKind::Dashes).count(), 4);
    assert!(overlay.iter().any(|o| o.text.starts_with("cut x = 1")), "{overlay:?}");
    // the line plot has a curve for the shown result and one more when another is checked
    let plot = |s: &SolidSession| card_items(s).into_iter().find_map(|i| if let DockItem::Plot(p) = i { Some(p) } else { None }).expect("the line plot");
    assert_eq!(plot(&s).series.len(), 1);
    assert!(plot(&s).series[0].points.len() > 10);
    s.do_action(SolidAction::Multi(MultiAct::PlotEntry(1)));
    s.do_action(SolidAction::Multi(MultiAct::PlotEntry(2)));
    assert_eq!(plot(&s).series.len(), 2);
    // leaving the tab shows the whole model again
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Cases)));
    assert_eq!(s.build_scene().unwrap().triangles.len(), full.triangles.len());
}

#[test]
fn loads_times_k_scale_every_shown_value_and_the_unit_system_is_the_models_own() {
    let k = 5.0;
    let base = plate_cases();
    let mut big = base.clone();
    big.loads = base.loads.iter().map(|l| l.scaled(k)).collect();
    let (mut a, mut b) = (SolidSession::new(base, temp("scale-a")), SolidSession::new(big, temp("scale-b")));
    all_solved(&mut a);
    all_solved(&mut b);
    for source in [MultiAct::Show(2), MultiAct::EnvView(EnvView::Max)] {
        a.do_action(SolidAction::Multi(source));
        b.do_action(SolidAction::Multi(source));
        let (sa, sb) = (a.build_scene().unwrap(), b.build_scene().unwrap());
        for (x, y) in [(sa.range, sb.range)].into_iter().chain(sa.fields.iter().zip(&sb.fields).map(|(f, g)| (f.range, g.range))) {
            let scale = y[0].abs().max(y[1].abs()).max(1e-30);
            assert!((k as f32 * x[0] - y[0]).abs() <= 2e-5 * scale && (k as f32 * x[1] - y[1]).abs() <= 2e-5 * scale, "{x:?} x {k} against {y:?}");
        }
    }
    // the cards print in the problem's own system and name it
    assert!(texts(&a).iter().any(|t| t.contains("Stress in psi")), "{:?}", texts(&a));
    let mut mm = SolidSession::new(plate_cases(), temp("scale-mm"));
    mm.problem.convert_units(fea_problem::UnitSystem::MmMpa).unwrap();
    all_solved(&mut mm);
    assert!(texts(&mm).iter().any(|t| t.contains("Stress in MPa") && t.contains("displacement in mm")), "{:?}", texts(&mm));
}

#[test]
fn the_ribbon_offers_the_multi_case_commands_without_taking_the_name_of_solve() {
    // Controls are found by label prefix: "Solve" must stay the first control that starts with it.
    let buttons = |s: &SolidSession| -> Vec<crate::gpu_viewer::menu::Entry> { Authoring::ribbon(s).into_iter().flat_map(|t| t.groups).flat_map(|g| g.buttons).collect() };
    let s = SolidSession::new(plate_cases(), temp("ribbon"));
    let all = buttons(&s);
    let labels: Vec<&str> = all.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(labels.iter().find(|l| l.starts_with("Solve")), Some(&"Solve"), "{labels:?}");
    assert!(labels.contains(&"New combination..."));
    let entry = all.iter().find(|b| b.label == "Solve all load cases").expect("the command");
    assert!(entry.enabled, "{:?}", entry.reason);
    // a model without a second case says what to do instead
    let single = SolidSession::new(fea_problem::templates::templates().remove(0).1, temp("ribbon-single"));
    let all = buttons(&single);
    let entry = all.iter().find(|b| b.label == "Solve all load cases").expect("the command");
    assert!(!entry.enabled && entry.reason.as_deref().is_some_and(|r| r.contains("second load case")), "{:?}", entry.reason);
}

#[test]
fn the_margin_of_safety_colours_the_model_and_a_missing_allowable_is_said_not_defaulted() {
    use fea_problem::margin::{Strength, MARGIN_SHOWN_MAX};
    let mut s = SolidSession::new(plate_cases(), temp("margin"));
    all_solved(&mut s);
    let set = s.multi_current().expect("solved").clone();
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Envelope)));
    s.do_action(SolidAction::Multi(MultiAct::Margin(Strength::Yield)));
    assert_eq!(s.mc.kind, SourceKind::Margin);
    let scene = s.build_scene().unwrap();
    assert!(scene.field_label.contains("Yield margin of safety"), "{}", scene.field_label);
    let lowest = set.margins(Strength::Yield, &[]).unwrap().governing.unwrap().margin;
    assert!((scene.range[0] as f64 - lowest).abs() <= 1e-5 * (1.0 + lowest.abs()), "{:?} against {lowest}", scene.range);
    assert!(scene.range[1] <= MARGIN_SHOWN_MAX as f32 + 1e-6, "{:?}", scene.range);
    // the card lists every result and the lowest margin, and the stress fields stay selectable
    let items = card_items(&s);
    let table = items.iter().filter_map(|i| if let DockItem::Compare(c) = i { Some(c) } else { None }).last().expect("the margin table");
    assert_eq!(table.rows.len(), 4);
    assert!(table.rows.iter().filter(|r| r.governing).count() == 1);
    assert!(texts(&s).iter().any(|t| t.starts_with("Lowest margin")), "{:?}", texts(&s));
    assert!(!scene.fields.is_empty());
    // the template steel has no Ftu: the card says so, the viewport leaves the margin source, nothing is made up
    s.do_action(SolidAction::Multi(MultiAct::Margin(Strength::Ultimate)));
    assert!(s.status.contains("Ftu"), "{}", s.status);
    assert_ne!(s.mc.kind, SourceKind::Margin);
    assert!(texts(&s).iter().any(|t| t.contains("has no tensile ultimate strength")), "{:?}", texts(&s));
    s.build_scene().unwrap();
}

#[test]
fn a_heat_only_study_with_cases_says_cases_do_not_apply() {
    let mut p = plate_cases();
    p.study = fea_problem::Study::Thermal;
    let s = SolidSession::new(p, temp("heat-cases"));
    assert!(texts(&s).iter().any(|t| t.contains("Thermal") && t.contains("not worked out here")), "{:?}", texts(&s));
}

/// A 12 x 2 bar under a uniform pull of 1000 psi: the von Mises stress is 1000 along any line, on any mesh.
fn bar_cases() -> Problem {
    use fea_problem::{Geometry, Shape, Support};
    let mut p = fea_problem::templates::templates().remove(0).1;
    p.geometry = Geometry::Sketch { outer: Shape::Rect { x0: 0.0, y0: 0.0, x1: 12.0, y1: 2.0 }, holes: Vec::new(), depth: 1.0, layers: 1, regions: Vec::new() };
    p.supports = vec![Support::roller("left", 0), Support::Point { x: 0.0, y: 0.0, z: 0.0, ux: None, uy: Some(0.0), uz: None }];
    p.loads = vec![Load::Traction { edge: "right".into(), tx: 1000.0, ty: 0.0, tz: 0.0 }];
    p.mesh.size = 0.9;
    p.mesh.adapt_passes = 0;
    p.add_case("Pull");
    p
}

fn line_plot(s: &SolidSession) -> crate::gpu_viewer::ui::Plot {
    card_items(s).into_iter().find_map(|i| if let DockItem::Plot(p) = i { Some(p) } else { None }).expect("the line plot")
}

#[test]
fn the_line_plot_axes_and_the_chosen_line_follow_a_unit_conversion() {
    use fea_problem::UnitSystem;
    let mut s = SolidSession::new(bar_cases(), temp("units-line"));
    all_solved(&mut s);
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Section)));
    s.mc.section.line = Some([2.0, 1.0, 10.0, 1.0]);
    let before = line_plot(&s);
    assert!(before.x_label.ends_with("[in]") && before.y_label.ends_with("[psi]"), "{} / {}", before.x_label, before.y_label);
    for to in [UnitSystem::MmMpa, UnitSystem::MeterPa] {
        let from = s.problem.units;
        let (lf, sf) = (from.length_m() / to.length_m(), from.stress_pa() / to.stress_pa());
        let old = line_plot(&s);
        s.convert_units(to);
        all_solved(&mut s);
        s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Section)));
        let new = line_plot(&s);
        assert!(new.x_label.ends_with(&format!("[{}]", to.length())) && new.y_label.ends_with(&format!("[{}]", to.stress())), "{} / {}", new.x_label, new.y_label);
        let (a, b) = (&old.series[0].points, &new.series[0].points);
        assert_eq!(a.len(), b.len(), "{to:?}: the line lies where it lay, so as many points are inside");
        let span = b.last().expect("points on the line")[0];
        for (x, y) in a.iter().zip(b) {
            assert!((x[0] * lf - y[0]).abs() <= 1e-9 * span, "{to:?} distance {} against {}", y[0], x[0] * lf);
            assert!((x[1] * sf - y[1]).abs() <= 1e-8 * y[1].abs(), "{to:?} stress {} against {}", y[1], x[1] * sf);
        }
    }
}

#[test]
fn the_cut_the_line_and_a_point_probe_move_with_a_conversion_and_its_undo_but_not_with_a_declaration() {
    use fea_problem::UnitSystem;
    let mut s = SolidSession::new(block_cases(), temp("units-cut"));
    s.mc.section.position = Some(1.0);
    s.mc.section.line = Some([0.5, 0.25, 2.0, 0.25]);
    s.mc.probe = Some(ProbeAt::Point([1.0, 0.5, 0.25]));
    let close = |s: &SolidSession, k: f64| {
        let line = s.mc.section.line.unwrap();
        let ProbeAt::Point(p) = s.mc.probe.unwrap() else { panic!("a point probe") };
        let got = [s.mc.section.position.unwrap(), line[0], line[1], line[2], line[3], p[0], p[1], p[2]];
        for (g, w) in got.iter().zip([1.0, 0.5, 0.25, 2.0, 0.25, 1.0, 0.5, 0.25]) {
            assert!((g - k * w).abs() <= 1e-12 * k * w, "{got:?} x {k}");
        }
    };
    s.convert_units(UnitSystem::MmMpa);
    close(&s, 25.4);
    s.do_action(SolidAction::Undo);
    assert_eq!(s.problem.units, UnitSystem::InchPsi);
    close(&s, 1.0);
    s.do_action(SolidAction::Redo);
    close(&s, 25.4);
    // reading the same numbers as other units moves nothing
    s.declare_units(UnitSystem::MeterPa);
    close(&s, 25.4);
    s.do_action(SolidAction::Undo);
    close(&s, 25.4);
    // an edit that has nothing to do with units moves nothing
    s.edit(|p| p.mesh.size *= 0.5);
    close(&s, 25.4);
}

#[test]
fn applying_the_section_card_unchanged_keeps_the_line_of_a_plane_model() {
    let mut s = SolidSession::new(bar_cases(), temp("line-card"));
    all_solved(&mut s);
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Section)));
    let before = line_plot(&s).series[0].points.clone();
    assert!(before.len() > 10, "the line crosses the bar");
    s.do_action(SolidAction::OpenCard(CardForm::Section));
    s.do_action(SolidAction::CardApply);
    // down the middle of the 12 x 2 bar, as the card said, not along the plane axes of a solid's cut
    assert_eq!(s.mc.section.line, Some([6.0, 0.0, 6.0, 2.0]));
    assert_eq!(line_plot(&s).series[0].points, before);
}

#[test]
fn the_line_plot_breaks_where_the_line_leaves_the_material() {
    let mut s = SolidSession::new(plate_cases(), temp("gap"));
    all_solved(&mut s);
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Section)));
    // the default line of this plane model runs down its middle, through the bore
    let plot = line_plot(&s);
    assert_eq!(plot.series.len(), 2, "a stretch on each side of the bore");
    assert!(plot.series[0].label == plot.series[1].label && plot.series[0].color == plot.series[1].color);
    let step = plot.series[0].points[1][0] - plot.series[0].points[0][0];
    let gap = plot.series[1].points[0][0] - plot.series[0].points.last().unwrap()[0];
    assert!(gap > 3.0 * step, "gap {gap} against a sample step {step}");
}

#[test]
fn another_model_starts_without_the_probe_and_cut_of_the_one_before() {
    let mut s = SolidSession::new(block_cases(), temp("forget-places"));
    s.mc.section.position = Some(1.0);
    s.mc.section.line = Some([0.5, 0.25, 2.0, 0.25]);
    s.mc.probe = Some(ProbeAt::Point([1.0, 0.5, 0.25]));
    s.mc.plotted.insert(1);
    s.do_action(SolidAction::OpenTemplate(0));
    assert_eq!((s.mc.section.position, s.mc.section.line, s.mc.probe, s.mc.plotted.len()), (None, None, None, 0));
}

#[test]
fn the_case_set_is_written_beside_the_model_with_the_probe_and_the_line_shown() {
    let path = temp("export");
    let dir = path.with_file_name("model-load-cases");
    let mut s = SolidSession::new(bar_cases(), path);
    // before a solve the command says what is missing and writes nothing
    assert!(s.multi_export_availability().is_err_and(|e| e.contains("solve all load cases")));
    s.do_action(SolidAction::Multi(MultiAct::Export));
    assert!(s.status.starts_with("Cannot export") && !dir.exists(), "{}", s.status);
    all_solved(&mut s);
    let offered = |s: &SolidSession| card_items(s).into_iter().any(|i| matches!(i, DockItem::Pills(p) if p.iter().any(|p| p.text == "Export results")));
    assert!(offered(&s));
    assert!(s.model_items().iter().any(|i| matches!(i, crate::gpu_viewer::menu::Item::Entry(e) if e.label.starts_with("Export load cases") && e.enabled)));
    s.mc.section.line = Some([2.0, 1.0, 10.0, 1.0]);
    s.mc.probe = Some(ProbeAt::Point([6.0, 1.0, 0.0]));
    s.do_action(SolidAction::Multi(MultiAct::Export));
    assert!(s.status.starts_with("Wrote"), "{}", s.status);
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let profile = read("profile.csv");
    let rows: Vec<Vec<&str>> = profile.lines().skip(1).map(|l| l.split(',').collect()).collect();
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Section)));
    let plot = line_plot(&s).series[0].points.clone();
    assert_eq!(rows.len(), 2 * super::multi::PROFILE_SAMPLES, "two results (the model as set up and the pull)");
    let first: f64 = rows[0][3].parse().unwrap();
    assert_eq!(first, 2.0, "the profile starts where the chosen line does: {}", profile.lines().nth(1).unwrap());
    assert_eq!(plot.len(), super::multi::PROFILE_SAMPLES);
    assert!(read("probe.csv").lines().count() == 3 && read("report.txt").contains("profile.csv"));
    // a second export replaces the files and leaves no backup copies in the folder
    let names = || {
        let mut v: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    };
    let before = names();
    s.do_action(SolidAction::Multi(MultiAct::Export));
    assert_eq!(names(), before);
    assert!(before.iter().all(|n| !n.contains("previous")), "{before:?}");
    // an edit makes the results stale: no export, and the pill goes
    s.edit(|p| p.mesh.size *= 0.5);
    assert!(!offered(&s) && s.multi_export_availability().is_err_and(|e| e.contains("changed")));
}

/// The scene of the envelope drawn per element.
fn element_scene(s: &mut SolidSession, view: EnvView) -> crate::gpu_viewer::scene::Scene {
    s.do_action(SolidAction::Multi(MultiAct::EnvView(view)));
    s.do_action(SolidAction::Multi(MultiAct::EnvElement(true)));
    s.build_scene().unwrap()
}

/// Every triangle of `scene` has one scalar over its three vertices; returns those scalars.
fn flat_triangle_values(scene: &crate::gpu_viewer::scene::Scene) -> Vec<f32> {
    scene
        .triangles
        .chunks_exact(3)
        .map(|t| {
            let v = [t[0], t[1], t[2]].map(|i| scene.samples[i as usize][3]);
            assert!(v[0] == v[1] && v[1] == v[2], "a triangle shows one value per element: {v:?}");
            v[0]
        })
        .collect()
}

#[test]
fn the_element_envelope_is_drawn_one_colour_per_element_not_smoothed_to_the_nodes() {
    let mut s = SolidSession::new(plate_cases(), temp("per-element"));
    all_solved(&mut s);
    let env = s.mc.set.as_ref().unwrap().envelope(fea_problem::Field::VonMises, &[]).unwrap();
    let nodal = {
        s.do_action(SolidAction::Multi(MultiAct::EnvView(EnvView::Max)));
        s.do_action(SolidAction::Multi(MultiAct::EnvElement(false)));
        s.build_scene().unwrap()
    };
    let scene = element_scene(&mut s, EnvView::Max);
    assert!(scene.label.contains("per element"), "{}", scene.label);
    assert!(scene.positions.len() > nodal.positions.len(), "elements do not share vertices");
    assert_eq!(scene.weld.len(), scene.positions.len());
    // every triangle shows the envelope maximum of one element, and each element's value is shown
    let values = flat_triangle_values(&scene);
    let want: std::collections::BTreeSet<u32> = env.elem_max.iter().map(|v| (*v as f32).to_bits()).collect();
    assert!(values.iter().all(|v| want.contains(&v.to_bits())), "a triangle shows a value no element has");
    let shown: std::collections::BTreeSet<u32> = values.iter().map(|v| v.to_bits()).collect();
    assert!(shown.len() > nodal.positions.len() / 10, "{} distinct values", shown.len());
    // the colour range is that of the element values
    let (lo, hi) = env.elem_max.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| (l.min(*v), h.max(*v)));
    assert!((scene.range[0] as f64 - lo).abs() <= 1e-5 * hi && (scene.range[1] as f64 - hi).abs() <= 1e-5 * hi, "{:?} vs {lo} {hi}", scene.range);
    // the copies of a node are one vertex to the edge detection: the outline is the nodal scene's
    assert_eq!(scene.feature_edges(30.0).len(), nodal.feature_edges(30.0).len());
    assert!(scene.validate().is_ok());
    // the minimum is drawn the same way
    let low = element_scene(&mut s, EnvView::Min);
    let want_min: std::collections::BTreeSet<u32> = env.elem_min.iter().map(|v| (*v as f32).to_bits()).collect();
    assert!(flat_triangle_values(&low).iter().all(|v| want_min.contains(&v.to_bits())));
}

#[test]
fn the_governing_result_per_element_is_a_result_number_and_is_never_averaged() {
    let mut s = SolidSession::new(plate_cases(), temp("governing"));
    all_solved(&mut s);
    let scene = element_scene(&mut s, EnvView::Governing);
    let values = flat_triangle_values(&scene);
    assert!(values.iter().all(|v| v.fract() == 0.0 && (1.0..=4.0).contains(v)), "result numbers are whole: {values:?}");
    // at the nodes too: the governing result of a node is its own, not a mean over elements
    s.do_action(SolidAction::Multi(MultiAct::EnvElement(false)));
    let nodal = s.build_scene().unwrap();
    assert!(nodal.samples.iter().all(|v| v[3].fract() == 0.0 && (1.0..=4.0).contains(&v[3])));
    // the probe names the result that governs where it is, and gives no stress unit to a result number
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Probe)));
    let text = s.multi_probe_text(&s.multi_probe().unwrap());
    assert!(text.starts_with("P1  governed by ") && !text.contains(s.problem.units.stress()), "{text}");
    let peak = s.mc.set.as_ref().unwrap().envelope(fea_problem::Field::VonMises, &[]).unwrap().node_max;
    let top = peak.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i);
    assert!(matches!((s.mc.probe, top), (Some(ProbeAt::Node(a)), Some(b)) if a == b), "the probe starts at the envelope's peak node");
}

#[test]
fn an_element_probe_on_the_element_envelope_reads_the_elements_own_value() {
    let mut s = SolidSession::new(plate_cases(), temp("element-probe"));
    all_solved(&mut s);
    let env = s.mc.set.as_ref().unwrap().envelope(fea_problem::Field::VonMises, &[]).unwrap();
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Probe)));
    s.do_action(SolidAction::Multi(MultiAct::EnvView(EnvView::Max)));
    s.do_action(SolidAction::Multi(MultiAct::EnvElement(true)));
    s.do_action(SolidAction::Multi(MultiAct::ProbeKind(ProbeKind::Element)));
    let e = 7.min(env.elem_max.len() - 1);
    s.mc.probe = Some(ProbeAt::Element(e));
    let text = s.multi_probe_text(&s.multi_probe().unwrap());
    assert_eq!(text, format!("P1  {} {}", super::multi::sig(env.elem_max[e]), s.problem.units.stress()));
    // the governing view names the case that governs that element
    s.do_action(SolidAction::Multi(MultiAct::EnvView(EnvView::Governing)));
    let text = s.multi_probe_text(&s.multi_probe().unwrap());
    let name = &s.mc.set.as_ref().unwrap().entries[env.elem_max_entry[e]].name;
    assert_eq!(text, format!("P1  governed by {name}"));
}

#[test]
fn the_element_envelope_is_cut_with_the_element_values_on_the_cap() {
    let mut s = SolidSession::new(block_cases(), temp("element-cut"));
    all_solved(&mut s);
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Section)));
    s.do_action(SolidAction::Multi(MultiAct::SectionAxis(SectionAxis::X)));
    s.do_action(SolidAction::OpenCard(CardForm::Section));
    set_field(&mut s, 0, "1");
    s.do_action(SolidAction::CardApply);
    let env = s.mc.set.as_ref().unwrap().envelope(fea_problem::Field::VonMises, &[]).unwrap();
    let cut = element_scene(&mut s, EnvView::Max);
    assert_eq!(cut.weld.len(), cut.positions.len(), "the cut keeps the vertex copies in step");
    let want: std::collections::BTreeSet<u32> = env.elem_max.iter().map(|v| (*v as f32).to_bits()).collect();
    let values = flat_triangle_values(&cut);
    assert!(values.iter().all(|v| want.contains(&v.to_bits())), "the cut surface and its cap show element values only");
    assert!(cut.validate().is_ok());
    // leaving the per-element drawing restores the nodal scene of the same cut
    s.do_action(SolidAction::Multi(MultiAct::EnvElement(false)));
    let nodal = s.build_scene().unwrap();
    assert!(nodal.weld.is_empty() && nodal.positions.len() < cut.positions.len());
}

fn reopen(path: &std::path::Path) -> SolidSession {
    SolidSession::new(super::read_problem(path).unwrap(), path.to_path_buf())
}

/// Place a node probe, a cut with its line and a plotted result the way the window does.
fn place(s: &mut SolidSession, node: usize) {
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Probe)));
    s.do_action(SolidAction::OpenCard(CardForm::Probe));
    set_field(s, 0, &(node + 1).to_string());
    s.do_action(SolidAction::CardApply);
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Section)));
    s.do_action(SolidAction::Multi(MultiAct::SectionAxis(SectionAxis::Y)));
    s.do_action(SolidAction::OpenCard(CardForm::Section));
    for (i, text) in [(0, "1"), (4, "0.25"), (5, "0.5"), (6, "2"), (7, "0.5")] {
        set_field(s, i, text);
    }
    s.do_action(SolidAction::CardApply);
    s.do_action(SolidAction::Multi(MultiAct::PlotEntry(1)));
}

#[test]
fn a_saved_model_reopens_with_its_results_probe_and_cut() {
    let path = temp("persist");
    let mut s = SolidSession::new(block_cases(), path.clone());
    all_solved(&mut s);
    assert!(s.dirty, "new results are unsaved work");
    s.save();
    assert!(!s.dirty && s.status.contains("results saved"), "{}", s.status);
    // an edit of a place alone is something to save
    place(&mut s, 7);
    assert!(s.dirty);
    s.save();
    let places = |s: &SolidSession| (s.mc.probe, s.mc.probe_kind, s.mc.section, s.mc.plotted.clone());
    let values = |s: &SolidSession| s.multi_current().unwrap().node_values(1, fea_problem::Field::VonMises).unwrap();
    let (before, solved) = (places(&s), values(&s));
    assert_eq!(before.0, Some(ProbeAt::Node(7)));
    assert!(!before.3.is_empty() && before.2.line.is_some());

    let mut by_new = reopen(&path);
    let mut by_load = SolidSession::new(plate_cases(), path.clone());
    by_load.load();
    let mut by_open = SolidSession::new(plate_cases(), temp("persist-other"));
    by_open.open_path(&path.to_string_lossy());
    for (how, r) in [("new", &mut by_new), ("load", &mut by_load), ("open", &mut by_open)] {
        assert!(r.multi_shown() && !r.dirty && !r.solving(), "{how}: {}", r.status);
        assert!(r.status.contains("results restored"), "{how}: {}", r.status);
        assert_eq!(places(r), before, "{how}");
        assert_eq!(values(r), solved, "{how}");
        r.build_scene().unwrap();
    }
}

#[test]
fn results_of_another_version_of_the_model_are_not_used_and_a_node_probe_waits_for_its_mesh() {
    let path = temp("persist-stale");
    let mut s = SolidSession::new(block_cases(), path.clone());
    all_solved(&mut s);
    place(&mut s, 7);
    s.save();
    // the material changes: the saved results are refused, the places stay
    s.edit(|p| p.material.e *= 2.0);
    s.save();
    assert!(!s.status.contains("results saved"), "stale results are not written: {}", s.status);
    let mut r = reopen(&path);
    assert!(r.multi_current().is_none(), "{}", r.status);
    assert!(r.status.contains("different version"), "{}", r.status);
    assert_eq!(r.mc.probe, Some(ProbeAt::Node(7)));
    assert_eq!(r.mc.section.axis, SectionAxis::Y);
    // saved again without a solve, the probe still knows its mesh
    r.save();
    let mut again = reopen(&path);
    // the same mesh: the node number still means the same place
    all_solved(&mut again);
    assert_eq!(again.mc.probe, Some(ProbeAt::Node(7)));
    all_solved(&mut again);
    assert_eq!(again.mc.probe, Some(ProbeAt::Node(7)), "a second solve keeps it too");
    // another mesh: node 8 is somewhere else, so the probe goes; a point is a point on any mesh
    r.edit(|p| p.mesh.size *= 0.7);
    all_solved(&mut r);
    assert_eq!(r.mc.probe, None);
    r.mc.set_probe(Some(ProbeAt::Point([1.0, 0.5, 0.25])));
    r.edit(|p| p.mesh.size *= 1.2);
    all_solved(&mut r);
    assert_eq!(r.mc.probe, Some(ProbeAt::Point([1.0, 0.5, 0.25])));
}

#[test]
fn a_model_without_places_is_written_as_before_and_a_newer_view_is_reported() {
    let path = temp("persist-plain");
    let mut s = SolidSession::new(block_cases(), path.clone());
    s.save();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), s.problem.to_json().unwrap(), "{}", s.status);
    assert!(!super::saved::results_path(&path).exists());
    let plain = reopen(&path);
    assert!(plain.status.is_empty() && plain.mc.probe.is_none(), "{}", plain.status);

    s.mc.set_probe(Some(ProbeAt::Point([1.0, 0.5, 0.25])));
    s.save();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"view\""), "{text}");
    assert_eq!(super::read_problem(&path).unwrap(), s.problem, "the view key does not disturb the problem");
    let mut model: serde_json::Value = serde_json::from_str(&text).unwrap();
    model["view"]["version"] = 99.into();
    std::fs::write(&path, model.to_string()).unwrap();
    let newer = reopen(&path);
    assert!(newer.status.contains("newer version") && newer.mc.probe.is_none(), "{}", newer.status);
}

#[test]
fn the_recovery_file_keeps_the_probe_and_cut() {
    let path = temp("persist-recovery");
    let mut s = SolidSession::new(block_cases(), path.clone());
    s.mc.set_probe(Some(ProbeAt::Point([1.0, 0.5, 0.25])));
    s.mc.section.position = Some(1.0);
    crate::persistence::write(path.with_extension("recovery.json"), Authoring::recovery_json(&s).unwrap()).unwrap();
    let mut r = SolidSession::new(block_cases(), path);
    Authoring::restore_recovery(&mut r).unwrap();
    assert!(r.dirty);
    assert_eq!((r.mc.probe, r.mc.section.position), (Some(ProbeAt::Point([1.0, 0.5, 0.25])), Some(1.0)));
}

#[test]
fn reading_a_changed_mesh_file_drops_what_was_solved_from_the_old_one() {
    let inp = "*NODE\n1,0,0\n2,1,0\n3,2,0\n4,0,1\n5,1,1\n6,2,1\n*ELEMENT, TYPE=CPS4\n1,1,2,5,4\n2,2,3,6,5\n*NSET, NSET=LEFT\n1,4\n*NSET, NSET=RIGHT\n3,6\n";
    let path = temp("persist-import");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mesh = path.with_file_name("bar.inp");
    std::fs::write(&mesh, inp).unwrap();
    let name = mesh.to_string_lossy().into_owned();
    let mut p = bar_cases();
    p.geometry = fea_problem::Geometry::Imported { path: name.clone(), scale: Default::default() };
    p.supports = vec![fea_problem::Support::fixed("LEFT")];
    p.loads = vec![Load::Force { edge: "RIGHT".into(), fx: 100.0, fy: 0.0, fz: 0.0 }];
    let mut s = SolidSession::new(p, path.clone());
    s.read_mesh(&name);
    all_solved(&mut s);
    assert!(s.multi_current().is_some_and(|set| set.mesh().is_some()), "{}", s.status);
    s.save();
    s.read_mesh(&name);
    assert!(s.multi_current().is_some(), "the same contents change nothing: {}", s.status);
    // reopened without the text read: the saved results are of the file as it is
    let mut r = reopen(&path);
    assert!(r.multi_current().is_some(), "{}", r.status);
    std::fs::write(&mesh, inp.replace("3,2,0", "3,2.5,0")).unwrap();
    for s in [&mut s, &mut r] {
        s.read_mesh(&name);
        assert!(s.multi_current().is_none() && !s.multi_shown(), "{}", s.status);
        assert!(s.status.contains("changed"), "{}", s.status);
    }
    let late = reopen(&path);
    assert!(late.multi_current().is_none() && late.status.contains("mesh file has changed"), "{}", late.status);
}

#[test]
fn a_ranged_factor_is_typed_as_a_range_and_its_end_patterns_are_recombined_without_a_solve() {
    let mut s = SolidSession::new(plate_cases(), temp("range"));
    all_solved(&mut s);
    s.do_action(SolidAction::Multi(MultiAct::NewCombination));
    set_field(&mut s, 0, "1.4 D + (0..1.7) L");
    for (i, text) in [(1, "0"), (2, "1.4"), (3, "0..1.7"), (4, "0")] {
        set_field(&mut s, i, text);
    }
    s.do_action(SolidAction::CardApply);
    let c = &s.problem.combinations[0];
    assert_eq!((c.terms.clone(), c.upper.clone()), (vec![(1, 1.4), (2, 0.0)], vec![(2, 1.7)]), "the zero end of a range keeps its term");
    s.poll();
    let set = s.multi_current().expect("recombined from the solved cases").clone();
    assert!(!s.solving(), "no new solve");
    assert_eq!(set.entries.len(), 6, "one result for each end of the range");
    assert!(set.entries[4..].iter().all(|e| e.data.as_ref().unwrap().method() == fea_problem::case_set::Method::Superposed));
    // both end patterns are marked in the table of results and in the envelope's shares, and the minimum is explained
    let marked = |s: &SolidSession| card_items(s).into_iter().filter_map(|i| if let DockItem::Compare(c) = i { Some(c) } else { None }).flat_map(|c| c.rows).filter(|r| r.chip.as_ref().is_some_and(|c| c.0 == "range end")).count();
    assert_eq!(marked(&s), 2);
    assert!(texts(&s).iter().any(|t| t.contains("1.4 Pull + 0..1.7 Pressure")), "{:?}", texts(&s));
    assert!(texts(&s).iter().any(|t| t.contains("2 end patterns")), "{:?}", texts(&s));
    s.do_action(SolidAction::Multi(MultiAct::Tab(MultiTab::Envelope)));
    assert!(marked(&s) >= 2, "the envelope names the end pattern that governs");
    assert!(texts(&s).iter().any(|t| t.contains("smallest end value")), "{:?}", texts(&s));
    // the card shows the range as it was typed and refuses what is not one
    s.do_action(SolidAction::OpenCard(CardForm::Combination(0)));
    let shown = s.card_view().unwrap().rows.iter().find_map(|r| match r {
        CardRow::Field { label, text, .. } if label == "Pressure" => Some(text.clone()),
        _ => None,
    });
    assert_eq!(shown.as_deref(), Some("0..1.7"));
    set_field(&mut s, 3, "2..1");
    s.do_action(SolidAction::CardApply);
    assert!(s.status.contains("lower end below") && s.card_view().is_some(), "{}", s.status);
    set_field(&mut s, 3, "x..1");
    s.do_action(SolidAction::CardApply);
    assert!(s.status.contains("not a number") && s.card_view().is_some(), "{}", s.status);
    assert_eq!(s.problem.combinations[0].upper, vec![(2, 1.7)], "a refused card changes nothing");
}
