//! The dimensionless wrapper around [`crate::solve::compute`]. The physics in `solve.rs` runs on a unit problem: every
//! length is divided by the nominal bore diameter and every stress, modulus and strength by the housing modulus, so the
//! bore is 1 and the housing modulus is 1 and every absolute floor and tolerance in the solve is a fraction of the bore
//! (a `1e-6 in^2` area floor once changed the answer for a 0.05 mm bore). Results are multiplied back to inch / psi / lbf
//! only here, at the edge of the crate. Margins, ratios, angles, factors and flags are dimensionless and pass through.
//!
//! The `*_ksi` fields of a [`Material`] in the unit problem hold `stress / E_housing[psi]` (the solver multiplies them by
//! 1000 to get its stress, so that product is stress over the housing modulus); the housing modulus itself becomes 1/1000.
//! A case whose scale cannot be formed (a zero or negative bore or modulus) is solved unscaled, exactly as before.

use crate::countersink::CsCorner;
use crate::solve::{BushingInputs, BushingOutput, RangedValue};
use crate::tolerance::{BoreCapability, EnforcementPolicy, ToleranceRange};
use mechanics_core::lame::LameSample;
use mechanics_core::materials::Material;
use mechanics_core::scale::Scale;

/// The scale of `input`: its nominal bore diameter and its housing modulus in psi.
pub(crate) fn scale_of(input: &BushingInputs) -> Result<Scale, String> {
    Scale::new(input.bore_dia, input.mat_housing.e_ksi * 1000.0)
}

fn material(m: &Material, stress: f64) -> Material {
    Material { e_ksi: m.e_ksi / stress, sy_ksi: m.sy_ksi / stress, fbru_ksi: m.fbru_ksi / stress, fbru_e15_ksi: m.fbru_e15_ksi / stress, fsu_ksi: m.fsu_ksi / stress, ftu_ksi: m.ftu_ksi / stress, ..*m }
}

/// `input` in units of the bore diameter and the housing modulus. The default edge load (1000 lbf) is applied here, in lbf,
/// before it is scaled.
pub(crate) fn nondimensional(input: &BushingInputs, sc: Scale) -> BushingInputs {
    let l = |v: f64| v / sc.len;
    let load = input.load.filter(|v| v.is_finite()).unwrap_or(1000.0);
    BushingInputs {
        bore_dia: l(input.bore_dia),
        bore_tol_plus: l(input.bore_tol_plus),
        bore_tol_minus: l(input.bore_tol_minus),
        id_bushing: l(input.id_bushing),
        interference: l(input.interference),
        interference_tol_plus: l(input.interference_tol_plus),
        interference_tol_minus: l(input.interference_tol_minus),
        housing_len: l(input.housing_len),
        housing_width: l(input.housing_width),
        edge_dist: l(input.edge_dist),
        mat_housing: material(&input.mat_housing, sc.stress),
        mat_bushing: material(&input.mat_bushing, sc.stress),
        min_wall_straight: l(input.min_wall_straight),
        load: Some(load / sc.force()),
        flange_od: l(input.flange_od),
        flange_thk: l(input.flange_thk),
        min_wall_neck: l(input.min_wall_neck),
        cs_dia: l(input.cs_dia),
        cs_depth: l(input.cs_depth),
        cs_dia_tol_plus: l(input.cs_dia_tol_plus),
        cs_dia_tol_minus: l(input.cs_dia_tol_minus),
        cs_depth_tol_plus: l(input.cs_depth_tol_plus),
        cs_depth_tol_minus: l(input.cs_depth_tol_minus),
        ext_cs_dia: l(input.ext_cs_dia),
        ext_cs_depth: l(input.ext_cs_depth),
        ext_cs_dia_tol_plus: l(input.ext_cs_dia_tol_plus),
        ext_cs_dia_tol_minus: l(input.ext_cs_dia_tol_minus),
        ext_cs_depth_tol_plus: l(input.ext_cs_depth_tol_plus),
        ext_cs_depth_tol_minus: l(input.ext_cs_depth_tol_minus),
        enforcement: EnforcementPolicy { max_bore_nominal_shift: l(input.enforcement.max_bore_nominal_shift), ..input.enforcement },
        bore_capability: input.bore_capability.map(|c| BoreCapability { min_achievable_tol_width: c.min_achievable_tol_width.map(l) }),
        ..input.clone()
    }
}

fn tol(t: ToleranceRange, k: f64) -> ToleranceRange {
    ToleranceRange { lower: t.lower * k, upper: t.upper * k, nominal: t.nominal * k, tol_plus: t.tol_plus * k, tol_minus: t.tol_minus * k, ..t }
}

