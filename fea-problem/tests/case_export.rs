//! Export of a case set: every number in the CSV and `.vtu` files is the number the `CaseSet` gives (full precision, so exact),
//! what has no value is an empty cell with its reason, and the files stay in the problem's own units, checked on a uniform bar
//! whose answer is known along any line in every unit system.
use fea_problem::case_export::{ExportRequest, LineSpec, EXPORT_FIELDS};
use fea_problem::case_set::{solve_case_set, CaseSet};
use fea_problem::margin::{Strength, MARGIN_SHOWN_MAX};
use fea_problem::probe::Probe;
use fea_problem::{solve, templates, CaseCombination, Field, Geometry, Load, Problem, Shape, Support, UnitSystem};
use fea_core::locate::Locator;

fn run(p: &Problem) -> CaseSet {
    solve_case_set(p, None, &|_, _, _| Ok(()), &|_| Ok(())).unwrap()
}

/// The plate with a hole, cases Pull / Pressure and the combination `1.5 pull - pressure`, with yield and shear strengths and no Ftu.
fn plate() -> Problem {
    let mut p = templates::templates().remove(0).1;
    p.mesh.size = 1.0;
    p.mesh.adapt_passes = 0;
    p.material.yield_stress = Some(50_000.0);
    p.material.ftu = None;
    p.material.fsu = Some(40_000.0);
    p.loads.push(Load::Pressure { edge: "top".into(), p: 800.0 });
    p.add_case("Pull");
    p.add_case("Pressure");
    p.cases[1].set_factor(1, 0.0);
    p.cases[2].set_factor(0, 0.0);
    p.combinations.push({
        let mut c = CaseCombination::new("1.5 pull - pressure");
        c.set_factor(1, 1.5);
        c.set_factor(2, -1.0);
        c
    });
    p
}

/// A 12 x 2 bar under a uniform pull of 1000 psi: `sxx` and the von Mises stress are 1000 everywhere, on any mesh.
fn bar() -> Problem {
    let mut p = templates::templates().remove(0).1;
    p.geometry = Geometry::Sketch { outer: Shape::Rect { x0: 0.0, y0: 0.0, x1: 12.0, y1: 2.0 }, holes: Vec::new(), depth: 1.0, layers: 1, regions: Vec::new() };
    p.supports = vec![Support::roller("left", 0), Support::Point { x: 0.0, y: 0.0, z: 0.0, ux: None, uy: Some(0.0), uz: None }];
    p.loads = vec![Load::Traction { edge: "right".into(), tx: 1000.0, ty: 0.0, tz: 0.0 }];
    p.mesh.size = 0.9;
    p.mesh.adapt_passes = 0;
    p.add_case("Pull");
    p.combinations.push({
        let mut c = CaseCombination::new("2.5 pull");
        c.set_factor(1, 2.5);
        c
    });
    p
}

/// RFC 4180 cells of one export (no cell here holds a line break).
fn table(text: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let mut rows = text.lines().map(|line| {
        let (mut cells, mut cell, mut quoted) = (Vec::new(), String::new(), false);
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => cell.push(chars.next().unwrap()),
                '"' => quoted = !quoted,
                ',' if !quoted => cells.push(std::mem::take(&mut cell)),
                c => cell.push(c),
            }
        }
        cells.push(cell);
        cells
    });
    let head = rows.next().expect("a header");
    let body: Vec<Vec<String>> = rows.collect();
    assert!(body.iter().all(|r| r.len() == head.len()), "every row has a cell per column: {head:?}");
    (head, body)
}

fn column(head: &[String], name: &str) -> usize {
    head.iter().position(|h| h == name).unwrap_or_else(|| panic!("no column '{name}' in {head:?}"))
}

fn value(cell: &str) -> f64 {
    cell.parse().unwrap_or_else(|_| panic!("'{cell}' is not a number"))
}

/// The numbers of the `.vtu` data array `name`.
fn array(vtu: &str, name: &str) -> Vec<f64> {
    let after = vtu.split(&format!("Name=\"{name}\"")).nth(1).unwrap_or_else(|| panic!("no array '{name}'"));
    let body = after.split_once('\n').unwrap().1.split("</DataArray>").next().unwrap();
    body.split_whitespace().map(value).collect()
}

fn key(f: Field) -> &'static str {
    match f {
        Field::VonMises => "von_mises",
        Field::MaxPrincipal => "max_principal",
        Field::MinPrincipal => "min_principal",
        Field::Displacement => "displacement",
        other => panic!("{other:?} is not exported"),
    }
}

