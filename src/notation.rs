//! Dice notation parsing.
//!
//! Supported grammar (whitespace is ignored, letters are case-insensitive):
//!
//! ```text
//! expr    := [sign] term (sign term)*
//! sign    := '+' | '-'
//! term    := dice | number
//! dice    := [number] 'd' (number | '%') ['!'] [keep]
//! keep    := ('kh' | 'kl' | 'k') number
//! ```
//!
//! Examples: `d20`, `4d6kh3`, `2d20kl1 + 5`, `3d6! - 2`, `d%`.

use std::fmt;

/// Upper bound on the number of sides a single die may have.
pub const MAX_SIDES: u32 = 1_000_000;

/// Upper bound on the total number of dice in one expression.
pub const MAX_TOTAL_DICE: u32 = 1_000;

/// Which dice to keep after rolling a pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    Highest(u32),
    Lowest(u32),
}

/// A pool of identical dice, e.g. `4d6kh3`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiceTerm {
    pub count: u32,
    pub sides: u32,
    pub explode: bool,
    pub keep: Option<Keep>,
}

/// A single additive component of an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Term {
    Dice(DiceTerm),
    Constant(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Plus,
    Minus,
}

impl Sign {
    pub fn apply(self, value: i64) -> i64 {
        match self {
            Sign::Plus => value,
            Sign::Minus => -value,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedTerm {
    pub sign: Sign,
    pub term: Term,
}

/// A fully parsed dice expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiceExpr {
    pub terms: Vec<SignedTerm>,
}

impl DiceExpr {
    /// Sum of all constant terms, with signs applied.
    pub fn modifier(&self) -> i64 {
        self.terms
            .iter()
            .filter_map(|t| match t.term {
                Term::Constant(n) => Some(t.sign.apply(n)),
                Term::Dice(_) => None,
            })
            .sum()
    }

    /// Iterate over the dice pools along with their signs.
    pub fn dice(&self) -> impl Iterator<Item = (Sign, &DiceTerm)> {
        self.terms.iter().filter_map(|t| match &t.term {
            Term::Dice(d) => Some((t.sign, d)),
            Term::Constant(_) => None,
        })
    }

    /// Total number of dice rolled initially (before explosions).
    pub fn total_dice(&self) -> u32 {
        self.dice().map(|(_, d)| d.count).sum()
    }
}

impl fmt::Display for DiceTerm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}d{}", self.count, self.sides)?;
        if self.explode {
            write!(f, "!")?;
        }
        match self.keep {
            Some(Keep::Highest(n)) => write!(f, "kh{}", n),
            Some(Keep::Lowest(n)) => write!(f, "kl{}", n),
            None => Ok(()),
        }
    }
}

impl fmt::Display for DiceExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, t) in self.terms.iter().enumerate() {
            match (i, t.sign) {
                (0, Sign::Plus) => {}
                (0, Sign::Minus) => write!(f, "-")?,
                (_, Sign::Plus) => write!(f, " + ")?,
                (_, Sign::Minus) => write!(f, " - ")?,
            }
            match &t.term {
                Term::Dice(d) => write!(f, "{}", d)?,
                Term::Constant(n) => write!(f, "{}", n)?,
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseErrorKind {
    Empty,
    UnexpectedChar(char),
    UnexpectedEnd,
    ExpectedNumber,
    NumberTooLarge,
    ZeroCount,
    ZeroSides,
    SidesTooLarge,
    ZeroKeep,
    KeepTooMany { keep: u32, count: u32 },
    ExplodeOnOneSided,
    TooManyDice,
}

/// A parse failure, with the byte offset into the original input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub kind: ParseErrorKind,
    pub position: usize,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ParseErrorKind::*;
        match &self.kind {
            Empty => write!(f, "empty dice expression"),
            UnexpectedChar(c) => write!(f, "unexpected '{}' at position {}", c, self.position),
            UnexpectedEnd => write!(f, "expression ended unexpectedly"),
            ExpectedNumber => write!(f, "expected a number at position {}", self.position),
            NumberTooLarge => write!(f, "number too large at position {}", self.position),
            ZeroCount => write!(f, "cannot roll zero dice (position {})", self.position),
            ZeroSides => write!(f, "a die needs at least one side (position {})", self.position),
            SidesTooLarge => write!(
                f,
                "dice may have at most {} sides (position {})",
                MAX_SIDES, self.position
            ),
            ZeroKeep => write!(f, "must keep at least one die (position {})", self.position),
            KeepTooMany { keep, count } => write!(
                f,
                "cannot keep {} of only {} dice (position {})",
                keep, count, self.position
            ),
            ExplodeOnOneSided => write!(
                f,
                "a one-sided die would explode forever (position {})",
                self.position
            ),
            TooManyDice => write!(f, "expression rolls more than {} dice", MAX_TOTAL_DICE),
        }
    }
}

