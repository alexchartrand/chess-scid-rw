# `chess-scid-rw` API reference

An exhaustive listing of the API meant for a user of the crate: the
public types and methods of `Si4Database`/`Si5Database` (reading and
writing a SCID database), and the error types these methods return. No
examples here — just, for each element: its arguments, its purpose, and
the conditions for it to work. Grouped by topic.

> Scope of this document: only the high-level API intended for an
> external user of the crate (`Si4Database`, `Si5Database`, `Si4Paths`,
> `Si5Paths`, the error types they return, and `chess::pgn::sanitize_tag_value`
> — the one helper a caller genuinely needs when building PGN text by hand
> for `add_game`/`update_game`, see §4 and §7). The rest of the crate's
> public modules (`chess`, `game_blob`, `pgn_build`, `pgn_ingest`,
> `entry`, `names`, `bytes`, `dates`, `eco`, `moves`) are internal
> plumbing reused by `Si4Database`/`Si5Database` themselves; a user who
> only reads/writes SCID databases normally never needs to touch them
> directly.

si4 and si5 expose exactly the same set of methods, with the same
behavior — only three things differ between the two formats:

| | si4 | si5 |
|---|---|---|
| Database type | `Si4Database` / `Si4Paths` | `Si5Database` / `Si5Paths` |
| File extensions | `.si4` (index), `.sn4` (names), `.sg4` (games) | `.si5` (index), `.sn5` (names), `.sg5` (games) |
| Max. games-file size | ~4 GB | ~140 TB |

Every write method (`create`, `add_game`, `update_game`, `delete_game`,
`undelete_game`, `is_deleted`, `compact`, `save`) is only available if
the `chess-extras` Cargo feature is enabled — it is on by default, so
nothing to do unless the calling project has explicitly disabled default
features.

## 1. File paths

| Element | Arguments | Purpose | Conditions to work |
|---|---|---|---|
| `Si4Paths` / `Si5Paths` (struct) | Public fields: `index`, `namebase`, `games` (all three `PathBuf`) | Groups the three file paths of a database (index, name table, games file). Every open/write method of `Si4Database`/`Si5Database` needs one. | Can be built directly field by field, or via `from_index_path`. |
| `Si4Paths::from_index_path(si4_path: &Path) -> Si4Paths` / `Si5Paths::from_index_path(si5_path: &Path) -> Si5Paths` | `si4_path`/`si5_path`: path to the `.si4`/`.si5` file | Automatically derives the other two paths (`.sn4`/`.sg4` or `.sn5`/`.sg5`) from the index file's path, keeping the same base name and directory. | The other two files must share the same base name as the given index file, in the same directory — otherwise the derived paths will be wrong (which only surfaces as an error at `open`/`save` time, not here). |

## 2. Opening and creating a database

| Element | Arguments | Purpose | Conditions to work |
|---|---|---|---|
| `Si4Database::open(paths: &Si4Paths) -> Result<Si4Database, ScidError>` / `Si5Database::open(paths: &Si5Paths) -> Result<Si5Database, ScidError>` | `paths`: the three paths of the database to open | Fully loads an existing database into memory (index decoded, names resolved, games file kept as-is) — the entry point for reading a database already on disk. | All three files must exist and be readable, with a recognized magic number and version (si4: version 400 only). Loads the entirety of all three files into memory at once — no partial/lazy reading, even if the caller only intends to read a few games afterward. Returns `Err(ScidError)` otherwise (see §6). |
| `Si4Database::create(paths: &Si4Paths) -> Si4Database` / `Si5Database::create(paths: &Si5Paths) -> Si5Database` | `paths`: the three paths the new database will occupy once saved | Creates an empty database entirely in memory, to start a brand new one — no file is touched until `save()` is called. | Requires the `chess-extras` feature (on by default). Does not check or modify anything on disk when called: files are only written on the first `save()`. |

## 3. Reading

