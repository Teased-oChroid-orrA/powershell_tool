//! Combination ranges (pattern loading, #44 follow-up 7): a factor `lo..hi` stands for every loading between its ends.
//! The end patterns are checked against hand-written combinations to round-off, the envelope against factors sampled inside the
//! ranges (every sampled loading lies within it, the maximum of von Mises is reached at an end), and everything against scaling
//! of the loads.
use fea_problem::case_set::{solve_case_set, CaseSet, EntryKind};
use fea_problem::{cases::MAX_RANGED, templates, CaseCombination, Field, Load, Problem};

fn run(p: &Problem) -> CaseSet {
    solve_case_set(p, None, &|_, _, _| Ok(()), &|_| Ok(())).unwrap()
}

/// The plate with a hole, three cases: pull, pressure on top, a point load (cases 1, 2, 3; case 0 has everything).
fn plate() -> Problem {
    let mut p = templates::templates().remove(0).1;
    p.mesh.size = 1.0;
    p.mesh.adapt_passes = 0;
    p.loads.push(Load::Pressure { edge: "top".into(), p: 800.0 });
    p.loads.push(Load::Point { x: 12.0, y: 4.0, z: 0.0, fx: 0.0, fy: -300.0, fz: 0.0 });
    p.add_case("Pull");
    p.add_case("Pressure");
    p.add_case("Point");
    for (case, off) in [(1, [1, 2]), (2, [0, 2]), (3, [0, 1])] {
        for load in off {
            p.cases[case].set_factor(load, 0.0);
        }
    }
    p
}

/// `1.4 pull + (0..1.7) pressure`.
fn ranged() -> CaseCombination {
    let mut c = CaseCombination::new("1.4 D + (0..1.7) L");
    c.set_factor(1, 1.4);
    c.set_range(2, 0.0, 1.7);
    c
}

fn plain(terms: &[(usize, f64)]) -> CaseCombination {
    let mut c = CaseCombination::new("plain");
    for &(k, f) in terms {
        c.set_factor(k, f);
    }
    c
}

fn max_abs(v: &[f64]) -> f64 {
    v.iter().fold(0.0f64, |a, b| a.max(b.abs()))
}

#[test]
fn a_range_keeps_its_zero_end_and_a_plain_zero_still_removes_the_term() {
    let mut c = ranged();
    assert_eq!(c.terms, vec![(1, 1.4), (2, 0.0)], "the range 0..1.7 keeps its term");
    assert_eq!((c.factor(2), c.upper_factor(2), c.upper_factor(1)), (0.0, 1.7, 1.4));
    assert!(c.is_ranged());
    c.set_factor(2, 0.0);
    assert_eq!(c.terms, vec![(1, 1.4)], "a plain 0 removes the term and its range");
    assert!(!c.is_ranged());
    c.set_range(2, 0.5, 0.5);
    assert_eq!((c.terms.clone(), c.upper.is_empty()), (vec![(1, 1.4), (2, 0.5)], true), "lo == hi is one number");
}

#[test]
fn the_end_patterns_follow_the_bit_order_of_the_ranged_terms() {
    assert_eq!(plain(&[(1, 1.4), (2, 1.0)]).patterns().unwrap(), vec![(0, vec![(1, 1.4), (2, 1.0)])], "a plain combination is one pattern");
    assert_eq!(ranged().patterns().unwrap(), vec![(0, vec![(1, 1.4), (2, 0.0)]), (1, vec![(1, 1.4), (2, 1.7)])]);
    let mut two = CaseCombination::new("two");
    two.set_range(1, 0.0, 1.4);
    two.set_range(3, -1.0, 1.0);
    let p = two.patterns().unwrap();
    assert_eq!(p.len(), 4);
    assert_eq!(p[0].1, vec![(1, 0.0), (3, -1.0)]);
    assert_eq!(p[1].1, vec![(1, 1.4), (3, -1.0)], "bit 0 is the first ranged term");
    assert_eq!(p[2].1, vec![(1, 0.0), (3, 1.0)]);
    assert_eq!(p[3].1, vec![(1, 1.4), (3, 1.0)]);
}

