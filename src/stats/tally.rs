//! Per-die face tallies and the histogram renderer used by `stats`.
//!
//! A [`Tally`] counts how many times each face of a single die size came up.
//! A [`TallySet`] groups tallies by die size so a mixed session (d20s, d6s,
//! a stray d100) can be reported one die at a time.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Default width, in characters, of the longest histogram bar.
pub const DEFAULT_BAR_WIDTH: usize = 40;

const FILL: char = '#';
const EMPTY: char = ' ';
/// Expected-count marker drawn past the end of a bar.
const MARKER: char = ':';
/// Expected-count marker drawn inside a bar.
const MARKER_FILLED: char = '+';

/// Face counts for a single die size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tally {
    sides: u32,
    counts: Vec<u64>,
}

impl Tally {
    /// Creates an empty tally for a die with `sides` faces.
    ///
    /// # Panics
    ///
    /// Panics if `sides` is zero.
    pub fn new(sides: u32) -> Self {
        assert!(sides > 0, "a die must have at least one side");
        Self {
            sides,
            counts: vec![0; sides as usize],
        }
    }

    /// Number of faces on this die.
    pub fn sides(&self) -> u32 {
        self.sides
    }

    /// Records a single face. Returns `false` (and records nothing) if the
    /// face is outside `1..=sides`.
    pub fn record(&mut self, face: u32) -> bool {
        if face == 0 || face > self.sides {
            return false;
        }
        self.counts[(face - 1) as usize] += 1;
        true
    }

    /// How many times `face` was rolled. Out-of-range faces report zero.
    pub fn count(&self, face: u32) -> u64 {
        if face == 0 || face > self.sides {
            0
        } else {
            self.counts[(face - 1) as usize]
        }
    }

    /// Total number of rolls recorded.
    pub fn total(&self) -> u64 {
        self.counts.iter().sum()
    }

    /// Returns `true` if nothing has been recorded yet.
    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// Count each face would have under a perfectly uniform distribution.
    pub fn expected_per_face(&self) -> f64 {
        self.total() as f64 / self.sides as f64
    }

    /// Mean of a fair die with this many sides.
    pub fn expected_mean(&self) -> f64 {
        (self.sides as f64 + 1.0) / 2.0
    }

    /// Observed mean, or `None` if no rolls were recorded.
    pub fn mean(&self) -> Option<f64> {
        let total = self.total();
        if total == 0 {
            return None;
        }
        let sum: u64 = self
            .counts
            .iter()
            .enumerate()
            .map(|(i, &c)| (i as u64 + 1) * c)
            .sum();
        Some(sum as f64 / total as f64)
    }

    /// Renders the histogram using [`DEFAULT_BAR_WIDTH`].
    pub fn histogram(&self) -> String {
        self.histogram_with_width(DEFAULT_BAR_WIDTH)
    }

    /// Renders a text histogram with bars at most `width` characters long.
    ///
    /// Face labels and counts are right-aligned so columns line up for any
    /// die size, and bars are scaled against whichever is larger: the most
    /// common face or the expected count. That keeps the expected-count
    /// marker on screen even when every face came up short.
    pub fn histogram_with_width(&self, width: usize) -> String {
        let width = width.max(1);
        let total = self.total();
        let mut out = String::new();

        if total == 0 {
            let _ = writeln!(out, "d{} - no rolls recorded", self.sides);
            return out;
        }

        let expected = self.expected_per_face();
        let _ = writeln!(
            out,
            "d{} - {} {} (expected {:.1} per face, mean {:.2} vs {:.2})",
            self.sides,
            total,
            if total == 1 { "roll" } else { "rolls" },
            expected,
            self.mean().unwrap_or(0.0),
            self.expected_mean(),
        );

        let max_count = self.counts.iter().copied().max().unwrap_or(0);
        let scale = (max_count as f64).max(expected);
        let marker_col = scaled_len(expected, scale, width).saturating_sub(1);

        let face_width = digits(self.sides as u64);
        let count_width = digits(max_count);

        for (i, &count) in self.counts.iter().enumerate() {
            let face = i + 1;
            let filled = scaled_len(count as f64, scale, width);
            let bar = render_bar(filled, marker_col, width);
            let deviation = count as f64 - expected;
            let _ = writeln!(
                out,
                "{face:>fw$} |{bar}| {count:>cw$}  ({deviation:+.1})",
                face = face,
                fw = face_width,
                bar = bar,
                count = count,
                cw = count_width,
                deviation = deviation,
            );
        }

        out
    }
}

