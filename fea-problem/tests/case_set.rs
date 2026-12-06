//! Multi-case analysis: all cases in one run, combinations (superposed or solved), envelopes, comparison, probes, section cuts.
//! Linear static results are checked against direct solves to round-off, the envelope against a brute-force pass, a probe against
//! the nodal values, and every number against scaling of the loads and of the lengths.
use fea_core::locate::Locator;
use fea_problem::case_set::{element_means, same_mesh, solve_case_set, CaseSet, Data, Entry, EntryKind, Method};
use fea_problem::probe::{line_probes, Probe, ProbeTarget};
use fea_problem::section::{Plane, Section};
use fea_problem::{solve, templates, CaseCombination, Field, Load, MeshStrategy, Problem, Support};

fn ok_step(_: usize, _: usize, _: &str) -> Result<(), String> {
    Ok(())
}

fn run(p: &Problem) -> CaseSet {
    solve_case_set(p, None, &ok_step, &|_| Ok(())).unwrap()
}

/// The plate with a hole, three loads and three cases: pull, pressure on top, a point load; a combination on top.
fn plate() -> Problem {
    let mut p = templates::templates().remove(0).1;
    p.mesh.size = 1.0;
    p.mesh.adapt_passes = 0;
    // loads: 0 = the pull of the template, 1 = pressure on the top, 2 = a concentrated force
    p.loads.push(Load::Pressure { edge: "top".into(), p: 800.0 });
    p.loads.push(Load::Point { x: 12.0, y: 4.0, z: 0.0, fx: 0.0, fy: -300.0, fz: 0.0 });
    p.add_case("Pull"); // cases: [Case 1 (everything), Pull]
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

fn max_abs(v: &[f64]) -> f64 {
    v.iter().fold(0.0f64, |a, b| a.max(b.abs()))
}

fn solved(set: &CaseSet, i: usize) -> &fea_problem::Solved {
    set.entries[i].data.as_ref().unwrap().solved().unwrap()
}

#[test]
fn every_case_meshes_alike_even_when_a_case_switches_off_a_point_feature() {
    // The mesh predictor refines around the node a point load or support names. A case that switches that load off must still
    // mesh like the others, or its nodes differ and nothing can be added or enveloped.
    let p = plate();
    let set = run(&p);
    assert_eq!(set.entries.len(), 4);
    let first = &solved(&set, 0).model.mesh;
    for i in 1..4 {
        assert!(same_mesh(first, &solved(&set, i).model.mesh), "case {i} has its own mesh");
    }
}

#[test]
fn a_superposed_combination_equals_the_direct_solve_of_the_combined_loads_to_round_off() {
    let mut p = plate();
    p.combinations.push({
        let mut c = CaseCombination::new("1.4 pull + 1.7 pressure - 0.5 point");
        c.set_factor(1, 1.4);
        c.set_factor(2, 1.7);
        c.set_factor(3, -0.5);
        c
    });
    let set = run(&p);
    let combo = set.entries.last().unwrap();
    assert_eq!(combo.kind, EntryKind::Combination(0));
    let Data::Superposed(sup) = combo.data.as_ref().unwrap() else { panic!("a linear static combination is superposed") };
    // The direct solve: a case that carries the factored loads.
    let mut q = p.clone();
    let direct = p.combined_case("direct", &p.combinations[0].terms).unwrap();
    q.cases.push(direct);
    q.combinations.clear();
    q.active_case = q.cases.len() - 1;
    let want = solve(&q, None).unwrap();
    assert!(same_mesh(&solved(&set, 0).model.mesh, &want.model.mesh));
    let (scale_u, scale_s) = (max_abs(&want.u), want.nodal.iter().flatten().fold(0.0f64, |a, b| a.max(b.abs())));
    let du = sup.u.iter().zip(&want.u).fold(0.0f64, |a, (x, y)| a.max((x - y).abs()));
    let ds = sup.nodal.iter().zip(&want.nodal).flat_map(|(a, b)| a.iter().zip(b)).fold(0.0f64, |a, (x, y)| a.max((x - y).abs()));
    assert!(du < 1e-9 * scale_u, "displacement differs by {du:e} of {scale_u:e}");
    assert!(ds < 1e-9 * scale_s, "stress differs by {ds:e} of {scale_s:e}");
    // Derived fields come from the summed state, so they agree as well (the von Mises of a sum is not the sum of von Mises).
    for f in Field::ALL {
        let (a, b) = (sup.node_values(f), want.node_values(f));
        let scale = max_abs(&b).max(1e-300);
        let d = a.iter().zip(&b).fold(0.0f64, |m, (x, y)| m.max((x - y).abs()));
        assert!(d < 1e-9 * scale, "{f:?}: {d:e} of {scale:e}");
    }
    let sum_of_vm: Vec<f64> = (1..=3).map(|c| set.node_values(c, Field::VonMises).unwrap()).fold(vec![0.0; sup.nodal.len()], |acc, v| acc.iter().zip(v).map(|(a, b)| a + b).collect());
    let vm = sup.node_values(Field::VonMises);
    assert!(vm.iter().zip(&sum_of_vm).any(|(a, b)| (a - b).abs() > 1e-6 * max_abs(&vm)), "von Mises is not additive: the test must be able to tell");
    // The combination's own loads: Case 1 solves everything as entered, so cases 1.. are the parts.
    assert_eq!(combo.data.as_ref().unwrap().method(), Method::Superposed);
}

#[test]
fn a_combination_that_cannot_be_superposed_says_why() {
    let p = plate();
    let terms = [(1usize, 1.0), (2, 1.0)];
    assert!(p.combination_refusal(&terms).is_none());
    // different supports are different structures
    let mut q = p.clone();
    q.cases[2].set_support(0, false);
    let why = q.combination_refusal(&terms).unwrap();
    assert!(why.contains("different supports"), "{why}");
    assert!(q.combined_case("x", &terms).is_err());
    // a prescribed displacement scales with no case: only factors that add to 1 keep it
    let mut q = p.clone();
    q.supports.push(Support::Point { x: 12.0, y: 0.0, z: 0.0, ux: None, uy: Some(0.01), uz: None });
    assert!(q.combination_refusal(&[(1, 1.0), (2, 1.0)]).unwrap().contains("add to 1"));
    assert!(q.combination_refusal(&[(1, 0.4), (2, 0.6)]).is_none());
    let mut q = p.clone();
    q.delta_t = 50.0;
    assert!(q.combination_refusal(&[(1, 1.4), (2, 1.7)]).unwrap().contains("add to 1"));
    // plasticity, contact and thermal studies are nonlinear or not case-scaled
    let mut q = p.clone();
    q.material.plastic = true;
    q.material.hardening = 1.0e5;
    assert!(q.combination_refusal(&terms).unwrap().contains("elastic-plastic"));
    let mut q = templates::templates().remove(4).1; // the bushed lug
    q.add_case("A");
    assert!(q.combination_refusal(&[(0, 1.0), (1, 1.0)]).unwrap().contains("contact"));
    let mut q = p.clone();
    q.study = fea_problem::Study::ThermalStress;
    assert!(q.combination_refusal(&terms).unwrap().contains("thermal"));
    // not a case
    assert!(p.combination_refusal(&[(9, 1.0)]).unwrap().contains("names case 10"));
    assert!(p.combination_refusal(&[]).unwrap().contains("at least one"));
    assert!(p.combination_refusal(&[(1, f64::NAN)]).unwrap().contains("finite"));
}

#[test]
fn a_nonlinear_combination_is_solved_as_a_load_case_not_added() {
    let mut p = plate();
    // yielding: the pull alone is elastic, twice of it is not
    p.material.plastic = true;
    p.material.hardening = 2.0e5;
    p.material.yield_stress = Some(20_000.0);
    p.loads[0] = Load::Traction { edge: "right".into(), tx: 9_000.0, ty: 0.0, tz: 0.0 };
    p.combinations.push({
        let mut c = CaseCombination::new("2 pull");
        c.set_factor(1, 2.0);
        c
    });
    let set = run(&p);
    let combo = &set.entries[4];
    let data = combo.data.as_ref().unwrap();
    assert_eq!(data.method(), Method::Solved, "a plastic problem's combination is solved");
    let direct = {
        let mut q = p.clone();
        q.cases[1].set_factor(0, 2.0);
        q.active_case = 1;
        q.combinations.clear();
        solve(&q, None).unwrap()
    };
    let (a, b) = (data.node_values(Field::VonMises), direct.node_values(Field::VonMises));
    assert!(a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1e-9 * max_abs(&b)));
    // and it is not twice the single case: that is what adding would have given
    let single = set.node_values(1, Field::PlasticStrain).unwrap();
    let doubled = data.node_values(Field::PlasticStrain);
    assert!(max_abs(&doubled) > 0.0 && max_abs(&doubled) > 2.0 * max_abs(&single) + 1e-12, "{} vs {}", max_abs(&doubled), max_abs(&single));
    assert!(set.superpose(&p.combinations[0].terms).is_err(), "superposing it is refused");
}

