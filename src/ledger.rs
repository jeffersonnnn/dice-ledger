//! Plain-text session ledger.
//!
//! Every roll is appended to a session file as a single tab-separated line:
//!
//! ```text
//! <unix-seconds>\t<label>\t<expression>\t<sides:value,...>\t<total>
//! ```
//!
//! An empty label field means the roll had no label. Backslashes, tabs and
//! newlines inside the label or expression are escaped, so a record always
//! fits on one line. Blank lines and lines starting with `#` are ignored on
//! load. The format is human-readable and easy to grep, but it also keeps
//! the individual die faces so statistics can be computed later.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Header written at the top of every new session file.
pub const HEADER: &str = "# dice-ledger session v1";

/// A single die face that was rolled, together with the die size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DieResult {
    pub sides: u32,
    pub value: u32,
}

impl DieResult {
    pub fn new(sides: u32, value: u32) -> Self {
        DieResult { sides, value }
    }
}

/// One logged roll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollRecord {
    /// Seconds since the Unix epoch when the roll was made.
    pub timestamp: u64,
    /// Optional free-form label, e.g. "goblin attack".
    pub label: Option<String>,
    /// The dice expression as the user typed it.
    pub expression: String,
    /// Every die face that was rolled (including dropped and exploded dice).
    pub dice: Vec<DieResult>,
    /// Final total after keep/drop rules and modifiers.
    pub total: i64,
}

impl RollRecord {
    /// Creates a record stamped with the current time.
    pub fn new(expression: impl Into<String>, dice: Vec<DieResult>, total: i64) -> Self {
        RollRecord {
            timestamp: now_unix(),
            label: None,
            expression: expression.into(),
            dice,
            total,
        }
    }

    /// Attaches a label. Empty labels are treated as no label.
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        let label = label.into();
        self.label = if label.is_empty() { None } else { Some(label) };
        self
    }

    /// Overrides the timestamp (useful for tests and imports).
    pub fn with_timestamp(mut self, timestamp: u64) -> Self {
        self.timestamp = timestamp;
        self
    }

    /// Serializes the record into a single ledger line (without newline).
    pub fn to_line(&self) -> String {
        let label = self.label.as_deref().map(escape).unwrap_or_default();
        let dice = self
            .dice
            .iter()
            .map(|d| format!("{}:{}", d.sides, d.value))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{}\t{}\t{}\t{}\t{}",
            self.timestamp,
            label,
            escape(&self.expression),
            dice,
            self.total
        )
    }

    /// Parses a single ledger line.
    pub fn from_line(line: &str) -> Result<Self, String> {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 5 {
            return Err(format!("expected 5 fields, found {}", fields.len()));
        }

        let timestamp = fields[0]
            .parse::<u64>()
            .map_err(|_| format!("invalid timestamp '{}'", fields[0]))?;

        let label = if fields[1].is_empty() {
            None
        } else {
            Some(unescape(fields[1])?)
        };

        let expression = unescape(fields[2])?;
        if expression.is_empty() {
            return Err("empty expression".to_string());
        }

        let mut dice = Vec::new();
        if !fields[3].is_empty() {
            for entry in fields[3].split(',') {
                let (sides, value) = entry
                    .split_once(':')
                    .ok_or_else(|| format!("invalid die entry '{}'", entry))?;
                let sides = sides
                    .parse::<u32>()
                    .map_err(|_| format!("invalid die size in '{}'", entry))?;
                let value = value
                    .parse::<u32>()
                    .map_err(|_| format!("invalid die value in '{}'", entry))?;
                if sides == 0 || value == 0 || value > sides {
                    return Err(format!("impossible die result '{}'", entry));
                }
                dice.push(DieResult { sides, value });
            }
        }

        let total = fields[4]
            .parse::<i64>()
            .map_err(|_| format!("invalid total '{}'", fields[4]))?;

        Ok(RollRecord {
            timestamp,
            label,
            expression,
            dice,
            total,
        })
    }
}

/// Errors produced while reading or writing a ledger.
#[derive(Debug)]
pub enum LedgerError {
    Io(io::Error),
    Parse { line: usize, reason: String },
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedgerError::Io(err) => write!(f, "ledger I/O error: {}", err),
            LedgerError::Parse { line, reason } => {
                write!(f, "ledger parse error on line {}: {}", line, reason)
            }
        }
    }
}

impl std::error::Error for LedgerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LedgerError::Io(err) => Some(err),
            LedgerError::Parse { .. } => None,
        }
    }
}

