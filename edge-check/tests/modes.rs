//! The per-mode allowables of `edge_check::modes`: every closed form against its hand calculation, the fit pressure against
//! Lamé, and the rows that must say why they have no number.

use edge_check::modes::{analyse, fit_pressure, Group, ModesInput, ModesResult, PinSpec};
use edge_check::types::Strengths;
use mechanics_core::materials::get_material;

const D: f64 = 0.25;

fn plate() -> Strengths {
    Strengths::from_material(get_material("al7075"))
}

fn pin(delta: f64) -> PinSpec {
    PinSpec { dia: D + delta, e: 29.0e6, nu: 0.30, ftu: 160_000.0, fsu: 95_000.0, fty: Some(140_000.0), fbru: Some(240_000.0), planes: 2, span: 0.5 }
}

fn input(edge_over_d: f64, delta: f64) -> ModesInput {
    let mut plate = plate();
    plate.fbru_e15 = 100_000.0;
    ModesInput { bore_dia: D, edge: edge_over_d * D, thickness: 0.125, plate, fbry: 90_000.0, fbry_e15: 70_000.0, pin: pin(delta), delta, custom_pressure: None, friction: 0.0, plane_angle_deg: 40.0, deep: false }
}

fn row<'a>(r: &'a ModesResult, id: &str) -> &'a edge_check::modes::ModeRow {
    r.rows.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("no row {id}"))
}

fn close(a: f64, b: f64) {
    assert!((a / b - 1.0).abs() < 1e-9, "{a} vs {b}");
}

#[test]
fn bearing_rows_follow_the_tabulated_edge_ratio_rule() {
    let i = input(2.0, 0.0);
    let r = analyse(&i).unwrap();
    close(row(&r, "bearing_onset").handbook.unwrap(), 90_000.0 * D * 0.125);
    close(row(&r, "bearing_ultimate").handbook.unwrap(), i.plate.fbru * D * 0.125);
    // Halfway between 1.5 and 2.0 the value is the mean of the two table points.
    let r = analyse(&input(1.75, 0.0)).unwrap();
    close(row(&r, "bearing_onset").handbook.unwrap(), 0.5 * (90_000.0 + 70_000.0) * D * 0.125);
    // Below e/D 1.5 the tables do not reach: a reason, no number.
    let r = analyse(&input(1.3, 0.0)).unwrap();
    let b = row(&r, "bearing_onset");
    assert!(b.handbook.is_none() && b.why.as_deref().unwrap().contains("tables stop at e/D 1.5"));
}

#[test]
fn no_tabulated_fbry_gives_a_reason_not_a_guess() {
    let mut i = input(2.0, 0.0);
    i.fbry = 0.0;
    i.fbry_e15 = 0.0;
    let r = analyse(&i).unwrap();
    let b = row(&r, "bearing_onset");
    assert!(b.handbook.is_none() && b.why.as_deref().unwrap().contains("Fbry"));
}

#[test]
fn shear_out_is_the_two_plane_rule_charged_with_the_fit_pressure() {
    let i = input(2.0, 0.0);
    let r = analyse(&i).unwrap();
    let th = 40f64.to_radians();
    let expect = 2.0 * i.plate.fsu * 0.125 * (i.edge - 0.5 * D * th.cos());
    close(row(&r, "shear_out").handbook.unwrap(), expect);
    // A press fit consumes p D t of it (the same strip equilibrium `AllowableModel` uses).
    let fit = input(2.0, 0.0008);
    let p = fit_pressure(D, 0.0008, &fit.plate, &fit.pin);
    let r = analyse(&fit).unwrap();
    close(r.fit_pressure, p);
    close(row(&r, "shear_out").handbook.unwrap(), expect - p * D * 0.125);
}

