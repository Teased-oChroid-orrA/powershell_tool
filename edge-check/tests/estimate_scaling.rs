//! Scale invariance of the shared estimate (`edge_check::estimate`, the Bushing window's cross-check): every length x `k`, every
//! stress, modulus, strength and pressure x `s`, the load x `k^2 s`: the margins are the same, the capacities x `k^2 s`, the
//! minimum edge distances x `k`. Measured (`docs/dimensionless-audit.md`): equal to 1e-9 (the minimum edge distance is a bisection
//! to 1e-9 of its bracket, 9e-8 at k = 1e-5) for k from 1e-5 to 1e3 and s from 0.01 to 7, with and without the contact FE.
//! (The contact FE's bare pin is steel (`PIN_E`): a change of stress scale other than 1 does not scale it, so the deep run varies
//! the length only.)

use edge_check::estimate::{estimate, BoreFit, EstimateInput, EstimateOptions, LoadCase};
use edge_check::runner::EdgeMin;
use edge_check::types::Strengths;
use mechanics_core::materials::get_material;

fn input(k: f64, s: f64, fit: BoreFit) -> EstimateInput {
    let a = 0.25 * k;
    let m = Strengths::from_material(get_material("al7075"));
    EstimateInput {
        bore_radius: a,
        edge: 4.0 * a,
        thickness: 0.25 * k,
        plane_angle_deg: 40.0,
        material: Strengths { e: m.e * s, sy: m.sy * s, fsu: m.fsu * s, ftu: m.ftu * s, fbru: m.fbru * s, fbru_e15: m.fbru_e15 * s, ..m },
        fit,
        load: LoadCase::PinTowardEdge { load: 1000.0 * k * k * s },
        fit_pressure: 8800.0 * s,
        fit_pressure_min: 6000.0 * s,
        fit_pressure_max: 11000.0 * s,
        legacy: None,
    }
}
fn nums(k: f64, s: f64, fit: BoreFit, deep: bool) -> Vec<(String, f64)> {
    let est = estimate(&input(k, s, fit), &EstimateOptions { strength_cv: Some(0.0), deep, ..Default::default() }).unwrap();
    let f = k * k * s;
    let mut v = Vec::new();
    for m in &est.report.models {
        if let Some(e) = &m.error {
            v.push((format!("{} error", m.id), e.len() as f64));
        }
        for (ti, t) in m.targets.iter().enumerate() {
            if let Some(t) = t {
                v.push((format!("{} t{} margin", m.id, ti), t.margin));
                v.push((format!("{} t{} margin_no_fit", m.id, ti), t.margin_no_fit));
                v.push((format!("{} t{} capacity", m.id, ti), t.capacity_lbf / f));
                v.push((format!("{} t{} capacity_no_fit", m.id, ti), t.capacity_no_fit_lbf / f));
                let e = match t.e_min { EdgeMin::Value(x) | EdgeMin::AtMost(x) | EdgeMin::Exceeds(x) => x / k, EdgeMin::NotSearched => -1.0 };
                v.push((format!("{} t{} e_min", m.id, ti), e));
            }
        }
    }
    v
}
fn check(fit: BoreFit, deep: bool, cases: &[(f64, f64)]) {
    let base = nums(1.0, 1.0, fit, deep);
    assert!(base.len() >= 20, "{} numbers", base.len());
    for &(k, s) in cases {
        let other = nums(k, s, fit, deep);
        assert_eq!(base.len(), other.len(), "({k}, {s}): the same models and targets");
        for ((name, a), (_, b)) in base.iter().zip(&other) {
            let ok = if a.is_finite() && b.is_finite() { (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1e-9) } else { a == b };
            assert!(ok, "({k}, {s}) {name}: {a:e} against {b:e}");
        }
    }
}

#[test]
fn the_stress_models_are_scale_free() {
    check(BoreFit::PressureOnly, false, &[(2.0, 3.0), (0.0254, 1.0 / 6.894757), (1.0e-3, 1.0), (1.0e3, 0.01), (1.0e-5, 7.0)]);
}

#[test]
fn the_contact_fe_of_a_bare_pin_is_scale_free_in_length() {
    check(BoreFit::Pin { friction: 0.0 }, true, &[(2.0, 1.0), (1.0e-3, 1.0), (1.0e3, 1.0), (1.0e-5, 1.0)]);
}
