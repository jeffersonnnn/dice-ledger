//! Luck score: how far a session's results deviate from what the dice
//! should produce on average.
//!
//! Earlier versions used the naive `count * (sides + 1) / 2` mean for every
//! roll. That is wrong in two common cases:
//!
//! * keep-highest / keep-lowest (`4d6kh3`, `2d20kl1`): the naive mean counts
//!   dropped dice and ignores the order-statistic bias, so advantage rolls
//!   looked unusually lucky.
//! * exploding dice (`3d6!`): rerolled maximums raise the expected value per
//!   die, so exploding sessions also looked lucky.
//!
//! The expected value is now derived from order statistics for keep rolls
//! and from the closed-form exploding mean for exploding rolls. A zero
//! variance session (for example only `1d1` rolls) no longer divides by zero.

use std::fmt;

/// Which dice in a pool count toward the total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    All,
    Highest(u32),
    Lowest(u32),
}

/// The shape of a single dice term, independent of the values rolled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RollShape {
    pub count: u32,
    pub sides: u32,
    pub keep: Keep,
    pub exploding: bool,
}

impl RollShape {
    pub fn plain(count: u32, sides: u32) -> Self {
        RollShape {
            count,
            sides,
            keep: Keep::All,
            exploding: false,
        }
    }

    /// Number of dice that actually contribute to the total.
    pub fn kept(&self) -> u32 {
        match self.keep {
            Keep::All => self.count,
            Keep::Highest(k) | Keep::Lowest(k) => k.min(self.count),
        }
    }

    /// A one-sided die cannot meaningfully explode (it would never stop),
    /// so the roller treats it as a plain die and so do we.
    fn explodes(&self) -> bool {
        self.exploding && self.sides > 1
    }
}

/// Expected value of a single die.
pub fn die_mean(sides: u32, exploding: bool) -> f64 {
    if sides == 0 {
        return 0.0;
    }
    let s = sides as f64;
    let base = (s + 1.0) / 2.0;
    if exploding && sides > 1 {
        // E[X] = E[Y] + P(Y = s) * E[X]  =>  E[X] = E[Y] * s / (s - 1)
        base * s / (s - 1.0)
    } else {
        base
    }
}

/// Variance of a single die.
pub fn die_variance(sides: u32, exploding: bool) -> f64 {
    if sides <= 1 {
        return 0.0;
    }
    let s = sides as f64;
    if exploding {
        let m = die_mean(sides, true);
        let ey2 = (s + 1.0) * (2.0 * s + 1.0) / 6.0;
        // X = Y + [Y = s] X'  =>  E[X^2] (1 - 1/s) = E[Y^2] + 2 * E[X]
        let ex2 = (ey2 + 2.0 * m) / (1.0 - 1.0 / s);
        ex2 - m * m
    } else {
        (s * s - 1.0) / 12.0
    }
}

fn binomial(n: u32, k: u32) -> f64 {
    if k > n {
        return 0.0;
    }
    let k = k.min(n - k);
    let mut acc = 1.0;
    for i in 0..k {
        acc *= (n - i) as f64;
        acc /= (i + 1) as f64;
    }
    acc
}

/// Probability that at least `m` of `n` independent trials succeed.
fn at_least(n: u32, m: u32, p: f64) -> f64 {
    if m == 0 {
        return 1.0;
    }
    (m..=n)
        .map(|j| binomial(n, j) * p.powi(j as i32) * (1.0 - p).powi((n - j) as i32))
        .sum()
}

/// Expected value of the `rank`-th smallest of `n` fair dice (1-based).
fn order_stat_mean(n: u32, sides: u32, rank: u32) -> f64 {
    let s = sides as f64;
    // E[X] = sum_{v=1}^{s} P(X >= v); X_(rank) >= v iff at least
    // n - rank + 1 dice show v or more.
    (1..=sides)
        .map(|v| {
            let p = (s - v as f64 + 1.0) / s;
            at_least(n, n - rank + 1, p)
        })
        .sum()
}

