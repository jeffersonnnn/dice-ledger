//! dice-ledger: a terminal dice roller that logs every roll and reports
//! statistics on how fair your luck has been.

pub mod ledger;
pub mod notation;
pub mod rng;

pub use ledger::{DieResult, LedgerError, RollRecord, SessionLog};