#[test]
fn fit_pressure_is_lame_for_a_solid_pin_and_zero_without_interference() {
    let (pl, pn) = (plate(), pin(0.001));
    let p = fit_pressure(D, 0.001, &pl, &pn);
    // Radial displacement of the bore wall plus the pin's: (delta / 2) = p a [(1 + nu_plate) / E_plate + (1 - nu_pin) / E_pin].
    let a = 0.5 * D;
    close(0.5 * 0.001, p * a * ((1.0 + pl.nu) / pl.e + (1.0 - pn.nu) / pn.e));
    assert!(p > 0.0);
    assert_eq!(fit_pressure(D, 0.0, &pl, &pn), 0.0);
    assert_eq!(fit_pressure(D, -0.001, &pl, &pn), 0.0, "a clearance has no pressure");
    // A stiffer pin raises the pressure for the same interference.
    let mut soft = pn;
    soft.e = 10.0e6;
    assert!(fit_pressure(D, 0.001, &pl, &soft) < p);
}

#[test]
fn pin_rows_are_closed_forms_and_say_what_is_missing() {
    let i = input(2.0, 0.0);
    let r = analyse(&i).unwrap();
    close(row(&r, "pin_shear").handbook.unwrap(), 2.0 * 95_000.0 * std::f64::consts::PI * D * D / 4.0);
    close(row(&r, "pin_bearing").handbook.unwrap(), 240_000.0 * D * 0.125);
    // Double shear: M = P L / 8 against Fty pi D^3 / 32.
    close(row(&r, "pin_bending").handbook.unwrap(), 140_000.0 * std::f64::consts::PI * D.powi(3) / 32.0 / (0.5 / 8.0));
    for id in ["pin_shear", "pin_bearing", "pin_bending"] {
        assert_eq!(row(&r, id).group, Group::Pin);
    }
    // A bolt's specification gives no yield or bearing strength: those rows are unavailable, not invented.
    let mut bolt = input(2.0, 0.0);
    bolt.pin.fty = None;
    bolt.pin.fbru = None;
    let r = analyse(&bolt).unwrap();
    assert!(row(&r, "pin_bearing").handbook.is_none() && row(&r, "pin_bearing").why.is_some());
    assert!(row(&r, "pin_bending").handbook.is_none() && row(&r, "pin_bending").why.is_some());
    assert!(row(&r, "pin_shear").handbook.is_some());
    // Single shear carries half the planes.
    let mut single = input(2.0, 0.0);
    single.pin.planes = 1;
    let r1 = analyse(&single).unwrap();
    close(row(&r1, "pin_shear").handbook.unwrap(), 0.5 * row(&r, "pin_shear").handbook.unwrap());
}

#[test]
fn the_elastic_field_gives_shear_out_tear_out_and_first_yield_and_the_lowest_row_governs() {
    let r = analyse(&input(2.0, 0.0)).unwrap();
    let so = row(&r, "shear_out");
    // The elastic mean-shear criterion and the classical planes agree to within the idealisation (both are the
    // Fsu limit of the same strip), so neither is wildly off the other.
    let (h, e) = (so.handbook.unwrap(), so.elastic.unwrap());
    assert!((e / h - 1.0).abs() < 0.5, "handbook {h:.0} vs elastic {e:.0}");
    assert!(row(&r, "first_yield").elastic.unwrap() > 0.0);
    assert!(row(&r, "tear_out").elastic.is_some());
    let g = r.governing.expect("a governing row");
    let lowest = r.rows.iter().filter(|x| x.governs).filter_map(|x| x.lowest()).filter(|v| v.is_finite()).fold(f64::INFINITY, f64::min);
    close(r.rows[g].lowest().unwrap(), lowest);
    assert!(r.rows[g].governs, "informational rows never govern");
}

/// The shear-out row's elastic column is the plane of least capacity found on the field, never above the handbook-angle
/// planes evaluated on the same field, and the result carries the angles it picked; an interference fit lowers it.
#[test]
fn the_shear_out_elastic_column_is_the_derived_plane() {
    let r = analyse(&input(2.0, 0.0)).unwrap();
    let scan = r.shear_scan.as_ref().expect("a scan");
    close(row(&r, "shear_out").elastic.unwrap(), scan.best.capacity);
    assert!(scan.best.capacity <= scan.classical.capacity && scan.best.capacity <= scan.tangent.capacity);
    assert_eq!(scan.classical.start_deg, 40.0);
    assert!((30.0..=80.0).contains(&scan.best.start_deg) && scan.best.length > 0.0, "{:?}", scan.best);
    let fit = analyse(&input(2.0, 0.003)).unwrap();
    assert!(fit.shear_scan.unwrap().best.capacity < scan.best.capacity);
}

