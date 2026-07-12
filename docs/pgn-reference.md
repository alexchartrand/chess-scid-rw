# PGN reference

## Why does a SCID crate talk about PGN?

`chess-scid-rw` reads and writes SCID database files (`.si4`/`.sn4`/`.sg4` and
`.si5`/`.sn5`/`.sg5`), whose actual on-disk content is SCID's own
proprietary binary encoding — never PGN. But the public API never
exposes that binary encoding to a caller: every method that reads or
writes a game speaks PGN text at the boundary instead. `game_pgn`
decodes a game's binary blob and returns standard PGN text;
`add_game`/`update_game` accept PGN text and encode it into the binary
format internally (see `docs/api-reference.md`). This is why the two
method names literally contain "pgn".

The reason is simple: PGN is the one chess format every tool, library,
and chess player already understands. Using it as the interchange
format at the API boundary means a caller of this crate never needs to
learn anything about SCID's internal binary layout — only about PGN,
which they likely already know.

What this crate reads and writes is not, however, full, unrestricted
PGN — it is a specific, deliberately limited subset. This document
describes that subset precisely: exactly what `game_pgn` produces, and
exactly what `add_game`/`update_game` accept.

## Overall structure

```text
[Tag "Value"]
[Tag "Value"]
...

<move text><result>
```

A tag block (zero or more `[Key "Value"]` lines), then a blank line,
then the move text, optionally ending with a result token. This is the
same shape `game_pgn` produces and the same shape `add_game`/
`update_game` expect back.

## Tags

### Recognized as input (`add_game`/`update_game`)

| Tag | Format | If missing or invalid |
|---|---|---|
| `White`, `Black`, `Event`, `Site`, `Round` | Free text | Falls back to `"?"` — never an error |
| `Date` | `"YYYY.MM.DD"`, any field may be `"??"` | Falls back to fully unknown — never an error |
| `Result` | One of `"1-0"`, `"0-1"`, `"1/2-1/2"`, `"*"` | Falls back to "no result" — never an error |
| `WhiteElo`, `BlackElo` | A plain integer | Falls back to `0` ("unknown") — never an error |
| `ECO` | A base code `"A00"`..`"E99"` (uppercase letter, exactly two digits) | Falls back to `0` ("no classification") — never an error |
| `FEN` | A valid FEN string | If present but not a syntactically valid FEN: **the whole call fails** (`AddGameError::Pgn`) |
| `SetUp` | Not actually checked — only the presence of a valid `FEN` tag matters | No effect either way |

Every other tag (`Annotator`, `PlyCount`, `WhiteCountry`, `EventDate`,
`Source`, any custom tag) is silently ignored: not parsed, not stored
anywhere, never an error either. There is no way to make `add_game`/
`update_game` preserve them.

### Emitted as output (`game_pgn`)

Always emitted (the Seven Tag Roster, minus `FEN`/`SetUp`): `Event`,
`Site`, `Date`, `Round`, `White`, `Black`, `Result`.

Conditionally emitted: `SetUp`/`FEN` (only if the game's starting
position is not the standard one — always emitted as a pair), `ECO`
(only if the game has a classification, i.e. its raw code is not `0`),
`WhiteElo`/`BlackElo` (only if greater than `0`).

Never emitted, regardless of what the original SCID file (written by
this crate or by a real SCID installation) contains: `Annotator`,
`PlyCount`, `WhiteCountry`, `EventDate`, `Source`, or any other
SCID-specific "extra tag" — these exist in the SCID binary format but
this crate never decodes them into PGN text, and never writes them back
either (see `docs/api-reference.md` for the broader data-loss picture).

## Move text

- **Move numbers** (`"1."`, `"12..."`, any run of digits followed by one
  or more dots) are purely decorative on input: they are recognized and
  discarded, never checked against the actual move count. `game_pgn`
  always emits standard `"N."` for White's move and `"N..."` only where
  needed to disambiguate (after a comment, a NAG, or a variation).
- **SAN moves**: standard algebraic notation — piece letter (`K`/`Q`/
  `R`/`B`/`N`, none for a pawn move), optional disambiguation (file,
  rank, or full square), `x` for a capture, destination square,
  `=Q`/`=R`/`=B`/`=N` for a promotion, castling as `O-O`/`O-O-O`. A
  trailing `+` (check) or `#` (mate) is accepted but not required on
  input (stripped before matching); `game_pgn` emits it exactly when the
  position after the move is actually check or mate.
- **Comments**: `{...}`, free text, attached to the move immediately
  preceding them. A comment (or NAG) appearing before the first move of
  a line is tolerated and silently discarded rather than causing an
  error — it cannot be attached to anything.
- **NAGs**: either the numeric form `$n` (`n` in `0..=255`) or a
  traditional glyph glued to the end of a move (`!`, `?`, `!!`, `??`,
  `!?`, `?!`) — both accepted on input. `game_pgn` only ever emits the
  numeric `$n` form.
- **Variations**: `(...)`, nested to any depth, standard RAV style —
  inserted as siblings in the game tree without affecting the main
  line.
- **Result token**: one of `"1-0"`, `"0-1"`, `"1/2-1/2"`, `"*"`, at the
  very end. Entirely optional on input — reaching the end of the move
  text with no result token is treated exactly like encountering one:
  neither is an error. The game's actual recorded result always comes
  from the `[Result]` tag (input side) or the database's stored result
  (output side), never from this trailing token.

## What is always an error

Unlike tags, the move text itself is strictly validated: an unresolvable
or illegal SAN move, an unclosed variation (`(` with no matching `)`),
or any other token appearing where a move is expected all cause
`add_game`/`update_game` to fail outright — no partial modification is
made to the database (see `docs/api-reference.md`, §8).