#[test]
fn a_failing_case_keeps_its_reason_and_the_others_still_solve() {
    let mut p = plate();
    p.cases[2].set_support(0, false);
    p.cases[2].set_support(1, false); // no support at all: not solvable
    p.combinations.push({
        let mut c = CaseCombination::new("uses the broken case");
        c.set_factor(1, 1.0);
        c.set_factor(2, 1.0);
        c
    });
    let set = run(&p);
    assert!(set.entries[2].data.is_err());
    assert!(set.entries[1].data.is_ok() && set.entries[3].data.is_ok());
    let why = set.entries[4].data.as_ref().err().expect("the combination has no result");
    assert!(!why.is_empty());
    // the envelope over the entries that have results skips the failed ones
    let env = set.envelope(Field::VonMises, &[]).unwrap();
    assert!(!env.entries.contains(&2) && env.entries.contains(&1));
    assert!(set.envelope(Field::VonMises, &[2]).unwrap_err().contains("no result"));
    // a step callback can stop the run
    let stop = solve_case_set(&p, None, &|done, _, _| if done == 1 { Err("stopped".into()) } else { Ok(()) }, &|_| Ok(()));
    assert_eq!(stop.err().as_deref(), Some("stopped"));
}

#[test]
fn the_envelope_is_the_brute_force_minimum_and_maximum_with_the_governing_entry() {
    let mut p = plate();
    p.combinations.push({
        let mut c = CaseCombination::new("1.4 / 1.7 / -0.5");
        c.set_factor(1, 1.4);
        c.set_factor(2, 1.7);
        c.set_factor(3, -0.5);
        c
    });
    p.combinations.push({
        let mut c = CaseCombination::new("pull - pressure");
        c.set_factor(1, 1.0);
        c.set_factor(2, -1.0);
        c
    });
    let set = run(&p);
    let mesh = set.mesh().unwrap();
    for field in [Field::VonMises, Field::Ux, Field::Uy, Field::MinPrincipal] {
        let members: Vec<usize> = (0..set.entries.len()).collect();
        let env = set.envelope(field, &members).unwrap();
        let all: Vec<Vec<f64>> = members.iter().map(|&i| set.node_values(i, field).unwrap()).collect();
        for n in 0..mesh.nodes.len() {
            let col: Vec<f64> = all.iter().map(|v| v[n]).collect();
            let (lo, hi) = (col.iter().cloned().fold(f64::INFINITY, f64::min), col.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
            assert_eq!(env.node_min[n], lo, "{field:?} node {n}");
            assert_eq!(env.node_max[n], hi, "{field:?} node {n}");
            assert_eq!(all[members.iter().position(|m| *m == env.node_min_entry[n]).unwrap()][n], lo, "governing entry of the minimum");
            assert_eq!(all[members.iter().position(|m| *m == env.node_max_entry[n]).unwrap()][n], hi, "governing entry of the maximum");
        }
        // elements: the mean of the element's nodes, from an independent walk of the connectivity
        let mut e = 0;
        for blk in &mesh.blocks {
            for k in 0..blk.n_elems() {
                let means: Vec<f64> = all.iter().map(|v| blk.elem(k).iter().map(|&n| v[n]).sum::<f64>() / blk.kind.n_nodes() as f64).collect();
                assert_eq!(env.elem_min[e], means.iter().cloned().fold(f64::INFINITY, f64::min));
                assert_eq!(env.elem_max[e], means.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
                let g = members.iter().position(|m| *m == env.elem_max_entry[e]).unwrap();
                assert_eq!(means[g], env.elem_max[e]);
                e += 1;
            }
        }
        assert_eq!(e, env.elem_max.len());
        assert_eq!(element_means(mesh, &all[0]).len(), e);
    }
    // The envelope of a subset only sees that subset, and the max can only grow with more members.
    let sub = set.envelope(Field::VonMises, &[1, 2]).unwrap();
    let all = set.envelope(Field::VonMises, &[]).unwrap();
    assert!(sub.node_max.iter().zip(&all.node_max).all(|(a, b)| a <= b) && sub.node_min.iter().zip(&all.node_min).all(|(a, b)| a >= b));
    assert!(sub.node_max_entry.iter().all(|e| *e == 1 || *e == 2));
}

#[test]
fn the_difference_field_and_the_table_of_extremes_match_a_direct_reading() {
    let mut p = plate();
    p.combinations.push({
        let mut c = CaseCombination::new("sum");
        c.set_factor(1, 1.0);
        c.set_factor(2, 1.0);
        c
    });
    let set = run(&p);
    let mesh = set.mesh().unwrap();
    let diff = set.difference(1, 2, Field::Uy).unwrap();
    let (a, b) = (set.node_values(1, Field::Uy).unwrap(), set.node_values(2, Field::Uy).unwrap());
    assert!(diff.iter().zip(a.iter().zip(&b)).all(|(d, (x, y))| *d == x - y));
    assert!(set.difference(1, 1, Field::VonMises).unwrap().iter().all(|d| *d == 0.0));
    let table = set.extremes_table(Field::VonMises);
    assert_eq!(table.len(), 5);
    for row in &table {
        let v = set.node_values(row.entry, Field::VonMises).unwrap();
        let e = row.extremes.as_ref().unwrap();
        assert_eq!(e.max, v.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
        assert_eq!(e.min, v.iter().cloned().fold(f64::INFINITY, f64::min));
        assert_eq!(v[e.max_node], e.max);
        assert_eq!(e.max_at, mesh.nodes[e.max_node]);
    }
    // two results on different meshes cannot be compared node by node, and the message names them
    let mut q = p.clone();
    q.mesh.size = 0.7;
    let other = run(&q);
    let mixed = CaseSet { problem: p.clone(), notes: Vec::new(), import: None, entries: vec![set.entries[1].clone(), Entry { name: "finer".into(), kind: EntryKind::Case(0), data: other.entries[1].data.clone() }] };
    let why = mixed.difference(0, 1, Field::VonMises).unwrap_err();
    assert!(why.contains("different meshes") && why.contains("finer"), "{why}");
    assert!(mixed.envelope(Field::VonMises, &[]).is_err());
}

#[test]
fn a_probe_reads_the_nodal_values_of_every_case_and_combination() {
    let mut p = plate();
    p.combinations.push({
        let mut c = CaseCombination::new("sum");
        c.set_factor(1, 1.0);
        c.set_factor(3, 2.0);
        c
    });
    let set = run(&p);
    let first = solved(&set, 0);
    let mesh = &first.model.mesh;
    let locator = Locator::new(&first.model);
    let fields = [Field::VonMises, Field::Displacement, Field::Ux, Field::MinPrincipal];
    for node in (0..mesh.nodes.len()).step_by(7) {
        let by_node = Probe::node(mesh, node).unwrap();
        let by_point = Probe::point(&locator, &first.model, mesh.nodes[node]).expect("a node is inside the mesh");
        let rows = set.probe_table(&by_node, &fields);
        let rows_point = set.probe_table(&by_point, &fields);
        for (r, rp) in rows.iter().zip(&rows_point) {
            let (v, vp) = (r.values.as_ref().unwrap(), rp.values.as_ref().unwrap());
            for (k, &f) in fields.iter().enumerate() {
                let nodal = set.node_values(r.entry, f).unwrap();
                assert_eq!(v[k], nodal[node], "node probe, {f:?}");
                assert!((vp[k] - nodal[node]).abs() <= 1e-9 * max_abs(&nodal).max(1e-300), "point probe at node {node}, entry {}, {f:?}: {} vs {}", r.entry, vp[k], nodal[node]);
            }
        }
    }
    // a point inside an element reads the shape-function interpolation; the weights add to 1
    let centroid = Probe::element(mesh, 3).unwrap();
    assert!((centroid.weights().iter().map(|w| w.1).sum::<f64>() - 1.0).abs() < 1e-14 && matches!(centroid.target, ProbeTarget::Element(3)));
    let inside = Probe::point(&locator, &first.model, centroid.at).unwrap();
    assert!((inside.weights().iter().map(|w| w.1).sum::<f64>() - 1.0).abs() < 1e-12);
    let ux = set.node_values(1, Field::Ux).unwrap();
    let (lo, hi) = inside.weights().iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), (n, _)| (l.min(ux[*n]), h.max(ux[*n])));
    let v = inside.value(&ux);
    assert!(v >= lo - 1e-9 * max_abs(&ux) && v <= hi + 1e-9 * max_abs(&ux), "an interior value lies within its element's nodal range");
    // outside the model there is no probe
    assert!(Probe::point(&locator, &first.model, [-5.0, 2.0, 0.0]).is_none());
    assert!(Probe::node(mesh, mesh.nodes.len()).is_err() && Probe::element(mesh, mesh.n_elems()).is_err());
    // a line of probes follows the line and leaves the model with None
    let line = line_probes(&locator, &first.model, [-1.0, 2.0, 0.0], [13.0, 2.0, 0.0], 15);
    assert_eq!(line.len(), 15);
    assert!((line.last().unwrap().0 - 14.0).abs() < 1e-12);
    assert!(line[0].1.is_none() && line[1].1.is_some() && line[14].1.is_none());
}

fn block() -> Problem {
    let mut p = templates::templates().remove(5).1;
    p.mesh.size = 0.6;
    p.mesh.strategy = MeshStrategy::Unstructured;
    p.loads.push(Load::Pressure { edge: "top".into(), p: 1500.0 });
    p.add_case("Pull");
    p.add_case("Pressure");
    p.cases[1].set_factor(1, 0.0);
    p.cases[2].set_factor(0, 0.0);
    p
}

#[test]
fn a_solid_superposes_and_cuts_with_the_same_numbers_as_its_direct_solve() {
    let mut p = block();
    p.combinations.push({
        let mut c = CaseCombination::new("1.2 pull + 0.8 pressure");
        c.set_factor(1, 1.2);
        c.set_factor(2, 0.8);
        c
    });
    let set = run(&p);
    let mut q = p.clone();
    q.cases.push(p.combined_case("d", &p.combinations[0].terms).unwrap());
    q.combinations.clear();
    q.active_case = 3;
    let want = solve(&q, None).unwrap();
    let got = set.entries[3].data.as_ref().unwrap();
    let (a, b) = (got.node_values(Field::VonMises), want.node_values(Field::VonMises));
    assert!(a.iter().zip(&b).all(|(x, y)| (x - y).abs() <= 1e-9 * max_abs(&b)), "3D superposition vs direct solve");
    // Cut it: any field on the cut is the weights on the nodes, and a vertex lies on the plane.
    let mesh = set.mesh().unwrap();
    let section = Section::cut(mesh, Plane::at_axis(0, 1.0).unwrap()).unwrap();
    let extent = 4.0;
    for v in &section.vertices {
        assert!((v.pos[0] - 1.0).abs() < 1e-11 * extent, "vertex off the plane by {:e}", (v.pos[0] - 1.0).abs());
        assert!((v.weights.iter().map(|w| w.1).sum::<f64>() - 1.0).abs() < 1e-12);
    }
    // each vertex names the element it lies in (counted through the blocks): its weights' nodes are that element's
    let first_of: Vec<usize> = mesh.blocks.iter().scan(0, |at, b| { let f = *at; *at += b.n_elems(); Some(f) }).collect();
    for v in &section.vertices {
        let bi = first_of.iter().rposition(|&f| f <= v.element).unwrap();
        let conn = mesh.blocks[bi].elem(v.element - first_of[bi]);
        assert!(v.weights.iter().all(|w| conn.contains(&(w.0 as usize))), "vertex weights outside element {}", v.element);
    }
    // the x coordinate is a field the map reproduces exactly
    let xs: Vec<f64> = mesh.nodes.iter().map(|n| n[0]).collect();
    let on_cut = section.values(&xs);
    assert!(on_cut.iter().zip(&section.vertices).all(|(x, v)| (x - v.pos[0]).abs() < 1e-11));
    // a plate 2 high and 0.5 deep, cut away from the hole: the cut is 2 x 0.5
    assert!((section.area() - 1.0).abs() < 1e-9, "section area {}", section.area());
    // through the hole centre the hole's diameter 1 is missing
    let through = Section::cut(mesh, Plane::at_axis(0, 2.0).unwrap()).unwrap();
    assert!((through.area() - 0.5).abs() < 0.01, "section area through the hole {}", through.area());
    // every triangle faces the plane normal
    assert!(section.triangles.iter().all(|t| {
        let (a, b, c) = (section.vertices[t[0]].pos, section.vertices[t[1]].pos, section.vertices[t[2]].pos);
        let n = [(b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]), (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]), (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])];
        n[0] > 0.0
    }));
    // a slanted plane: the cut still lies on it and the coordinate field is exact
    let slant = Plane::new([2.0, 1.0, 0.25], [1.0, 1.0, 0.0]).unwrap();
    let s = Section::cut(mesh, slant).unwrap();
    assert!(!s.triangles.is_empty());
    assert!(s.vertices.iter().all(|v| slant.distance(v.pos).abs() < 1e-11 * extent));
    // a plane that misses the model, and a plane model
    assert!(Section::cut(mesh, Plane::at_axis(0, 40.0).unwrap()).unwrap().triangles.is_empty());
    let flat = run(&plate());
    assert!(Section::cut(flat.mesh().unwrap(), Plane::at_axis(0, 1.0).unwrap()).is_err());
    assert!(Plane::new([0.0; 3], [0.0; 3]).is_err());
}