impl std::error::Error for ParseError {}

/// Parse a dice expression such as `4d6kh3 + 2`.
pub fn parse(input: &str) -> Result<DiceExpr, ParseError> {
    Parser::new(input).expression()
}

struct Parser {
    /// Non-whitespace characters paired with their byte offset in the input.
    chars: Vec<(usize, char)>,
    pos: usize,
    input_len: usize,
}

impl Parser {
    fn new(input: &str) -> Self {
        Parser {
            chars: input
                .char_indices()
                .filter(|(_, c)| !c.is_whitespace())
                .map(|(i, c)| (i, c.to_ascii_lowercase()))
                .collect(),
            pos: 0,
            input_len: input.len(),
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).map(|&(_, c)| c)
    }

    fn offset(&self) -> usize {
        self.chars
            .get(self.pos)
            .map(|&(i, _)| i)
            .unwrap_or(self.input_len)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn eat(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn error_at(&self, kind: ParseErrorKind, position: usize) -> ParseError {
        ParseError { kind, position }
    }

    fn error(&self, kind: ParseErrorKind) -> ParseError {
        self.error_at(kind, self.offset())
    }

    fn unexpected(&self) -> ParseError {
        match self.peek() {
            Some(c) => self.error(ParseErrorKind::UnexpectedChar(c)),
            None => self.error(ParseErrorKind::UnexpectedEnd),
        }
    }

    fn number(&mut self) -> Result<Option<u32>, ParseError> {
        let start = self.offset();
        let mut value: u64 = 0;
        let mut seen = false;
        while let Some(d) = self.peek().and_then(|c| c.to_digit(10)) {
            self.pos += 1;
            seen = true;
            value = value * 10 + u64::from(d);
            if value > u64::from(u32::MAX) {
                return Err(self.error_at(ParseErrorKind::NumberTooLarge, start));
            }
        }
        Ok(if seen { Some(value as u32) } else { None })
    }

    fn required_number(&mut self) -> Result<u32, ParseError> {
        match self.number()? {
            Some(n) => Ok(n),
            None => Err(self.error(ParseErrorKind::ExpectedNumber)),
        }
    }

    fn expression(&mut self) -> Result<DiceExpr, ParseError> {
        if self.chars.is_empty() {
            return Err(self.error_at(ParseErrorKind::Empty, 0));
        }

        let mut terms = Vec::new();
        let first_sign = if self.eat('-') {
            Sign::Minus
        } else {
            self.eat('+');
            Sign::Plus
        };
        terms.push(SignedTerm {
            sign: first_sign,
            term: self.term()?,
        });

        loop {
            let sign = match self.peek() {
                None => break,
                Some('+') => Sign::Plus,
                Some('-') => Sign::Minus,
                Some(_) => return Err(self.unexpected()),
            };
            self.bump();
            terms.push(SignedTerm {
                sign,
                term: self.term()?,
            });
        }

        let expr = DiceExpr { terms };
        if expr.total_dice() > MAX_TOTAL_DICE {
            return Err(self.error_at(ParseErrorKind::TooManyDice, 0));
        }
        Ok(expr)
    }

    fn term(&mut self) -> Result<Term, ParseError> {
        let start = self.offset();
        let count = self.number()?;
        if self.eat('d') {
            self.dice_term(count, start).map(Term::Dice)
        } else {
            match count {
                Some(n) => Ok(Term::Constant(i64::from(n))),
                None => Err(self.unexpected()),
            }
        }
    }

    fn dice_term(&mut self, count: Option<u32>, start: usize) -> Result<DiceTerm, ParseError> {
        let count = count.unwrap_or(1);
        if count == 0 {
            return Err(self.error_at(ParseErrorKind::ZeroCount, start));
        }

        let sides_pos = self.offset();
        let sides = if self.eat('%') {
            100
        } else {
            self.required_number()?
        };
        if sides == 0 {
            return Err(self.error_at(ParseErrorKind::ZeroSides, sides_pos));
        }
        if sides > MAX_SIDES {
            return Err(self.error_at(ParseErrorKind::SidesTooLarge, sides_pos));
        }

        let explode_pos = self.offset();
        let explode = self.eat('!');
        if explode && sides == 1 {
            return Err(self.error_at(ParseErrorKind::ExplodeOnOneSided, explode_pos));
        }

        let keep_pos = self.offset();
        let keep = if self.eat('k') {
            let lowest = if self.eat('l') {
                true
            } else {
                self.eat('h');
                false
            };
            let n = self.required_number()?;
            if n == 0 {
                return Err(self.error_at(ParseErrorKind::ZeroKeep, keep_pos));
            }
            if n > count {
                return Err(self.error_at(
                    ParseErrorKind::KeepTooMany { keep: n, count },
                    keep_pos,
                ));
            }
            Some(if lowest { Keep::Lowest(n) } else { Keep::Highest(n) })
        } else {
            None
        };

        Ok(DiceTerm {
            count,
            sides,
            explode,
            keep,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single_dice(input: &str) -> DiceTerm {
        let expr = parse(input).expect("should parse");
        let (_, d) = expr.dice().next().expect("should contain dice");
        d.clone()
    }

    #[test]
    fn parses_bare_die() {
        let d = single_dice("d20");
        assert_eq!(d.count, 1);
        assert_eq!(d.sides, 20);
        assert!(!d.explode);
        assert_eq!(d.keep, None);
    }

    #[test]
    fn parses_percentile() {
        assert_eq!(single_dice("d%").sides, 100);
    }

    #[test]
    fn parses_keep_variants() {
        assert_eq!(single_dice("4d6kh3").keep, Some(Keep::Highest(3)));
        assert_eq!(single_dice("4d6k3").keep, Some(Keep::Highest(3)));
        assert_eq!(single_dice("2d20KL1").keep, Some(Keep::Lowest(1)));
    }

    #[test]
    fn parses_exploding_with_keep() {
        let d = single_dice("5d10!kh2");
        assert!(d.explode);
        assert_eq!(d.keep, Some(Keep::Highest(2)));
    }

    #[test]
    fn parses_modifiers_and_whitespace() {
        let expr = parse(" 2d6 + 3 - 1d4 - 1 ").unwrap();
        assert_eq!(expr.modifier(), 2);
        assert_eq!(expr.total_dice(), 3);
        let signs: Vec<Sign> = expr.dice().map(|(s, _)| s).collect();
        assert_eq!(signs, vec![Sign::Plus, Sign::Minus]);
    }

    #[test]
    fn display_round_trips() {
        let expr = parse("4d6kh3+2-d8!").unwrap();
        assert_eq!(expr.to_string(), "4d6kh3 + 2 - 1d8!");
        assert_eq!(parse(&expr.to_string()).unwrap(), expr);
    }

    #[test]
    fn reports_error_positions() {
        let err = parse("2d6 + x").unwrap_err();
        assert_eq!(err.kind, ParseErrorKind::UnexpectedChar('x'));
        assert_eq!(err.position, 6);

        let err = parse("3d0").unwrap_err();
        assert_eq!(err.kind, ParseErrorKind::ZeroSides);
        assert_eq!(err.position, 2);
    }

    #[test]
    fn rejects_invalid_expressions() {
        assert_eq!(parse("").unwrap_err().kind, ParseErrorKind::Empty);
        assert_eq!(parse("   ").unwrap_err().kind, ParseErrorKind::Empty);
        assert_eq!(parse("0d6").unwrap_err().kind, ParseErrorKind::ZeroCount);
        assert_eq!(parse("2d").unwrap_err().kind, ParseErrorKind::ExpectedNumber);
        assert_eq!(parse("2d6+").unwrap_err().kind, ParseErrorKind::UnexpectedEnd);
        assert_eq!(parse("1d1!").unwrap_err().kind, ParseErrorKind::ExplodeOnOneSided);
        assert_eq!(parse("4d6kh0").unwrap_err().kind, ParseErrorKind::ZeroKeep);
        assert_eq!(
            parse("2d6kh3").unwrap_err().kind,
            ParseErrorKind::KeepTooMany { keep: 3, count: 2 }
        );
        assert_eq!(parse("1001d6").unwrap_err().kind, ParseErrorKind::TooManyDice);
        assert_eq!(parse("99999999999d6").unwrap_err().kind, ParseErrorKind::NumberTooLarge);
    }
}