/// Expected total for a roll shape, excluding any flat modifier.
pub fn expected_total(shape: &RollShape) -> f64 {
    if shape.count == 0 || shape.sides == 0 {
        return 0.0;
    }
    let n = shape.count;
    match shape.keep {
        Keep::Highest(k) | Keep::Lowest(k) if k < n => {
            let k = k.min(n);
            let ranks: Vec<u32> = match shape.keep {
                Keep::Highest(_) => (n - k + 1..=n).collect(),
                _ => (1..=k).collect(),
            };
            let plain: f64 = ranks
                .iter()
                .map(|&r| order_stat_mean(n, shape.sides, r))
                .sum();
            if shape.explodes() {
                // Exact order statistics of exploding dice are unbounded;
                // scale by the per-die explosion factor as an approximation.
                let factor = die_mean(shape.sides, true) / die_mean(shape.sides, false);
                plain * factor
            } else {
                plain
            }
        }
        _ => n as f64 * die_mean(shape.sides, shape.explodes()),
    }
}

/// Approximate variance of a roll shape's total. For keep rolls this uses
/// the per-die variance of the kept dice, which slightly overestimates the
/// spread but keeps the score conservative.
pub fn expected_variance(shape: &RollShape) -> f64 {
    shape.kept() as f64 * die_variance(shape.sides, shape.explodes())
}

/// Summary of how lucky a session has been.
#[derive(Debug, Clone, PartialEq)]
pub struct LuckReport {
    pub rolls: usize,
    pub observed_mean: f64,
    pub expected_mean: f64,
    /// Standardised deviation: positive is lucky, negative is unlucky.
    pub score: f64,
}

impl LuckReport {
    pub fn verdict(&self) -> &'static str {
        match self.score {
            s if s >= 2.0 => "blessed",
            s if s >= 0.5 => "lucky",
            s if s > -0.5 => "fair",
            s if s > -2.0 => "unlucky",
            _ => "cursed",
        }
    }
}

impl fmt::Display for LuckReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "luck {:+.2} ({}) over {} rolls: average {:.2} vs expected {:.2}",
            self.score,
            self.verdict(),
            self.rolls,
            self.observed_mean,
            self.expected_mean
        )
    }
}

/// Compute a luck report from `(shape, dice_total)` pairs, where
/// `dice_total` excludes any flat modifier.
pub fn luck_score(samples: &[(RollShape, i64)]) -> Option<LuckReport> {
    if samples.is_empty() {
        return None;
    }
    let mut observed = 0.0;
    let mut expected = 0.0;
    let mut variance = 0.0;
    for (shape, total) in samples {
        observed += *total as f64;
        expected += expected_total(shape);
        variance += expected_variance(shape);
    }
    let n = samples.len() as f64;
    let score = if variance > f64::EPSILON {
        (observed - expected) / variance.sqrt()
    } else {
        0.0
    };
    Some(LuckReport {
        rolls: samples.len(),
        observed_mean: observed / n,
        expected_mean: expected / n,
        score,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn plain_mean_matches_naive() {
        assert!(close(expected_total(&RollShape::plain(3, 6)), 10.5));
    }

    #[test]
    fn keep_highest_uses_order_statistics() {
        let shape = RollShape {
            count: 4,
            sides: 6,
            keep: Keep::Highest(3),
            exploding: false,
        };
        assert!(close(expected_total(&shape), 12.2446));
    }

    #[test]
    fn advantage_and_disadvantage() {
        let adv = RollShape { count: 2, sides: 20, keep: Keep::Highest(1), exploding: false };
        let dis = RollShape { count: 2, sides: 20, keep: Keep::Lowest(1), exploding: false };
        assert!(close(expected_total(&adv), 13.825));
        assert!(close(expected_total(&dis), 7.175));
    }

    #[test]
    fn keep_more_than_rolled_is_plain() {
        let shape = RollShape { count: 2, sides: 6, keep: Keep::Highest(5), exploding: false };
        assert!(close(expected_total(&shape), 7.0));
    }

    #[test]
    fn exploding_raises_mean() {
        assert!(close(die_mean(6, true), 4.2));
        assert!(close(die_mean(1, true), 1.0));
        assert!(die_variance(6, true) > die_variance(6, false));
    }

    #[test]
    fn zero_variance_does_not_panic() {
        let report = luck_score(&[(RollShape::plain(1, 1), 1)]).unwrap();
        assert_eq!(report.score, 0.0);
        assert_eq!(report.verdict(), "fair");
    }

    #[test]
    fn average_advantage_rolls_are_fair() {
        let adv = RollShape { count: 2, sides: 20, keep: Keep::Highest(1), exploding: false };
        let samples = vec![(adv, 14), (adv, 13), (adv, 14), (adv, 14)];
        let report = luck_score(&samples).unwrap();
        assert!(report.score.abs() < 0.5, "score was {}", report.score);
    }

    #[test]
    fn empty_session_has_no_report() {
        assert!(luck_score(&[]).is_none());
    }
}