#[test]
fn the_extremes_and_envelope_tables_hold_the_numbers_of_the_set_exactly() {
    let set = run(&plate());
    let (head, rows) = table(&set.extremes_csv().unwrap());
    assert_eq!(rows.len(), EXPORT_FIELDS.len() * set.entries.len());
    for (f, chunk) in EXPORT_FIELDS.iter().zip(rows.chunks(set.entries.len())) {
        for (row, want) in chunk.iter().zip(set.extremes_table(*f)) {
            let e = want.extremes.unwrap();
            assert_eq!(row[column(&head, "result")], (want.entry + 1).to_string());
            assert_eq!(row[column(&head, "name")], want.name);
            assert_eq!(row[column(&head, "field")], key(*f));
            assert_eq!(row[column(&head, "unit")], set.field_unit(*f));
            assert_eq!(value(&row[column(&head, "min")]), e.min);
            assert_eq!(value(&row[column(&head, "max")]), e.max);
            assert_eq!(row[column(&head, "max_node")], (e.max_node + 1).to_string());
            assert_eq!(value(&row[column(&head, "max_x [in]")]), e.max_at[0]);
            assert_eq!(row[column(&head, "status")], "ok");
        }
    }

    let (head, rows) = table(&set.envelope_csv().unwrap());
    assert_eq!(rows.len(), set.mesh().unwrap().nodes.len());
    let env = set.envelope(Field::VonMises, &[]).unwrap();
    let ms = set.margins(Strength::Yield, &[]).unwrap();
    for (k, row) in rows.iter().enumerate() {
        assert_eq!(value(&row[column(&head, "von_mises_max [psi]")]), env.node_max[k]);
        assert_eq!(row[column(&head, "von_mises_max_result")], (env.node_max_entry[k] + 1).to_string());
        assert_eq!(value(&row[column(&head, "von_mises_min [psi]")]), env.node_min[k]);
        let cell = &row[column(&head, "margin_yield")];
        if ms.node_margin[k].is_finite() {
            assert_eq!(value(cell), ms.node_margin[k], "the table is not capped");
            assert_eq!(row[column(&head, "margin_yield_result")], (ms.node_entry[k] + 1).to_string());
        } else {
            assert_eq!(cell, "");
        }
    }
    // no Ftu: no ultimate margin column at all, and the report says what is missing
    assert!(head.iter().all(|h| !h.starts_with("margin_ftu")), "{head:?}");
    assert!(head.iter().any(|h| h == "margin_fsu"));
    let report = set.case_report(&ExportRequest::default(), &[]).unwrap();
    assert!(report.contains("not worked out") && report.contains("Ftu"), "{report}");
    assert!(report.contains("Probe: none placed."));

    let (head, rows) = table(&set.element_envelope_csv().unwrap());
    assert_eq!(rows.len(), set.mesh().unwrap().n_elems());
    for (k, row) in rows.iter().enumerate() {
        assert_eq!(value(&row[column(&head, "von_mises_max [psi]")]), env.elem_max[k]);
        assert_eq!(row[column(&head, "von_mises_max_result")], (env.elem_max_entry[k] + 1).to_string());
    }
}

#[test]
fn the_vtu_files_hold_the_fields_of_solved_superposed_and_enveloped_results() {
    let set = run(&plate());
    let combo = set.entries.len() - 1;
    for i in [1, combo] {
        let vtu = set.entry_vtu(i).unwrap();
        for (f, name) in [(Field::VonMises, "von_mises"), (Field::MaxPrincipal, "max_principal"), (Field::MinPrincipal, "min_principal")] {
            assert_eq!(array(&vtu, name), set.node_values(i, f).unwrap(), "result {i}, {name}");
        }
        assert_eq!(array(&vtu, "stress_xx_yy_zz_xy_yz_zx").len(), 6 * set.mesh().unwrap().nodes.len());
    }
    let vtu = set.envelope_vtu().unwrap();
    let env = set.envelope(Field::VonMises, &[]).unwrap();
    assert_eq!(array(&vtu, "von_mises_max"), env.node_max);
    assert_eq!(array(&vtu, "von_mises_element_max"), env.elem_max);
    assert_eq!(array(&vtu, "von_mises_element_max_result"), env.elem_max_entry.iter().map(|e| (e + 1) as f64).collect::<Vec<_>>());
    let margins = array(&vtu, &format!("margin_yield_capped_at_{MARGIN_SHOWN_MAX}"));
    assert_eq!(margins, set.margins(Strength::Yield, &[]).unwrap().field());
    assert!(margins.iter().all(|m| m.is_finite() && *m <= MARGIN_SHOWN_MAX));
}

