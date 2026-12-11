# Dice notation reference

`dice-ledger` accepts a compact notation familiar to most tabletop players.
Whitespace is ignored and the parser is case-insensitive (`1D20` == `1d20`).

## Basic rolls

| Expression | Meaning                     |
|------------|-----------------------------|
| `d20`      | Roll one twenty-sided die   |
| `3d6`      | Roll three six-sided dice   |
| `d%`       | Shorthand for `1d100`       |

The count defaults to 1 when omitted. Dice must have at least 2 sides, and a
single term is limited to 1000 dice to keep accidental typos from hanging the
terminal.

## Modifiers and arithmetic

Terms can be added or subtracted, and flat modifiers can appear anywhere:

```text
1d20+5
2d6+1d4-1
1d8+1d6+3
```

Only `+` and `-` are supported; multiplication and division are deliberately
left out because few systems use them and they complicate the luck maths.

## Keep highest / keep lowest

| Suffix | Meaning                       | Example   |
|--------|-------------------------------|-----------|
| `khN`  | Keep the highest N dice       | `4d6kh3`  |
| `klN`  | Keep the lowest N dice        | `2d20kl1` |
| `kN`   | Alias for `khN`               | `4d6k3`   |

N must be between 1 and the number of dice rolled. Dropped dice are still
recorded in the ledger and counted in histograms, since they were genuinely
rolled.

Common uses:

- `4d6kh3` - classic ability score generation
- `2d20kh1` - advantage
- `2d20kl1` - disadvantage

## Exploding dice

Append `!` to reroll and add any die that shows its maximum face:

```text
3d6!      # every 6 explodes
1d10!     # every 10 explodes
```

Use `!>N` to explode on N or higher:

```text
5d10!>9   # 9s and 10s explode
```

Explosions chain, but are capped at 100 extra dice per term as a safety
limit. Each additional die from an explosion is logged individually so the
histogram stays accurate.

Exploding and keep modifiers can be combined; explosions are resolved first,
then the keep rule is applied:

```text
4d6!kh3
```

## Errors

Invalid expressions produce an error pointing at the offending position:

```text
error: expected die size after 'd'
  4d+3
    ^
```

## Grammar

For the curious, the accepted grammar is roughly:

```text
expr     := term (('+' | '-') term)*
term     := dice | number
dice     := number? 'd' sides explode? keep?
sides    := number | '%'
explode  := '!' ('>' number)?
keep     := 'k' ('h' | 'l')? number
number   := [0-9]+
```
