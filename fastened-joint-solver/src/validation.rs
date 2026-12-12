//! Input validation - spec section 69: reject non-physical geometry/
//! material inputs before they reach the solver pipeline, rather than
//! producing a plausible-looking but meaningless result.

use crate::compliance::{FastenerSegment, MemberStack};
use crate::thread::{ThreadGeometry, ThreadGeometryError};

#[derive(Debug, Clone, PartialEq)]
pub enum ValidationError {
    Thread(ThreadGeometryError),
    NonPositiveModulus,
    InvalidPoissonRatio,
    NegativeFriction,
    ZeroMemberThickness,
    NonPositiveMemberModulus,
    NonFiniteValue(&'static str),
    ZeroContactArea,
    NegativeFastenerSegmentLength,
    EmptyMemberStack,
    InvalidFatigueInput(&'static str),
    InvalidConeAngle,
    /// Member (0-based): its outer diameter does not exceed its hole.
    MemberOuterInsideHole(usize),
    /// Member (0-based): its hole is at least as wide as the pressure cone where the cone reaches it.
    MemberHoleOutsideContact(usize),
    Negative(&'static str),
    TooMany(&'static str, u32),
}

impl std::fmt::Display for ValidationError {
    /// Plain sentence without a final period; members are numbered from 1, as the workbench shows them.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use ThreadGeometryError as T;
        match self {
            Self::Thread(T::NonPositiveDiameter) => f.write_str("thread diameters must be above zero"),
            Self::Thread(T::NonPositivePitch) => f.write_str("thread pitch must be above zero"),
            Self::Thread(T::ZeroStarts) => f.write_str("thread needs at least one start"),
            Self::Thread(T::MajorNotGreaterThanMinor) => f.write_str("thread major diameter must exceed the minor diameter"),
            Self::Thread(T::InvalidThreadAngle) => f.write_str("thread angle must be between 0 and 180 degrees"),
            Self::Thread(T::PitchDiameterOutOfRange) => f.write_str("pitch diameter must lie between the minor and major diameters"),
            Self::NonPositiveModulus => f.write_str("fastener modulus must be above zero"),
            Self::InvalidPoissonRatio => f.write_str("Poisson's ratio must be at least 0 and below 0.5"),
            Self::NegativeFriction => f.write_str("friction coefficients cannot be negative"),
            Self::ZeroMemberThickness => f.write_str("every member needs a thickness above zero"),
            Self::NonPositiveMemberModulus => f.write_str("every member needs a modulus above zero"),
            Self::NonFiniteValue(what) => write!(f, "{what} is not a usable number"),
            Self::ZeroContactArea => f.write_str("bearing outer radius must exceed the inner radius"),
            Self::NegativeFastenerSegmentLength => f.write_str("shank length cannot be negative"),
            Self::EmptyMemberStack => f.write_str("add at least one clamped member"),
            Self::InvalidFatigueInput(what) => f.write_str(what),
            Self::InvalidConeAngle => f.write_str("pressure cone half angle must be at least 0 and below 90 degrees"),
            Self::MemberOuterInsideHole(i) => write!(f, "member {}: outer diameter must exceed its hole", i + 1),
            Self::MemberHoleOutsideContact(i) => write!(f, "member {}: hole is as wide as the bearing contact, nothing is clamped", i + 1),
            Self::Negative(what) => write!(f, "{what} cannot be negative"),
            Self::TooMany(what, max) => write!(f, "{what} is limited to {max}"),
        }
    }
}

impl std::error::Error for ValidationError {}

/// A finite value that is not below zero.
pub fn validate_not_negative(value: f64, what: &'static str) -> Result<(), ValidationError> {
    if !value.is_finite() {
        return Err(ValidationError::NonFiniteValue(what));
    }
    if value < 0.0 {
        return Err(ValidationError::Negative(what));
    }
    Ok(())
}

/// The pressure cone (diameter `contact_diameter` at both faces, opening at `cone_half_angle_deg`) must leave an annulus of
/// material in every member: without one the slice area is zero and the compliance is meaningless.
pub fn validate_cone(stack: &MemberStack, contact_diameter: f64, cone_half_angle_deg: f64) -> Result<(), ValidationError> {
    if !cone_half_angle_deg.is_finite() || !(0.0..90.0).contains(&cone_half_angle_deg) {
        return Err(ValidationError::InvalidConeAngle);
    }
    let tan = cone_half_angle_deg.to_radians().tan();
    let total = stack.total_thickness();
    let mut start = 0.0;
    for (i, m) in stack.members.iter().enumerate() {
        let end = start + m.thickness;
        if m.outer_diameter.is_some_and(|od| od.is_nan() || od <= m.hole_diameter) {
            return Err(ValidationError::MemberOuterInsideHole(i));
        }
        // The cone is narrowest where the member comes closest to a face.
        let nearest = start.min(total - end).max(0.0);
        if m.hole_diameter >= contact_diameter + 2.0 * nearest * tan {
            return Err(ValidationError::MemberHoleOutsideContact(i));
        }
        start = end;
    }
    Ok(())
}

pub fn validate_thread(thread: &ThreadGeometry) -> Result<(), ValidationError> {
    thread.validate().map_err(ValidationError::Thread)
}

pub fn validate_material(e: f64, nu: f64) -> Result<(), ValidationError> {
    if !e.is_finite() || e <= 0.0 {
        return Err(ValidationError::NonPositiveModulus);
    }
    if !nu.is_finite() || !(0.0..0.5).contains(&nu) {
        return Err(ValidationError::InvalidPoissonRatio);
    }
    Ok(())
}

pub fn validate_friction(mu: f64) -> Result<(), ValidationError> {
    if !mu.is_finite() || mu < 0.0 {
        return Err(ValidationError::NegativeFriction);
    }
    Ok(())
}

pub fn validate_fastener_segments(segments: &[FastenerSegment]) -> Result<(), ValidationError> {
    for s in segments {
        if !s.length.is_finite() || s.length < 0.0 {
            return Err(ValidationError::NegativeFastenerSegmentLength);
        }
        if !s.diameter.is_finite() || s.diameter <= 0.0 {
            return Err(ValidationError::NonFiniteValue("fastener segment diameter"));
        }
    }
    Ok(())
}

pub fn validate_member_stack(stack: &MemberStack) -> Result<(), ValidationError> {
    if stack.members.is_empty() {
        return Err(ValidationError::EmptyMemberStack);
    }
    for m in &stack.members {
        if !m.thickness.is_finite() || m.thickness <= 0.0 {
            return Err(ValidationError::ZeroMemberThickness);
        }
        if !m.e.is_finite() || m.e <= 0.0 {
            return Err(ValidationError::NonPositiveMemberModulus);
        }
        if !m.hole_diameter.is_finite() || m.hole_diameter < 0.0 {
            return Err(ValidationError::NonFiniteValue("member hole diameter"));
        }
    }
    Ok(())
}

pub fn validate_contact_annulus(inner_radius: f64, outer_radius: f64) -> Result<(), ValidationError> {
    if !inner_radius.is_finite() || !outer_radius.is_finite() || outer_radius <= inner_radius || inner_radius < 0.0 {
        return Err(ValidationError::ZeroContactArea);
    }
    Ok(())
}

/// Non-fatal advisory warnings (spec section 70) - the analysis still
/// proceeds, but the result should visibly flag these to the user.
pub fn warnings_for(preload: f64, proof_load: Option<f64>, von_mises: f64, yield_strength: Option<f64>, separation_margin: f64, slip_margin: f64) -> Vec<String> {
    let mut warnings = Vec::new();
    if let Some(proof) = proof_load {
        if preload > proof {
            warnings.push("Preload exceeds proof load".to_string());
        }
    }
    if let Some(sy) = yield_strength {
        if von_mises > sy {
            warnings.push("Combined stress exceeds yield".to_string());
        }
    }
    if separation_margin.is_finite() && separation_margin < 0.15 {
        warnings.push("Joint near separation".to_string());
    }
    if slip_margin.is_finite() && slip_margin < 0.15 {
        warnings.push("Low slip margin".to_string());
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_material_rejects_negative_modulus() {
        assert_eq!(validate_material(-1.0, 0.3), Err(ValidationError::NonPositiveModulus));
    }

    #[test]
    fn validate_material_rejects_out_of_range_poisson_ratio() {
        assert_eq!(validate_material(200_000.0, 0.9), Err(ValidationError::InvalidPoissonRatio));
    }

    #[test]
    fn validate_friction_rejects_negative_values() {
        assert_eq!(validate_friction(-0.1), Err(ValidationError::NegativeFriction));
    }

    #[test]
    fn validate_contact_annulus_rejects_zero_or_inverted_area() {
        assert_eq!(validate_contact_annulus(5.0, 5.0), Err(ValidationError::ZeroContactArea));
        assert_eq!(validate_contact_annulus(6.0, 5.0), Err(ValidationError::ZeroContactArea));
    }

    #[test]
    fn warnings_for_flags_preload_exceeding_proof_load() {
        let warnings = warnings_for(10000.0, Some(9000.0), 0.0, None, f64::INFINITY, f64::INFINITY);
        assert!(warnings.iter().any(|w| w.contains("proof load")));
    }

    #[test]
    fn warnings_for_is_empty_when_everything_is_healthy() {
        let warnings = warnings_for(5000.0, Some(9000.0), 30000.0, Some(50000.0), 1.0, 1.0);
        assert!(warnings.is_empty());
    }
}
