//! The scales of a dimensionless solve: a length and a stress. A calculator divides every length by `len` and every
//! stress, modulus and strength by `stress`, solves the unit problem (so every number it sees is a ratio and no
//! inch-valued constant, floor or tolerance can leak into the answer), and multiplies back only when a result leaves the
//! crate. A force is then measured in `stress * len^2`, a moment in `stress * len^3`, a compliance in `len / stress`.
//!
//! Same idea as `edge-check::scale::Scale` (Plate Edge) and `eccentric-bushing::scaling::Scale`; this one lives in the
//! crate every solver already depends on so the remaining crates share it (`docs/dimensionless-audit.md`).

/// Length and stress scales: a quantity in units of `len` and `stress` is multiplied by them to leave the solver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub len: f64,
    pub stress: f64,
}

impl Scale {
    /// The scales, or why they cannot be used (zero, negative, not finite, or a force scale that overflows).
    pub fn new(len: f64, stress: f64) -> Result<Self, String> {
        let s = Self { len, stress };
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if ok(len) && ok(stress) && ok(s.force()) && ok(s.moment()) && ok(s.compliance()) {
            Ok(s)
        } else {
            Err("the reference length and stress must be finite and positive".into())
        }
    }

    /// Force scale `stress * len^2`.
    pub fn force(self) -> f64 {
        self.stress * self.len * self.len
    }

    /// Moment (torque) scale `stress * len^3`.
    pub fn moment(self) -> f64 {
        self.force() * self.len
    }

    /// Compliance (length per stress, e.g. a diametral interference per unit pressure) scale `len / stress`.
    pub fn compliance(self) -> f64 {
        self.len / self.stress
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derived_scales_follow_the_dimensions() {
        let s = Scale::new(0.5, 10.0e6).unwrap();
        assert_eq!(s.force(), 10.0e6 * 0.25);
        assert_eq!(s.moment(), 10.0e6 * 0.125);
        assert_eq!(s.compliance(), 0.5 / 10.0e6);
    }

    #[test]
    fn unusable_scales_are_refused() {
        for (l, e) in [(0.0, 1.0), (1.0, 0.0), (-1.0, 1.0), (1.0, f64::NAN), (f64::INFINITY, 1.0), (1e200, 1e200), (1e-200, 1e-200)] {
            assert!(Scale::new(l, e).is_err(), "({l}, {e})");
        }
    }
}
