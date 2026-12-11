# dice-ledger

A terminal dice roller for tabletop games that logs every roll and tells you,
with numbers, whether the dice really have been out to get you.

`dice-ledger` parses common dice notation, records each roll to a plain-text
session file, and reports per-die histograms and a "luck score" so you can
settle arguments at the table with data instead of superstition.

## Features

- **Dice notation parser** with modifiers, keep-highest / keep-lowest, and
  exploding dice (`4d6kh3`, `2d20kl1+5`, `3d6!`, `1d8+1d6-2`).
- **Session ledger**: every roll is appended to a plain-text file with a
  timestamp and an optional label.
- **Histograms**: per-die-size breakdown of actual face counts compared with
  the expected uniform distribution.
- **Luck score**: how far your session's average sits from the expected mean,
  measured in standard errors.
- **Seedable RNG**: reproducible rolls for testing homebrew mechanics.

## Installation

```sh
cargo install --path .
```

Or run directly from a checkout:

```sh
cargo run -- roll 1d20+3
```

## Usage

### Rolling

```sh
dice-ledger roll 1d20+5
dice-ledger roll 4d6kh3 --label "Strength"
dice-ledger roll 3d6! --label "Fireball damage"
```

Each roll prints the individual dice, which ones were kept or dropped, and the
final total:

```text
Strength: 4d6kh3 -> [6, 4, 3, (1)] = 13
```

Dropped dice are shown in parentheses. Exploded dice are marked with `!`.

### Session files

By default rolls are logged to `dice-ledger.log` in the current directory.
Use `--session` to choose a different file, for example one per campaign:

```sh
dice-ledger --session curse-of-strahd.log roll 1d20
```

The file format is one roll per line, pipe-separated, and intended to be easy
to read, grep, or import into a spreadsheet:

```text
2024-05-11T19:42:07Z | Strength | 4d6kh3 | d6:6,4,3,1 | 13
2024-05-11T19:43:15Z |          | 1d20+5 | d20:17     | 22
```

Pass `--no-log` to roll without writing to the session file.

### Statistics

```sh
dice-ledger stats
dice-ledger --session curse-of-strahd.log stats --die 20
```

The stats report includes a histogram for every die size that appears in the
session. Each row shows the observed count, the expected count under a fair
die, and a bar for quick visual comparison:

```text
d20 (240 rolls, expected 12.0 per face)
  1 | ##########     10
  2 | ############## 14
  ...
 20 | #########       9
```

Statistics are computed over **every die rolled**, including dropped dice, so
keep-highest mechanics don't make your d6s look suspiciously generous.

### Luck score

The luck score compares each die's observed mean to its expected mean
`(sides + 1) / 2`, normalised by the standard error for the number of rolls.
Scores are combined across die sizes into a single session figure:

| Score         | Interpretation          |
|---------------|-------------------------|
| above +2.0    | Remarkably lucky        |
| +1.0 to +2.0  | Running hot             |
| -1.0 to +1.0  | About what you'd expect |
| -2.0 to -1.0  | Running cold            |
| below -2.0    | Remarkably unlucky      |

Small sessions produce noisy scores; the report will warn you when a die has
fewer than 30 rolls.

### Reproducible rolls

Pass `--seed` to use a deterministic RNG. The same seed and the same sequence
of expressions always produce the same results, which is handy for testing
homebrew mechanics or writing examples:

```sh
dice-ledger --seed 42 roll 4d6kh3
```

Seeded rolls are tagged in the session file so they can be excluded from luck
calculations with `stats --exclude-seeded`.

## Notation reference

See [docs/NOTATION.md](docs/NOTATION.md) for the full grammar and examples.

## Development

```sh
cargo test
cargo clippy --all-targets
```

The crate is split into a library (`src/lib.rs`) and a thin CLI
(`src/main.rs`):

- `notation` - tokenising and parsing dice expressions
- `rng` - seedable and system-backed random sources
- `ledger` - reading and writing session files
- `stats` - histogram tallies (`stats::tally`) and luck scoring
  (`stats::luck`)

## License

MIT
