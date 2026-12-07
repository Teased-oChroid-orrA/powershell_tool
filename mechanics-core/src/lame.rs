//! General, self-contained thick-wall (Lamé) pressure-vessel primitives -
//! not specific to bushings, not specific to this crate's particular
//! interference-fit problem. Every function here implements the closed-
//! form Lamé solution for a cylinder loaded by uniform pressure on its
//! inner (`p_inner`) and outer (`p_outer`) surfaces - exact at every
//! radius between them, not an approximation, not a thin-wall reduction,
//! and not an interpolation between boundary values. Any future pressure-
//! vessel calculation (a different shrink fit, a hydraulic cylinder, a
//! pipe under internal pressure) can call directly into this module
//! without touching bushing-specific code.
//!
//! `solve.rs` is the one and only caller today, and it is deliberately
//! written to *derive* every stress/compliance value it needs from these
//! functions rather than re-deriving the same algebra inline a second
//! time - `stress_hoop_housing`/`stress_hoop_bushing` come from
//! [`lame_stress_at_radius`] evaluated at the shared bore interface, and
//! `term_b`/`term_h` (the shrink-fit compliance terms) come from
//! [`diametral_interference_compliance`]. This is a correctness
//! discipline, not just tidiness: before this module existed as a single
//! source of truth, `solve.rs` and this module's own field sampler each
//! hand-rolled their own copy of the same closed-form hoop-stress
//! expression, and the only thing proving they agreed was a differential
//! test that happened to still pass - two independent implementations of
//! the same physics have no structural guarantee of staying in sync if
//! either is edited later. Ported/verified against engineering.toolbox's
//! `src/lib/core/bushing/solveEngine.ts`'s `lameStressAtRadius`/
//! `buildLameRegionField` (the per-radius stress *field* this module's
//! [`sample_lame_field`] builds - the original motivation for adding this
//! module before `solve.rs` was refactored to depend on it too).
//!
//! ## The physics
//!
//! For a cylinder with inner radius `a`, outer radius `b`, uniform
//! pressure `p_inner` at `r=a` and `p_outer` at `r=b`, the Lamé stress
//! state at any radius `r` in `[a, b]` is:
//!
//! ```text
//! A = (a²·p_inner - b²·p_outer) / (b² - a²)
//! B = a²·b²·(p_inner - p_outer) / (b² - a²)
//! σ_r(r)     = A - B/r²
//! σ_θ(r)     = A + B/r²      (hoop/tangential stress)
//! ```
//!
//! This is the general two-constant thick-wall solution from any
//! elasticity reference (e.g. Timoshenko & Goodier, *Theory of
//! Elasticity*) - `A`/`B` fall out of the two boundary conditions
//! `σ_r(a) = -p_inner`, `σ_r(b) = -p_outer` and hold for *any* radius
//! in between, which is exactly what makes this "the full form" rather
//! than a boundary-only reduction.
//!
//! For an interference fit between two such cylinders sharing an
//! interface, the classic shrink-fit result (same reference) says the
//! contact pressure is the diametral interference divided by the sum of
//! each cylinder's own compliance at the interface - see
//! [`diametral_interference_compliance`]'s own doc for that derivation.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LameSample {
    pub r: f64,
    pub sigma_r: f64,
    pub sigma_theta: f64,
    /// Plane-strain-style axial stress estimate at this radius -
    /// `axial_scale * nu * (sigma_r + sigma_theta)`, matching
    /// `buildLameRegionField`'s own per-sample formula (`solveEngine.ts:146`)
    /// but NOT the same formula `solve.rs`'s boundary-level
    /// `stress_axial_housing`/`stress_axial_bushing` use
    /// (`axial_scale * nu * stress_hoop`, hoop only, no radial term) -
    /// the TS source genuinely uses two different axial estimates for
    /// two different purposes, confirmed by reading both call sites, not
    /// assumed to be the same formula reused.
    pub sigma_axial: f64,
}

