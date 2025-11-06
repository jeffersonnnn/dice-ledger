//! Parsing of common tabletop dice notation.
//!
//! Supported forms (case-insensitive, whitespace ignored):
//!
//! - `d20`, `3d6`, `d%` (percentile, same as `d100`)
//! - `1d20+5`, `2d8-1`, `1d20+5-2` (modifiers are summed)
//! - `4d6kh3` / `4d6k3` (keep highest N), `2d20kl1` (keep lowest N)
//! - `3d6!` (exploding dice: roll again whenever a die shows its max)
//!
//! Suffixes may be combined, e.g. `4d6!kh3+2`.

use std::fmt;
use std::str::FromStr;

/// Maximum number of dice allowed in a single expression.
pub const MAX_DICE: u32 = 1_000;
/// Maximum number of sides allowed on a single die.
pub const MAX_SIDES: u32 = 1_000_000;

/// Which dice to keep after rolling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Highest(u32),
    Lowest(u32),
}

impl Keep {
    pub fn amount(&self) -> u32 {
        match *self {
            Keep::Highest(n) | Keep::Lowest(n) => n,
        }
    }
}

/// A parsed dice expression such as `4d6kh3+2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiceExpr {
    pub count: u32,
    pub sides: u32,
    pub keep: Option<Keep>,
    pub explode: bool,
    pub modifier: i64,
}

impl DiceExpr {
    /// Parse a dice expression from a string.
    pub fn parse(input: &str) -> Result<Self, ParseError> {
        Parser::new(input).parse()
    }

    /// Number of dice that contribute to the total after keep rules.
    pub fn kept_count(&self) -> u32 {
        match self.keep {
            Some(k) => k.amount(),
            None => self.count,
        }
    }
}

impl FromStr for DiceExpr {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        DiceExpr::parse(s)
    }
}

impl fmt::Display for DiceExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}d{}", self.count, self.sides)?;
        if self.explode {
            write!(f, "!")?;
        }
        match self.keep {
            Some(Keep::Highest(n)) => write!(f, "kh{}", n)?,
            Some(Keep::Lowest(n)) => write!(f, "kl{}", n)?,
            None => {}
        }
        if self.modifier > 0 {
            write!(f, "+{}", self.modifier)?;
        } else if self.modifier < 0 {
            write!(f, "-{}", self.modifier.unsigned_abs())?;
        }
        Ok(())
    }
}

/// Errors produced while parsing dice notation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    UnexpectedChar { found: char, pos: usize, expected: &'static str },
    UnexpectedEnd { expected: &'static str },
    NumberTooLarge,
    InvalidCount(u32),
    InvalidSides(u32),
    InvalidKeep { keep: u32, count: u32 },
    DuplicateSuffix(&'static str),
    ExplodeOnSingleSide,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty dice expression"),
            ParseError::UnexpectedChar { found, pos, expected } => {
                write!(f, "unexpected '{}' at position {}, expected {}", found, pos, expected)
            }
            ParseError::UnexpectedEnd { expected } => {
                write!(f, "unexpected end of expression, expected {}", expected)
            }
            ParseError::NumberTooLarge => write!(f, "number is too large"),
            ParseError::InvalidCount(n) => {
                write!(f, "dice count must be between 1 and {}, got {}", MAX_DICE, n)
            }
            ParseError::InvalidSides(n) => {
                write!(f, "die sides must be between 1 and {}, got {}", MAX_SIDES, n)
            }
            ParseError::InvalidKeep { keep, count } => {
                write!(f, "cannot keep {} dice out of {}", keep, count)
            }
            ParseError::DuplicateSuffix(s) => write!(f, "suffix '{}' given more than once", s),
            ParseError::ExplodeOnSingleSide => {
                write!(f, "a one-sided die cannot explode (it would never stop)")
            }
        }
    }
}

impl std::error::Error for ParseError {}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn new(input: &str) -> Self {
        let chars = input
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        Parser { chars, pos: 0 }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn advance(&mut self) {
        self.pos += 1;
    }

    fn error_here(&self, expected: &'static str) -> ParseError {
        match self.peek() {
            Some(found) => ParseError::UnexpectedChar { found, pos: self.pos, expected },
            None => ParseError::UnexpectedEnd { expected },
        }
    }

    /// Consume a run of ASCII digits. Returns `Ok(None)` if no digits are present.
    fn number(&mut self) -> Result<Option<u32>, ParseError> {
        let mut value: Option<u32> = None;
        while let Some(c) = self.peek() {
            let digit = match c.to_digit(10) {
                Some(d) => d,
                None => break,
            };
            let current = value.unwrap_or(0);
            value = Some(
                current
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or(ParseError::NumberTooLarge)?,
            );
            self.advance();
        }
        Ok(value)
    }

    fn required_number(&mut self, expected: &'static str) -> Result<u32, ParseError> {
        match self.number()? {
            Some(n) => Ok(n),
            None => Err(self.error_here(expected)),
        }
    }

