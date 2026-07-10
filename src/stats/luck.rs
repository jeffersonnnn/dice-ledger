//! Luck score: how far a session's rolls drift from what fair dice predict.
//!
//! Every recorded die contributes its face value to an observed total and
//! its theoretical mean to an expected total. Because each die is uniform on
//! `1..=sides`, its variance is `(sides^2 - 1) / 12`. Summing those
//! variances lets us express the session's deviation as a z-score, which is
//! comparable across sessions that mix different die sizes.

use std::fmt;

use super::{expected_mean, expected_variance};

/// A coarse, human-friendly description of a luck z-score.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Cursed,
    Unlucky,
    Average,
    Lucky,
    Blessed,
}

impl Verdict {
    /// Buckets a z-score into a verdict using one and two standard deviations.
    pub fn from_z(z: f64) -> Self {
        if z <= -2.0 {
            Verdict::Cursed
        } else if z <= -1.0 {
            Verdict::Unlucky
        } else if z < 1.0 {
            Verdict::Average
        } else if z < 2.0 {
            Verdict::Lucky
        } else {
            Verdict::Blessed
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Verdict::Cursed => "cursed",
            Verdict::Unlucky => "unlucky",
            Verdict::Average => "about average",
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

/// Running accumulator for a session's luck.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LuckScore {
    dice: u64,
    observed_total: f64,
    expected_total: f64,
    variance_total: f64,
}

impl LuckScore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds a score from `(sides, face)` pairs.
    pub fn from_faces<I>(faces: I) -> Self
    where
        I: IntoIterator<Item = (u32, u32)>,
    {
        let mut score = Self::new();
        for (sides, face) in faces {
            score.record(sides, face);
        }
        score
    }

    /// Records a single die result. Returns `false` (and ignores the value)
    /// if the face is not a legal result for a die with `sides` faces.
    pub fn record(&mut self, sides: u32, face: u32) -> bool {
        if sides == 0 || face == 0 || face > sides {
            return false;
        }
        self.dice += 1;
        self.observed_total += f64::from(face);
        self.expected_total += expected_mean(sides);
        self.variance_total += expected_variance(sides);
        true
    }

    /// Folds another accumulator into this one, e.g. to combine labels.
    pub fn merge(&mut self, other: &LuckScore) {
        self.dice += other.dice;
        self.observed_total += other.observed_total;
        self.expected_total += other.expected_total;
        self.variance_total += other.variance_total;
    }

    pub fn dice(&self) -> u64 {
        self.dice
    }

    pub fn observed_mean(&self) -> Option<f64> {
        (self.dice > 0).then(|| self.observed_total / self.dice as f64)
    }

    pub fn expected_mean(&self) -> Option<f64> {
        (self.dice > 0).then(|| self.expected_total / self.dice as f64)
    }

    /// Raw difference between observed and expected pip totals.
    pub fn deviation(&self) -> f64 {
        self.observed_total - self.expected_total
    }

    /// Standardised deviation. `None` when there is no variance to measure
    /// against (no dice yet, or only single-sided dice).
    pub fn z_score(&self) -> Option<f64> {
        if self.variance_total <= 0.0 {
            return None;
        }
        Some(self.deviation() / self.variance_total.sqrt())
    }

    /// The z-score mapped onto -100..=100, saturating at three sigma.
    pub fn score(&self) -> Option<i32> {
        self.z_score()
            .map(|z| ((z.clamp(-3.0, 3.0) / 3.0) * 100.0).round() as i32)
    }

    pub fn verdict(&self) -> Option<Verdict> {
        self.z_score().map(Verdict::from_z)
    }
}

impl fmt::Display for LuckScore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (
            self.score(),
            self.verdict(),
            self.observed_mean(),
            self.expected_mean(),
        ) {
            (Some(score), Some(verdict), Some(obs), Some(exp)) => write!(
                f,
                "luck {:+} ({}) - avg {:.2} vs expected {:.2} over {} dice",
                score, verdict, obs, exp, self.dice
            ),
            _ => f.write_str("luck: not enough rolls to judge"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_session_has_no_score() {
        let luck = LuckScore::new();
        assert_eq!(luck.z_score(), None);
        assert_eq!(luck.verdict(), None);
        assert_eq!(luck.to_string(), "luck: not enough rolls to judge");
    }

    #[test]
    fn balanced_rolls_are_average() {
        let luck = LuckScore::from_faces([(6, 1), (6, 6), (6, 2), (6, 5), (6, 3), (6, 4)]);
        assert_eq!(luck.dice(), 6);
        assert!(luck.deviation().abs() < 1e-9);
        assert_eq!(luck.score(), Some(0));
        assert_eq!(luck.verdict(), Some(Verdict::Average));
    }

    #[test]
    fn streak_of_maximums_is_blessed() {
        let luck = LuckScore::from_faces(std::iter::repeat((20, 20)).take(10));
        assert_eq!(luck.verdict(), Some(Verdict::Blessed));
        assert_eq!(luck.score(), Some(100));
    }

    #[test]
    fn streak_of_ones_is_cursed() {
        let luck = LuckScore::from_faces(std::iter::repeat((20, 1)).take(10));
        assert_eq!(luck.verdict(), Some(Verdict::Cursed));
        assert_eq!(luck.score(), Some(-100));
    }

    #[test]
    fn rejects_impossible_faces() {
        let mut luck = LuckScore::new();
        assert!(!luck.record(6, 7));
        assert!(!luck.record(6, 0));
        assert!(!luck.record(0, 1));
        assert_eq!(luck.dice(), 0);
    }

    #[test]
    fn single_sided_dice_have_no_variance() {
        let luck = LuckScore::from_faces([(1, 1), (1, 1)]);
        assert_eq!(luck.dice(), 2);
        assert_eq!(luck.z_score(), None);
    }

    #[test]
    fn merge_combines_sessions() {
        let mut a = LuckScore::from_faces([(6, 6)]);
        let b = LuckScore::from_faces([(6, 1)]);
        a.merge(&b);
        assert_eq!(a.dice(), 2);
        assert_eq!(a.verdict(), Some(Verdict::Average));
    }
}
