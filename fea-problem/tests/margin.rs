//! Margin-of-safety envelope of a case set: the margin is `allowable / demand - 1`, taken at every node over all results, with the
//! result that governs it. Checked against a brute-force pass, against hand numbers on a uniform stress, and against scaling:
//! the margin is a ratio of stresses, so a stress unit changes nothing and a load factor `k` turns `m` into `(m + 1) / k - 1`.
use fea_problem::case_set::{solve_case_set, CaseSet};
use fea_problem::margin::{margin_of, Strength, MARGIN_SHOWN_MAX};
use fea_problem::{templates, CaseCombination, Field, Geometry, Load, MaterialSpec, MeshStrategy, Problem, Shape, SketchRegion, Support};

fn run(p: &Problem) -> CaseSet {
    solve_case_set(p, None, &|_, _, _| Ok(()), &|_| Ok(())).unwrap()
}

/// The plate with a hole, two loads, cases Pull / Pressure and a combination, with a full set of strengths.
fn plate() -> Problem {
    let mut p = templates::templates().remove(0).1;
    p.mesh.size = 1.0;
    p.mesh.adapt_passes = 0;
    p.material.yield_stress = Some(50_000.0);
    p.material.ftu = Some(70_000.0);
    p.material.fsu = Some(40_000.0);
    p.loads.push(Load::Pressure { edge: "top".into(), p: 800.0 });
    p.add_case("Pull");
    p.add_case("Pressure");
    p.cases[1].set_factor(1, 0.0);
    p.cases[2].set_factor(0, 0.0);
    p.combinations.push({
        let mut c = CaseCombination::new("1.5 pull + pressure");
        c.set_factor(1, 1.5);
        c.set_factor(2, 1.0);
        c
    });
    p
}

#[test]
fn the_yield_margin_is_the_brute_force_minimum_over_every_result_with_its_governing_entry() {
    let set = run(&plate());
    let m = set.margins(Strength::Yield, &[]).unwrap();
    assert_eq!(m.entries.len(), set.entries.len());
    let vms: Vec<Vec<f64>> = (0..set.entries.len()).map(|i| set.node_values(i, Field::VonMises).unwrap()).collect();
    for k in 0..m.node_margin.len() {
        let want = vms.iter().map(|v| margin_of(50_000.0, v[k])).fold(f64::INFINITY, f64::min);
        assert!((m.node_margin[k] - want).abs() <= 1e-9 * (1.0 + want.abs().min(1e6)), "node {k}: {} against {want}", m.node_margin[k]);
        // the entry it names reaches that margin
        let at = margin_of(50_000.0, vms[m.node_entry[k]][k]);
        assert!((at - m.node_margin[k]).abs() <= 1e-9 * (1.0 + at.abs().min(1e6)), "node {k}: governing entry {}", m.node_entry[k]);
    }
    // the set's governing margin is the smallest of the rows, at the node and entry it names
    let g = m.governing.unwrap();
    let rows_min = m.rows.iter().filter_map(|r| r.min.map(|x| x.margin)).fold(f64::INFINITY, f64::min);
    assert_eq!(g.margin, rows_min);
    assert!((g.margin - margin_of(g.allowable, vms[g.entry][g.node])).abs() < 1e-12);
    assert_eq!(g.allowable, 50_000.0);
    assert_eq!(g.at, set.mesh().unwrap().nodes[g.node]);
    // the combination (1.5 pull + pressure) is the heaviest load here, so it must govern
    assert_eq!(g.entry, 3, "the combination carries the most stress");
    assert!(m.rows.iter().all(|r| r.min.is_some_and(|x| x.margin >= g.margin)));
    // the drawn field is capped, never above the cap
    assert!(m.field().iter().all(|v| *v <= MARGIN_SHOWN_MAX));
}

#[test]
fn a_missing_allowable_is_reported_missing_never_defaulted() {
    let mut p = plate();
    p.material.ftu = None;
    let set = run(&p);
    let why = set.margins(Strength::Ultimate, &[]).unwrap_err();
    assert!(why.contains(&p.material.name) && why.contains("Ftu") && why.contains("no margin"), "{why}");
    // the other checks still work
    assert!(set.margins(Strength::Yield, &[]).is_ok());
    p.material.yield_stress = None;
    let why = run(&p).margins(Strength::Yield, &[]).unwrap_err();
    assert!(why.contains("yield stress"), "{why}");
    p.material.yield_stress = Some(-5.0);
    let why = run(&p).margins(Strength::Yield, &[]).unwrap_err();
    assert!(why.contains("not a positive number"), "{why}");
    // bearing is not a field check and says where to look
    let why = set.margins(Strength::BearingUltimate, &[]).unwrap_err();
    assert!(why.contains("Plate Edge"), "{why}");
}