| Element | Arguments | Purpose | Conditions to work |
|---|---|---|---|
| `db.game_count() -> usize` | None | Total number of games in the database, including games marked deleted (see §5) — used to bound a `for n in 0..db.game_count()` loop. | Always works, no precondition. |
| `db.game_pgn(n: usize) -> Result<String, GameDecodeError>` | `n`: game index, 0-based | Decodes game `n` and returns its full PGN text (tags + moves, variations, comments, NAGs, custom starting position if any). | `n` must be `< game_count()`. This particular game's move stream must be structurally valid (see §6, `GameDecodeError`) — an error only concerns this one game, the rest of the database stays usable normally. |

## 4. Writing (adding and updating)

| Element | Arguments | Purpose | Conditions to work |
|---|---|---|---|
| `db.add_game(pgn: &str) -> Result<usize, AddGameError>` | `pgn`: full PGN text of a game (tags + moves) — exactly what `game_pgn` produces, or an export from another PGN source | Adds a new game to the database, in memory (`save()` must be called afterward to persist it to disk). The only entry point for writing a game: no separate struct to fill in by hand, no knowledge of the binary format required. A `[FEN "..."]` tag (with or without `[SetUp "1"]`) is recognized and produces a custom starting position; a valid `[ECO "..."]` tag (`"A00"`..`"E99"`) is recognized and preserved. Returns the new game's index (0-based). | Requires `chess-extras`. The move text must be a valid PGN (legal moves, correct syntax); a missing or malformed tag (`White`, `Elo`, `Date`, `ECO`...) is never an error, it falls back to an "unknown" default. Can fail if the custom starting position has more than 16 pieces of one color, or if a size limit of the format is exceeded (see §6). No modification is made to the database on failure. |
| `db.update_game(n: usize, pgn: &str) -> Result<(), AddGameError>` | `n`: index of the game to replace, 0-based; `pgn`: new full PGN text | Replaces an existing game entirely (tags and moves) — same rules as `add_game`, but targets an existing game instead of appending a new one. `n`'s deleted status (see §5) is never touched by this call. | Requires `chess-extras`. `n` must be `< game_count()`, otherwise `AddGameError::NotFound`. Same PGN validity conditions as `add_game`. The new content is always appended to the end of the games file rather than replaced in place — the old content becomes dead space, reclaimable via `compact()` (see §6). |
| `db.save() -> Result<(), ScidError>` | None | Writes the database's current full state to disk, into the three files derived from the paths given to `open`/`create` — always rewrites all three files in full (no incremental write). Safe to call repeatedly (e.g. once after several `add_game` calls). | Requires `chess-extras`. Can fail on an I/O error (disk full, permissions, invalid path...). |

## 5. Deleting and restoring

| Element | Arguments | Purpose | Conditions to work |
|---|---|---|---|
| `db.delete_game(n: usize) -> Result<(), GameDecodeError>` | `n`: game index, 0-based | Marks game `n` as deleted (the standard SCID `DELETE` flag, recognized by a real SCID installation). The game and its moves are NOT removed from the file: `game_pgn`/`game_count` behave exactly as before. Reversible via `undelete_game`. | Requires `chess-extras`. `n` must be `< game_count()`, otherwise an error. Deleting an already-deleted game is not an error (idempotent). |
| `db.undelete_game(n: usize) -> Result<(), GameDecodeError>` | `n`: game index, 0-based | Undoes the effect of `delete_game`. | Requires `chess-extras`. `n` must be `< game_count()`, otherwise an error. Undeleting a game that is not deleted is not an error (idempotent). |
| `db.is_deleted(n: usize) -> Option<bool>` | `n`: game index, 0-based | Reports whether game `n` is marked deleted. | Requires `chess-extras`. Returns `None` (not an error) if `n` is out of bounds — this is a plain query, not an operation that can meaningfully fail. |

## 6. Maintenance

| Element | Arguments | Purpose | Conditions to work |
|---|---|---|---|
| `db.compact() -> usize` | None | Rewrites the games file in memory, dropping the dead space left behind by `update_game` (the replaced old content). Game numbering, PGN content, and deleted status never change — only each game's internal storage location may move. Returns the number of bytes reclaimed. | Requires `chess-extras`. Never called automatically by `save()`: its cost is proportional to the total size of the games file, not to what actually changed, so it must be called deliberately (periodically, or after a batch of `update_game` calls). A no-op (returns `0`) if there is nothing to reclaim. `save()` must be called afterward to persist the result to disk. |

