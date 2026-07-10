//! Statistics over logged rolls: per-face tallies for histograms and a
//! session-wide luck score.

pub mod luck;
pub mod tally;

pub use luck::{LuckScore, Verdict};
pub use tally::*;

/// Mean of a fair die with `sides` faces numbered `1..=sides`.
pub fn expected_mean(sides: u32) -> f64 {
    (f64::from(sides) + 1.0) / 2.0
}

/// Variance of a fair die with `sides` faces numbered `1..=sides`.
pub fn expected_variance(sides: u32) -> f64 {
    let n = f64::from(sides);
    (n * n - 1.0) / 12.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d6_moments() {
        assert!((expected_mean(6) - 3.5).abs() < 1e-9);
        assert!((expected_variance(6) - 35.0 / 12.0).abs() < 1e-9);
    }

    #[test]
    fn d1_has_zero_variance() {
        assert_eq!(expected_variance(1), 0.0);
    }
}
