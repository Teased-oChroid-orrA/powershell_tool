//! A set of load cases refined on one common adaptive mesh: the mesh follows the envelope of the cases' error estimates, so each
//! case's hot spot is resolved, and nothing about it depends on the size of a load.
use fea_problem::case_set::{same_mesh, solve_case_set, CaseSet, Method};
use fea_problem::{solve, templates, AdaptMode, CaseCombination, Load, Problem};
use std::cell::Cell;
use std::cell::RefCell;

fn ok_step(_: usize, _: usize, _: &str) -> Result<(), String> {
    Ok(())
}

fn run(p: &Problem) -> CaseSet {
    solve_case_set(p, None, &ok_step, &|_| Ok(())).unwrap()
}

#[test]
fn invalid_cases_still_report_each_step() {
    let mut p = plate(1);
    p.material.e = -1.0;
    let steps = Cell::new(0);
    let set = solve_case_set(&p, None, &|_, _, _| { steps.set(steps.get() + 1); Ok(()) }, &|_| Ok(())).unwrap();
    assert_eq!(steps.get(), p.cases.len());
    assert!(set.entries.iter().all(|e| e.data.is_err()));
}

fn solved(set: &CaseSet, i: usize) -> &fea_problem::Solved {
    set.entries[i].data.as_ref().unwrap().solved().unwrap()
}

/// The plate with a hole and two cases with two hot spots far apart: the pull (a stress concentration at the hole) and a pressure on
/// the top edge (the restraints at the left end). Loads: 0 = the pull, 1 = the pressure. A concentrated force would not do: its
/// singularity keeps the error estimate from falling, which stops the refinement of a case alone and of a set alike.
fn plate(passes: u8) -> Problem {
    let mut p = templates::templates().remove(0).1;
    p.mesh.size = 1.0;
    p.mesh.adapt_passes = passes;
    p.mesh.target_error = 0.01;
    p.loads.push(Load::Pressure { edge: "top".into(), p: 800.0 });
    p.add_case("Pull"); // cases: [Case 1 (everything), Pull, Pressure]
    p.add_case("Pressure");
    p.cases[1].set_factor(1, 0.0);
    p.cases[2].set_factor(0, 0.0);
    p
}

#[test]
fn the_cases_share_one_adaptive_mesh_that_is_finer_than_the_first_pass_and_each_case_improves() {
    let p = plate(3);
    let set = run(&p);
    assert!(set.notes.iter().any(|n| n.contains("envelope of the error estimates")), "{:?}", set.notes);
    let plain = run(&plate(0));
    let mesh = &solved(&set, 0).model.mesh;
    for i in 1..3 {
        assert!(same_mesh(mesh, &solved(&set, i).model.mesh), "case {i} has its own mesh");
    }
    assert!(mesh.nodes.len() > solved(&plain, 0).model.mesh.nodes.len(), "{} nodes, first pass {}", mesh.nodes.len(), solved(&plain, 0).model.mesh.nodes.len());
    for i in 0..3 {
        let h = &solved(&set, i).history;
        let best = h.iter().map(|x| x.zz_error).fold(f64::INFINITY, f64::min);
        assert!(h.len() >= 2 && best < h[0].zz_error, "case {i}: history {h:?}");
        let mut q = p.clone();
        q.active_case = i;
        let direct = fea_problem::case_adapt::solve_on_mesh(&q, mesh).unwrap();
        let actual = solved(&set, i);
        let scale = direct.u.iter().fold(0.0f64, |m, u| m.max(u.abs())).max(1e-30);
        let worst = actual.u.iter().zip(&direct.u).fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
        assert!(worst <= 1e-11 * scale, "case {i}: shared factorization differs by {worst} of {scale}");
    }
}

#[test]
fn fixed_mesh_linear_cases_match_independent_solves() {
    let p = plate(0);
    let set = run(&p);
    assert!(set.notes.is_empty());
    let mesh = &solved(&set, 0).model.mesh;
    for i in 0..p.cases.len() {
        let mut q = p.clone();
        q.active_case = i;
        let direct = fea_problem::case_adapt::solve_on_mesh(&q, mesh).unwrap();
        let actual = solved(&set, i);
        let scale = direct.u.iter().fold(0.0f64, |m, u| m.max(u.abs())).max(1e-30);
        let worst = actual.u.iter().zip(&direct.u).fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
        assert!(worst <= 1e-11 * scale, "case {i}: shared factorization differs by {worst} of {scale}");
    }
}

#[test]
fn one_mesh_resolves_the_hot_spot_of_every_case() {
    let p = plate(3);
    let set = run(&p);
    let common = solved(&set, 0);
    // each case refined alone puts its nodes at its own hot spot (the hole, the restrained left end); the common mesh has both
    let alone = |case: usize| {
        let mut q = p.clone();
        q.active_case = case;
        solve(&q, None).unwrap()
    };
    let (pull, pressure) = (alone(1), alone(2));
    let share = |s: &fea_problem::Solved, near: &dyn Fn(&[f64; 3]) -> bool| s.model.mesh.nodes.iter().filter(|n| near(n)).count() as f64 / s.model.mesh.nodes.len() as f64;
    let hole = |n: &[f64; 3]| (n[0] - 6.0).hypot(n[1] - 2.0) < 1.5;
    let left_end = |n: &[f64; 3]| n[0] < 2.0;
    assert!(share(common, &hole) > share(&pressure, &hole), "the hole is no finer than in the mesh of the pressure alone");
    assert!(share(common, &left_end) > share(&pull, &left_end), "the left end is no finer than in the mesh of the pull alone");
}