#[test]
fn the_ultimate_checks_read_the_principal_and_shear_stresses_of_the_nodal_state() {
    let set = run(&plate());
    let mesh_nodes = set.mesh().unwrap().nodes.len();
    let (tension, shear) = (set.margins(Strength::Ultimate, &[0]).unwrap(), set.margins(Strength::ShearUltimate, &[0]).unwrap());
    let (p1, p3) = (set.node_values(0, Field::MaxPrincipal).unwrap(), set.node_values(0, Field::MinPrincipal).unwrap());
    for k in 0..mesh_nodes {
        // tension only: a node with no tensile stress has no tensile demand
        assert_eq!(tension.node_margin[k], margin_of(70_000.0, p1[k]), "node {k}");
        assert!((shear.node_margin[k] - margin_of(40_000.0, 0.5 * (p1[k] - p3[k]))).abs() <= 1e-9 * (1.0 + shear.node_margin[k].abs().min(1e6)), "node {k}");
    }
    assert!(p1.iter().any(|v| *v <= 0.0) || tension.node_margin.iter().all(|m| m.is_finite()));
}

#[test]
fn an_unloaded_entry_has_no_minimum_and_does_not_govern() {
    let mut p = plate();
    p.add_case("Nothing");
    let last = p.cases.len() - 1;
    p.cases[last].set_factor(0, 0.0);
    p.cases[last].set_factor(1, 0.0);
    let set = run(&p);
    let m = set.margins(Strength::Yield, &[]).unwrap();
    let row = m.rows.iter().find(|r| r.name == "Nothing").unwrap();
    assert!(row.min.is_none(), "an unloaded result has no margin");
    assert!(m.governing.is_some_and(|g| g.entry != row.entry));
}

/// Two bars end to end under one pull: stiff (yield 50 000) on the left, soft (yield 30 000) on the right, stress 1000 x factor.
fn two_materials() -> Problem {
    let mut p = templates::templates()[0].1.clone();
    p.geometry = Geometry::Sketch {
        outer: Shape::Rect { x0: 0.0, y0: 0.0, x1: 6.0, y1: 2.0 },
        holes: Vec::new(),
        depth: 1.0,
        layers: 1,
        regions: vec![SketchRegion { outer: Shape::Rect { x0: 6.0, y0: 0.0, x1: 12.0, y1: 2.0 }, holes: Vec::new() }],
    };
    p.thickness = 1.0;
    let mat = |name: &str, e: f64, y: f64| MaterialSpec { name: name.into(), e, nu: 0.3, alpha: 0.0, yield_stress: Some(y), density: 0.0, plastic: false, hardening: 0.0, ftu: None, fsu: None, fbru: None };
    p.material = mat("stiff", 30.0e6, 50_000.0);
    p.region_materials = vec![Some(mat("soft", 10.0e6, 30_000.0))];
    p.supports = vec![Support::roller("left", 0), Support::Point { x: 0.0, y: 1.0, z: 0.0, ux: None, uy: Some(0.0), uz: None }];
    p.loads = vec![Load::Traction { edge: "r2/right".into(), tx: 1000.0, ty: 0.0, tz: 0.0 }];
    p.mesh.size = 0.4;
    p.mesh.hole_factor = 1.0;
    p.mesh.adapt_passes = 0;
    p.mesh.bond_regions = true;
    p.mesh.strategy = MeshStrategy::Unstructured;
    p.add_case("Light");
    p.add_case("Heavy");
    p.cases[2].set_factor(0, 2.0);
    p
}