impl From<io::Error> for LedgerError {
    fn from(err: io::Error) -> Self {
        LedgerError::Io(err)
    }
}

/// A session file on disk.
#[derive(Debug, Clone)]
pub struct SessionLog {
    path: PathBuf,
}

impl SessionLog {
    pub fn new(path: impl AsRef<Path>) -> Self {
        SessionLog {
            path: path.as_ref().to_path_buf(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Appends a record, creating the file (with header) if needed.
    pub fn append(&self, record: &RollRecord) -> Result<(), LedgerError> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        if file.metadata()?.len() == 0 {
            writeln!(file, "{}", HEADER)?;
        }
        writeln!(file, "{}", record.to_line())?;
        file.flush()?;
        Ok(())
    }

    /// Loads every record in the session. A missing file is an empty session.
    pub fn load(&self) -> Result<Vec<RollRecord>, LedgerError> {
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(err.into()),
        };

        let mut records = Vec::new();
        for (idx, line) in BufReader::new(file).lines().enumerate() {
            let line = line?;
            let trimmed = line.trim_end_matches('\r');
            if trimmed.trim().is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let record = RollRecord::from_line(trimmed).map_err(|reason| LedgerError::Parse {
                line: idx + 1,
                reason,
            })?;
            records.push(record);
        }
        Ok(records)
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

fn unescape(input: &str) -> Result<String, String> {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => return Err(format!("unknown escape '\\{}'", other)),
            None => return Err("dangling escape at end of field".to_string()),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "dice-ledger-{}-{}-{}.log",
            name,
            std::process::id(),
            nanos
        ))
    }

    fn sample() -> RollRecord {
        RollRecord::new(
            "2d6+3",
            vec![DieResult::new(6, 4), DieResult::new(6, 2)],
            9,
        )
        .with_timestamp(1_700_000_000)
    }

    #[test]
    fn line_round_trip_without_label() {
        let record = sample();
        let line = record.to_line();
        assert_eq!(line, "1700000000\t\t2d6+3\t6:4,6:2\t9");
        assert_eq!(RollRecord::from_line(&line).unwrap(), record);
    }

    #[test]
    fn label_with_special_characters_round_trips() {
        let record = sample().with_label("sneak\tattack\\crit\nbonus");
        let line = record.to_line();
        assert!(!line.contains('\n'));
        assert_eq!(line.split('\t').count(), 5);
        assert_eq!(RollRecord::from_line(&line).unwrap(), record);
    }

    #[test]
    fn empty_label_is_none() {
        assert_eq!(sample().with_label("").label, None);
    }

    #[test]
    fn rejects_malformed_lines() {
        assert!(RollRecord::from_line("not a record").is_err());
        assert!(RollRecord::from_line("abc\t\t1d6\t6:3\t3").is_err());
        assert!(RollRecord::from_line("1\t\t1d6\t6:7\t7").is_err());
        assert!(RollRecord::from_line("1\t\t1d6\t6:3\tx").is_err());
        assert!(RollRecord::from_line("1\tbad\\q\t1d6\t6:3\t3").is_err());
    }

    #[test]
    fn missing_file_loads_as_empty_session() {
        let log = SessionLog::new(temp_path("missing"));
        assert!(log.load().unwrap().is_empty());
    }

    #[test]
    fn append_then_load() {
        let path = temp_path("append");
        let log = SessionLog::new(&path);
        let first = sample().with_label("fireball");
        let second = RollRecord::new("1d20", vec![DieResult::new(20, 17)], 17)
            .with_timestamp(1_700_000_060);

        log.append(&first).unwrap();
        log.append(&second).unwrap();

        let contents = std::fs::read_to_string(&path).unwrap();
        assert!(contents.starts_with(HEADER));
        assert_eq!(contents.matches(HEADER).count(), 1);

        let loaded = log.load().unwrap();
        assert_eq!(loaded, vec![first, second]);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_reports_line_number_on_error() {
        let path = temp_path("corrupt");
        std::fs::write(&path, format!("{}\n1\t\t1d6\t6:3\t3\ngarbage\n", HEADER)).unwrap();
        let err = SessionLog::new(&path).load().unwrap_err();
        match err {
            LedgerError::Parse { line, .. } => assert_eq!(line, 3),
            other => panic!("unexpected error: {}", other),
        }
        let _ = std::fs::remove_file(&path);
    }
}
