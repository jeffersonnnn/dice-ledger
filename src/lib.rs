//! dice-ledger: a terminal dice roller that logs every roll and reports
//! how fair your luck has been.
//!
//! The crate is split into small modules:
//!
//! * [`notation`] parses dice expressions such as `4d6kh3` or `1d20+5`.
//! * [`rng`] provides the random source, including a seedable mode for
//!   reproducible rolls.
//! * [`ledger`] records rolls with timestamps and labels to a session file.
//! * [`stats`] builds per-die histograms and compares them to a fair die.

pub mod ledger;
pub mod notation;
pub mod rng;
pub mod stats;

pub use stats::{histograms_by_die, Histogram, HistogramRow, StatsError};
