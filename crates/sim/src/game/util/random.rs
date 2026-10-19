//! `java.util.Random` and the `java.util.random.RandomGenerator` methods the Java server calls,
//! reimplemented bit for bit. No Java file maps here one to one: Java takes these from the JDK.
//!
//! Every random draw of the simulation goes through [`RandomGenerator`], usually the context's
//! (`ctx.rng()`), so a test can seed it. The deck shuffle depends on [`JavaRandom`] matching
//! `new Random(seed)` exactly; `tests` below pins values printed by a JDK 21.

/// The subset of `java.util.random.RandomGenerator` the simulation uses.
///
/// Only [`next_int`](Self::next_int) and [`next_long`](Self::next_long) are required. The other
/// methods default to the `RandomGenerator` default methods (JDK 21 `RandomSupport`), and
/// [`JavaRandom`] overrides the ones `java.util.Random` overrides.
pub trait RandomGenerator {
    /// `nextInt()`: 32 random bits.
    fn next_int(&mut self) -> i32;

    /// `nextLong()`: 64 random bits.
    fn next_long(&mut self) -> i64;

    /// `nextInt(bound)`, in `[0, bound)`. Panics when `bound <= 0`, as Java throws.
    fn next_int_bound(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive");
        // RandomSupport.boundedNextInt(rng, bound)
        let mut r = self.next_int();
        let m = bound.wrapping_sub(1);
        if bound & m == 0 {
            r &= m;
        } else {
            let mut u = ((r as u32) >> 1) as i32;
            loop {
                r = u % bound;
                if u.wrapping_add(m).wrapping_sub(r) >= 0 {
                    break;
                }
                u = ((self.next_int() as u32) >> 1) as i32;
            }
        }
        r
    }

    /// `nextInt(origin, bound)`, in `[origin, bound)`. Panics when `origin >= bound`.
    fn next_int_range(&mut self, origin: i32, bound: i32) -> i32 {
        assert!(origin < bound, "bound must be greater than origin");
        // RandomSupport.boundedNextInt(rng, origin, bound)
        let mut r = self.next_int();
        let n = bound.wrapping_sub(origin);
        let m = n.wrapping_sub(1);
        if n & m == 0 {
            r = (r & m).wrapping_add(origin);
        } else if n > 0 {
            let mut u = ((r as u32) >> 1) as i32;
            loop {
                r = u % n;
                if u.wrapping_add(m).wrapping_sub(r) >= 0 {
                    break;
                }
                u = ((self.next_int() as u32) >> 1) as i32;
            }
            r = r.wrapping_add(origin);
        } else {
            while r < origin || r >= bound {
                r = self.next_int();
            }
        }
        r
    }

    /// `nextLong(bound)`, in `[0, bound)`. Panics when `bound <= 0`.
    fn next_long_bound(&mut self, bound: i64) -> i64 {
        assert!(bound > 0, "bound must be positive");
        // RandomSupport.boundedNextLong(rng, bound)
        let m = bound.wrapping_sub(1);
        let mut r = self.next_long();
        if bound & m == 0 {
            r &= m;
        } else {
            let mut u = ((r as u64) >> 1) as i64;
            loop {
                r = u % bound;
                if u.wrapping_add(m).wrapping_sub(r) >= 0 {
                    break;
                }
                u = ((self.next_long() as u64) >> 1) as i64;
            }
        }
        r
    }

    /// `nextDouble()`, in `[0, 1)`.
    fn next_double(&mut self) -> f64 {
        ((self.next_long() as u64) >> 11) as f64 * DOUBLE_UNIT
    }

    /// `nextDouble(origin, bound)`. Panics when the range is empty or not finite.
    fn next_double_range(&mut self, origin: f64, bound: f64) -> f64 {
        assert!(
            origin < bound && (bound - origin).is_finite(),
            "bound must be greater than origin"
        );
        // RandomSupport.boundedNextDouble(rng, origin, bound)
        let mut r = self.next_double();
        r = r * (bound - origin) + origin;
        if r >= bound {
            r = next_down_f64(bound);
        }
        r
    }

    /// `nextFloat()`, in `[0, 1)`.
    fn next_float(&mut self) -> f32 {
        ((self.next_int() as u32) >> 8) as f32 * FLOAT_UNIT
    }

    /// `nextFloat(bound)`, in `[0, bound)`. Panics when `bound` is not positive and finite.
    fn next_float_bound(&mut self, bound: f32) -> f32 {
        assert!(
            bound > 0.0 && bound.is_finite(),
            "bound must be finite and positive"
        );
        // RandomSupport.boundedNextFloat(rng, bound)
        let mut r = self.next_float();
        r *= bound;
        if r >= bound {
            r = next_down_f32(bound);
        }
        r
    }