#[test]
fn the_probe_and_profile_tables_read_every_result_and_leave_points_outside_empty() {
    let set = run(&plate());
    let first = set.entries[0].data.as_ref().unwrap().solved().unwrap();
    let locator = Locator::new(&first.model);
    let probe = Probe::point(&locator, &first.model, [2.0, 1.0, 0.0]).unwrap();
    let (head, rows) = table(&set.probe_csv(&probe).unwrap());
    for (row, want) in rows.iter().zip(set.probe_table(&probe, &Field::ALL)) {
        let values = want.values.unwrap();
        assert_eq!(value(&row[column(&head, "x [in]")]), 2.0);
        assert_eq!(value(&row[column(&head, "von_mises [psi]")]), values[Field::ALL.iter().position(|f| *f == Field::VonMises).unwrap()]);
    }
    assert_eq!(rows.len(), set.entries.len());

    // a line that starts left of the plate: its first points are outside
    let line = LineSpec { from: [-3.0, 1.0, 0.0], to: [3.0, 1.0, 0.0], samples: 7 };
    let (head, rows) = table(&set.profile_csv(&line).unwrap());
    assert_eq!(rows.len(), set.entries.len() * line.samples);
    for (i, chunk) in rows.chunks(line.samples).enumerate() {
        let vm = set.node_values(i, Field::VonMises).unwrap();
        for (k, row) in chunk.iter().enumerate() {
            assert_eq!(value(&row[column(&head, "distance [in]")]), k as f64);
            let x = value(&row[column(&head, "x [in]")]);
            match Probe::point(&locator, &first.model, [x, 1.0, 0.0]) {
                Some(p) => {
                    assert_eq!(row[column(&head, "inside")], "1");
                    assert!((value(&row[column(&head, "von_mises [psi]")]) - p.value(&vm)).abs() <= 1e-12 * p.value(&vm).abs());
                }
                None => {
                    assert_eq!(row[column(&head, "inside")], "0");
                    assert_eq!(row[column(&head, "von_mises [psi]")], "");
                }
            }
        }
        assert_eq!(chunk[0][column(&head, "inside")], "0");
    }
}

#[test]
fn the_export_lists_its_files_and_a_failed_result_keeps_its_reason() {
    let mut p = plate();
    p.cases[2].set_support(0, false);
    p.cases[2].set_support(1, false);
    // a name that a spreadsheet would run, with the characters a CSV cell must quote
    p.cases[1].name = "=1+1,\"pull\"".into();
    let set = run(&p);
    let failed: Vec<usize> = (0..set.entries.len()).filter(|i| set.entries[*i].data.is_err()).collect();
    assert_eq!(failed, [2, 3], "the case without supports and the combination that uses it");
    let line = LineSpec { from: [0.0, 1.0, 0.0], to: [3.0, 1.0, 0.0], samples: 4 };
    let files = set.export_files(&ExportRequest { probe: None, line: Some(line), section: None }).unwrap();
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["report.txt", "extremes.csv", "envelope.csv", "envelope-elements.csv", "envelope.vtu", "profile.csv", "result-01.vtu", "result-02.vtu"]);
    for f in &files[1..] {
        assert!(files[0].text.contains(&format!("  {}\n", f.name)), "the report lists {}", f.name);
    }
    assert!(files[0].text.contains("no result:"));

    let text = &files[1].text;
    assert!(text.contains("\"'=1+1,\"\"pull\"\"\""), "quoted and neutralised: {text}");
    let (head, rows) = table(text);
    let row = &rows[2];
    assert_eq!(row[column(&head, "method")], "failed");
    assert_eq!((row[column(&head, "min")].as_str(), row[column(&head, "max")].as_str()), ("", ""));
    assert!(row[column(&head, "status")].contains("no result"), "{row:?}");
    assert_eq!(rows[1][column(&head, "name")], "'=1+1,\"pull\"");
}

#[test]
fn results_on_different_meshes_get_no_envelope_or_profile_and_the_report_says_why() {
    let mut set = run(&plate());
    let mut fine = plate();
    fine.mesh.size = 0.5;
    let other = run(&fine).entries.swap_remove(0);
    set.entries.push(other);
    let line = LineSpec { from: [0.0, 1.0, 0.0], to: [3.0, 1.0, 0.0], samples: 4 };
    let files = set.export_files(&ExportRequest { probe: None, line: Some(line), section: None }).unwrap();
    assert!(files.iter().all(|f| !f.name.starts_with("envelope") && f.name != "profile.csv"));
    assert!(files[0].text.contains("different meshes"), "{}", files[0].text);
    // every result still has its own file and its own extremes, on its own mesh
    assert_eq!(files.iter().filter(|f| f.name.ends_with(".vtu")).count(), set.entries.len());
    let (head, rows) = table(&files[1].text);
    assert!(rows.iter().all(|r| r[column(&head, "status")] == "ok"));
}

