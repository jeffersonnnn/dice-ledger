//! Core library for dice-ledger.
//!
//! The crate is organised around a few shared types that the notation parser,
//! the roller, the session log and the statistics reporter all agree on.
//! The implementations of those components are added in later commits; this
//! module establishes the vocabulary they share.

use std::fmt;

/// Errors produced anywhere in dice-ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The dice expression could not be parsed.
    Parse { input: String, reason: String },
    /// The expression parsed but describes an impossible roll
    /// (e.g. zero-sided dice or keeping more dice than were rolled).
    InvalidRoll(String),
    /// Reading or writing the session file failed.
    Io(String),
    /// The command line arguments were not understood.
    Usage(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Parse { input, reason } => {
                write!(f, "could not parse '{}': {}", input, reason)
            }
            Error::InvalidRoll(msg) => write!(f, "invalid roll: {}", msg),
            Error::Io(msg) => write!(f, "session file error: {}", msg),
            Error::Usage(msg) => write!(f, "usage error: {}", msg),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Error::Io(err.to_string())
    }
}

/// Convenience result alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Which dice survive a keep operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// Keep every die rolled.
    All,
    /// Keep the N highest dice (`kh`).
    Highest(u32),
    /// Keep the N lowest dice (`kl`).
    Lowest(u32),
}

impl Default for Keep {
    fn default() -> Self {
        Keep::All
    }
}

/// A single result from rolling one die.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DieResult {
    /// Number of faces on the die that produced this value.
    pub sides: u32,
    /// The face that came up, in `1..=sides`.
    pub value: u32,
    /// Whether the die counts toward the total after keep rules.
    pub kept: bool,
    /// Whether this die was added because a previous die exploded.
    pub from_explosion: bool,
}

impl DieResult {
    /// Create a kept, non-exploded die result.
    pub fn new(sides: u32, value: u32) -> Self {
        DieResult {
            sides,
            value,
            kept: true,
            from_explosion: false,
        }
    }
}

/// The full outcome of evaluating a dice expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollOutcome {
    /// The expression as the user typed it.
    pub expression: String,
    /// Every individual die rolled, including dropped and exploded dice.
    pub dice: Vec<DieResult>,
    /// Flat modifier applied after summing kept dice.
    pub modifier: i64,
}

impl RollOutcome {
    /// Sum of all kept dice plus the modifier.
    pub fn total(&self) -> i64 {
        let dice_sum: i64 = self
            .dice
            .iter()
            .filter(|d| d.kept)
            .map(|d| d.value as i64)
            .sum();
        dice_sum + self.modifier
    }

    /// Iterator over the dice that count toward the total.
    pub fn kept_dice(&self) -> impl Iterator<Item = &DieResult> {
        self.dice.iter().filter(|d| d.kept)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn total_ignores_dropped_dice() {
        let mut dropped = DieResult::new(6, 1);
        dropped.kept = false;
        let outcome = RollOutcome {
            expression: "2d6kh1+3".to_string(),
            dice: vec![DieResult::new(6, 5), dropped],
            modifier: 3,
        };
        assert_eq!(outcome.total(), 8);
        assert_eq!(outcome.kept_dice().count(), 1);
    }

    #[test]
    fn error_display_is_readable() {
        let err = Error::Parse {
            input: "3x6".to_string(),
            reason: "expected 'd'".to_string(),
        };
        assert_eq!(err.to_string(), "could not parse '3x6': expected 'd'");
    }
}
