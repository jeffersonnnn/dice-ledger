//! Session statistics: per-die histograms and the luck score.
//!
//! Both reports are now derived from a shared [`Tally`] instead of each
//! re-scanning the raw results.

use std::fmt;

mod tally;

pub use tally::Tally;

/// One row of a histogram.
#[derive(Debug, Clone, PartialEq)]
pub struct Bucket {
    pub face: u32,
    pub observed: u64,
    pub expected: f64,
}

impl Bucket {
    /// Observed minus expected count.
    pub fn deviation(&self) -> f64 {
        self.observed as f64 - self.expected
    }
}

/// Observed vs. expected counts for every face of a die.
#[derive(Debug, Clone, PartialEq)]
pub struct Histogram {
    pub sides: u32,
    pub total: u64,
    pub buckets: Vec<Bucket>,
}

impl Histogram {
    pub fn from_tally(tally: &Tally) -> Self {
        let expected = tally.expected_per_face();
        let buckets = (1..=tally.sides())
            .map(|face| Bucket {
                face,
                observed: tally.count(face),
                expected,
            })
            .collect();
        Histogram {
            sides: tally.sides(),
            total: tally.total(),
            buckets,
        }
    }

    /// Pearson chi-square statistic against a uniform distribution.
    pub fn chi_square(&self) -> f64 {
        self.buckets
            .iter()
            .filter(|b| b.expected > 0.0)
            .map(|b| b.deviation().powi(2) / b.expected)
            .sum()
    }

    /// Renders the histogram as text. Bars are `#`, and the expected count
    /// is marked with `|` (or `+` when it falls inside the bar).
    pub fn render(&self, width: usize) -> String {
        let width = width.max(1);
        let peak = self
            .buckets
            .iter()
            .map(|b| (b.observed as f64).max(b.expected))
            .fold(0.0_f64, f64::max);
        let label_width = self.sides.to_string().len();

        let mut out = String::new();
        for bucket in &self.buckets {
            let scale = |value: f64| -> usize {
                if peak <= 0.0 {
                    0
                } else {
                    ((value / peak) * width as f64).round() as usize
                }
            };
            let filled = scale(bucket.observed as f64).min(width);
            let marker = scale(bucket.expected);

            let mut bar: Vec<char> = vec![' '; width + 1];
            for slot in bar.iter_mut().take(filled) {
                *slot = '#';
            }
            if bucket.expected > 0.0 && marker <= width {
                bar[marker] = if marker < filled { '+' } else { '|' };
            }
            let bar: String = bar.into_iter().collect();

            out.push_str(&format!(
                "{:>lw$} {} {} (exp {:.1})\n",
                bucket.face,
                bar,
                bucket.observed,
                bucket.expected,
                lw = label_width
            ));
        }
        out
    }
}

/// Builds a histogram for a die with `sides` faces from raw results.
pub fn histogram(sides: u32, results: &[u32]) -> Histogram {
    Histogram::from_tally(&Tally::from_results(sides, results.iter().copied()))
}

/// How far a session's average strayed from a fair die's mean.
#[derive(Debug, Clone, PartialEq)]
pub struct LuckScore {
    pub samples: u64,
    pub mean: f64,
    pub expected_mean: f64,
    /// Standard score of the observed mean; positive means rolling high.
    pub z: f64,
}

impl LuckScore {
    pub fn from_tally(tally: &Tally) -> Option<Self> {
        let mean = tally.mean()?;
        let expected_mean = tally.expected_mean();
        let std_err = (tally.expected_variance() / tally.total() as f64).sqrt();
        let z = if std_err > 0.0 {
            (mean - expected_mean) / std_err
        } else {
            0.0
        };
        Some(LuckScore {
            samples: tally.total(),
            mean,
            expected_mean,
            z,
        })
    }

    pub fn verdict(&self) -> &'static str {
        match self.z {
            z if z >= 2.0 => "blessed",
            z if z >= 1.0 => "lucky",
            z if z > -1.0 => "fair",
            z if z > -2.0 => "unlucky",
            _ => "cursed",
        }
    }
}

impl fmt::Display for LuckScore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "luck {:+.2} ({}) - mean {:.2} vs expected {:.2} over {} rolls",
            self.z,
            self.verdict(),
            self.mean,
            self.expected_mean,
            self.samples
        )
    }
}

/// Computes the luck score for raw results, or `None` if there are none.
pub fn luck_score(sides: u32, results: &[u32]) -> Option<LuckScore> {
    LuckScore::from_tally(&Tally::from_results(sides, results.iter().copied()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfectly_uniform_has_zero_chi_square() {
        let h = histogram(4, &[1, 2, 3, 4, 1, 2, 3, 4]);
        assert_eq!(h.total, 8);
        assert!(h.chi_square().abs() < 1e-12);
    }

    #[test]
    fn render_has_one_line_per_face() {
        let h = histogram(6, &[1, 1, 2, 6]);
        assert_eq!(h.render(20).lines().count(), 6);
    }

    #[test]
    fn high_rolls_are_lucky() {
        let score = luck_score(20, &[20, 19, 18, 20, 17, 20]).unwrap();
        assert!(score.z > 0.0);
        assert_eq!(score.verdict(), "blessed");
    }

    #[test]
    fn empty_session_has_no_luck_score() {
        assert!(luck_score(6, &[]).is_none());
    }

    #[test]
    fn single_sided_die_is_always_fair() {
        let score = luck_score(1, &[1, 1, 1]).unwrap();
        assert_eq!(score.z, 0.0);
        assert_eq!(score.verdict(), "fair");
    }
}