    /// `nextFloat(origin, bound)`. Panics when the range is empty or not finite.
    fn next_float_range(&mut self, origin: f32, bound: f32) -> f32 {
        assert!(
            origin < bound && (bound - origin).is_finite(),
            "bound must be greater than origin"
        );
        // RandomSupport.boundedNextFloat(rng, origin, bound)
        let mut r = self.next_float();
        r = r * (bound - origin) + origin;
        if r >= bound {
            r = next_down_f32(bound);
        }
        r
    }

    /// `nextBoolean()`.
    fn next_boolean(&mut self) -> bool {
        self.next_int() < 0
    }

    /// `nextGaussian()`. The default is the polar method `java.util.Random` uses, without its
    /// cached second value; [`JavaRandom`] overrides it with the exact Java behavior.
    fn next_gaussian(&mut self) -> f64 {
        loop {
            let v1 = 2.0 * self.next_double() - 1.0;
            let v2 = 2.0 * self.next_double() - 1.0;
            let s = v1 * v1 + v2 * v2;
            if s < 1.0 && s != 0.0 {
                return v1 * (-2.0 * s.ln() / s).sqrt();
            }
        }
    }
}

const DOUBLE_UNIT: f64 = 1.0 / (1u64 << 53) as f64;
const FLOAT_UNIT: f32 = 1.0 / (1u32 << 24) as f32;

fn next_down_f32(value: f32) -> f32 {
    if value.is_nan() || value == f32::NEG_INFINITY {
        value
    } else if value == 0.0 {
        -f32::from_bits(1)
    } else if value > 0.0 {
        f32::from_bits(value.to_bits() - 1)
    } else {
        f32::from_bits(value.to_bits() + 1)
    }
}

fn next_down_f64(value: f64) -> f64 {
    if value.is_nan() || value == f64::NEG_INFINITY {
        value
    } else if value == 0.0 {
        -f64::from_bits(1)
    } else if value > 0.0 {
        f64::from_bits(value.to_bits() - 1)
    } else {
        f64::from_bits(value.to_bits() + 1)
    }
}

/// `java.util.Random`: the 48-bit linear congruential generator.
#[derive(Debug, Clone)]
pub struct JavaRandom {
    seed: i64,
    next_next_gaussian: f64,
    have_next_next_gaussian: bool,
}

const MULTIPLIER: i64 = 0x5DEE_CE66D;
const ADDEND: i64 = 0xB;
const MASK: i64 = (1 << 48) - 1;

impl JavaRandom {
    /// `new Random(seed)`.
    pub fn new(seed: i64) -> Self {
        Self {
            seed: Self::initial_scramble(seed),
            next_next_gaussian: 0.0,
            have_next_next_gaussian: false,
        }
    }

    /// `new Random()`: seeded from the clock and a process-wide counter, as Java does. Not
    /// reproducible; tests construct with [`JavaRandom::new`].
    pub fn from_entropy() -> Self {
        use std::sync::atomic::{AtomicI64, Ordering};
        use std::time::{SystemTime, UNIX_EPOCH};
        static SEED_UNIQUIFIER: AtomicI64 = AtomicI64::new(8_682_522_807_148_012);
        let mut current = SEED_UNIQUIFIER.load(Ordering::Relaxed);
        let uniquifier = loop {
            let next = current.wrapping_mul(1_181_783_497_276_652_981);
            match SEED_UNIQUIFIER.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break next,
                Err(actual) => current = actual,
            }
        };
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as i64)
            .unwrap_or(0);
        Self::new(uniquifier ^ nanos)
    }

    fn initial_scramble(seed: i64) -> i64 {
        (seed ^ MULTIPLIER) & MASK
    }

    /// `setSeed(seed)`.
    pub fn set_seed(&mut self, seed: i64) {
        self.seed = Self::initial_scramble(seed);
        self.have_next_next_gaussian = false;
    }

    /// `next(bits)`: the generator step every other method is built on.
    pub fn next(&mut self, bits: u32) -> i32 {
        self.seed = self.seed.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
        ((self.seed as u64) >> (48 - bits)) as i32
    }
}

impl RandomGenerator for JavaRandom {
    fn next_int(&mut self) -> i32 {
        self.next(32)
    }

    fn next_long(&mut self) -> i64 {
        ((self.next(32) as i64) << 32).wrapping_add(self.next(32) as i64)
    }

    // java.util.Random keeps its legacy bounded algorithm instead of the RandomGenerator default.
    fn next_int_bound(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound must be positive");
        let mut r = self.next(31);
        let m = bound - 1;
        if bound & m == 0 {
            r = ((bound as i64 * r as i64) >> 31) as i32;
        } else {
            let mut u = r;
            loop {
                r = u % bound;
                if u.wrapping_sub(r).wrapping_add(m) >= 0 {
                    break;
                }
                u = self.next(31);
            }
        }
        r
    }

    fn next_double(&mut self) -> f64 {
        (((self.next(26) as i64) << 27) + self.next(27) as i64) as f64 * DOUBLE_UNIT
    }

    fn next_float(&mut self) -> f32 {
        self.next(24) as f32 / (1u32 << 24) as f32
    }