#[test]
fn loads_times_k_give_results_times_k_through_every_new_function() {
    let k = 7.0;
    let base = {
        let mut p = plate();
        p.combinations.push({
            let mut c = CaseCombination::new("sum");
            c.set_factor(1, 1.4);
            c.set_factor(2, 1.7);
            c
        });
        p
    };
    let mut scaled = base.clone();
    scaled.loads = base.loads.iter().map(|l| l.scaled(k)).collect();
    let (a, b) = (run(&base), run(&scaled));
    let rel = |x: f64, y: f64, scale: f64| (x - y).abs() <= 1e-9 * scale;
    for f in [Field::VonMises, Field::Ux, Field::MaxPrincipal] {
        let (ea, eb) = (a.envelope(f, &[]).unwrap(), b.envelope(f, &[]).unwrap());
        let scale = max_abs(&eb.node_max).max(max_abs(&eb.node_min));
        assert!(ea.node_max.iter().zip(&eb.node_max).all(|(x, y)| rel(k * x, *y, scale)), "{f:?} envelope maximum");
        assert!(ea.node_min.iter().zip(&eb.node_min).all(|(x, y)| rel(k * x, *y, scale)), "{f:?} envelope minimum");
        // The governing entry does not depend on the load level wherever one entry clearly leads; entries that tie to round-off
        // (a node a support holds at zero in every case) have no governing entry to compare.
        let members: Vec<usize> = (0..a.entries.len()).collect();
        let values: Vec<Vec<f64>> = members.iter().map(|&i| a.node_values(i, f).unwrap()).collect();
        let (mut compared, mut tied) = (0usize, 0usize);
        for n in 0..ea.node_max.len() {
            let mut col: Vec<f64> = values.iter().map(|v| v[n]).collect();
            col.sort_by(|x, y| y.total_cmp(x));
            if col[0] - col[1] > 1e-9 * scale {
                assert_eq!(ea.node_max_entry[n], eb.node_max_entry[n], "{f:?} node {n}: the governing entry does not depend on the load level");
                compared += 1;
            } else {
                tied += 1;
            }
        }
        assert!(compared > 10 * tied, "{f:?}: the comparison must cover almost every node ({compared} compared, {tied} tied)");
        let (da, db) = (a.difference(1, 2, f).unwrap(), b.difference(1, 2, f).unwrap());
        assert!(da.iter().zip(&db).all(|(x, y)| rel(k * x, *y, max_abs(&db))));
        for (ra, rb) in a.extremes_table(f).iter().zip(&b.extremes_table(f)) {
            let (xa, xb) = (ra.extremes.as_ref().unwrap(), rb.extremes.as_ref().unwrap());
            assert!(rel(k * xa.max, xb.max, xb.max.abs()) && rel(k * xa.min, xb.min, xb.max.abs()));
            // The node of an extreme may differ where several nodes tie to round-off; the other run must then read the same
            // extreme at that node.
            let vb = b.node_values(rb.entry, f).unwrap();
            let scale = xb.max.abs().max(xb.min.abs());
            assert!(rel(vb[xa.max_node], xb.max, scale) && rel(vb[xa.min_node], xb.min, scale), "{f:?} entry {}: the extremes sit at the same nodes", ra.entry);
        }
    }
    let first = solved(&a, 0);
    let locator = Locator::new(&first.model);
    let probe = Probe::point(&locator, &first.model, [6.5, 1.7, 0.0]).unwrap();
    for (ra, rb) in a.probe_table(&probe, &[Field::VonMises]).iter().zip(&b.probe_table(&probe, &[Field::VonMises])) {
        let (x, y) = (ra.values.as_ref().unwrap()[0], rb.values.as_ref().unwrap()[0]);
        assert!(rel(k * x, y, y.abs()));
    }
}