#[test]
fn the_contact_fe_adds_collapse_and_first_yield_when_asked() {
    let mut i = input(2.0, 0.0);
    i.deep = true;
    let r = analyse(&i).unwrap();
    let c = row(&r, "collapse");
    assert!(c.contact.is_some() && c.why.is_none());
    let fy = row(&r, "first_yield");
    assert!(fy.contact.unwrap() <= c.contact.unwrap(), "first yield comes before collapse");
    // Without the FE the collapse row says how to get it.
    let r = analyse(&input(2.0, 0.0)).unwrap();
    assert!(row(&r, "collapse").contact.is_none() && row(&r, "collapse").why.is_some());
}

#[test]
fn an_interference_pin_lowers_shear_out_and_a_clearance_does_not() {
    let clr = analyse(&input(2.0, -0.001)).unwrap();
    let line = analyse(&input(2.0, 0.0)).unwrap();
    let prs = analyse(&input(2.0, 0.001)).unwrap();
    close(row(&clr, "shear_out").handbook.unwrap(), row(&line, "shear_out").handbook.unwrap());
    assert!(row(&prs, "shear_out").handbook.unwrap() < row(&line, "shear_out").handbook.unwrap());
    assert!(prs.fit_pressure > 0.0 && clr.fit_pressure == 0.0);
}

#[test]
fn bad_inputs_are_refused() {
    let mut i = input(2.0, 0.0);
    i.edge = 0.5 * D;
    assert!(analyse(&i).unwrap_err().contains("edge distance"));
    let mut i = input(2.0, 0.0);
    i.pin.dia = D + 0.01;
    assert!(analyse(&i).unwrap_err().contains("pin diameter"));
    let mut i = input(2.0, 0.0);
    i.pin.planes = 3;
    assert!(analyse(&i).is_err());
    let mut i = input(2.0, 0.0);
    i.thickness = f64::NAN;
    assert!(analyse(&i).is_err());
}

// ---- dimensionless solve: the units of a case do not matter ----------------------------------------------------------------

/// Every length of the case times `s` (the pressure, strengths and moduli are untouched).
fn lengths(i: &ModesInput, s: f64) -> ModesInput {
    ModesInput { bore_dia: i.bore_dia * s, edge: i.edge * s, thickness: i.thickness * s, pin: PinSpec { dia: i.pin.dia * s, span: i.pin.span * s, ..i.pin }, delta: i.delta * s, ..i.clone() }
}

/// Every modulus, strength and pressure of the case times `s` (the lengths are untouched).
fn stiffness(i: &ModesInput, s: f64) -> ModesInput {
    let p = i.plate;
    let plate = Strengths { e: p.e * s, sy: p.sy * s, fsu: p.fsu * s, ftu: p.ftu * s, fbru: p.fbru * s, fbru_e15: p.fbru_e15 * s, ..p };
    let pin = PinSpec { e: i.pin.e * s, ftu: i.pin.ftu * s, fsu: i.pin.fsu * s, fty: i.pin.fty.map(|v| v * s), fbru: i.pin.fbru.map(|v| v * s), ..i.pin };
    ModesInput { plate, fbry: i.fbry * s, fbry_e15: i.fbry_e15 * s, pin, custom_pressure: i.custom_pressure.map(|v| v * s), ..i.clone() }
}