/// Solves the two Lamé integration constants `(C_1, C_2)` from the two
/// boundary conditions `σ_r(a) = -p_inner`, `σ_r(b) = -p_outer` applied to
/// the trial form `σ_r(r) = C_1 - C_2/r²`, `σ_θ(r) = C_1 + C_2/r²` - the
/// step between "assume this functional form" and "here is the stress at
/// any radius" in the derivation this module's doc comment walks through.
/// Exposed publicly (not just an internal helper of
/// [`lame_stress_at_radius`]) so a caller that wants to *show* the
/// derivation step-by-step - not just consume the final stress numbers -
/// can display the real, live `C_1`/`C_2` values rather than a static
/// symbolic placeholder.
pub fn lame_constants(inner_radius: f64, outer_radius: f64, p_inner: f64, p_outer: f64) -> (f64, f64) {
    let a2 = inner_radius.powi(2);
    let b2 = outer_radius.powi(2);
    // Floors are fractions of the outer radius squared (never a length of 1 in the caller's units): a vessel of any size has
    // the same degenerate cases.
    let denom = (b2 - a2).max(1e-12 * b2);
    let c1 = (a2 * p_inner - b2 * p_outer) / denom;
    let c2 = (a2 * b2 * (p_inner - p_outer)) / denom;
    (c1, c2)
}

/// Ported from `lameStressAtRadius` (`solveEngine.ts:108-124`) - the
/// trial form `σ_r(r) = C_1 - C_2/r²`, `σ_θ(r) = C_1 + C_2/r²` with the
/// constants from [`lame_constants`] substituted back in.
pub fn lame_stress_at_radius(r: f64, inner_radius: f64, outer_radius: f64, p_inner: f64, p_outer: f64) -> (f64, f64) {
    let (c1, c2) = lame_constants(inner_radius, outer_radius, p_inner, p_outer);
    let rr = r.powi(2).max(1e-12 * outer_radius.powi(2));
    (c1 - c2 / rr, c1 + c2 / rr)
}

/// Radial displacement at radius `r` under a plane-stress Lamé stress
/// state `(sigma_r, sigma_theta)` already evaluated at that radius via
/// [`lame_stress_at_radius`] - Hooke's law for a thin axial slice:
/// `u(r) = (r/E)·(σ_θ - ν·σ_r)`. General elasticity, not specific to any
/// particular loading - the caller decides what boundary pressures
/// produced `sigma_r`/`sigma_theta`.
pub fn radial_displacement(r: f64, sigma_r: f64, sigma_theta: f64, e: f64, nu: f64) -> f64 {
    (r / e) * (sigma_theta - nu * sigma_r)
}

/// The shrink-fit "compliance" (or "flexibility") of one cylinder region
/// at its own loaded interface radius: how much that interface's
/// diameter changes per unit of contact pressure applied there, always
/// reported as a positive quantity regardless of whether the interface
/// physically moves inward (a bore compressed from outside) or outward
/// (a bore expanded from inside).
///
/// Derivation: apply a unit pressure at `interface_radius` (whichever of
/// `inner_radius`/`outer_radius` is the loaded boundary), read off the
/// Lamé stress state there via [`lame_stress_at_radius`], convert to
/// radial displacement via [`radial_displacement`], and double it -
/// displacement is radial (half the diameter), so the *diametral* change
/// is twice the radial one. This is exactly Timoshenko's compound-
/// cylinder interference-fit compliance term; a two-cylinder interference
/// fit's contact pressure is the diametral interference divided by the
/// sum of each region's own `diametral_interference_compliance` at the
/// shared interface (optionally with a finite-plate/geometry correction
/// factor applied to one side, as `solve.rs`'s `psi` does for a bushing
/// seated in a finite-width housing - that correction is a bushing-
/// specific geometry concern, not part of the general pressure-vessel
/// physics, so it stays out of this function and gets multiplied in by
/// the caller).
pub fn diametral_interference_compliance(inner_radius: f64, outer_radius: f64, interface_radius: f64, p_inner: f64, p_outer: f64, e: f64, nu: f64) -> f64 {
    let (sigma_r, sigma_theta) = lame_stress_at_radius(interface_radius, inner_radius, outer_radius, p_inner, p_outer);
    2.0 * radial_displacement(interface_radius, sigma_r, sigma_theta, e, nu).abs()
}