#[test]
fn lengths_times_k_scale_the_cut_the_probe_and_the_envelope_positions() {
    // The pure functions on a mesh whose coordinates are multiplied by k: weights and values are unchanged, positions go with k,
    // the area with k squared. (The mesher is not scale invariant to the bit, so the mesh itself is scaled, not regenerated.)
    let k = 25.4;
    let set = run(&block());
    let first = solved(&set, 0);
    let mut mesh_k = first.model.mesh.clone();
    for n in &mut mesh_k.nodes {
        *n = n.map(|v| v * k);
    }
    let model_k = fea_core::Model::new(mesh_k.clone()).unwrap();
    let locator = Locator::new(&first.model);
    let locator_k = Locator::new(&model_k);
    let xs = [0.7, 0.9, 0.2];
    let (p1, pk) = (Probe::point(&locator, &first.model, xs).unwrap(), Probe::point(&locator_k, &model_k, xs.map(|v| v * k)).unwrap());
    assert_eq!(p1.weights().len(), pk.weights().len());
    assert!(p1.weights().iter().zip(pk.weights()).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-9));
    for plane in [(Plane::at_axis(1, 0.8).unwrap(), Plane::at_axis(1, 0.8 * k).unwrap()), (Plane::new([2.0, 1.0, 0.25], [1.0, 2.0, 0.5]).unwrap(), Plane::new([2.0 * k, k, 0.25 * k], [1.0, 2.0, 0.5]).unwrap())] {
        let (s1, sk) = (Section::cut(&first.model.mesh, plane.0).unwrap(), Section::cut(&mesh_k, plane.1).unwrap());
        assert_eq!(s1.vertices.len(), sk.vertices.len());
        assert!((sk.area() / (k * k * s1.area()) - 1.0).abs() < 1e-9, "area scales with k squared");
        let (v1, vk) = (s1.values(&first.node_values(Field::VonMises)), sk.values(&first.node_values(Field::VonMises)));
        assert!(v1.iter().zip(&vk).all(|(a, b)| (a - b).abs() < 1e-9 * max_abs(&v1)), "a field read on the cut does not depend on the length unit");
        assert!(s1.vertices.iter().zip(&sk.vertices).all(|(a, b)| (0..3).all(|i| (b.pos[i] - k * a.pos[i]).abs() < 1e-9 * k * 4.0)));
    }
}

