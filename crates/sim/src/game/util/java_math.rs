//! `java.lang.Math` functions whose Rust counterparts differ at the edges. No Java file maps here.
//!
//! - `Math.min` / `Math.max` return NaN when either argument is NaN and order `-0.0` below
//!   `0.0`; `f32::min` / `f32::max` return the other argument for NaN.
//! - `Math.signum(0.0)` is `0.0`; `f32::signum(0.0)` is `1.0`.

pub fn min_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a == 0.0 && b == 0.0 {
        return if a.is_sign_negative() { a } else { b };
    }
    if a <= b { a } else { b }
}

pub fn max_f64(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        return f64::NAN;
    }
    if a == 0.0 && b == 0.0 {
        return if a.is_sign_positive() { a } else { b };
    }
    if a >= b { a } else { b }
}

pub fn min_f32(a: f32, b: f32) -> f32 {
    min_f64(a as f64, b as f64) as f32
}

pub fn max_f32(a: f32, b: f32) -> f32 {
    max_f64(a as f64, b as f64) as f32
}

pub fn signum_f32(value: f32) -> f32 {
    if value == 0.0 || value.is_nan() {
        value
    } else {
        value.signum()
    }
}

pub fn signum_f64(value: f64) -> f64 {
    if value == 0.0 || value.is_nan() {
        value
    } else {
        value.signum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_java_at_the_edges() {
        assert!(min_f64(f64::NAN, 1.0).is_nan());
        assert!(max_f32(1.0, f32::NAN).is_nan());
        assert!(min_f64(0.0, -0.0).is_sign_negative());
        assert!(max_f64(-0.0, 0.0).is_sign_positive());
        assert_eq!(signum_f32(0.0), 0.0);
        assert_eq!(signum_f32(-3.0), -1.0);
        assert_eq!(min_f32(2.0, 1.0), 1.0);
    }
}
