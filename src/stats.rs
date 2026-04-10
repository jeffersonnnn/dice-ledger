//! Roll statistics.
//!
//! This module turns raw die results into per-die histograms and compares
//! them against the expected uniform distribution of a fair die. It is
//! intentionally independent of the ledger format so it can be fed from a
//! live session, a parsed session file, or a seeded test run.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

/// Errors that can occur while collecting statistics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatsError {
    /// A histogram cannot be built for a die with zero sides.
    ZeroSides,
    /// A recorded face was outside `1..=sides`.
    FaceOutOfRange { face: u32, sides: u32 },
}

impl fmt::Display for StatsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StatsError::ZeroSides => write!(f, "a die must have at least one side"),
            StatsError::FaceOutOfRange { face, sides } => {
                write!(f, "face {} is not valid for a d{}", face, sides)
            }
        }
    }
}

impl Error for StatsError {}

/// A single row of a histogram: one face of the die.
#[derive(Debug, Clone, PartialEq)]
pub struct HistogramRow {
    /// The face value (1-based).
    pub face: u32,
    /// How many times this face was rolled.
    pub count: u64,
    /// How many times this face would be rolled on average with a fair die.
    pub expected: f64,
    /// Percentage deviation from the expected count (`+` means rolled more often).
    pub deviation_pct: f64,
}

/// Counts of each face for a single die size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Histogram {
    sides: u32,
    counts: Vec<u64>,
    total: u64,
}

impl Histogram {
    /// Creates an empty histogram for a die with the given number of sides.
    pub fn new(sides: u32) -> Result<Self, StatsError> {
        if sides == 0 {
            return Err(StatsError::ZeroSides);
        }
        Ok(Histogram {
            sides,
            counts: vec![0; sides as usize],
            total: 0,
        })
    }

    /// Number of sides on the die this histogram tracks.
    pub fn sides(&self) -> u32 {
        self.sides
    }

    /// Total number of results recorded.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// Records a single face result.
    pub fn record(&mut self, face: u32) -> Result<(), StatsError> {
        if face == 0 || face > self.sides {
            return Err(StatsError::FaceOutOfRange {
                face,
                sides: self.sides,
            });
        }
        self.counts[(face - 1) as usize] += 1;
        self.total += 1;
        Ok(())
    }

    /// Records every face from an iterator, stopping at the first invalid one.
    pub fn record_all<I>(&mut self, faces: I) -> Result<(), StatsError>
    where
        I: IntoIterator<Item = u32>,
    {
        for face in faces {
            self.record(face)?;
        }
        Ok(())
    }

    /// How many times the given face has been recorded.
    pub fn count(&self, face: u32) -> u64 {
        if face == 0 || face > self.sides {
            0
        } else {
            self.counts[(face - 1) as usize]
        }
    }

    /// Expected count for each face under a fair uniform distribution.
    pub fn expected_per_face(&self) -> f64 {
        self.total as f64 / self.sides as f64
    }

    /// Per-face breakdown of actual vs. expected counts.
    pub fn rows(&self) -> Vec<HistogramRow> {
        let expected = self.expected_per_face();
        self.counts
            .iter()
            .enumerate()
            .map(|(i, &count)| {
                let deviation_pct = if expected > 0.0 {
                    (count as f64 - expected) / expected * 100.0
                } else {
                    0.0
                };
                HistogramRow {
                    face: i as u32 + 1,
                    count,
                    expected,
                    deviation_pct,
                }
            })
            .collect()
    }

    /// Pearson's chi-squared statistic against a uniform distribution.
    ///
    /// Larger values mean the observed results are less consistent with a
    /// fair die. Returns `0.0` when nothing has been recorded yet.
    pub fn chi_squared(&self) -> f64 {
        let expected = self.expected_per_face();
        if expected == 0.0 {
            return 0.0;
        }
        self.counts
            .iter()
            .map(|&c| {
                let diff = c as f64 - expected;
                diff * diff / expected
            })
            .sum()
    }

