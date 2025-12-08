//! dice-ledger: a terminal dice roller that keeps an honest record.
//!
//! The crate is organised into small modules:
//!
//! * [`notation`] parses dice expressions such as `4d6kh3` or `1d20+5`.
//! * [`rng`] provides the random sources that rolls are drawn from,
//!   including a seedable generator for reproducible sessions.

pub mod notation;
pub mod rng;