fn corner(c: CsCorner, len: f64) -> CsCorner {
    CsCorner { dia: c.dia * len, depth: c.depth * len, ..c }
}

fn ranged(r: RangedValue, k: f64) -> RangedValue {
    RangedValue { nominal: r.nominal * k, min: r.min * k, max: r.max * k }
}

fn field(v: Vec<LameSample>, sc: Scale) -> Vec<LameSample> {
    v.into_iter().map(|s| LameSample { r: s.r * sc.len, sigma_r: s.sigma_r * sc.stress, sigma_theta: s.sigma_theta * sc.stress, sigma_axial: s.sigma_axial * sc.stress }).collect()
}

/// The result of the unit problem in inch / psi / lbf.
pub(crate) fn dimensional(o: BushingOutput, sc: Scale) -> BushingOutput {
    let (len, stress, force, compliance) = (sc.len, sc.stress, sc.force(), sc.compliance());
    BushingOutput {
        od_installed: o.od_installed * len,
        wall_straight: o.wall_straight * len,
        wall_neck: o.wall_neck * len,
        wall_neck_nominal: o.wall_neck_nominal * len,
        cs_solved_id: o.cs_solved_id.map(|c| corner(c, len)),
        cs_solved_od: o.cs_solved_od.map(|c| corner(c, len)),
        delta_thermal: o.delta_thermal * len,
        delta_user: o.delta_user * len,
        delta_total: o.delta_total * len,
        pressure: o.pressure * stress,
        effective_od_housing: o.effective_od_housing * len,
        d_equivalent: o.d_equivalent * len,
        term_b: o.term_b * compliance,
        term_h: o.term_h * compliance,
        stress_hoop_housing: o.stress_hoop_housing * stress,
        stress_hoop_bushing: o.stress_hoop_bushing * stress,
        stress_axial_housing: o.stress_axial_housing * stress,
        stress_axial_bushing: o.stress_axial_bushing * stress,
        bushing_stress_field: field(o.bushing_stress_field, sc),
        housing_stress_field: field(o.housing_stress_field, sc),
        install_force: o.install_force * force,
        retained_install_force: o.retained_install_force * force,
        t_eff_seq: o.t_eff_seq * len,
        wall_straight_range: ranged(o.wall_straight_range, len),
        pressure_range: ranged(o.pressure_range, stress),
        stress_hoop_housing_range: ranged(o.stress_hoop_housing_range, stress),
        stress_hoop_bushing_range: ranged(o.stress_hoop_bushing_range, stress),
        install_force_range: ranged(o.install_force_range, force),
        retained_install_force_range: ranged(o.retained_install_force_range, force),
        bore_tol: tol(o.bore_tol, len),
        interference_tol: tol(o.interference_tol, len),
        od_tol: tol(o.od_tol, len),
        achieved_interference_tol: tol(o.achieved_interference_tol, len),
        cs_internal_dia_tol: o.cs_internal_dia_tol.map(|t| tol(t, len)),
        cs_internal_depth_tol: o.cs_internal_depth_tol.map(|t| tol(t, len)),
        cs_external_dia_tol: o.cs_external_dia_tol.map(|t| tol(t, len)),
        cs_external_depth_tol: o.cs_external_depth_tol.map(|t| tol(t, len)),
        assembly_thermal_delta: o.assembly_thermal_delta * len,
        install_delta: o.install_delta * len,
        install_pressure: o.install_pressure * stress,
        // Dimensionless or not a physical quantity: the factors psi / lambda, the margins and ratios, the angle tolerances,
        // the flags, the status and the notes (`tolerance_notes` are formatted in inches inside the solve).
        ..o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::countersink::CsMode;
    use crate::geometry::{BushingType, IdType};
    use crate::solve::{compute, compute_core, EndConstraint};
    use mechanics_core::materials::get_material;

    fn straight() -> BushingInputs {
        BushingInputs {
            bore_dia: 0.5,
            bore_tol_plus: 0.0002,
            bore_tol_minus: 0.0002,
            id_bushing: 0.375,
            interference: 0.0015,
            interference_tol_plus: 0.0005,
            interference_tol_minus: 0.0005,
            housing_len: 0.5,
            housing_width: 1.5,
            edge_dist: 0.75,
            mat_housing: *get_material("al7075"),
            mat_bushing: *get_material("bronze"),
            friction: Some(0.15),
            d_t: 30.0,
            end_constraint: EndConstraint::BothEnds,
            min_wall_straight: 0.05,
            min_wall_neck: 0.04,
            load: Some(1000.0),
            ..Default::default()
        }
    }

    fn countersunk() -> BushingInputs {
        BushingInputs {
            bushing_type: BushingType::Countersink,
            id_type: IdType::Countersink,
            flange_od: 0.75,
            flange_thk: 0.063,
            cs_mode: CsMode::DepthAngle,
            cs_dia: 0.5,
            cs_depth: 0.08,
            cs_angle: 100.0,
            cs_dia_tol_plus: 0.002,
            cs_depth_tol_plus: 0.005,
            cs_angle_tol_plus: 1.0,
            cs_angle_tol_minus: 1.0,
            ext_cs_mode: CsMode::DiaDepth,
            ext_cs_dia: 0.6,
            ext_cs_depth: 0.06,
            ext_cs_angle: 100.0,
            ext_cs_dia_tol_plus: 0.002,
            ext_cs_depth_tol_plus: 0.005,
            assembly_housing_temperature: Some(250.0),
            assembly_bushing_temperature: Some(-100.0),
            ..straight()
        }
    }

    /// A band too wide for the target with an enforcement policy that is blocked by the capability floor (the one note that
    /// quotes lengths), one that tightens the bore, and a custom housing without a bearing strength.
    fn enforced(blocked: bool) -> BushingInputs {
        let mut m = *get_material("steel");
        m.fbru_ksi = 0.0;
        BushingInputs {
            bore_tol_plus: 0.003,
            bore_tol_minus: 0.001,
            interference_tol_plus: 0.0004,
            interference_tol_minus: 0.0004,
            enforcement: EnforcementPolicy { enabled: true, lock_bore: false, preserve_bore_nominal: false, allow_bore_nominal_shift: true, max_bore_nominal_shift: 0.0005 },
            bore_capability: Some(BoreCapability { min_achievable_tol_width: Some(if blocked { 0.002 } else { 0.0 }) }),
            mat_housing: m,
            ..straight()
        }
    }

    fn scaled(i: &BushingInputs, k: f64, s: f64) -> BushingInputs {
        let m = |m: &Material| Material { e_ksi: m.e_ksi * s, sy_ksi: m.sy_ksi * s, fbru_ksi: m.fbru_ksi * s, fbru_e15_ksi: m.fbru_e15_ksi * s, fsu_ksi: m.fsu_ksi * s, ftu_ksi: m.ftu_ksi * s, ..*m };
        let l = |v: f64| v * k;
        BushingInputs {
            bore_dia: l(i.bore_dia),
            bore_tol_plus: l(i.bore_tol_plus),
            bore_tol_minus: l(i.bore_tol_minus),
            id_bushing: l(i.id_bushing),
            interference: l(i.interference),
            interference_tol_plus: l(i.interference_tol_plus),
            interference_tol_minus: l(i.interference_tol_minus),
            housing_len: l(i.housing_len),
            housing_width: l(i.housing_width),
            edge_dist: l(i.edge_dist),
            mat_housing: m(&i.mat_housing),
            mat_bushing: m(&i.mat_bushing),
            min_wall_straight: l(i.min_wall_straight),
            min_wall_neck: l(i.min_wall_neck),
            load: i.load.map(|v| v * k * k * s),
            flange_od: l(i.flange_od),
            flange_thk: l(i.flange_thk),
            cs_dia: l(i.cs_dia),
            cs_depth: l(i.cs_depth),
            cs_dia_tol_plus: l(i.cs_dia_tol_plus),
            cs_depth_tol_plus: l(i.cs_depth_tol_plus),
            ext_cs_dia: l(i.ext_cs_dia),
            ext_cs_depth: l(i.ext_cs_depth),
            ext_cs_dia_tol_plus: l(i.ext_cs_dia_tol_plus),
            ext_cs_depth_tol_plus: l(i.ext_cs_depth_tol_plus),
            enforcement: EnforcementPolicy { max_bore_nominal_shift: l(i.enforcement.max_bore_nominal_shift), ..i.enforcement },
            bore_capability: i.bore_capability.map(|c| BoreCapability { min_achievable_tol_width: c.min_achievable_tol_width.map(l) }),
            ..i.clone()
        }
    }

    /// Debug text with its numbers lifted out: the words (names, statuses, `inf`, `NaN`, notes) must be equal and the numbers
    /// close.
    fn skeleton(o: &BushingOutput) -> (String, Vec<f64>) {
        let text = format!("{o:?}");
        let (mut shape, mut nums) = (String::new(), Vec::new());
        let b: Vec<char> = text.chars().collect();
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            let start = c.is_ascii_digit() || (c == '-' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()));
            let prev_word = i > 0 && (b[i - 1].is_alphanumeric() || b[i - 1] == '_');
            if start && !prev_word {
                let mut j = i + 1;
                while j < b.len() && (b[j].is_ascii_digit() || matches!(b[j], '.' | 'e' | 'E') || (matches!(b[j], '+' | '-') && matches!(b[j - 1], 'e' | 'E'))) {
                    j += 1;
                }
                nums.push(b[i..j].iter().collect::<String>().parse::<f64>().expect("a number"));
                shape.push('#');
                i = j;
            } else {
                shape.push(c);
                i += 1;
            }
        }
        (shape, nums)
    }

    /// The wrapper against the old solve (the same physics on the inputs as entered): every field of the output, inch / psi /
    /// lbf, to round-off over straight, countersunk / flanged / assembly-assisted and enforced cases, and a case with no
    /// scale at all.
    #[test]
    fn the_wrapper_reproduces_the_unscaled_solve_field_for_field() {
        let mut zero_bore = straight();
        zero_bore.bore_dia = 0.0;
        for (name, i) in [("straight", straight()), ("countersunk", countersunk()), ("enforced and tightened", enforced(false)), ("enforced and blocked", enforced(true)), ("no bore", zero_bore)] {
            let (new, old) = (skeleton(&compute(&i)), skeleton(&compute_core(&i, 1.0)));
            assert_eq!(new.0, old.0, "{name}: words differ");
            assert_eq!(new.1.len(), old.1.len(), "{name}");
            // Round-off relative to the largest number of the result (a boundary stress that cancels to ~1e-12 psi
            // against hoop stresses of 1e4 psi has no meaningful relative error).
            let top = new.1.iter().chain(&old.1).filter(|v| v.is_finite()).fold(0.0f64, |m, v| m.max(v.abs()));
            for (n, (a, b)) in new.1.iter().zip(&old.1).enumerate() {
                let both_zero = a.abs().max(b.abs()) <= 1e-11 * top;
                assert!(both_zero || (a - b).abs() <= 1e-9 * a.abs().max(b.abs()), "{name}: number {n}: {a:e} against {b:e}");
            }
        }
    }

    /// Every dimensional output divided back by its scale (length `k`, stress `s`, force `k^2 s`, compliance `k / s`).
    fn normalised(o: &BushingOutput, k: f64, s: f64) -> Vec<(&'static str, f64)> {
        let (f, c) = (k * k * s, k / s);
        let range = |r: &RangedValue, d: f64| [r.nominal / d, r.min / d, r.max / d];
        let tolr = |t: &ToleranceRange| [t.lower / k, t.upper / k, t.nominal / k, t.tol_plus / k, t.tol_minus / k];
        let mut v = vec![
            ("od_installed", o.od_installed / k),
            ("wall_straight", o.wall_straight / k),
            ("wall_neck", o.wall_neck / k),
            ("wall_neck_nominal", o.wall_neck_nominal / k),
            ("delta_thermal", o.delta_thermal / k),
            ("delta_user", o.delta_user / k),
            ("delta_total", o.delta_total / k),
            ("pressure", o.pressure / s),
            ("effective_od_housing", o.effective_od_housing / k),
            ("d_equivalent", o.d_equivalent / k),
            ("psi", o.psi),
            ("lambda", o.lambda),
            ("term_b", o.term_b / c),
            ("term_h", o.term_h / c),
            ("stress_hoop_housing", o.stress_hoop_housing / s),
            ("stress_hoop_bushing", o.stress_hoop_bushing / s),
            ("housing_ms", o.housing_ms),
            ("bushing_ms", o.bushing_ms),
            ("axial_length_factor", o.axial_length_factor),
            ("stress_axial_housing", o.stress_axial_housing / s),
            ("stress_axial_bushing", o.stress_axial_bushing / s),
            ("install_force", o.install_force / f),
            ("retained_install_force", o.retained_install_force / f),
            ("ed_actual", o.ed_actual),
            ("t_eff_seq", o.t_eff_seq / k),
            ("ed_min_sequence", o.ed_min_sequence),
            ("ed_min_strength", o.ed_min_strength),
            ("sequence_margin", o.sequence_margin),
            ("strength_margin", o.strength_margin),
            ("governing", o.governing.margin),
            ("assembly_thermal_delta", o.assembly_thermal_delta / k),
            ("install_delta", o.install_delta / k),
            ("install_pressure", o.install_pressure / s),
        ];
        for (name, r, d) in [
            ("wall_straight_range", &o.wall_straight_range, k),
            ("pressure_range", &o.pressure_range, s),
            ("hoop_housing_range", &o.stress_hoop_housing_range, s),
            ("hoop_bushing_range", &o.stress_hoop_bushing_range, s),
            ("housing_ms_range", &o.housing_ms_range, 1.0),
            ("bushing_ms_range", &o.bushing_ms_range, 1.0),
            ("install_force_range", &o.install_force_range, f),
            ("retained_force_range", &o.retained_install_force_range, f),
            ("sequence_margin_range", &o.sequence_margin_range, 1.0),
        ] {
            v.extend(range(r, d).map(|x| (name, x)));
        }
        for (name, t) in [("bore_tol", &o.bore_tol), ("interference_tol", &o.interference_tol), ("od_tol", &o.od_tol), ("achieved_tol", &o.achieved_interference_tol)] {
            v.extend(tolr(t).map(|x| (name, x)));
        }
        for t in [&o.cs_internal_dia_tol, &o.cs_internal_depth_tol, &o.cs_external_dia_tol, &o.cs_external_depth_tol].into_iter().flatten() {
            v.extend(tolr(t).map(|x| ("cs_tol", x)));
        }
        for c in [&o.cs_solved_id, &o.cs_solved_od].into_iter().flatten() {
            v.extend([("cs_dia", c.dia / k), ("cs_depth", c.depth / k), ("cs_angle", c.angle_deg)]);
        }
        for (name, f_) in [("bushing_field", &o.bushing_stress_field), ("housing_field", &o.housing_stress_field)] {
            for p in f_ {
                v.extend([(name, p.r / k), (name, p.sigma_r / s), (name, p.sigma_theta / s), (name, p.sigma_axial / s)]);
            }
        }
        v
    }

    /// All lengths x `k`, all stresses (moduli, strengths, load / `k^2`) x `s`: the same problem. Down to a bore of
    /// `5e-5 in` (the old `1e-6 in^2` area floor changed the answer from `5e-5`) and up to `500 in`.
    #[test]
    fn a_geometrically_and_elastically_similar_case_gives_the_same_numbers() {
        for (name, i) in [("straight", straight()), ("countersunk", countersunk()), ("enforced", enforced(false))] {
            let base = normalised(&compute(&i), 1.0, 1.0);
            let top = base.iter().filter(|(_, v)| v.is_finite()).fold(0.0f64, |m, (_, v)| m.max(v.abs()));
            for (k, s) in [(2.0, 3.0), (0.0254, 1.0 / 6.894757), (1.0e-3, 1.0), (1.0e-4, 7.0), (1.0e3, 0.01)] {
                let other = normalised(&compute(&scaled(&i, k, s)), k, s);
                assert_eq!(base.len(), other.len(), "{name} at ({k}, {s})");
                for ((n, a), (_, b)) in base.iter().zip(&other) {
                    let ok = if a.is_finite() && b.is_finite() { a.abs().max(b.abs()) <= 1e-11 * top || (a - b).abs() <= 1e-9 * a.abs().max(b.abs()) } else { a == b || (a.is_nan() && b.is_nan()) };
                    assert!(ok, "{name} at ({k}, {s}): {n}: {a:e} against {b:e}");
                }
            }
        }
    }

    /// The case that failed before: a bore of 0.05 mm-ish (5e-5 in) with a housing around it. The unit problem never meets
    /// the old absolute floor.
    #[test]
    fn a_very_small_bore_is_not_clipped_by_an_inch_valued_floor() {
        let i = straight();
        let (small, big) = (compute(&scaled(&i, 1.0e-4, 1.0)), compute(&i));
        assert!((small.d_equivalent / 1.0e-4 / big.d_equivalent - 1.0).abs() < 1e-12, "{} against {}", small.d_equivalent / 1.0e-4, big.d_equivalent);
        // The old solve on the same inputs, as entered, does clip it.
        let old = compute_core(&scaled(&i, 1.0e-4, 1.0), 1.0);
        assert!((old.d_equivalent / 1.0e-4 / big.d_equivalent - 1.0).abs() > 0.1, "the unscaled solve no longer clips: the test lost its meaning");
    }

    /// The capability-floor note quotes inches whatever the scale of the unit problem.
    #[test]
    fn the_capability_note_quotes_inches() {
        let out = compute(&enforced(true));
        assert!(out.tolerance_notes.iter().any(|n| n.contains("(0.0020 > target width")), "{:?}", out.tolerance_notes);
    }
}