#[test]
fn each_region_uses_its_own_allowable_and_a_shared_node_the_lower_one() {
    let p = two_materials();
    let set = run(&p);
    let m = set.margins(Strength::Yield, &[]).unwrap();
    let mesh = set.mesh().unwrap();
    // uniform tension, 1000 x factor: Heavy governs everywhere. Each node's margin is its own allowable over the solved von Mises of
    // Heavy (the stress is uniform only to the FE's end effects, so the closed form is a sanity band, not the proof).
    let heavy = set.node_values(2, Field::VonMises).unwrap();
    for (k, x) in mesh.nodes.iter().enumerate() {
        assert_eq!(m.node_entry[k], 2, "node {k}");
        let allowable = if x[0] < 6.0 - 1e-9 { 50_000.0 } else { 30_000.0 };
        let interface = (x[0] - 6.0).abs() < 1e-9;
        let want = margin_of(if interface { 30_000.0 } else { allowable }, heavy[k]);
        assert!((m.node_margin[k] - want).abs() <= 1e-9 * (1.0 + want), "node at x = {}: {} against {want}", x[0], m.node_margin[k]);
        assert_eq!(m.node_allowable[k], if interface { 30_000.0 } else { allowable }, "node at x = {}", x[0]);
        let closed = allowable / 2000.0 - 1.0;
        // (near the interface the two bars' different lateral contraction disturbs the stress: the band is for the middle of each bar)
        assert!((x[0] - 6.0).abs() < 2.5 || (want - closed).abs() < 0.05 * (1.0 + closed), "node at x = {}: {want} far from the uniform-stress {closed}", x[0]);
    }
    let g = m.governing.unwrap();
    // the lowest margin is the brute-force one, in the soft bar (its allowable) and from Heavy; the interface disturbs the stress so it sits there
    let lowest = (0..mesh.nodes.len()).map(|k| margin_of(m.node_allowable[k], heavy[k])).fold(f64::INFINITY, f64::min);
    assert!((g.margin - lowest).abs() <= 1e-9 * (1.0 + lowest), "{} against {lowest}", g.margin);
    assert_eq!(g.entry, 2);
    assert!(g.margin < 14.0 && g.at[0] >= 6.0 - 1e-9, "{g:?}");
    assert_eq!(g.allowable, 30_000.0);
    // the soft material lacks Ftu: the check names it, though the stiff one is fine
    let mut q = p.clone();
    q.material.ftu = Some(80_000.0);
    let why = run(&q).margins(Strength::Ultimate, &[]).unwrap_err();
    assert!(why.contains("soft"), "{why}");
}

#[test]
fn the_margin_is_a_ratio_of_stresses_so_a_stress_unit_changes_nothing_and_a_load_factor_k_gives_m_plus_one_over_k_minus_one() {
    let base = plate();
    let k = 3.5;
    // stress unit: loads and every strength times k (the stresses of this statically determined plate are independent of E)
    let mut unit = base.clone();
    unit.loads = base.loads.iter().map(|l| l.scaled(k)).collect();
    for f in [&mut unit.material.yield_stress, &mut unit.material.ftu, &mut unit.material.fsu] {
        *f = f.map(|v| v * k);
    }
    // loads only
    let mut heavy = base.clone();
    heavy.loads = base.loads.iter().map(|l| l.scaled(k)).collect();
    let (a, b, c) = (run(&base), run(&unit), run(&heavy));
    for s in Strength::FIELD_CHECKS {
        let (ma, mb, mc) = (a.margins(s, &[]).unwrap(), b.margins(s, &[]).unwrap(), c.margins(s, &[]).unwrap());
        for n in 0..ma.node_margin.len() {
            let (x, y, z) = (ma.node_margin[n], mb.node_margin[n], mc.node_margin[n]);
            if !x.is_finite() {
                assert!(!y.is_finite() && !z.is_finite(), "{s:?} node {n}: no demand stays no demand");
                continue;
            }
            // A demand of round-off size (a node in compression, a principal stress of 1e-12) has a margin of 1e15 that depends on
            // the round-off: past 1e6 only "far beyond any allowable" is meaningful.
            if x > 1e6 {
                assert!(y > 1e6 && z > 1e6, "{s:?} node {n}: {x} {y} {z}");
                continue;
            }
            let tol = 1e-8 * (1.0 + x.abs());
            assert!((x - y).abs() <= tol, "{s:?} node {n}: unit change moved the margin {x} to {y}");
            assert!(((x + 1.0) / k - 1.0 - z).abs() <= 1e-8 * (1.0 + z.abs()), "{s:?} node {n}: {z} against {}", (x + 1.0) / k - 1.0);
        }
        let (ga, gb) = (ma.governing.unwrap(), mb.governing.unwrap());
        assert_eq!((ga.entry, ga.node), (gb.entry, gb.node), "{s:?}: the same result governs at the same node");
    }
}