/// Rows of `b` against `a`: loads times `load`, pressures times `pressure`, planes' lengths times `len`, angles unchanged.
fn compare(a: &ModesResult, b: &ModesResult, load: f64, pressure: f64, len: f64) {
    assert_eq!(a.rows.len(), b.rows.len());
    assert_eq!(a.governing, b.governing);
    for (x, y) in a.rows.iter().zip(&b.rows) {
        assert_eq!((x.id, x.why.is_some()), (y.id, y.why.is_some()));
        for (u, v, col) in [(x.handbook, y.handbook, "handbook"), (x.elastic, y.elastic, "elastic"), (x.contact, y.contact, "contact")] {
            match (u, v) {
                (Some(u), Some(v)) => assert!((v / (load * u) - 1.0).abs() < 1e-9, "{} {col}: {u} x {load} should be {v}", x.id),
                (None, None) => {}
                other => panic!("{} {col}: {other:?}", x.id),
            }
        }
    }
    if a.fit_pressure == 0.0 {
        assert_eq!(b.fit_pressure, 0.0);
    } else {
        close(b.fit_pressure, pressure * a.fit_pressure);
    }
    let (sa, sb) = (a.shear_scan.as_ref().unwrap(), b.shear_scan.as_ref().unwrap());
    for (p, q) in [(&sa.best, &sb.best), (&sa.classical, &sb.classical), (&sa.tangent, &sb.tangent)] {
        assert!((p.start_deg - q.start_deg).abs() < 1e-9 && (p.incline_deg - q.incline_deg).abs() < 1e-9, "{p:?} vs {q:?}");
        close(q.length, len * p.length);
        close(q.capacity, load * p.capacity);
    }
}

/// A case with a fit, friction, a bearing table and a pin: every column of every row.
fn scaled_case() -> ModesInput {
    ModesInput { friction: 0.12, ..input(1.75, 0.0008) }
}

#[test]
fn all_lengths_times_two_give_every_load_times_four() {
    let i = scaled_case();
    let (a, b) = (analyse(&i).unwrap(), analyse(&lengths(&i, 2.0)).unwrap());
    compare(&a, &b, 4.0, 1.0, 2.0);
}

#[test]
fn all_moduli_and_strengths_times_two_give_every_load_and_the_pressure_times_two() {
    let i = scaled_case();
    let (a, b) = (analyse(&i).unwrap(), analyse(&stiffness(&i, 2.0)).unwrap());
    compare(&a, &b, 2.0, 2.0, 1.0);
}

#[test]
fn a_custom_pressure_scales_with_the_stresses_and_a_line_to_line_fit_with_both() {
    let i = ModesInput { custom_pressure: Some(6000.0), pin: pin(0.0), delta: 0.0, ..input(2.0, 0.0) };
    let (a, b) = (analyse(&i).unwrap(), analyse(&stiffness(&i, 3.0)).unwrap());
    compare(&a, &b, 3.0, 3.0, 1.0);
    let j = input(2.0, 0.0);
    let (a, b) = (analyse(&j).unwrap(), analyse(&stiffness(&lengths(&j, 25.4), 6.894757e-3)).unwrap());
    compare(&a, &b, 25.4 * 25.4 * 6.894757e-3, 6.894757e-3, 25.4);
}

/// The contact FE column too (the one with a plastic collapse, about 3 s): lengths x 2, moduli x 2.
#[test]
fn the_contact_fe_columns_scale_with_the_units_too() {
    let i = ModesInput { deep: true, ..scaled_case() };
    let a = analyse(&i).unwrap();
    assert!(a.rows.iter().any(|r| r.id == "collapse" && r.contact.is_some()), "the contact FE ran");
    compare(&a, &analyse(&lengths(&i, 2.0)).unwrap(), 4.0, 1.0, 2.0);
    compare(&a, &analyse(&stiffness(&i, 2.0)).unwrap(), 2.0, 2.0, 1.0);
}

/// The pin of the case is the pin of the contact FE, line to line as well as with an interference: a softer pin gives a
/// different (more compliant) collapse load than steel. (The line-to-line fit once took the validation steel whatever the pin.)
#[test]
fn the_contact_fe_uses_the_chosen_pin_in_a_line_to_line_hole() {
    let steel = ModesInput { deep: true, ..input(2.0, 0.0) };
    let soft = ModesInput { pin: PinSpec { e: 0.5e6, ..steel.pin }, ..steel.clone() };
    let (a, b) = (analyse(&steel).unwrap(), analyse(&soft).unwrap());
    let collapse = |r: &ModesResult| row(r, "collapse").contact.unwrap();
    assert!(collapse(&a) != collapse(&b), "a pin of modulus 0.5e6 psi is not the validation steel: {} vs {}", collapse(&a), collapse(&b));
}
