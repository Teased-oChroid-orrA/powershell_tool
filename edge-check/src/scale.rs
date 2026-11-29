//! The scales of a dimensionless solve. The Plate Edge calculations measure length in units of the hole diameter and stress
//! in units of the plate's modulus, solve with a hole of diameter 1 in a plate of modulus 1, and multiply back only when a
//! result leaves the crate (a load in lbf, a pressure in psi, a length in inches). A force is then measured in
//! `stress * len^2`.
//!
//! What this buys, and what the tests pin (`tests/modes.rs`, `lug-solver/tests/edge_scaling.rs`): every number the solver
//! sees is a ratio, so no inch-valued constant (a tolerance, a floor, a starting load) can leak into the answer, and a case
//! in other units is the same unit problem: lengths x `s` give loads x `s^2`, moduli and strengths x `s` give loads x `s`.

/// Length and stress scales: a quantity in units of `len` and `stress` is multiplied by them to leave the solver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub len: f64,
    pub stress: f64,
}

impl Scale {
    /// The scales, or why they cannot be used (zero, negative, not finite, or whose force scale overflows).
    pub fn new(len: f64, stress: f64) -> Result<Self, String> {
        let s = Self { len, stress };
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if ok(len) && ok(stress) && ok(s.force()) {
            Ok(s)
        } else {
            Err("the hole diameter and the plate modulus must be finite and positive".into())
        }
    }

    /// The force scale `stress * len^2`.
    pub fn force(self) -> f64 {
        self.stress * self.len * self.len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scale_is_refused_unless_it_is_finite_and_positive() {
        assert!(Scale::new(0.25, 10.4e6).is_ok());
        for (l, s) in [(0.0, 1.0), (1.0, 0.0), (-1.0, 1.0), (f64::NAN, 1.0), (1.0, f64::INFINITY), (1e200, 1e200)] {
            assert!(Scale::new(l, s).is_err(), "{l} {s}");
        }
        assert_eq!(Scale::new(2.0, 3.0).unwrap().force(), 12.0);
    }
}