    /// Renders the histogram as text.
    ///
    /// Each bar is drawn with `#`, scaled so the longest bar (or the
    /// expected marker) fits in `width` columns. The expected count is shown
    /// as `|` when the bar falls short of it and `+` when the bar passes it.
    pub fn render(&self, width: usize) -> String {
        let width = width.max(1);
        let expected = self.expected_per_face();
        let max_count = self.counts.iter().copied().max().unwrap_or(0) as f64;
        let scale_max = max_count.max(expected);
        let scale = if scale_max > 0.0 {
            width as f64 / scale_max
        } else {
            0.0
        };
        let label_width = self.sides.to_string().len();
        let marker = ((expected * scale).round() as usize).min(width);

        let mut out = format!(
            "d{} ({} rolls, expected {:.1} per face)\n",
            self.sides, self.total, expected
        );
        for row in self.rows() {
            let filled = ((row.count as f64 * scale).round() as usize).min(width);
            let bar: String = (0..=width)
                .map(|i| {
                    if i == marker && i < filled {
                        '+'
                    } else if i == marker && self.total > 0 {
                        '|'
                    } else if i < filled {
                        '#'
                    } else {
                        ' '
                    }
                })
                .collect();
            out.push_str(&format!(
                "{:>lw$} {} {:>5} ({:+.1}%)\n",
                row.face,
                bar,
                row.count,
                row.deviation_pct,
                lw = label_width
            ));
        }
        out.push_str(&format!("chi-squared: {:.3}\n", self.chi_squared()));
        out
    }
}

/// Groups `(sides, face)` results into one histogram per die size.
pub fn histograms_by_die<I>(results: I) -> Result<BTreeMap<u32, Histogram>, StatsError>
where
    I: IntoIterator<Item = (u32, u32)>,
{
    let mut map: BTreeMap<u32, Histogram> = BTreeMap::new();
    for (sides, face) in results {
        if !map.contains_key(&sides) {
            map.insert(sides, Histogram::new(sides)?);
        }
        if let Some(hist) = map.get_mut(&sides) {
            hist.record(face)?;
        }
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_sides_is_rejected() {
        assert_eq!(Histogram::new(0), Err(StatsError::ZeroSides));
    }

    #[test]
    fn records_and_counts_faces() {
        let mut h = Histogram::new(6).unwrap();
        h.record_all([1, 2, 2, 6]).unwrap();
        assert_eq!(h.total(), 4);
        assert_eq!(h.count(2), 2);
        assert_eq!(h.count(3), 0);
        assert_eq!(h.count(7), 0);
    }

    #[test]
    fn out_of_range_face_is_an_error() {
        let mut h = Histogram::new(4).unwrap();
        assert_eq!(
            h.record(5),
            Err(StatsError::FaceOutOfRange { face: 5, sides: 4 })
        );
        assert!(h.record(0).is_err());
        assert_eq!(h.total(), 0);
    }

    #[test]
    fn perfectly_uniform_has_zero_chi_squared() {
        let mut h = Histogram::new(4).unwrap();
        h.record_all([1, 2, 3, 4, 1, 2, 3, 4]).unwrap();
        assert_eq!(h.expected_per_face(), 2.0);
        assert!(h.chi_squared().abs() < 1e-9);
        assert!(h.rows().iter().all(|r| r.deviation_pct.abs() < 1e-9));
    }

    #[test]
    fn skewed_results_report_deviation() {
        let mut h = Histogram::new(2).unwrap();
        h.record_all([2, 2, 2, 1]).unwrap();
        let rows = h.rows();
        assert!((rows[0].deviation_pct + 50.0).abs() < 1e-9);
        assert!((rows[1].deviation_pct - 50.0).abs() < 1e-9);
        assert!((h.chi_squared() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn groups_results_by_die_size() {
        let map = histograms_by_die([(6, 3), (20, 17), (6, 3), (6, 1)]).unwrap();
        assert_eq!(map.len(), 2);
        assert_eq!(map[&6].total(), 3);
        assert_eq!(map[&6].count(3), 2);
        assert_eq!(map[&20].count(17), 1);
    }

    #[test]
    fn render_includes_every_face() {
        let mut h = Histogram::new(6).unwrap();
        h.record_all([1, 1, 6]).unwrap();
        let text = h.render(20);
        assert!(text.starts_with("d6 (3 rolls"));
        assert_eq!(text.lines().count(), 1 + 6 + 1);
        assert!(text.contains("chi-squared"));
    }

    #[test]
    fn render_empty_histogram_does_not_panic() {
        let h = Histogram::new(8).unwrap();
        let text = h.render(10);
        assert!(text.contains("0 rolls"));
    }
}
