//! Random number sources for rolling dice.
//!
//! Rolling logic never talks to a concrete RNG directly. It goes through the
//! [`DieSource`] trait, which lets the same code run in three modes:
//!
//! * [`SeededRng::from_entropy`] for normal play.
//! * [`SeededRng::new`] for reproducible sessions when testing homebrew
//!   mechanics.
//! * [`ScriptedRolls`] for unit tests that need exact face values, such as
//!   checking that exploding dice chain correctly.
//!
//! The generator is a small SplitMix64 implementation. It is not
//! cryptographically secure, but it is fast, has good statistical quality
//! for dice, and needs no external dependencies.

use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

/// Something that can produce the result of a single die roll.
pub trait DieSource {
    /// Roll one die with `sides` faces and return a value in `1..=sides`.
    ///
    /// Implementations must return `1` when `sides` is `0` or `1`, so that
    /// callers never have to special-case degenerate dice.
    fn roll_die(&mut self, sides: u32) -> u32;

    /// The seed this source was created with, if it is reproducible.
    fn seed(&self) -> Option<u64> {
        None
    }
}

/// A seedable SplitMix64 pseudo-random generator.
#[derive(Debug, Clone)]
pub struct SeededRng {
    seed: u64,
    state: u64,
}

impl SeededRng {
    /// Create a generator from an explicit seed. The same seed always
    /// produces the same sequence of rolls.
    pub fn new(seed: u64) -> Self {
        SeededRng { seed, state: seed }
    }

    /// Create a generator seeded from the system clock and process id.
    ///
    /// The chosen seed is still recorded, so a surprising session can be
    /// replayed later via [`DieSource::seed`].
    pub fn from_entropy() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let pid = u64::from(std::process::id());
        let local = 0u8;
        let addr = &local as *const u8 as u64;
        let mut mixer = SeededRng::new(nanos ^ pid.rotate_left(32) ^ addr);
        SeededRng::new(mixer.next_u64())
    }

    /// Advance the generator and return the next 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Return a uniformly distributed value in `0..n` without modulo bias.
    ///
    /// `n` must be non-zero.
    fn below(&mut self, n: u64) -> u64 {
        debug_assert!(n > 0, "range must be non-empty");
        // Reject the low values that would make some residues more likely.
        let threshold = n.wrapping_neg() % n;
        loop {
            let x = self.next_u64();
            if x >= threshold {
                return x % n;
            }
        }
    }
}

impl DieSource for SeededRng {
    fn roll_die(&mut self, sides: u32) -> u32 {
        if sides <= 1 {
            return 1;
        }
        self.below(u64::from(sides)) as u32 + 1
    }

    fn seed(&self) -> Option<u64> {
        Some(self.seed)
    }
}

/// A die source that replays a fixed list of faces, for tests.
///
/// Values are clamped into `1..=sides` so a script written for a d20 still
/// behaves sensibly if reused on a d6. Once the script is exhausted every
/// roll returns `1`.
#[derive(Debug, Clone, Default)]
pub struct ScriptedRolls {
    faces: VecDeque<u32>,
}

impl ScriptedRolls {
    /// Build a scripted source from the faces to return, in order.
    pub fn new<I: IntoIterator<Item = u32>>(faces: I) -> Self {
        ScriptedRolls {
            faces: faces.into_iter().collect(),
        }
    }

    /// Number of scripted faces not yet consumed.
    pub fn remaining(&self) -> usize {
        self.faces.len()
    }
}

impl DieSource for ScriptedRolls {
    fn roll_die(&mut self, sides: u32) -> u32 {
        let max = sides.max(1);
        self.faces.pop_front().unwrap_or(1).clamp(1, max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_sequence() {
        let mut a = SeededRng::new(42);
        let mut b = SeededRng::new(42);
        for _ in 0..100 {
            assert_eq!(a.roll_die(20), b.roll_die(20));
        }
    }

    #[test]
    fn different_seeds_diverge() {
        let mut a = SeededRng::new(1);
        let mut b = SeededRng::new(2);
        let left: Vec<u32> = (0..20).map(|_| a.roll_die(100)).collect();
        let right: Vec<u32> = (0..20).map(|_| b.roll_die(100)).collect();
        assert_ne!(left, right);
    }

    #[test]
    fn rolls_stay_in_range() {
        let mut rng = SeededRng::new(7);
        for sides in [2u32, 4, 6, 8, 10, 12, 20, 100] {
            for _ in 0..1_000 {
                let r = rng.roll_die(sides);
                assert!((1..=sides).contains(&r), "d{} rolled {}", sides, r);
            }
        }
    }

    #[test]
    fn degenerate_dice_return_one() {
        let mut rng = SeededRng::new(0);
        assert_eq!(rng.roll_die(0), 1);
        assert_eq!(rng.roll_die(1), 1);
    }

    #[test]
    fn every_face_appears() {
        let mut rng = SeededRng::new(12345);
        let mut seen = [false; 6];
        for _ in 0..600 {
            seen[(rng.roll_die(6) - 1) as usize] = true;
        }
        assert!(seen.iter().all(|&s| s));
    }

    #[test]
    fn seed_is_reported() {
        assert_eq!(SeededRng::new(99).seed(), Some(99));
        assert!(SeededRng::from_entropy().seed().is_some());
        assert_eq!(ScriptedRolls::new([1]).seed(), None);
    }

    #[test]
    fn scripted_rolls_replay_and_clamp() {
        let mut s = ScriptedRolls::new([6, 6, 3, 9]);
        assert_eq!(s.roll_die(6), 6);
        assert_eq!(s.roll_die(6), 6);
        assert_eq!(s.roll_die(6), 3);
        assert_eq!(s.roll_die(6), 6);
        assert_eq!(s.remaining(), 0);
        assert_eq!(s.roll_die(6), 1);
    }
}