/// Longitudinal (axial) stress in a **closed-end** thick-wall cylinder
/// under pressure - a genuinely different physical mechanism from
/// [`radial_displacement`]'s Poisson-coupling estimate (that one models a
/// mechanically end-*constrained* part, e.g. a press-fit bushing pinned
/// by its housing; this one models pressure pushing on real end caps).
///
/// Derivation (classical, e.g. Timoshenko & Goodier, *Theory of
/// Elasticity*; Shigley, *Mechanical Engineering Design*, thick-wall
/// cylinder chapter): axial force equilibrium on the end cap. Internal
/// pressure pushes outward on the bore's cross-sectional area (`p_inner *
/// pi * a^2`); external pressure pushes inward on the full outer area
/// (`p_outer * pi * b^2`). The wall's own annular cross-section (area `pi
/// * (b^2 - a^2)`) reacts the net force uniformly:
///
/// ```text
/// sigma_z * pi * (b^2 - a^2) = p_inner * pi * a^2 - p_outer * pi * b^2
/// sigma_z = (p_inner * a^2 - p_outer * b^2) / (b^2 - a^2)
/// ```
///
/// That expression is exactly [`lame_constants`]'s `C_1` - not a
/// coincidence restated as a formula, but the same quantity: `C_1` is
/// already the r-independent term shared by `sigma_r(r)` and
/// `sigma_theta(r)`, and the equilibrium algebra above reduces to it
/// directly. Verified against a standard reference case in this module's
/// tests (ID 4 in, OD 6 in, 5000 psi internal pressure, no external
/// pressure -> 4000 psi axial stress, the textbook value for this exact
/// problem).
///
/// An **open-end** cylinder (free ends, or axial load reacted by an
/// external structure rather than the wall itself) has zero pressure-
/// induced axial stress - callers handle that case by simply not calling
/// this function, no separate "open end" function needed.
pub fn closed_end_axial_stress(inner_radius: f64, outer_radius: f64, p_inner: f64, p_outer: f64) -> f64 {
    lame_constants(inner_radius, outer_radius, p_inner, p_outer).0
}

