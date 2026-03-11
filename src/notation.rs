//! Parser for common tabletop dice notation.
//!
//! Supported grammar (whitespace is ignored, case-insensitive):
//!
//! ```text
//! expr     := [count] 'd' sides ['!'] [keep] { modifier }
//! keep     := 'k' ['h' | 'l'] number
//! modifier := ('+' | '-') number
//! ```
//!
//! Examples: `d20`, `3d6+2`, `4d6kh3`, `2d20kl1`, `1d6!`, `1d20+5-1`.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// Upper bound on dice in a single expression. Keeps a typo like
/// `100000d6` from locking up the terminal.
pub const MAX_DICE: u32 = 1000;

/// Upper bound on the number of sides on a single die.
pub const MAX_SIDES: u32 = 10_000;

/// Which dice survive after rolling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    All,
    Highest(u32),
    Lowest(u32),
}

/// A fully parsed and validated dice expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiceExpr {
    pub count: u32,
    pub sides: u32,
    pub keep: Keep,
    pub explode: bool,
    pub modifier: i32,
}

impl DiceExpr {
    /// Number of dice whose values contribute to the total.
    pub fn kept_count(&self) -> u32 {
        match self.keep {
            Keep::All => self.count,
            Keep::Highest(n) | Keep::Lowest(n) => n,
        }
    }
}

impl fmt::Display for DiceExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}d{}", self.count, self.sides)?;
        if self.explode {
            write!(f, "!")?;
        }
        match self.keep {
            Keep::All => {}
            Keep::Highest(n) => write!(f, "kh{}", n)?,
            Keep::Lowest(n) => write!(f, "kl{}", n)?,
        }
        if self.modifier > 0 {
            write!(f, "+{}", self.modifier)?;
        } else if self.modifier < 0 {
            write!(f, "{}", self.modifier)?;
        }
        Ok(())
    }
}

impl FromStr for DiceExpr {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse(s)
    }
}

/// Everything that can go wrong while parsing notation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    ExpectedD { found: Option<char> },
    MissingSides,
    MissingKeepCount,
    MissingModifierValue,
    UnexpectedChar { ch: char, pos: usize },
    NumberTooLarge,
    ZeroDice,
    ZeroSides,
    TooManyDice(u32),
    TooManySides(u32),
    /// Exploding a d1 would reroll forever.
    ExplodingD1,
    /// Keep count must be between 1 and the number of dice rolled.
    InvalidKeep { keep: u32, count: u32 },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty dice expression"),
            ParseError::ExpectedD { found: Some(c) } => {
                write!(f, "expected 'd' but found '{}'", c)
            }
            ParseError::ExpectedD { found: None } => {
                write!(f, "expected 'd' but reached end of input")
            }
            ParseError::MissingSides => write!(f, "missing number of sides after 'd'"),
            ParseError::MissingKeepCount => write!(f, "missing count after keep marker"),
            ParseError::MissingModifierValue => {
                write!(f, "missing value after '+' or '-'")
            }
            ParseError::UnexpectedChar { ch, pos } => {
                write!(f, "unexpected character '{}' at position {}", ch, pos)
            }
            ParseError::NumberTooLarge => write!(f, "number is too large"),
            ParseError::ZeroDice => write!(f, "cannot roll zero dice"),
            ParseError::ZeroSides => write!(f, "a die must have at least one side"),
            ParseError::TooManyDice(n) => {
                write!(f, "{} dice is more than the limit of {}", n, MAX_DICE)
            }
            ParseError::TooManySides(n) => {
                write!(f, "d{} exceeds the limit of {} sides", n, MAX_SIDES)
            }
            ParseError::ExplodingD1 => {
                write!(f, "a d1 cannot explode (it would reroll forever)")
            }
            ParseError::InvalidKeep { keep, count } => write!(
                f,
                "cannot keep {} of {} dice; keep count must be between 1 and {}",
                keep, count, count
            ),
        }
    }
}

