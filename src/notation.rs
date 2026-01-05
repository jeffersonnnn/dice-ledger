//! Parsing of common tabletop dice notation.
//!
//! Supported grammar (case-insensitive, whitespace ignored):
//!
//! ```text
//! [count] d <sides> [!] [kh N | kl N | k N] [(+|-) modifier]
//! ```
//!
//! Examples: `d20`, `3d6`, `4d6kh3`, `2d20kl1+5`, `3d6!-2`.

use std::fmt;

/// Upper bound on the number of dice in a single expression.
pub const MAX_DICE: u32 = 1_000;
/// Upper bound on the number of sides a die may have.
pub const MAX_SIDES: u32 = 10_000;

/// Which dice to keep after rolling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    All,
    Highest(u32),
    Lowest(u32),
}

/// A fully parsed dice expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiceExpr {
    pub count: u32,
    pub sides: u32,
    pub keep: Keep,
    pub explode: bool,
    pub modifier: i32,
}

impl DiceExpr {
    /// Number of dice that contribute to the total.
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

/// Errors produced while parsing dice notation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    MissingD,
    InvalidCount(String),
    InvalidSides(String),
    InvalidKeep(String),
    InvalidModifier(String),
    KeepExceedsCount { keep: u32, count: u32 },
    ExplodeOnD1,
    TrailingInput(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Empty => write!(f, "empty dice expression"),
            ParseError::MissingD => write!(f, "expected 'd' followed by number of sides"),
            ParseError::InvalidCount(s) => {
                write!(f, "invalid dice count '{}' (must be 1..={})", s, MAX_DICE)
            }
            ParseError::InvalidSides(s) => {
                write!(f, "invalid number of sides '{}' (must be 1..={})", s, MAX_SIDES)
            }
            ParseError::InvalidKeep(s) => write!(f, "invalid keep amount '{}'", s),
            ParseError::InvalidModifier(s) => write!(f, "invalid modifier '{}'", s),
            ParseError::KeepExceedsCount { keep, count } => write!(
                f,
                "cannot keep {} dice when only {} are rolled",
                keep, count
            ),
            ParseError::ExplodeOnD1 => {
                write!(f, "exploding a 1-sided die would never terminate")
            }
            ParseError::TrailingInput(s) => write!(f, "unexpected trailing input '{}'", s),
        }
    }
}

impl std::error::Error for ParseError {}

struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    fn new(input: &'a str) -> Self {
        Cursor { rest: input }
    }

    fn take_digits(&mut self) -> Option<&'a str> {
        let end = self
            .rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(self.rest.len());
        if end == 0 {
            return None;
        }
        let (digits, rest) = self.rest.split_at(end);
        self.rest = rest;
        Some(digits)
    }

    fn eat(&mut self, c: char) -> bool {
        if self.rest.starts_with(c) {
            self.rest = &self.rest[c.len_utf8()..];
            true
        } else {
            false
        }
    }

    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    fn remaining(&self) -> &'a str {
        self.rest
    }
}

