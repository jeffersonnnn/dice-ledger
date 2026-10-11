//! Plain-text session ledger.
//!
//! Every roll is appended to a session file as a single tab-separated line:
//!
//! ```text
//! <unix-seconds>\t<notation>\t<total>\t<dice>\t<label>
//! ```
//!
//! `<dice>` is a space-separated list of `sides:value` pairs. A trailing `x`
//! marks a die that was rolled but dropped by keep-highest/keep-lowest.
//! The label column may be empty. Lines starting with `#` and blank lines are
//! ignored, so users can annotate the file by hand.

use std::error::Error;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

/// A single physical die that was rolled as part of an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DieResult {
    pub sides: u32,
    pub value: u32,
    pub kept: bool,
}

impl DieResult {
    pub fn kept(sides: u32, value: u32) -> Self {
        DieResult { sides, value, kept: true }
    }

    pub fn dropped(sides: u32, value: u32) -> Self {
        DieResult { sides, value, kept: false }
    }
}

impl fmt::Display for DieResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.sides, self.value)?;
        if !self.kept {
            write!(f, "x")?;
        }
        Ok(())
    }
}

impl FromStr for DieResult {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (body, kept) = match s.strip_suffix('x') {
            Some(rest) => (rest, false),
            None => (s, true),
        };
        let (sides, value) = body
            .split_once(':')
            .ok_or_else(|| format!("die '{}' is missing ':'", s))?;
        let sides: u32 = sides
            .parse()
            .map_err(|_| format!("invalid side count in '{}'", s))?;
        let value: u32 = value
            .parse()
            .map_err(|_| format!("invalid face value in '{}'", s))?;
        if sides == 0 {
            return Err(format!("die '{}' has zero sides", s));
        }
        Ok(DieResult { sides, value, kept })
    }
}

/// One logged roll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerEntry {
    pub timestamp: u64,
    pub notation: String,
    pub total: i64,
    pub dice: Vec<DieResult>,
    pub label: Option<String>,
}

impl LedgerEntry {
    /// Build an entry stamped with the current wall-clock time.
    pub fn now(notation: &str, total: i64, dice: Vec<DieResult>, label: Option<&str>) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        LedgerEntry {
            timestamp,
            notation: sanitize(notation),
            total,
            dice,
            label: label.map(sanitize).filter(|l| !l.is_empty()),
        }
    }

    /// Dice that contributed to the total.
    pub fn kept_dice(&self) -> impl Iterator<Item = &DieResult> {
        self.dice.iter().filter(|d| d.kept)
    }
}

impl fmt::Display for LedgerEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let dice = self
            .dice
            .iter()
            .map(|d| d.to_string())
            .collect::<Vec<_>>()
            .join(" ");
        write!(
            f,
            "{}\t{}\t{}\t{}\t{}",
            self.timestamp,
            self.notation,
            self.total,
            dice,
            self.label.as_deref().unwrap_or("")
        )
    }
}

impl FromStr for LedgerEntry {
    type Err = String;

    fn from_str(line: &str) -> Result<Self, Self::Err> {
        let mut fields = line.splitn(5, '\t');
        let mut next = |name: &str| {
            fields
                .next()
                .ok_or_else(|| format!("missing {} field", name))
        };

        let timestamp = next("timestamp")?
            .parse::<u64>()
            .map_err(|_| "invalid timestamp".to_string())?;
        let notation = next("notation")?.to_string();
        if notation.is_empty() {
            return Err("empty notation".to_string());
        }
        let total = next("total")?
            .parse::<i64>()
            .map_err(|_| "invalid total".to_string())?;
        let dice = next("dice")?
            .split_whitespace()
            .map(DieResult::from_str)
            .collect::<Result<Vec<_>, _>>()?;
        let label = fields
            .next()
            .map(str::trim_end)
            .filter(|l| !l.is_empty())
            .map(str::to_string);

        Ok(LedgerEntry { timestamp, notation, total, dice, label })
    }
}

/// Errors produced while reading or writing a session file.
#[derive(Debug)]
pub enum LedgerError {
    Io(io::Error),
    Parse { line: usize, reason: String },
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedgerError::Io(e) => write!(f, "ledger I/O error: {}", e),
            LedgerError::Parse { line, reason } => {
                write!(f, "ledger line {}: {}", line, reason)
            }
        }
    }
}