/// Ported from `buildLameRegionField` (`solveEngine.ts:126-158`) - just
/// the sample array itself; the max-abs-hoop/axial tracking that
/// function also does has no caller yet in this port, so it's left out
/// per this project's no-speculative-surface rule. `axial_scale` is
/// `axial_constraint_factor * axial_length_factor` (`solve.rs`'s own
/// end-constraint/length-ratio product) and `nu` is the region's own
/// material Poisson's ratio - both required to get `sigma_axial` right
/// per sample, not just the pure hoop/radial field.
pub fn sample_lame_field(inner_radius: f64, outer_radius: f64, p_inner: f64, p_outer: f64, axial_scale: f64, nu: f64, sample_count: usize) -> Vec<LameSample> {
    let n = sample_count.max(3);
    (0..n)
        .map(|i| {
            let t = i as f64 / (n as f64 - 1.0);
            let r = inner_radius + (outer_radius - inner_radius) * t;
            let (sigma_r, sigma_theta) = lame_stress_at_radius(r, inner_radius, outer_radius, p_inner, p_outer);
            let sigma_axial = axial_scale * nu * (sigma_r + sigma_theta);
            LameSample { r, sigma_r, sigma_theta, sigma_axial }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64, label: &str) {
        let diff = (actual - expected).abs();
        let tol = expected.abs() * 1e-6 + 1e-6;
        assert!(diff <= tol, "{label}: expected {expected}, got {actual} (diff {diff})");
    }

    /// Golden values captured from the real TS `lameStressAtRadius`
    /// (2026-08-29) for the project's own base fixture (pressure
    /// 8794.147762602435, id_bushing 0.375, bore 0.5, effective housing
    /// OD 1.692568750643269 - the same fixture `differential.rs` uses).
    #[test]
    fn matches_real_ts_lame_stress_at_radius_for_bushing_and_housing_regions() {
        let pressure = 8794.147762602435;
        let id_bushing = 0.375;
        let bore = 0.5;
        let eff_od_housing = 1.692568750643269;

        let (r, sigma) = lame_stress_at_radius(id_bushing / 2.0, id_bushing / 2.0, bore / 2.0, 0.0, pressure);
        close(r, 0.0, "bushing@inner sigma_r");
        close(sigma, -40201.818343325416, "bushing@inner sigma_theta");

        let mid_bushing = (id_bushing / 2.0 + bore / 2.0) / 2.0;
        let (r, sigma) = lame_stress_at_radius(mid_bushing, id_bushing / 2.0, bore / 2.0, 0.0, pressure);
        close(r, -5332.894270032964, "bushing@mid sigma_r");
        close(sigma, -34868.92407329245, "bushing@mid sigma_theta");

        let (r, sigma) = lame_stress_at_radius(bore / 2.0, id_bushing / 2.0, bore / 2.0, 0.0, pressure);
        close(r, -8794.147762602435, "bushing@outer sigma_r");
        close(sigma, -31407.67058072298, "bushing@outer sigma_theta");

        let (r, sigma) = lame_stress_at_radius(bore / 2.0, bore / 2.0, eff_od_housing / 2.0, pressure, 0.0);
        close(r, -8794.147762602435, "housing@inner sigma_r");
        close(sigma, 10475.764872909105, "housing@inner sigma_theta");

        let mid_housing = (bore / 2.0 + eff_od_housing / 2.0) / 2.0;
        let (r, sigma) = lame_stress_at_radius(mid_housing, bore / 2.0, eff_od_housing / 2.0, pressure, 0.0);
        close(r, -1163.4018378137357, "housing@mid sigma_r");
        close(sigma, 2845.0189481204075, "housing@mid sigma_theta");

        let (r, sigma) = lame_stress_at_radius(eff_od_housing / 2.0, bore / 2.0, eff_od_housing / 2.0, pressure, 0.0);
        close(r, 0.0, "housing@outer sigma_r");
        close(sigma, 1681.6171103066717, "housing@outer sigma_theta");
    }

    /// Standard reference case (Shigley, *Mechanical Engineering Design*,
    /// thick-wall cylinder chapter): a closed-end cylinder, ID 4 in
    /// (a = 2 in), OD 6 in (b = 3 in), 5000 psi internal pressure, no
    /// external pressure -> 4000 psi axial stress. Independently
    /// computed by hand here (`p_inner * a^2 / (b^2 - a^2)`, the simpler
    /// internal-pressure-only special case of the general formula) as
    /// the textbook cross-check, not derived from the function under
    /// test.
    #[test]
    fn closed_end_axial_stress_matches_the_textbook_reference_case() {
        let a = 2.0;
        let b = 3.0;
        let p_inner = 5000.0;
        let expected = p_inner * a * a / (b * b - a * a);
        close(expected, 4000.0, "textbook expected value itself");
        let actual = closed_end_axial_stress(a, b, p_inner, 0.0);
        close(actual, expected, "closed_end_axial_stress vs. textbook formula");
    }

    #[test]
    fn closed_end_axial_stress_equals_the_first_lame_constant() {
        let (c1, _) = lame_constants(1.5, 2.75, 3200.0, 400.0);
        let sigma_z = closed_end_axial_stress(1.5, 2.75, 3200.0, 400.0);
        assert_eq!(sigma_z, c1, "closed-end axial stress must be exactly C_1, not an approximation of it");
    }

    #[test]
    fn closed_end_axial_stress_with_external_pressure_only_is_compressive() {
        // No internal pressure, only external (crushing) pressure -> the
        // wall must be in axial compression (negative), not tension.
        let sigma_z = closed_end_axial_stress(1.0, 2.0, 0.0, 500.0);
        assert!(sigma_z < 0.0, "expected compressive axial stress under external-only pressure, got {sigma_z}");
    }

    /// Proves `diametral_interference_compliance` reproduces the
    /// textbook shrink-fit compliance formula (Timoshenko, compound
    /// cylinders) from first principles - computed independently here
    /// (not by calling `solve.rs`, so this is a real cross-check against
    /// a second, hand-derived implementation of the same physics, not a
    /// tautology) for the project's own real base fixture (bore 0.5,
    /// id_bushing 0.375, effective housing OD 1.692568750643269, Al
    /// 7075-T6 housing / Al-Bronze C630 bushing - same materials/
    /// geometry `solve.rs`'s own `base_input()` test fixture uses).
    #[test]
    fn diametral_interference_compliance_matches_the_textbook_shrink_fit_formula() {
        let bore = 0.5_f64;
        let id_bushing = 0.375_f64;
        let eff_od_housing = 1.692568750643269_f64;
        let e_bushing = 17000.0 * 1000.0; // Al-Bronze C630, ksi -> psi
        let nu_bushing = 0.34;
        let e_housing = 10300.0 * 1000.0; // Al 7075-T6, ksi -> psi
        let nu_housing = 0.33;

        let expected_term_b = (bore / e_bushing) * (((bore.powi(2) + id_bushing.powi(2)) / (bore.powi(2) - id_bushing.powi(2))) - nu_bushing);
        let expected_term_h_pre_psi = (bore / e_housing) * (((eff_od_housing.powi(2) + bore.powi(2)) / (eff_od_housing.powi(2) - bore.powi(2))) + nu_housing);

        let term_b = diametral_interference_compliance(id_bushing / 2.0, bore / 2.0, bore / 2.0, 0.0, 1.0, e_bushing, nu_bushing);
        let term_h_pre_psi = diametral_interference_compliance(bore / 2.0, eff_od_housing / 2.0, bore / 2.0, 1.0, 0.0, e_housing, nu_housing);

        close(term_b, expected_term_b, "term_b (bushing compliance)");
        close(term_h_pre_psi, expected_term_h_pre_psi, "term_h pre-psi (housing compliance)");

        // Both compliances are always positive, regardless of which
        // direction the interface physically moves (bushing OD moves
        // inward under external pressure, housing ID moves outward
        // under internal pressure) - the whole point of the abs() in
        // the implementation.
        assert!(term_b > 0.0);
        assert!(term_h_pre_psi > 0.0);
    }

    #[test]
    fn radial_displacement_direction_matches_physical_loading() {
        // A cylinder loaded on its OUTER surface (p_outer > 0, p_inner =
        // 0) is compressed - its outer boundary must move inward
        // (negative radial displacement).
        let (sigma_r, sigma_theta) = lame_stress_at_radius(0.25, 0.1875, 0.25, 0.0, 8794.0);
        let u = radial_displacement(0.25, sigma_r, sigma_theta, 17000.0 * 1000.0, 0.34);
        assert!(u < 0.0, "outer-loaded cylinder's outer boundary should move inward, got {u}");

        // A cylinder loaded on its INNER surface (p_inner > 0, p_outer =
        // 0) is expanded - its inner boundary must move outward
        // (positive radial displacement).
        let (sigma_r, sigma_theta) = lame_stress_at_radius(0.25, 0.25, 0.846, 8794.0, 0.0);
        let u = radial_displacement(0.25, sigma_r, sigma_theta, 10300.0 * 1000.0, 0.33);
        assert!(u > 0.0, "inner-loaded cylinder's inner boundary should move outward, got {u}");
    }

    #[test]
    fn sample_lame_field_endpoints_match_boundary_evaluation() {
        let samples = sample_lame_field(0.25, 0.6, 100.0, 0.0, 1.0, 0.33, 21);
        assert_eq!(samples.len(), 21);
        let (r0, theta0) = lame_stress_at_radius(0.25, 0.25, 0.6, 100.0, 0.0);
        let (r1, theta1) = lame_stress_at_radius(0.6, 0.25, 0.6, 100.0, 0.0);
        assert!((samples.first().unwrap().r - 0.25).abs() < 1e-9);
        assert!((samples.first().unwrap().sigma_theta - theta0).abs() < 1e-9);
        assert!((samples.first().unwrap().sigma_r - r0).abs() < 1e-9);
        assert!((samples.first().unwrap().sigma_axial - 0.33 * (r0 + theta0)).abs() < 1e-9);
        assert!((samples.last().unwrap().r - 0.6).abs() < 1e-9);
        assert!((samples.last().unwrap().sigma_theta - theta1).abs() < 1e-9);
        assert!((samples.last().unwrap().sigma_r - r1).abs() < 1e-9);
    }

    #[test]
    fn sample_count_below_three_is_floored_to_three() {
        let samples = sample_lame_field(0.25, 0.6, 100.0, 0.0, 1.0, 0.33, 1);
        assert_eq!(samples.len(), 3);
    }

    #[test]
    fn zero_axial_scale_zeroes_sigma_axial_regardless_of_hoop_and_radial_stress() {
        // axial_scale = axial_constraint_factor * axial_length_factor - 0
        // for EndConstraint::Free (solve.rs's own end_constraint_factor),
        // matching the TS source's "no axial constraint -> no axial
        // stress estimate" behavior.
        let samples = sample_lame_field(0.25, 0.6, 100.0, 0.0, 0.0, 0.33, 5);
        assert!(samples.iter().all(|s| s.sigma_axial == 0.0));
    }

    /// Golden values captured from the real TS engine (2026-08-29) with
    /// `endConstraint: 'both_ends'` (axialConstraintFactor=1,
    /// axialLengthFactor=1 for this fixture, so axial_scale=1) - the
    /// project's own base fixture again, this time exercising the
    /// axial-stress formula this crate didn't have until now.
    #[test]
    fn matches_real_ts_sigma_axial_for_the_base_fixture_with_both_ends_constrained() {
        let pressure = 8794.147762602435;
        let id_bushing = 0.375;
        let bore = 0.5;
        let eff_od_housing = 1.692568750643269;
        let nu_bushing = 0.34; // bronze
        let nu_housing = 0.33; // al7075

        let bushing_samples = sample_lame_field(id_bushing / 2.0, bore / 2.0, 0.0, pressure, 1.0, nu_bushing, 41);
        close(bushing_samples[10].r, 0.203125, "bushing sample[10] r");
        close(bushing_samples[10].sigma_r, -2973.5072739146017, "bushing sample[10] sigma_r");
        close(bushing_samples[10].sigma_theta, -37228.31106941082, "bushing sample[10] sigma_theta");
        close(bushing_samples[10].sigma_axial, -13668.618236730643, "bushing sample[10] sigma_axial");

        let housing_samples = sample_lame_field(bore / 2.0, eff_od_housing / 2.0, pressure, 0.0, 1.0, nu_housing, 41);
        close(housing_samples[10].r, 0.3990710938304086, "housing sample[10] r");
        close(housing_samples[10].sigma_r, -2940.3877476639423, "housing sample[10] sigma_r");
        close(housing_samples[10].sigma_theta, 4622.0048579706145, "housing sample[10] sigma_theta");
        close(housing_samples[10].sigma_axial, 554.9336464012018, "housing sample[10] sigma_axial");
    }
}
