# dice-ledger

A terminal dice roller for tabletop games that logs every roll and reports statistics on how fair your luck has been

## Installation

```bash
cargo build
```

## Usage

```bash
cargo run
```

## Features

- Parses common dice notation including modifiers, keep-highest/keep-lowest, and exploding dice
- Logs every roll with a timestamp and optional label to a plain-text session file
- Prints a per-die histogram comparing actual results to expected uniform distribution
- Shows a 'luck score' that measures how far a session's average deviates from the expected mean
- Seedable RNG mode for reproducible rolls when testing homebrew mechanics
