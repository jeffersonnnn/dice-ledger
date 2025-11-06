//! dice-ledger: a terminal dice roller that logs every roll and reports
//! statistics on how fair your luck has been.

pub mod notation;

pub use notation::{DiceExpr, Keep, ParseError};