impl Error for ParseError {}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Cursor { bytes, pos: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn at_end(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn eat(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    /// Parses an unsigned decimal number, returning `None` if no digits
    /// are present at the current position.
    fn number(&mut self) -> Result<Option<u32>, ParseError> {
        let start = self.pos;
        let mut value: u32 = 0;
        while let Some(b) = self.peek() {
            if !b.is_ascii_digit() {
                break;
            }
            value = value
                .checked_mul(10)
                .and_then(|v| v.checked_add(u32::from(b - b'0')))
                .ok_or(ParseError::NumberTooLarge)?;
            self.pos += 1;
        }
        if self.pos == start {
            Ok(None)
        } else {
            Ok(Some(value))
        }
    }
}

/// Parses and validates a dice expression.
pub fn parse(input: &str) -> Result<DiceExpr, ParseError> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();

    if cleaned.is_empty() {
        return Err(ParseError::Empty);
    }

    let mut cur = Cursor::new(cleaned.as_bytes());

    let count = cur.number()?.unwrap_or(1);

    if !cur.eat(b'd') {
        return Err(ParseError::ExpectedD {
            found: cur.peek().map(char::from),
        });
    }

    let sides = cur.number()?.ok_or(ParseError::MissingSides)?;
    let explode = cur.eat(b'!');

    let keep = if cur.eat(b'k') {
        let lowest = if cur.eat(b'l') {
            true
        } else {
            cur.eat(b'h');
            false
        };
        let n = cur.number()?.ok_or(ParseError::MissingKeepCount)?;
        if lowest {
            Keep::Lowest(n)
        } else {
            Keep::Highest(n)
        }
    } else {
        Keep::All
    };

    // Previously the sign was discarded and every modifier was added,
    // so `1d20-2` rolled as `1d20+2`. Track the sign explicitly and
    // accumulate with overflow checks.
    let mut modifier: i32 = 0;
    while !cur.at_end() {
        let negative = if cur.eat(b'+') {
            false
        } else if cur.eat(b'-') {
            true
        } else {
            let ch = cur.peek().map(char::from).unwrap_or('?');
            return Err(ParseError::UnexpectedChar { ch, pos: cur.pos });
        };
        let value = cur.number()?.ok_or(ParseError::MissingModifierValue)?;
        let value = i32::try_from(value).map_err(|_| ParseError::NumberTooLarge)?;
        modifier = if negative {
            modifier.checked_sub(value)
        } else {
            modifier.checked_add(value)
        }
        .ok_or(ParseError::NumberTooLarge)?;
    }

    validate(DiceExpr {
        count,
        sides,
        keep,
        explode,
        modifier,
    })
}

fn validate(expr: DiceExpr) -> Result<DiceExpr, ParseError> {
    if expr.count == 0 {
        return Err(ParseError::ZeroDice);
    }
    if expr.count > MAX_DICE {
        return Err(ParseError::TooManyDice(expr.count));
    }
    if expr.sides == 0 {
        return Err(ParseError::ZeroSides);
    }
    if expr.sides > MAX_SIDES {
        return Err(ParseError::TooManySides(expr.sides));
    }
    if expr.explode && expr.sides == 1 {
        return Err(ParseError::ExplodingD1);
    }
    if let Keep::Highest(n) | Keep::Lowest(n) = expr.keep {
        if n == 0 || n > expr.count {
            return Err(ParseError::InvalidKeep {
                keep: n,
                count: expr.count,
            });
        }
    }
    Ok(expr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bare_die() {
        let e = parse("d20").unwrap();
        assert_eq!(e.count, 1);
        assert_eq!(e.sides, 20);
        assert_eq!(e.keep, Keep::All);
        assert!(!e.explode);
        assert_eq!(e.modifier, 0);
    }

    #[test]
    fn parses_keep_highest_and_lowest() {
        assert_eq!(parse("4d6kh3").unwrap().keep, Keep::Highest(3));
        assert_eq!(parse("4d6k3").unwrap().keep, Keep::Highest(3));
        assert_eq!(parse("2d20kl1").unwrap().keep, Keep::Lowest(1));
    }

    #[test]
    fn negative_modifier_is_subtracted() {
        assert_eq!(parse("1d20-2").unwrap().modifier, -2);
        assert_eq!(parse("1d20+5-1").unwrap().modifier, 4);
        assert_eq!(parse("1d20 - 3 - 3").unwrap().modifier, -6);
    }

    #[test]
    fn rejects_exploding_d1() {
        assert_eq!(parse("3d1!"), Err(ParseError::ExplodingD1));
        assert!(parse("3d1").is_ok());
    }

    #[test]
    fn rejects_out_of_range_keep() {
        assert_eq!(
            parse("2d6kh3"),
            Err(ParseError::InvalidKeep { keep: 3, count: 2 })
        );
        assert_eq!(
            parse("2d6kl0"),
            Err(ParseError::InvalidKeep { keep: 0, count: 2 })
        );
    }

    #[test]
    fn rejects_zero_and_huge_values() {
        assert_eq!(parse("0d6"), Err(ParseError::ZeroDice));
        assert_eq!(parse("1d0"), Err(ParseError::ZeroSides));
        assert_eq!(parse("5000d6"), Err(ParseError::TooManyDice(5000)));
        assert_eq!(parse("99999999999d6"), Err(ParseError::NumberTooLarge));
    }

    #[test]
    fn rejects_dangling_tokens() {
        assert_eq!(parse("1d20+"), Err(ParseError::MissingModifierValue));
        assert_eq!(parse("4d6kh"), Err(ParseError::MissingKeepCount));
        assert!(matches!(
            parse("1d20x"),
            Err(ParseError::UnexpectedChar { ch: 'x', .. })
        ));
    }

    #[test]
    fn display_round_trips() {
        for src in ["1d20", "4d6kh3", "2d20kl1-1", "3d6!+2"] {
            let e = parse(src).unwrap();
            assert_eq!(parse(&e.to_string()).unwrap(), e);
        }
    }
}