    fn next_boolean(&mut self) -> bool {
        self.next(1) != 0
    }

    // Java uses StrictMath.log (fdlibm). f64::ln is the platform libm, which can differ from
    // fdlibm in the last bit for rare inputs; the values pinned below match.
    fn next_gaussian(&mut self) -> f64 {
        if self.have_next_next_gaussian {
            self.have_next_next_gaussian = false;
            return self.next_next_gaussian;
        }
        loop {
            let v1 = 2.0 * self.next_double() - 1.0;
            let v2 = 2.0 * self.next_double() - 1.0;
            let s = v1 * v1 + v2 * v2;
            if s < 1.0 && s != 0.0 {
                let multiplier = (-2.0 * s.ln() / s).sqrt();
                self.next_next_gaussian = v2 * multiplier;
                self.have_next_next_gaussian = true;
                return v1 * multiplier;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every expected value below was printed by `new java.util.Random(seed)` on OpenJDK 21.

    #[test]
    fn next_int_bound_matches_java() {
        let mut random = JavaRandom::new(42);
        let values: Vec<i32> = (0..5).map(|_| random.next_int_bound(100)).collect();
        assert_eq!(values, [30, 63, 48, 84, 70]);

        let mut random = JavaRandom::new(1);
        let values: Vec<i32> = (0..5).map(|_| random.next_int_bound(64)).collect();
        assert_eq!(values, [46, 6, 26, 26, 13]);

        let mut random = JavaRandom::new(1);
        let values: Vec<i32> = (0..5)
            .map(|_| random.next_int_bound(1_500_000_000))
            .collect();
        assert_eq!(
            values,
            [215764588, 880641847, 874970313, 446064254, 77814904]
        );
    }

    #[test]
    fn next_int_matches_java() {
        let mut random = JavaRandom::new(42);
        let values: Vec<i32> = (0..3).map(|_| random.next_int()).collect();
        assert_eq!(values, [-1170105035, 234785527, -1360544799]);
    }

    #[test]
    fn next_long_matches_java() {
        let mut random = JavaRandom::new(-7);
        let values: Vec<i64> = (0..3).map(|_| random.next_long()).collect();
        assert_eq!(
            values,
            [
                4964420944606563203,
                -6028743012628894217,
                -8826958116857042465
            ]
        );
    }

    #[test]
    fn next_double_and_float_match_java() {
        let mut random = JavaRandom::new(123456789);
        let values: Vec<u64> = (0..3).map(|_| random.next_double().to_bits()).collect();
        assert_eq!(
            values,
            [
                4604156343054189992,
                4601903331488821802,
                4600706359258197490
            ]
        );

        let mut random = JavaRandom::new(123456789);
        let values: Vec<u32> = (0..3).map(|_| random.next_float().to_bits()).collect();
        assert_eq!(values, [1059716710, 1061382325, 1055520148]);
    }

    #[test]
    fn next_boolean_matches_java() {
        let mut random = JavaRandom::new(5);
        let values: Vec<bool> = (0..8).map(|_| random.next_boolean()).collect();
        assert_eq!(values, [true, false, false, true, false, true, false, true]);
    }

    #[test]
    fn next_gaussian_matches_java() {
        let mut random = JavaRandom::new(99);
        let values: Vec<i64> = (0..6)
            .map(|_| random.next_gaussian().to_bits() as i64)
            .collect();
        assert_eq!(
            values,
            [
                4608510154852676553,
                -4617188881996588056,
                4597610358971709409,
                4598579684266223040,
                4605829603386657876,
                -4618290767308032432
            ]
        );
    }

    #[test]
    fn bounded_default_methods_match_java() {
        let mut random = JavaRandom::new(1);
        let values: Vec<i32> = (0..5).map(|_| random.next_int_range(-5, 17)).collect();
        assert_eq!(values, [10, 1, 14, 14, 15]);

        let mut random = JavaRandom::new(3);
        let values: Vec<i32> = (0..3)
            .map(|_| random.next_float_range(-2.5, 4.0).to_bits() as i32)
            .collect();
        assert_eq!(values, [1074798254, 1066658960, -1073580125]);

        let mut random = JavaRandom::new(3);
        let values: Vec<i64> = (0..3)
            .map(|_| random.next_double_range(-2.5, 4.0).to_bits() as i64)
            .collect();
        assert_eq!(
            values,
            [
                4612253185775481416,
                -4611599207549624262,
                -4611542533880705794
            ]
        );

        let mut random = JavaRandom::new(3);
        let values: Vec<i64> = (0..3).map(|_| random.next_long_bound(1000)).collect();
        assert_eq!(values, [276, 741, 442]);

        let mut random = JavaRandom::new(3);
        let values: Vec<u32> = (0..3)
            .map(|_| random.next_float_bound(3.0).to_bits())
            .collect();
        assert_eq!(values, [1074552046, 1071118088, 1046091360]);
    }
}