/// Tallies for every die size seen in a session, ordered by number of sides.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TallySet {
    by_sides: BTreeMap<u32, Tally>,
}

impl TallySet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `face` on a die with `sides` faces. Returns `false` if the
    /// face is invalid for that die or `sides` is zero.
    pub fn record(&mut self, sides: u32, face: u32) -> bool {
        if sides == 0 {
            return false;
        }
        self.by_sides
            .entry(sides)
            .or_insert_with(|| Tally::new(sides))
            .record(face)
    }

    pub fn get(&self, sides: u32) -> Option<&Tally> {
        self.by_sides.get(&sides)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Tally> {
        self.by_sides.values()
    }

    pub fn is_empty(&self) -> bool {
        self.by_sides.values().all(Tally::is_empty)
    }

    /// Renders every non-empty tally, separated by blank lines.
    pub fn render(&self, width: usize) -> String {
        if self.is_empty() {
            return String::from("No rolls recorded yet.\n");
        }
        self.iter()
            .filter(|t| !t.is_empty())
            .map(|t| t.histogram_with_width(width))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn scaled_len(value: f64, scale: f64, width: usize) -> usize {
    if scale <= 0.0 {
        return 0;
    }
    let len = (value / scale * width as f64).round() as usize;
    len.min(width)
}

fn render_bar(filled: usize, marker_col: usize, width: usize) -> String {
    (0..width)
        .map(|col| match (col < filled, col == marker_col) {
            (true, true) => MARKER_FILLED,
            (false, true) => MARKER,
            (true, false) => FILL,
            (false, false) => EMPTY,
        })
        .collect()
}

fn digits(mut n: u64) -> usize {
    let mut d = 1;
    while n >= 10 {
        n /= 10;
        d += 1;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_out_of_range_faces() {
        let mut t = Tally::new(6);
        assert!(!t.record(0));
        assert!(!t.record(7));
        assert!(t.record(6));
        assert_eq!(t.total(), 1);
        assert_eq!(t.count(6), 1);
    }

    #[test]
    fn empty_histogram_says_so() {
        let t = Tally::new(20);
        assert_eq!(t.histogram(), "d20 - no rolls recorded\n");
    }

    #[test]
    fn singular_roll_wording() {
        let mut t = Tally::new(4);
        t.record(2);
        assert!(t.histogram().starts_with("d4 - 1 roll "));
    }

    #[test]
    fn face_labels_are_right_aligned() {
        let mut t = Tally::new(12);
        for face in 1..=12 {
            t.record(face);
        }
        let hist = t.histogram_with_width(10);
        let rows: Vec<&str> = hist.lines().skip(1).collect();
        assert_eq!(rows.len(), 12);
        assert!(rows[0].starts_with(" 1 |"));
        assert!(rows[11].starts_with("12 |"));
        let bar_ends: Vec<usize> = rows.iter().map(|r| r.rfind('|').unwrap()).collect();
        assert!(bar_ends.windows(2).all(|w| w[0] == w[1]));
    }

    #[test]
    fn bars_never_exceed_width() {
        let mut t = Tally::new(2);
        for _ in 0..50 {
            t.record(1);
        }
        let hist = t.histogram_with_width(8);
        for row in hist.lines().skip(1) {
            let start = row.find('|').unwrap();
            let end = row.rfind('|').unwrap();
            assert_eq!(end - start - 1, 8);
        }
    }

    #[test]
    fn mean_matches_rolls() {
        let mut t = Tally::new(6);
        t.record(1);
        t.record(6);
        assert_eq!(t.mean(), Some(3.5));
        assert_eq!(t.expected_mean(), 3.5);
    }

    #[test]
    fn set_orders_by_sides_and_skips_empty() {
        let mut set = TallySet::new();
        assert!(set.is_empty());
        set.record(20, 15);
        set.record(6, 3);
        let sides: Vec<u32> = set.iter().map(Tally::sides).collect();
        assert_eq!(sides, vec![6, 20]);
        let rendered = set.render(10);
        assert!(rendered.find("d6").unwrap() < rendered.find("d20").unwrap());
    }
}