/// Parse a dice expression such as `4d6kh3+2`.
pub fn parse(input: &str) -> Result<DiceExpr, ParseError> {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();

    if cleaned.is_empty() {
        return Err(ParseError::Empty);
    }

    let mut cur = Cursor::new(&cleaned);

    // A missing count (e.g. "d20") means a single die.
    let count = match cur.take_digits() {
        Some(digits) => {
            let n: u32 = digits
                .parse()
                .map_err(|_| ParseError::InvalidCount(digits.to_string()))?;
            if n == 0 || n > MAX_DICE {
                return Err(ParseError::InvalidCount(digits.to_string()));
            }
            n
        }
        None => 1,
    };

    if !cur.eat('d') {
        return Err(ParseError::MissingD);
    }

    let sides_digits = cur
        .take_digits()
        .ok_or_else(|| ParseError::InvalidSides(cur.remaining().to_string()))?;
    let sides: u32 = sides_digits
        .parse()
        .map_err(|_| ParseError::InvalidSides(sides_digits.to_string()))?;
    if sides == 0 || sides > MAX_SIDES {
        return Err(ParseError::InvalidSides(sides_digits.to_string()));
    }

    let explode = cur.eat('!');
    if explode && sides == 1 {
        return Err(ParseError::ExplodeOnD1);
    }

    let keep = if cur.eat('k') {
        let lowest = if cur.eat('l') {
            true
        } else {
            // "kh" and bare "k" both mean keep-highest.
            cur.eat('h');
            false
        };
        let digits = cur
            .take_digits()
            .ok_or_else(|| ParseError::InvalidKeep(cur.remaining().to_string()))?;
        let n: u32 = digits
            .parse()
            .map_err(|_| ParseError::InvalidKeep(digits.to_string()))?;
        if n == 0 {
            return Err(ParseError::InvalidKeep(digits.to_string()));
        }
        if n > count {
            return Err(ParseError::KeepExceedsCount { keep: n, count });
        }
        if lowest {
            Keep::Lowest(n)
        } else {
            Keep::Highest(n)
        }
    } else {
        Keep::All
    };

    let modifier = match cur.peek() {
        Some(sign @ ('+' | '-')) => {
            cur.eat(sign);
            let digits = cur
                .take_digits()
                .ok_or_else(|| ParseError::InvalidModifier(format!("{}{}", sign, cur.remaining())))?;
            let value: i32 = digits
                .parse()
                .map_err(|_| ParseError::InvalidModifier(format!("{}{}", sign, digits)))?;
            if sign == '-' {
                -value
            } else {
                value
            }
        }
        _ => 0,
    };

    if !cur.remaining().is_empty() {
        return Err(ParseError::TrailingInput(cur.remaining().to_string()));
    }

    Ok(DiceExpr {
        count,
        sides,
        keep,
        explode,
        modifier,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn implicit_count_defaults_to_one() {
        let e = parse("d20").unwrap();
        assert_eq!(e.count, 1);
        assert_eq!(e.sides, 20);
    }

    #[test]
    fn negative_modifier_is_parsed() {
        let e = parse("2d8-3").unwrap();
        assert_eq!(e.modifier, -3);
    }

    #[test]
    fn positive_modifier_and_whitespace() {
        let e = parse(" 1D20 + 5 ").unwrap();
        assert_eq!(e.modifier, 5);
        assert_eq!(e.sides, 20);
    }

    #[test]
    fn keep_highest_and_lowest() {
        assert_eq!(parse("4d6kh3").unwrap().keep, Keep::Highest(3));
        assert_eq!(parse("4d6k3").unwrap().keep, Keep::Highest(3));
        assert_eq!(parse("2d20kl1").unwrap().keep, Keep::Lowest(1));
    }

    #[test]
    fn keep_more_than_rolled_is_rejected() {
        assert_eq!(
            parse("2d6kh3"),
            Err(ParseError::KeepExceedsCount { keep: 3, count: 2 })
        );
    }

    #[test]
    fn keep_zero_is_rejected() {
        assert!(matches!(parse("3d6kh0"), Err(ParseError::InvalidKeep(_))));
    }

    #[test]
    fn exploding_d1_is_rejected() {
        assert_eq!(parse("3d1!"), Err(ParseError::ExplodeOnD1));
    }

    #[test]
    fn zero_dice_or_sides_rejected() {
        assert!(matches!(parse("0d6"), Err(ParseError::InvalidCount(_))));
        assert!(matches!(parse("3d0"), Err(ParseError::InvalidSides(_))));
    }

    #[test]
    fn trailing_garbage_rejected() {
        assert!(matches!(parse("3d6x"), Err(ParseError::TrailingInput(_))));
        assert!(matches!(parse("3d6+"), Err(ParseError::InvalidModifier(_))));
    }

    #[test]
    fn display_round_trips() {
        for s in ["1d20", "4d6kh3", "3d6!-2", "2d20kl1+5"] {
            let e = parse(s).unwrap();
            assert_eq!(e.to_string(), s);
            assert_eq!(parse(&e.to_string()).unwrap(), e);
        }
    }
}