#[test]
fn the_reference_decompositions_fill_their_elements() {
    // sum of the reference tetrahedra's volumes is the element's reference measure: checked through the cut of a one-element mesh
    // at many planes (the cut area of a unit cube is 1 whatever the plane position, for planes normal to an axis)
    for kind in [fea_core::ElementKind::Hex8, fea_core::ElementKind::Hex20, fea_core::ElementKind::Tet4, fea_core::ElementKind::Tet10, fea_core::ElementKind::Wedge6, fea_core::ElementKind::Wedge15, fea_core::ElementKind::Pyramid5] {
        let mut mesh = fea_core::Mesh::new(fea_core::Physics::Solid);
        let coords = kind.node_coords();
        let ids: Vec<usize> = coords.iter().map(|c| mesh.add_node(*c)).collect();
        mesh.add_block(kind, ids, fea_core::Elastic::new(1.0, 0.3), "b").unwrap();
        // volume of the reference element = the plane-cut areas integrated over a sweep of z (trapezoid on a fine grid)
        // over the element's own z range: the cut area of a tetrahedron jumps at its end, and a midpoint rule that straddles the
        // jump measures the rule, not the decomposition
        let lo = coords.iter().map(|c| c[2]).fold(f64::INFINITY, f64::min);
        let hi = coords.iter().map(|c| c[2]).fold(f64::NEG_INFINITY, f64::max);
        let steps = 400;
        let areas: Vec<f64> = (0..=steps).map(|i| Section::cut(&mesh, Plane::at_axis(2, lo + (hi - lo) * (i as f64 + 0.5) / (steps as f64 + 1.0)).unwrap()).unwrap().area()).collect();
        let volume = areas.iter().sum::<f64>() * (hi - lo) / (steps as f64 + 1.0);
        let want = kind.reference_measure();
        assert!((volume - want).abs() < 1e-5 * want, "{kind:?}: swept volume {volume} against {want}");
    }
}