#[test]
fn a_superposed_combination_equals_the_direct_solve_on_the_common_mesh() {
    let mut p = plate(2);
    p.combinations.push({
        let mut c = CaseCombination::new("1.4 pull + 1.7 pressure");
        c.set_factor(1, 1.4);
        c.set_factor(2, 1.7);
        c
    });
    let set = run(&p);
    let combo = set.entries.last().unwrap().data.as_ref().unwrap();
    assert_eq!(combo.method(), Method::Superposed);
    // the same loads as a case of their own, on the mesh the set made
    let mut q = p.clone();
    q.cases.push(p.combined_case("direct", &p.combinations[0].terms).unwrap());
    q.combinations.clear();
    q.active_case = q.cases.len() - 1;
    let direct = fea_problem::case_adapt::solve_on_mesh(&q, &solved(&set, 0).model.mesh).unwrap();
    assert!(same_mesh(&solved(&set, 0).model.mesh, &direct.model.mesh));
    let (a, b) = (combo.u(), &direct.u);
    let scale = b.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let worst = a.iter().zip(b).fold(0.0f64, |m, (x, y)| m.max((x - y).abs()));
    assert!(worst <= 1e-9 * scale, "displacements differ by {worst} of {scale}");
}

#[test]
fn a_case_a_hundred_times_heavier_does_not_take_the_mesh_over() {
    // The envelope is dimensionless (`case_adapt` unit tests: loads x k change nothing, to round-off). Whole-run check: the heavy
    // pull alone refines only the hole; in the set the left end that the pressure needs stays resolved. (Exact mesh equality under
    // scaling is not testable: the mesher amplifies the solver's ~1e-7 tolerance, a single case shows the same.)
    let mut p = plate(2);
    p.cases[1].set_factor(0, 100.0);
    let set = run(&p);
    let common = solved(&set, 0);
    let mut q = plate(2);
    q.active_case = 1;
    let pull = solve(&q, None).unwrap();
    let left_end = |s: &fea_problem::Solved| s.model.mesh.nodes.iter().filter(|n| n[0] < 2.0).count() as f64 / s.model.mesh.nodes.len() as f64;
    assert!(left_end(common) > 2.0 * left_end(&pull), "{} against {}", left_end(common), left_end(&pull));
}

#[test]
fn goal_oriented_adaptivity_is_refused_for_a_set_with_the_reason() {
    let mut p = plate(2);
    p.mesh.adapt_mode = AdaptMode::GoalOriented;
    let set = run(&p);
    assert!(set.notes.iter().any(|n| n.contains("Adaptive refinement is off") && n.contains("goal-oriented")), "{:?}", set.notes);
    let plain = run(&plate(0));
    assert_eq!(solved(&set, 0).model.mesh.nodes.len(), solved(&plain, 0).model.mesh.nodes.len());
}

#[test]
fn an_elastic_plastic_set_is_refused_with_the_reason() {
    let mut p = plate(2);
    p.material.plastic = true;
    p.material.hardening = 2.0e5;
    p.material.yield_stress = Some(1.0e9);
    let set = run(&p);
    assert!(set.notes.iter().any(|n| n.contains("Adaptive refinement is off") && n.contains("elastic-plastic")), "{:?}", set.notes);
    assert!(same_mesh(&solved(&set, 0).model.mesh, &solved(&set, 1).model.mesh));
}

#[test]
fn a_case_without_loads_takes_part_in_the_common_mesh_without_outvoting() {
    let mut p = plate(2);
    p.cases[2].set_factor(1, 0.0);
    let set = run(&p);
    assert!(set.entries.iter().all(|e| e.data.is_ok()));
    assert!(same_mesh(&solved(&set, 0).model.mesh, &solved(&set, 2).model.mesh));
}

#[test]
fn a_combination_that_cannot_be_added_is_solved_on_the_common_mesh() {
    // the bushed lug has contact: a combination of its cases is solved, and it must use the mesh the cases share
    let mut p = templates::templates().remove(4).1;
    p.mesh.adapt_passes = 1;
    p.add_case("A");
    p.add_case("B");
    p.cases[2].set_factor(0, 0.5);
    p.combinations.push({
        let mut c = CaseCombination::new("A + B");
        c.set_factor(1, 1.0);
        c.set_factor(2, 1.0);
        c
    });
    let stages = RefCell::new(Vec::new());
    let set = solve_case_set(&p, None, &ok_step, &|stage| { stages.borrow_mut().push(stage); Ok(()) }).unwrap();
    assert!(set.notes.iter().any(|n| n.contains("envelope of the error estimates")), "{:?}", set.notes);
    assert_eq!(set.entries.len(), 4);
    let combo = set.entries.last().unwrap().data.as_ref().unwrap();
    assert_eq!(combo.method(), Method::Solved);
    assert!(same_mesh(&solved(&set, 0).model.mesh, &combo.solved().unwrap().model.mesh));
    assert_eq!(stages.borrow().last().copied(), Some("Assembling and solving equilibrium"));
}
