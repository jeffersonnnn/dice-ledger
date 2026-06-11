//! Per-face counting shared by the histogram and luck calculations.
//!
//! Previously the histogram and the luck score each walked the raw roll
//! results on their own, duplicating bounds checks and summation. `Tally`
//! does that bookkeeping once so the higher-level reports only deal with
//! already-aggregated numbers.

/// Aggregated counts for a single die size.
#[derive(Debug, Clone, PartialEq)]
pub struct Tally {
    sides: u32,
    counts: Vec<u64>,
    total: u64,
    sum: u64,
    rejected: u64,
}

impl Tally {
    /// Creates an empty tally for a die with `sides` faces.
    ///
    /// # Panics
    ///
    /// Panics if `sides` is zero.
    pub fn new(sides: u32) -> Self {
        assert!(sides > 0, "a die must have at least one side");
        Tally {
            sides,
            counts: vec![0; sides as usize],
            total: 0,
            sum: 0,
            rejected: 0,
        }
    }

    /// Builds a tally from an iterator of face results.
    pub fn from_results<I>(sides: u32, results: I) -> Self
    where
        I: IntoIterator<Item = u32>,
    {
        let mut tally = Tally::new(sides);
        for face in results {
            tally.record(face);
        }
        tally
    }

    /// Records a single face. Returns `false` (and counts it as rejected)
    /// if the face is outside `1..=sides`.
    pub fn record(&mut self, face: u32) -> bool {
        if face == 0 || face > self.sides {
            self.rejected += 1;
            return false;
        }
        self.counts[(face - 1) as usize] += 1;
        self.total += 1;
        self.sum += u64::from(face);
        true
    }

    pub fn sides(&self) -> u32 {
        self.sides
    }

    /// Number of accepted results.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// Number of results that were out of range for this die.
    pub fn rejected(&self) -> u64 {
        self.rejected
    }

    /// Count for a specific face, or zero if the face is out of range.
    pub fn count(&self, face: u32) -> u64 {
        if face == 0 || face > self.sides {
            return 0;
        }
        self.counts[(face - 1) as usize]
    }

    /// Counts indexed by `face - 1`.
    pub fn counts(&self) -> &[u64] {
        &self.counts
    }

    /// Observed mean, or `None` if nothing has been recorded.
    pub fn mean(&self) -> Option<f64> {
        if self.total == 0 {
            None
        } else {
            Some(self.sum as f64 / self.total as f64)
        }
    }

    /// Mean of a fair die with this many sides.
    pub fn expected_mean(&self) -> f64 {
        (f64::from(self.sides) + 1.0) / 2.0
    }

    /// Variance of a single roll of a fair die with this many sides.
    pub fn expected_variance(&self) -> f64 {
        let s = f64::from(self.sides);
        (s * s - 1.0) / 12.0
    }

    /// Expected count per face under a uniform distribution.
    pub fn expected_per_face(&self) -> f64 {
        self.total as f64 / f64::from(self.sides)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_valid_faces() {
        let tally = Tally::from_results(6, vec![1, 6, 6, 3]);
        assert_eq!(tally.total(), 4);
        assert_eq!(tally.count(6), 2);
        assert_eq!(tally.count(2), 0);
        assert_eq!(tally.mean(), Some(4.0));
    }

    #[test]
    fn rejects_out_of_range_faces() {
        let tally = Tally::from_results(4, vec![0, 5, 2]);
        assert_eq!(tally.total(), 1);
        assert_eq!(tally.rejected(), 2);
    }

    #[test]
    fn expected_values_for_d6() {
        let tally = Tally::new(6);
        assert_eq!(tally.expected_mean(), 3.5);
        assert!((tally.expected_variance() - 35.0 / 12.0).abs() < 1e-12);
        assert_eq!(tally.mean(), None);
    }
}