#[test]
fn an_invalid_range_is_refused_with_the_reason_and_the_entry_has_no_result() {
    let mut backwards = CaseCombination::new("backwards");
    backwards.terms = vec![(1, 2.0)];
    backwards.upper = vec![(1, 1.0)];
    assert!(backwards.patterns().unwrap_err().contains("lower end below"));
    let mut nan = CaseCombination::new("nan");
    nan.terms = vec![(1, 0.0)];
    nan.upper = vec![(1, f64::NAN)];
    assert!(nan.patterns().is_err());
    let mut many = CaseCombination::new("many");
    for k in 0..=MAX_RANGED {
        many.set_range(k, 0.0, 1.0);
    }
    assert!(many.patterns().unwrap_err().contains("at most 6"));
    let mut p = plate();
    p.combinations.push(backwards);
    let set = run(&p);
    assert_eq!(set.entries.len(), 5);
    assert!(set.entries[4].data.as_ref().err().is_some_and(|e| e.contains("lower end below")));
}

#[test]
fn a_file_without_ranges_is_unchanged_and_one_with_ranges_round_trips() {
    let plain_text = serde_json::to_string(&plain(&[(1, 1.4)])).unwrap();
    assert!(!plain_text.contains("upper"), "{plain_text}");
    let old: CaseCombination = serde_json::from_str(r#"{"name":"old","terms":[[1,1.4],[2,0.5]]}"#).unwrap();
    assert!(!old.is_ranged() && old.terms == vec![(1, 1.4), (2, 0.5)]);
    let c = ranged();
    let back: CaseCombination = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    assert_eq!(back, c);
    // a whole model keeps its ranges
    let mut p = plate();
    p.combinations.push(c.clone());
    let q = Problem::from_json(&p.to_json().unwrap()).unwrap();
    assert_eq!(q.combinations, vec![c]);
}

#[test]
fn removing_a_case_renumbers_the_upper_ends_too() {
    let mut p = plate();
    p.combinations.push(ranged());
    p.remove_case(1);
    let c = &p.combinations[0];
    assert_eq!((c.terms.clone(), c.upper.clone()), (vec![(1, 0.0)], vec![(1, 1.7)]), "the pull term is gone, the pressure term moved up");
}

#[test]
fn each_end_pattern_equals_the_hand_written_combination_to_round_off() {
    let mut p = plate();
    p.combinations.push(ranged());
    let set = run(&p);
    assert_eq!(set.entries.len(), 4 + 2);
    assert!(set.entries[4..].iter().all(|e| e.kind == EntryKind::Combination(0)));
    assert_eq!(set.entries[4].name, "1.4 D + (0..1.7) L [1.4 Pull + 0 Pressure]");
    assert_eq!(set.entries[5].name, "1.4 D + (0..1.7) L [1.4 Pull + 1.7 Pressure]");
    assert_eq!(set.combination_entry(5).map(|e| (e.combo, e.mask, e.ranged)), Some((0, 1, true)));
    assert!(set.combination_entry(1).is_none(), "a case is no combination entry");
    let mut hand = plate();
    hand.combinations.push(plain(&[(1, 1.4)]));
    hand.combinations.push(plain(&[(1, 1.4), (2, 1.7)]));
    let want = run(&hand);
    for k in 0..2 {
        let (a, b) = (set.entries[4 + k].data.as_ref().unwrap(), want.entries[4 + k].data.as_ref().unwrap());
        let scale = max_abs(b.u()).max(1e-300);
        let du = a.u().iter().zip(b.u()).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
        assert!(du <= 1e-12 * scale, "pattern {k}: displacement differs by {du:e} of {scale:e}");
        let ds = a.nodal().iter().flatten().zip(b.nodal().iter().flatten()).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
        let ss = b.nodal().iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
        assert!(ds <= 1e-12 * ss, "pattern {k}: stress differs by {ds:e} of {ss:e}");
    }
    // recombining after a change of the range solves nothing and gives the same patterns
    let again = set.recombine(&p).unwrap();
    assert_eq!(again.entries.len(), 6);
    let mut changed = p.clone();
    changed.combinations[0].set_range(2, 0.0, 1.2);
    let r = set.recombine(&changed).unwrap();
    assert_eq!(r.entries.len(), 6);
    assert!(r.entries[5].name.contains("1.2 Pressure"), "{}", r.entries[5].name);
}

#[test]
fn every_loading_inside_the_ranges_lies_within_the_envelope_and_von_mises_peaks_at_an_end() {
    let mut p = plate();
    p.combinations.push({
        let mut c = CaseCombination::new("two ranges");
        c.set_range(1, 0.5, 1.4);
        c.set_range(2, -0.3, 1.7);
        c
    });
    let set = run(&p);
    assert_eq!(set.entries.len(), 4 + 4);
    let ends: Vec<usize> = (4..8).collect();
    for field in [Field::VonMises, Field::Sxx, Field::Syy, Field::Sxy, Field::Ux, Field::Uy, Field::MaxPrincipal, Field::MinPrincipal] {
        let env = set.envelope(field, &ends).unwrap();
        for (a, b) in [(0.5, -0.3), (1.4, 1.7), (0.95, 0.7), (0.7, 1.3), (1.1, -0.1), (0.5, 1.7), (1.4, -0.3)] {
            let s = set.superpose(&[(1, a), (2, b)]).unwrap();
            let v = s.node_values(field);
            let scale = max_abs(&env.node_max).max(max_abs(&env.node_min)).max(1e-300);
            // Linear fields are bounded on both sides by the end patterns; a convex one (von Mises, the larger principal stress) only
            // above (its minimum can lie between the ends), the smaller principal stress (concave) only below.
            let (above, below) = (field != Field::MinPrincipal, !matches!(field, Field::VonMises | Field::MaxPrincipal));
            for (k, x) in v.iter().enumerate() {
                assert!(!above || *x <= env.node_max[k] + 1e-9 * scale, "{field:?} node {k}: {x} above {} at ({a}, {b})", env.node_max[k]);
                assert!(!below || *x >= env.node_min[k] - 1e-9 * scale, "{field:?} node {k}: {x} below {} at ({a}, {b})", env.node_min[k]);
            }
        }
    }
    // the maximum of von Mises is at an end: an interior loading never exceeds it, an end reaches it
    let env = set.envelope(Field::VonMises, &ends).unwrap();
    let interior = set.superpose(&[(1, 0.95), (2, 0.7)]).unwrap().node_values(Field::VonMises);
    assert!(interior.iter().zip(&env.node_max).all(|(a, m)| a <= m), "an interior loading exceeds the end patterns' maximum");
    assert!(env.node_max.iter().zip(&env.node_max_entry).all(|(m, e)| set.node_values(*e, Field::VonMises).unwrap().iter().any(|v| v == m)));
}

#[test]
fn the_envelope_over_a_range_scales_with_the_loads_and_is_independent_of_their_size() {
    let mut base = plate();
    base.combinations.push(ranged());
    let reference = run(&base);
    let ends = [4usize, 5];
    let env = reference.envelope(Field::VonMises, &ends).unwrap();
    for s in [1e-6, 1e6] {
        let mut q = base.clone();
        q.loads = q.loads.iter().map(|l| l.scaled(s)).collect();
        let set = run(&q);
        let e = set.envelope(Field::VonMises, &ends).unwrap();
        assert_eq!(e.node_max_entry, env.node_max_entry, "the governing end pattern does not depend on the load size ({s:e})");
        let scale = max_abs(&env.node_max) * s;
        for (a, b) in e.node_max.iter().zip(&env.node_max) {
            assert!((a - b * s).abs() <= 1e-9 * scale, "{a:e} against {:e}", b * s);
        }
        for (a, b) in e.node_min.iter().zip(&env.node_min) {
            assert!((a - b * s).abs() <= 1e-9 * scale, "{a:e} against {:e}", b * s);
        }
    }
}

#[test]
fn a_combination_that_needs_its_own_solve_solves_each_end_pattern() {
    // an elastic-plastic material is not superposed: every end pattern is solved as a load case of its own
    let mut p = plate();
    p.material.plastic = true;
    p.material.yield_stress = Some(1.0e12);
    p.combinations.push(ranged());
    let set = run(&p);
    assert_eq!(set.entries.len(), 6);
    for e in &set.entries[4..] {
        assert!(e.data.as_ref().unwrap().solved().is_some(), "'{}' is solved, not added up", e.name);
    }
    // with a yield stress far above the stresses the solve is the elastic one: equal to the superposition of the elastic cases
    let mut elastic = plate();
    elastic.combinations.push(ranged());
    let want = run(&elastic);
    let (a, b) = (set.entries[5].data.as_ref().unwrap(), want.entries[5].data.as_ref().unwrap());
    let scale = max_abs(b.u());
    let du = a.u().iter().zip(b.u()).map(|(x, y)| (x - y).abs()).fold(0.0, f64::max);
    assert!(du <= 1e-6 * scale, "{du:e} of {scale:e}");
}