impl Error for LedgerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            LedgerError::Io(e) => Some(e),
            LedgerError::Parse { .. } => None,
        }
    }
}

impl From<io::Error> for LedgerError {
    fn from(e: io::Error) -> Self {
        LedgerError::Io(e)
    }
}

/// Handle to a session file on disk.
#[derive(Debug, Clone)]
pub struct Ledger {
    path: PathBuf,
}

impl Ledger {
    /// Open (creating if necessary) the session file at `path`.
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, LedgerError> {
        let path = path.as_ref().to_path_buf();
        OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Ledger { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Append a single entry to the end of the session file.
    pub fn record(&self, entry: &LedgerEntry) -> Result<(), LedgerError> {
        let mut file = OpenOptions::new().append(true).open(&self.path)?;
        writeln!(file, "{}", entry)?;
        Ok(())
    }

    /// Read every entry in the session file, in the order they were logged.
    pub fn entries(&self) -> Result<Vec<LedgerEntry>, LedgerError> {
        let reader = BufReader::new(File::open(&self.path)?);
        let mut entries = Vec::new();
        for (idx, line) in reader.lines().enumerate() {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let entry = line
                .parse::<LedgerEntry>()
                .map_err(|reason| LedgerError::Parse { line: idx + 1, reason })?;
            entries.push(entry);
        }
        Ok(entries)
    }
}

/// Replace characters that would break the tab-separated line format.
fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> LedgerEntry {
        LedgerEntry {
            timestamp: 1_700_000_000,
            notation: "4d6kh3+1".to_string(),
            total: 15,
            dice: vec![
                DieResult::kept(6, 5),
                DieResult::kept(6, 4),
                DieResult::kept(6, 5),
                DieResult::dropped(6, 1),
            ],
            label: Some("Strength".to_string()),
        }
    }

    #[test]
    fn entry_round_trips() {
        let entry = sample();
        let parsed: LedgerEntry = entry.to_string().parse().unwrap();
        assert_eq!(parsed, entry);
    }

    #[test]
    fn entry_without_label_round_trips() {
        let mut entry = sample();
        entry.label = None;
        let line = entry.to_string();
        assert!(line.ends_with('\t'));
        let parsed: LedgerEntry = line.parse().unwrap();
        assert_eq!(parsed.label, None);
    }

    #[test]
    fn dropped_dice_are_excluded_from_kept() {
        let entry = sample();
        let kept: u32 = entry.kept_dice().map(|d| d.value).sum();
        assert_eq!(kept, 14);
    }

    #[test]
    fn rejects_malformed_die() {
        assert!("6-3".parse::<DieResult>().is_err());
        assert!("0:1".parse::<DieResult>().is_err());
        assert!("d6:1".parse::<DieResult>().is_err());
    }

    #[test]
    fn sanitizes_labels() {
        let entry = LedgerEntry::now("1d20", 12, vec![DieResult::kept(20, 12)], Some("stealth\tcheck\n"));
        assert_eq!(entry.label.as_deref(), Some("stealth check"));
        let parsed: LedgerEntry = entry.to_string().parse().unwrap();
        assert_eq!(parsed, entry);
    }

    #[test]
    fn ledger_records_and_reads_back() {
        let path = std::env::temp_dir().join(format!(
            "dice-ledger-test-{}-{}.log",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_file(&path);

        let ledger = Ledger::open(&path).unwrap();
        ledger.record(&sample()).unwrap();
        let mut second = sample();
        second.label = None;
        ledger.record(&second).unwrap();

        let entries = ledger.entries().unwrap();
        assert_eq!(entries, vec![sample(), second]);

        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn reports_line_number_on_parse_error() {
        let path = std::env::temp_dir().join(format!(
            "dice-ledger-test-{}-{}.log",
            std::process::id(),
            line!()
        ));
        std::fs::write(&path, "# session\n\nnot-a-number\t1d6\t3\t6:3\t\n").unwrap();

        let ledger = Ledger::open(&path).unwrap();
        match ledger.entries() {
            Err(LedgerError::Parse { line, .. }) => assert_eq!(line, 3),
            other => panic!("expected parse error, got {:?}", other),
        }

        std::fs::remove_file(&path).unwrap();
    }
}