    fn parse(mut self) -> Result<DiceExpr, ParseError> {
        if self.chars.is_empty() {
            return Err(ParseError::Empty);
        }

        let count = self.number()?.unwrap_or(1);

        if self.peek() != Some('d') {
            return Err(self.error_here("'d'"));
        }
        self.advance();

        let sides = if self.peek() == Some('%') {
            self.advance();
            100
        } else {
            self.required_number("number of sides")?
        };

        let mut keep: Option<Keep> = None;
        let mut explode = false;
        let mut modifier: i64 = 0;

        while let Some(c) = self.peek() {
            match c {
                '!' => {
                    if explode {
                        return Err(ParseError::DuplicateSuffix("!"));
                    }
                    explode = true;
                    self.advance();
                }
                'k' => {
                    if keep.is_some() {
                        return Err(ParseError::DuplicateSuffix("k"));
                    }
                    self.advance();
                    let lowest = match self.peek() {
                        Some('h') => {
                            self.advance();
                            false
                        }
                        Some('l') => {
                            self.advance();
                            true
                        }
                        _ => false,
                    };
                    let n = self.required_number("number of dice to keep")?;
                    keep = Some(if lowest { Keep::Lowest(n) } else { Keep::Highest(n) });
                }
                '+' | '-' => {
                    let negative = c == '-';
                    self.advance();
                    let n = i64::from(self.required_number("modifier value")?);
                    let delta = if negative { -n } else { n };
                    modifier = modifier
                        .checked_add(delta)
                        .ok_or(ParseError::NumberTooLarge)?;
                }
                _ => return Err(self.error_here("'!', 'k', '+', or '-'")),
            }
        }

        if count == 0 || count > MAX_DICE {
            return Err(ParseError::InvalidCount(count));
        }
        if sides == 0 || sides > MAX_SIDES {
            return Err(ParseError::InvalidSides(sides));
        }
        if explode && sides == 1 {
            return Err(ParseError::ExplodeOnSingleSide);
        }
        if let Some(k) = keep {
            let n = k.amount();
            if n == 0 || n > count {
                return Err(ParseError::InvalidKeep { keep: n, count });
            }
        }

        Ok(DiceExpr { count, sides, keep, explode, modifier })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> DiceExpr {
        DiceExpr::parse(s).unwrap_or_else(|e| panic!("failed to parse {:?}: {}", s, e))
    }

    #[test]
    fn parses_simple_dice() {
        let e = p("3d6");
        assert_eq!(e.count, 3);
        assert_eq!(e.sides, 6);
        assert_eq!(e.keep, None);
        assert!(!e.explode);
        assert_eq!(e.modifier, 0);
    }

    #[test]
    fn count_defaults_to_one() {
        assert_eq!(p("d20").count, 1);
    }

    #[test]
    fn percentile_is_d100() {
        assert_eq!(p("d%").sides, 100);
    }

    #[test]
    fn parses_modifiers() {
        assert_eq!(p("1d20+5").modifier, 5);
        assert_eq!(p("2d8-1").modifier, -1);
        assert_eq!(p("1d20+5-2").modifier, 3);
    }

    #[test]
    fn parses_keep_rules() {
        assert_eq!(p("4d6kh3").keep, Some(Keep::Highest(3)));
        assert_eq!(p("4d6k3").keep, Some(Keep::Highest(3)));
        assert_eq!(p("2d20kl1").keep, Some(Keep::Lowest(1)));
        assert_eq!(p("4d6kh3").kept_count(), 3);
    }

    #[test]
    fn parses_exploding_and_combinations() {
        let e = p(" 4D6!KH3 + 2 ");
        assert!(e.explode);
        assert_eq!(e.keep, Some(Keep::Highest(3)));
        assert_eq!(e.modifier, 2);
    }

    #[test]
    fn display_round_trips() {
        for s in ["3d6", "1d20+5", "2d8-1", "4d6kh3", "2d20kl1", "3d6!", "4d6!kh3+2"] {
            let e = p(s);
            assert_eq!(e.to_string(), s);
            assert_eq!(p(&e.to_string()), e);
        }
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(DiceExpr::parse(""), Err(ParseError::Empty));
        assert_eq!(DiceExpr::parse("0d6"), Err(ParseError::InvalidCount(0)));
        assert_eq!(DiceExpr::parse("1d0"), Err(ParseError::InvalidSides(0)));
        assert_eq!(
            DiceExpr::parse("2d6kh3"),
            Err(ParseError::InvalidKeep { keep: 3, count: 2 })
        );
        assert_eq!(DiceExpr::parse("1d1!"), Err(ParseError::ExplodeOnSingleSide));
        assert_eq!(DiceExpr::parse("3d6!!"), Err(ParseError::DuplicateSuffix("!")));
        assert!(matches!(DiceExpr::parse("3x6"), Err(ParseError::UnexpectedChar { .. })));
        assert!(matches!(DiceExpr::parse("3d"), Err(ParseError::UnexpectedEnd { .. })));
        assert!(matches!(DiceExpr::parse("1d20+"), Err(ParseError::UnexpectedEnd { .. })));
        assert_eq!(DiceExpr::parse("1d99999999999"), Err(ParseError::NumberTooLarge));
    }
}