#[test]
fn an_unloaded_set_has_no_margin_anywhere() {
    let mut p = plate();
    p.combinations.clear();
    for c in &mut p.cases {
        c.set_factor(0, 0.0);
        c.set_factor(1, 0.0);
    }
    let set = run(&p);
    let (head, rows) = table(&set.envelope_csv().unwrap());
    assert!(rows.iter().all(|r| r[column(&head, "margin_yield")].is_empty() && r[column(&head, "margin_yield_result")].is_empty()));
    assert!(set.case_report(&ExportRequest::default(), &[]).unwrap().contains("no result loads the model"));
    assert!(!set.envelope_vtu().unwrap().contains("inf"), "a viewer cannot read an infinite value");
}

#[test]
fn a_plastic_result_exports_its_plastic_strain() {
    let mut p = bar();
    p.combinations.clear();
    p.cases.clear();
    p.material.plastic = true;
    p.material.hardening = 2.0e5;
    p.material.yield_stress = Some(600.0);
    let solved = solve(&p, None).unwrap();
    let want = solved.node_values(Field::PlasticStrain);
    assert!(want.iter().all(|v| *v > 0.0), "the whole bar yields");
    assert_eq!(array(&solved.vtu().unwrap(), "plastic_strain"), want);
    let (head, rows) = table(&solved.csv());
    assert!((value(&rows[0][column(&head, "plastic_strain")]) - want[0]).abs() <= 1e-5 * want[0], "six digits in the single-result table");
}

#[test]
fn the_line_plot_axes_follow_the_unit_system() {
    // The bar's answer along any line: distance as drawn, von Mises = the pull. Converting the problem must convert both axes and
    // rename them, and nothing else.
    let inch = bar();
    for to in UnitSystem::ALL {
        let mut p = inch.clone();
        p.convert_units(to).unwrap();
        let (lf, sf) = (inch.units.length_m() / to.length_m(), inch.units.stress_pa() / to.stress_pa());
        let set = run(&p);
        let line = LineSpec { from: [2.0 * lf, 0.7 * lf, 0.0], to: [10.0 * lf, 1.3 * lf, 0.0], samples: 5 };
        let files = set.export_files(&ExportRequest { probe: None, line: Some(line), section: None }).unwrap();
        let profile = &files.iter().find(|f| f.name == "profile.csv").unwrap().text;
        let (head, rows) = table(profile);
        let (s, vm) = (column(&head, &format!("distance [{}]", to.length())), column(&head, &format!("von_mises [{}]", to.stress())));
        let length = (64.0f64 + 0.36).sqrt() * lf;
        for (i, factor) in [(0usize, 1.0), (1, 1.0), (2, 2.5)] {
            for (k, row) in rows[i * 5..(i + 1) * 5].iter().enumerate() {
                assert!((value(&row[s]) - length * k as f64 / 4.0).abs() <= 1e-12 * length, "{to:?} distance");
                let want = 1000.0 * factor * sf;
                assert!((value(&row[vm]) - want).abs() <= 1e-8 * want, "{to:?} result {i}: {} against {want}", row[vm]);
            }
        }
        assert!(files[0].text.contains(&format!("Profile of von Mises stress [{}]", to.stress())));
    }
}

#[test]
fn loads_times_k_scale_the_stresses_and_move_the_margins() {
    let k = 3.5;
    let base = plate();
    let mut scaled = base.clone();
    scaled.loads = base.loads.iter().map(|l| l.scaled(k)).collect();
    let (a, b) = (run(&base).envelope_csv().unwrap(), run(&scaled).envelope_csv().unwrap());
    let ((head, a), (_, b)) = (table(&a), table(&b));
    let (vm, ms, x) = (column(&head, "von_mises_max [psi]"), column(&head, "margin_yield"), column(&head, "x [in]"));
    assert_eq!(a.len(), b.len());
    for (ra, rb) in a.iter().zip(&b) {
        assert_eq!(ra[x], rb[x]);
        assert!((k * value(&ra[vm]) - value(&rb[vm])).abs() <= 1e-9 * value(&rb[vm]).abs().max(1.0));
        let want = (value(&ra[ms]) + 1.0) / k - 1.0;
        assert!((value(&rb[ms]) - want).abs() <= 1e-9 * (1.0 + want.abs()));
    }
}
