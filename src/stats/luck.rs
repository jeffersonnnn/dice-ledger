//! Luck scoring.
//!
//! The luck score is a z-score that compares the total of every die rolled in
//! a session against the total you would expect from fair dice. Each die's
//! variance is accumulated, so a session mixing d4s and d20s is weighted
//! correctly.
//!
//! A score near zero means your dice behaved as expected. Positive scores mean
//! you rolled higher than expected, and negative scores mean lower.

use std::fmt;

/// Values smaller than this are shown as zero so the output never shows `-0.00`.
const DISPLAY_EPSILON: f64 = 0.005;

/// Returns the expected mean and variance of a single fair die with `sides` faces.
///
/// Returns `None` for a zero-sided die, which cannot be rolled.
pub fn die_moments(sides: u32) -> Option<(f64, f64)> {
    if sides == 0 {
        return None;
    }
    let s = f64::from(sides);
    let mean = (s + 1.0) / 2.0;
    let variance = (s * s - 1.0) / 12.0;
    Some((mean, variance))
}

/// A human-readable summary of how lucky a session has been.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Not enough information to judge.
    Unknown,
    /// Two or more standard errors below expectation.
    Cursed,
    /// Between one and two standard errors below expectation.
    Unlucky,
    /// Within one standard error of expectation.
    Typical,
    /// Between one and two standard errors above expectation.
    Lucky,
    /// Two or more standard errors above expectation.
    Blessed,
}

impl Verdict {
    /// Classifies a z-score into a verdict.
    pub fn from_score(score: f64) -> Self {
        if !score.is_finite() {
            Verdict::Unknown
        } else if score <= -2.0 {
            Verdict::Cursed
        } else if score <= -1.0 {
            Verdict::Unlucky
        } else if score < 1.0 {
            Verdict::Typical
        } else if score < 2.0 {
            Verdict::Lucky
        } else {
            Verdict::Blessed
        }
    }

    /// Short lowercase label suitable for terminal output.
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Unknown => "unknown",
            Verdict::Cursed => "cursed",
            Verdict::Unlucky => "unlucky",
            Verdict::Typical => "typical",
            Verdict::Lucky => "lucky",
            Verdict::Blessed => "blessed",
        }
    }
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Accumulates individual die results and reports a luck score.
#[derive(Debug, Clone, Default)]
pub struct LuckTracker {
    samples: usize,
    observed_sum: f64,
    expected_sum: f64,
    variance_sum: f64,
}

impl LuckTracker {
    /// Creates an empty tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a single die result. Zero-sided dice are ignored.
    pub fn record_die(&mut self, sides: u32, face: u32) {
        let Some((mean, variance)) = die_moments(sides) else {
            return;
        };
        self.samples += 1;
        self.observed_sum += f64::from(face);
        self.expected_sum += mean;
        self.variance_sum += variance;
    }

    /// Number of dice recorded so far.
    pub fn samples(&self) -> usize {
        self.samples
    }

    /// Difference between the observed total and the expected total.
    pub fn deviation(&self) -> f64 {
        self.observed_sum - self.expected_sum
    }

    /// Mean deviation per die, or `None` if nothing has been rolled.
    pub fn deviation_per_die(&self) -> Option<f64> {
        if self.samples == 0 {
            None
        } else {
            Some(self.deviation() / self.samples as f64)
        }
    }

    /// The luck score as a z-score.
    ///
    /// Returns `None` when no dice have been recorded or when every die had a
    /// single face (zero variance), since no meaningful score exists.
    pub fn score(&self) -> Option<f64> {
        if self.samples == 0 || self.variance_sum <= 0.0 {
            return None;
        }
        let z = self.deviation() / self.variance_sum.sqrt();
        Some(if z.abs() < DISPLAY_EPSILON { 0.0 } else { z })
    }

    /// Human-readable verdict for the current score.
    pub fn verdict(&self) -> Verdict {
        self.score().map_or(Verdict::Unknown, Verdict::from_score)
    }
}

impl fmt::Display for LuckTracker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.score() {
            None if self.samples == 0 => write!(f, "luck: n/a (no dice rolled yet)"),
            None => write!(f, "luck: n/a (only fixed-value dice rolled)"),
            Some(z) => {
                let noun = if self.samples == 1 { "die" } else { "dice" };
                write!(
                    f,
                    "luck: {:+.2}σ ({}) over {} {}",
                    z,
                    self.verdict(),
                    self.samples,
                    noun
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moments_of_d6() {
        let (mean, var) = die_moments(6).unwrap();
        assert!((mean - 3.5).abs() < 1e-9);
        assert!((var - 35.0 / 12.0).abs() < 1e-9);
    }

    #[test]
    fn zero_sided_die_has_no_moments() {
        assert!(die_moments(0).is_none());
    }

    #[test]
    fn empty_tracker_has_no_score() {
        let t = LuckTracker::new();
        assert_eq!(t.score(), None);
        assert_eq!(t.verdict(), Verdict::Unknown);
        assert_eq!(t.to_string(), "luck: n/a (no dice rolled yet)");
    }

    #[test]
    fn d1_only_has_no_score() {
        let mut t = LuckTracker::new();
        t.record_die(1, 1);
        assert_eq!(t.samples(), 1);
        assert_eq!(t.score(), None);
        assert_eq!(t.to_string(), "luck: n/a (only fixed-value dice rolled)");
    }

    #[test]
    fn perfectly_average_session_is_typical() {
        let mut t = LuckTracker::new();
        for face in 1..=6 {
            t.record_die(6, face);
        }
        assert_eq!(t.score(), Some(0.0));
        assert_eq!(t.verdict(), Verdict::Typical);
        assert!(t.to_string().starts_with("luck: +0.00σ (typical)"));
    }

    #[test]
    fn many_max_rolls_are_blessed() {
        let mut t = LuckTracker::new();
        for _ in 0..10 {
            t.record_die(20, 20);
        }
        assert_eq!(t.verdict(), Verdict::Blessed);
    }

    #[test]
    fn many_min_rolls_are_cursed() {
        let mut t = LuckTracker::new();
        for _ in 0..10 {
            t.record_die(20, 1);
        }
        assert_eq!(t.verdict(), Verdict::Cursed);
        assert!(t.to_string().contains("cursed"));
    }

    #[test]
    fn singular_die_wording() {
        let mut t = LuckTracker::new();
        t.record_die(20, 11);
        assert!(t.to_string().ends_with("over 1 die"));
    }

    #[test]
    fn verdict_thresholds() {
        assert_eq!(Verdict::from_score(-2.5), Verdict::Cursed);
        assert_eq!(Verdict::from_score(-1.5), Verdict::Unlucky);
        assert_eq!(Verdict::from_score(0.3), Verdict::Typical);
        assert_eq!(Verdict::from_score(1.5), Verdict::Lucky);
        assert_eq!(Verdict::from_score(3.0), Verdict::Blessed);
        assert_eq!(Verdict::from_score(f64::NAN), Verdict::Unknown);
    }
}