#[test]
fn a_set_of_cases_is_solved_on_one_mesh_even_when_the_model_asks_for_adaptive_refinement() {
    // Adaptive passes refine on the envelope of the cases' error estimates (`tests/case_adaptive.rs`): one mesh for all of them, so
    // the cases can be compared.
    let mut p = templates::templates().remove(0).1;
    p.mesh.size = 1.0;
    p.mesh.adapt_passes = 2;
    p.loads.push(Load::Pressure { edge: "top".into(), p: 800.0 });
    p.add_case("Pull");
    p.add_case("Pressure");
    p.cases[1].set_factor(1, 0.0);
    p.cases[2].set_factor(0, 0.0);
    let set = run(&p);
    assert!(set.notes.iter().any(|n| n.contains("envelope of the error estimates")), "{:?}", set.notes);
    let first = &solved(&set, 0).model.mesh;
    assert!((1..3).all(|i| same_mesh(first, &solved(&set, i).model.mesh)));
    assert!(set.envelope(Field::VonMises, &[]).is_ok() && set.difference(1, 2, Field::VonMises).is_ok());
    // one case is solved as it is, adaptive refinement included, and says nothing
    let mut single = templates::templates().remove(0).1;
    single.mesh.size = 1.0;
    single.mesh.adapt_passes = 2;
    assert!(run(&single).notes.is_empty());
}