## 7. Building PGN text safely

There is no builder struct for `add_game`/`update_game`'s input: the
caller constructs the full PGN text itself (`[Key "Value"]` tag lines,
a blank line, then the move text). The tag parser both this crate and
`add_game`/`update_game` use is deliberately simple (splits a tag line
on the first `[`, `]`, and `"` it finds) and has no escape syntax — so a
value that itself contains `"`, `[`, `]`, or a line break will silently
produce a malformed tag line rather than an error.

| Element | Arguments | Purpose | Conditions to work |
|---|---|---|---|
| `chess_scid_rw::chess::pgn::sanitize_tag_value(s: &str) -> String` | `s`: a raw value about to be embedded inside a `[Key "..."]` tag (a player name, event name, ...) | Strips `"`, `[`, `]`, and line breaks from `s` before it is embedded in a hand-built tag line — the same cleanup this crate already applies internally to every value it exports on the read side. Necessary whenever a value comes from a free-form or untrusted source (typed into a GUI, imported from elsewhere) rather than a fixed literal already known to be safe. | Always works, no precondition — pure function, removes characters rather than escaping them (there is no escape syntax to escape into). |

## 8. Error types

### `ScidError` — fatal, file-level error

Returned by `open`/`save`: the whole database cannot be opened/written.

| Variant | When it occurs |
|---|---|
| `Io(std::io::Error)` | I/O error on one of the three files (missing file, permissions, disk full...). |
| `BadMagic` | The magic number at the start of the file does not match the expected format (the file is probably not a SCID database of this format). |
| `BadVersion(u16)` | Unsupported format version (si4: only version 400 is read/written). |
| `Truncated(&'static str)` | File truncated or of a size inconsistent with the expected format. |

### `GameDecodeError` — non-fatal, single-game error

Returned by `game_pgn`/`delete_game`/`undelete_game`: the rest of the database stays usable.

| Variant | When it occurs |
|---|---|
| `BadOffset` | `n` out of bounds, or this game's `(offset, length)` exceeds the actual size of the games file. |
| `BadMoveStream(&'static str)` | A byte of the move stream does not match any known token (corrupted stream). |
| `IllegalMove { ply: usize }` | The move decoded at half-move `ply` does not match any legal move in the position reached (corrupted file, or inconsistent starting position). |
| `NullMove` | The game contains a null move, not representable. |
| `NonStandardStart` / `ContainsVariations` | Kept for display compatibility; never actually returned in practice (both cases are decoded normally). |

### `GameEncodeError` — error while encoding a game for writing

Should never occur for a legal PGN; wrapped inside `AddGameError::Encode`.

| Variant | When it occurs |
|---|---|
| `TooManyPieces` | The custom starting position (`[FEN]` tag) has more than 16 pieces of one color — the limit of SCID's piece-index table. |
| `UnknownPieceIndex` | Internal mismatch between the move tree and the position it claims to represent. |
| `UnencodableMove` | The move's geometry does not match any SCID encoding pattern for this piece type. |

### `StorageLimitError` — on-disk format size limit

Wrapped inside `AddGameError::Storage`.

| Variant | When it occurs |
|---|---|
| `GameTooLarge` | A game's encoded move stream exceeds 131071 bytes (the length field limit of an `IndexEntry`). |
| `DatabaseTooLarge` | The games file would exceed the format's addressable limit: ~4 GB for si4, ~140 TB for si5. |

### `AddGameError` — error from `add_game`/`update_game`

| Variant | When it occurs |
|---|---|
| `Pgn(chess::pgn::PgnError)` | The given text is not a valid PGN (illegal move, incorrect syntax, invalid `[FEN]` tag...). |
| `Encode(GameEncodeError)` | The parsed move tree could not be encoded — see `GameEncodeError` above. |
| `Storage(StorageLimitError)` | A size limit of the format was exceeded — see `StorageLimitError` above. |
| `NotFound` | `update_game` only: the targeted index `n` does not exist in the database. Never returned by `add_game`. |

In every case, an error from `add_game`/`update_game` never partially modifies the database: the operation either fully succeeds or fails with no effect.
