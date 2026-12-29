//! A tiny deterministic random number generator (xorshift64*). The same seed
//! gives the same numbers on every machine, so players who share a seed can
//! generate the same level, deck or round. Not for anything secret.

use std::hash::{BuildHasher, RandomState};

use bevy::prelude::*;

/// Where a game's randomness starts, different each time the program runs.
/// Make every [`Rng`] from it, and a test can play the same game twice: the
/// `playtest` feature always sets it to 1.
///
/// ```
/// # use soapbox::prelude::*;
/// #[derive(Resource)]
/// struct Dice(Rng);
///
/// fn start(seed: Res<Seed>, mut commands: Commands) {
///     commands.insert_resource(Dice(Rng::new(seed.0)));
/// }
/// ```
///
/// Online, every copy of the game has its own.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seed(pub u64);

impl Seed {
    pub(crate) fn random() -> Self {
        // The hasher starts from the system's randomness, except in browsers. The time helps there.
        Self(RandomState::new().hash_one(bevy::platform::time::Instant::now()))
    }
}

/// A seeded random number generator. The same seed always gives the same
/// sequence of numbers.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    /// Create a generator from a seed. The seed is scrambled first so that
    /// similar seeds still produce very different sequences.
    pub fn new(seed: u64) -> Self {
        // SplitMix64 finalizer: xorshift's early outputs barely change for
        // similar seeds (e.g. two clock readings, or seeds one bit apart),
        // which would make consecutive rounds alike.
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // Avoid the all-zero state, which xorshift never leaves.
        Self { state: if z == 0 { 0xDEAD_BEEF } else { z } }
    }

    /// The next raw 64-bit random number. Every other helper is built on this.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform float in `[0, 1)`.
    pub fn unit_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Uniform float in `[lo, hi)`.
    pub fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit_f32()
    }

    /// Uniform integer in `[0, n)`. `n` must be > 0.
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    /// Returns `true` with probability `p` (0.0 = never, 1.0 = always).
    pub fn chance(&mut self, p: f32) -> bool {
        self.unit_f32() < p
    }

    /// A random element of a non-empty slice.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    /// Shuffle a slice in place (Fisher-Yates).
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i + 1);
            items.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_sequence() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn different_seeds_differ() {
        assert_ne!(Rng::new(1).next_u64(), Rng::new(2).next_u64());
    }

    #[test]
    fn range_stays_in_bounds() {
        let mut r = Rng::new(7);
        for _ in 0..10_000 {
            let v = r.range_f32(0.25, 0.45);
            assert!((0.25..0.45).contains(&v), "{v}");
        }
    }
}

#[cfg(test)]
mod spread_tests {
    use super::*;

    #[test]
    fn first_pick_varies_across_nearby_seeds() {
        let base = 1_797_637_000_000_000_000u64;
        let mut counts = [0usize; 7];
        for i in 0..7000u64 {
            // Like a clock-based seed: Windows clock (100 ns steps) mixed with a round counter.
            let mut r = Rng::new((base + i * 1_700_000_100) ^ ((i % 5 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)));
            counts[r.below(7)] += 1;
        }
        assert!(counts.iter().all(|&c| c > 700), "{counts:?}");
    }

    #[test]
    fn seeds_one_bit_apart_are_uncorrelated() {
        let same = (0..5000u64)
            .filter(|&i| {
                let s = i.wrapping_mul(0x2545_F491_4F6C_DD1D);
                Rng::new(s).below(7) == Rng::new(s ^ 1).below(7)
            })
            .count();
        // Independent picks agree ~1/7 of the time (~714).
        assert!((550..900).contains(&same), "{same}");
    }
}
