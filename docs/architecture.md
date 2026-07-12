# Internal architecture

This document explains how `chess-scid-rw` is put together internally — not
how to use it (see `docs/api-reference.md`/`docs/reading-examples.md`/
`docs/writing-examples.md` for that), but where the code that implements
each piece of behavior actually lives, so a contributor knows where to
touch it.

The crate has two largely independent halves: a **SCID codec** (reads
and writes the actual `.si4`/`.sn4`/`.sg4`/`.si5`/`.sn5`/`.sg5` bytes)
and a **vendored chess engine** (`src/chess/`, general-purpose,
predates this crate, not SCID-specific). They meet at exactly two
points: `game_blob.rs` (SCID move-stream bytes ↔ the engine's
`GameTree`) and `chess/pgn.rs`/`pgn_build.rs`/`pgn_ingest.rs` (PGN text
↔ the same `GameTree`, via `GameState`).

## 1. Source file reference

Every `.rs` file under `src/`, with what it's responsible for.

### Crate root (`src/`)

| File | Function |
|---|---|
| `lib.rs` | Crate root: module declarations and the public re-exports (`Si4Database`, `Si5Database`, `Si4Paths`, `Si5Paths`, the five error types). |
| `scid_common.rs` | Private `LoadedDatabase`: the shared open/save/`game_pgn`/`add_game`/`update_game`/`compact`/`set_deleted`/`is_deleted` logic used by both `si4::database` and `si5::database`. |
| `entry.rs` | `IndexEntry` — the neutral, format-agnostic struct describing one decoded game's index-level metadata (name IDs, result, dates, Elo, ECO, flags), regardless of whether it came from si4 or si5. |
| `names.rs` | `NameTables` — the neutral, format-agnostic struct holding the four resolved name lists (players/events/sites/rounds), indexed by ID. |
| `error.rs` | All five error types: `ScidError`, `GameDecodeError`, `GameEncodeError`, `StorageLimitError`, `AddGameError`. |
| `bytes.rs` | `BeReader`/`BeWriter` — a bounds-checked, big-endian byte-cursor pair. Used by si4's index/namebase readers/writers; si5 reads/writes little-endian words directly instead. |
| `moves.rs` | The shared SCID move-byte decode table (`decode_move`, `standard_piece_list`, `castling_rook`) — identical between si4 and si5, ported from SCID's C++ `decodeMove`. |
| `game_blob.rs` | `decode_mainline`/`encode_mainline` — the `.sg4`/`.sg5` move-stream blob ↔ `GameTree` codec: main line, nested variations, comments, NAGs, custom FEN starting positions, and the SCID piece-index bookkeeping. |
| `pgn_build.rs` | `build_pgn` — assembles an `IndexEntry` + `NameTables` + move blob into full PGN text (the read-side PGN assembly). |
| `pgn_ingest.rs` | `parse_game`/`parse_tags` — parses PGN text into a `GameState` plus the handful of SCID index-level fields (`ParsedTags`) a bare move tree can't express (the write-side PGN ingestion). |
| `dates.rs` | Conversion between SCID's raw packed date encoding and PGN's `"YYYY.MM.DD"` text form. |
| `eco.rs` | `eco_to_string`/`eco_from_string` — conversion between the raw numeric ECO code and its `"A00"`..`"E99"` text form. |

### si4 (`src/si4/`)

| File | Function |
|---|---|
| `si4/mod.rs` | Submodule declarations for si4. |
| `si4/database.rs` | `Si4Database`/`Si4Paths` — the public si4 API surface; thin wrapper delegating to `scid_common::LoadedDatabase`. |
| `si4/index.rs` | The `.si4` index file format: 182-byte header + big-endian, irregularly bit-packed 47-byte records. |
| `si4/namebase.rs` | The `.sn4` name table format: sorted, front-coded (prefix-compressed) records, one block per name type. |

### si5 (`src/si5/`)

| File | Function |
|---|---|
| `si5/mod.rs` | Submodule declarations for si5. |
| `si5/database.rs` | `Si5Database`/`Si5Paths` — the public si5 API surface; thin wrapper delegating to `scid_common::LoadedDatabase`. |
| `si5/index.rs` | The `.si5` index file format: no header, flat array of little-endian, word-aligned 56-byte records. |
| `si5/namebase.rs` | The `.sn5` name table format: an append-only, varint length-prefixed journal, no header, no sorting. |

### Vendored chess engine (`src/chess/`)

| File | Function |
|---|---|
| `chess/mod.rs` | Submodule declarations for the vendored engine. |
| `chess/game.rs` | `GameState` — the integration type (`initial_fen`, `position`, `history`, `result`) that `game_blob.rs`/`chess/pgn.rs` construct and mutate directly. |
| `chess/game_tree.rs` | `GameTree`/`GameNode`/`Nag` — the branching variation-tree data structure (main line + nested variations, comments, NAGs). |
| `chess/history.rs` | `History`/`MoveRecord` — a linear "active line" view over one `GameTree`. |
| `chess/movegen.rs` | Legal move generation, `apply_move`, attack detection (`is_square_attacked`). |
| `chess/rules.rs` | `GameStatus`, checkmate/stalemate/draw detection, `make_move`. |
| `chess/notation.rs` | SAN text generation only (`move_to_san`) — the opposite direction (SAN → `Move`) lives in `chess/pgn.rs`. |
| `chess/pgn.rs` | PGN text import/export (`import_pgn`, `export_pgn`, `PgnTags`, `PgnError`, `sanitize_tag_value`), including the tokenizer and recursive-descent parser. |
| `chess/polyglot.rs` | Polyglot opening-book (`.bin`) reader — orthogonal to the SCID read/write path, never used by it. |

### Chess data model (`src/chess/types/`)

| File | Function |
|---|---|
| `chess/types/mod.rs` | Submodule declarations for the data model. |
| `chess/types/square.rs` | `Square` — a 0..=63 board index with algebraic notation conversion. |
| `chess/types/piece.rs` | `Color`, `PieceKind`, `Piece`. |
| `chess/types/board.rs` | `Board` — pure piece placement (no side-to-move/castling/en-passant). |
| `chess/types/position.rs` | `Position`/`CastlingRights` — a full position (board + side to move + castling + en passant + clocks). |
| `chess/types/fen.rs` | FEN parsing/serialization (`Position::from_fen`/`to_fen`), `FenError`, `repetition_key`. |
| `chess/types/chess_move.rs` | `Move`/`MoveKind`, UCI notation conversion. |
| `chess/types/game_state.rs` | `GameResult` only (distinct from the full `GameState` in `chess/game.rs`). |
| `chess/types/evaluation.rs` | `Score`/`Evaluation` — a UCI-engine-analysis result type, unused anywhere in the SCID read/write path. |

## 2. Module map

```mermaid
graph TD
    A["Si4Database / Si5Database<br/>(si4::database / si5::database)"]
    B["scid_common::LoadedDatabase<br/>(private, shared orchestration)"]
    C1["si4::index"]
    C2["si4::namebase"]
    C3["si5::index"]
    C4["si5::namebase"]
    D["game_blob<br/>(.sg4/.sg5 blob &lt;-&gt; GameTree)"]
    E1["pgn_build<br/>(entry+names+blob -&gt; PGN text)"]
    E2["pgn_ingest<br/>(PGN text -&gt; GameState+tags)"]
    F1["entry::IndexEntry<br/>(neutral, format-agnostic)"]
    F2["names::NameTables<br/>(neutral, format-agnostic)"]
    G["chess/*<br/>(vendored chess engine)"]
    H["bytes::BeReader/BeWriter<br/>(si4 only; si5 rolls its own LE access)"]
    I["moves<br/>(shared SCID move-byte decode table)"]
    J["eco / dates<br/>(small pure conversions)"]

    A --> B
    B --> C1
    B --> C3
    B --> C2
    B --> C4
    B --> D
    B --> F1
    B --> F2
    A --> E1
    A --> E2
    E1 --> G
    E2 --> G
    D --> G
    D --> I
    C1 --> H
    C2 --> H
    E1 --> J
    E2 --> J
    C1 --> F1
    C3 --> F1
    C2 --> F2
    C4 --> F2
```

`si4::database`/`si5::database` are deliberately thin: they resolve
name IDs, build an `IndexEntry`, and delegate everything else to
`scid_common::LoadedDatabase`, which is where the two formats' shared
logic (`game_count`, `game_pgn`, `add_game`'s offset bookkeeping,
`update_game`, `compact`, `set_deleted`/`is_deleted`, `save`) actually
lives, written once. The two `database.rs` files only differ in the
handful of places the formats genuinely differ: which `index`/
`namebase` reader/writer to pass in, the file extensions, and the
si4-vs-si5 offset-width constant.

## 3. The read path

```mermaid
flowchart LR
    A[".si4/.sn4/.sg4<br/>or .si5/.sn5/.sg5<br/>on disk"] -->|"std::fs::read<br/>(whole file, no streaming)"| B["raw bytes<br/>(3 buffers in memory)"]
    B -->|"si4::index::read_header +<br/>read_all_entries, or<br/>si5::index::read_all_entries"| C["Vec&lt;IndexEntry&gt;"]
    B -->|"si4::namebase::read_namebase<br/>or si5::namebase::read_namebase"| D["NameTables"]
    C -->|"open() bundles into"| E["LoadedDatabase<br/>{ entries, names, games: Vec&lt;u8&gt; }"]
    D --> E
    B -->|"games file kept as-is"| E
    E -->|"game_pgn(n): slice<br/>[offset, offset+length)"| F["one game's<br/>raw blob bytes"]
    F -->|"game_blob::decode_mainline"| G["GameState<br/>(chess/game.rs)"]
    G -->|"pgn_build::build_pgn<br/>+ chess::pgn::export_pgn"| H["PGN text<br/>(String)"]
```

`open()` always loads the entirety of all three files up front —
`LoadedDatabase::load` is a straight `std::fs::read` on each, followed
by decoding every index entry and every name into memory. There is no
partial or lazy loading anywhere in this crate: `game_pgn(n)` only
decodes that one game's move blob on demand, but by the time it's
called the whole games file is already resident in memory. This is the
single most important scalability fact about the crate — see
`docs/reading-examples.md`'s intro note.

## 4. The write path

```mermaid
flowchart LR
    A["PGN text<br/>(&amp;str)"] -->|"pgn_ingest::parse_game<br/>(chess::pgn::import_pgn +<br/>tag_value scans)"| B["ParsedGame<br/>{ GameState, ParsedTags }"]
    B -->|"si4/si5::database::add_game<br/>builds an IndexEntry from<br/>ParsedTags + name-table lookups"| C["IndexEntry<br/>(offset/length placeholder)"]
    B -->|"game_blob::encode_mainline"| D["move-stream blob<br/>(Vec&lt;u8&gt;)"]
    C -->|"LoadedDatabase::add_game:<br/>appends blob, fills in<br/>offset/length, checks<br/>StorageLimitError"| E["updated LoadedDatabase<br/>(in memory only)"]
    D --> E
    E -->|"save(): si4::index::write_all_entries<br/>+ si4::namebase::write_namebase,<br/>or si5 equivalents"| F[".si4/.sn4/.sg4<br/>or .si5/.sn5/.sg5<br/>on disk"]
```

`update_game` follows the same path but replaces an existing
`IndexEntry`/offset instead of appending a new one — the old blob bytes
become dead space, only reclaimed by an explicit `compact()` (see
`scid_common::LoadedDatabase::compact`). `delete_game`/`undelete_game`
don't go through this pipeline at all — they just flip
`IndexEntry::deleted` in place via `LoadedDatabase::set_deleted`.

## 5. `si4` vs `si5`: what's actually shared, what isn't

| | Shared (one implementation) | si4-specific | si5-specific |
|---|---|---|---|
| Orchestration | `scid_common::LoadedDatabase` (open/save/game_pgn/add_game/update_game/compact/delete) | — | — |
| Index record decode/encode | — | `si4::index` (182-byte header + 47-byte big-endian records, irregular nibble/byte-packed fields, `OFFSET_BITS = 32`) | `si5::index` (no header, 56-byte little-endian records, cleaner word-aligned fields, `OFFSET_BITS = 47`) |
| Name table decode/encode | — | `si4::namebase` (sorted, front-coded/prefix-compressed, IDs stored explicitly per record) | `si5::namebase` (append-only journal, varint length-prefixed, IDs implicit from stream position, **no magic number** to verify the file's origin) |
| Move-stream blob codec | `game_blob` (byte-for-byte identical format between si4 and si5) | — | — |
| PGN text codec | `pgn_build`, `pgn_ingest`, `chess::pgn` | — | — |
| Neutral data | `entry::IndexEntry`, `names::NameTables` (same struct shape describes a decoded game/name regardless of source format) | — | — |
| Low-level byte cursor | `bytes::BeReader`/`BeWriter` (si4 only) | used by si4 | si5 reads/writes little-endian words directly, doesn't use `bytes.rs` at all |

The practical rule: if a bug or feature concerns *what a game contains*
(moves, tags, comments, FEN, ECO...), it's in `game_blob.rs`/
`pgn_build.rs`/`pgn_ingest.rs`/`chess/pgn.rs` — fix it once, it applies
to both formats. If it concerns *how bytes are laid out on disk*
(record width, bit packing, header presence), it's necessarily
format-specific — look in `si4::index`/`si4::namebase` or
`si5::index`/`si5::namebase`, and check whether the equivalent fix is
also needed in the other format's file (the two are intentionally
structured as close mirrors of each other to make this easy).

## 6. The vendored chess engine (`src/chess/`)

`src/chess` is a general-purpose chess engine (position, legal move
generation, SAN, a variation tree, Polyglot books) that predates this
crate and is not SCID-specific — kept only as far as it's needed to
decode/encode SCID's move stream and to speak PGN. It is layered
roughly bottom-to-top like this:

```mermaid
graph BT
    T0["types/square.rs<br/>types/piece.rs"]
    T1["types/board.rs<br/>types/chess_move.rs<br/>types/game_state.rs<br/>(GameResult only)"]
    T2["types/position.rs"]
    T3["types/fen.rs<br/>(impl block on Position)"]
    MG["movegen.rs<br/>(legal move generation,<br/>apply_move, attack detection)"]
    RU["rules.rs<br/>(checkmate/stalemate/draw status)"]
    NO["notation.rs<br/>(SAN generation only)"]
    HI["history.rs<br/>(MoveRecord, linear<br/>active-line view)"]
    GT["game_tree.rs<br/>(GameTree, variations,<br/>comments, NAGs)"]
    GA["game.rs<br/>(GameState — the<br/>integration point)"]
    PG["chess/pgn.rs<br/>(PGN text import/export,<br/>SAN resolution)"]

    T0 --> T1 --> T2 --> T3
    T3 --> MG
    MG --> RU
    MG --> NO
    HI <--> GT
    T3 --> HI
    RU --> GA
    NO --> GA
    HI --> GA
    GA --> PG
    GT --> PG
    HI --> PG
    MG --> PG
```

Two things worth calling out explicitly:

- **`game_tree.rs`/`history.rs` are a self-contained pair, independent
  of the legality/SAN engine (`movegen.rs`/`rules.rs`/`notation.rs`).**
  `GameTree` is the branching data structure (`children[0]` = main
  line, the rest = variations); `History` is a linear "active line"
  view over one (`path: Vec<usize>` of node IDs). They only meet the
  rest of the engine in `game.rs`. Both `game_blob::decode_mainline`
  and `chess::pgn::import_pgn` reach into `history_mut().tree_mut()`
  directly to reconstruct variations — they bypass `GameState::play`
  entirely for anything that isn't the main line, since `play` only
  ever touches the active line.
- **`polyglot.rs`** (Polyglot opening-book reading) is completely
  orthogonal — never referenced by `game_blob.rs`, `pgn_build.rs`,
  `pgn_ingest.rs`, or `chess/pgn.rs`. It's a leftover from the vendored
  engine's original interactive-GUI use case, kept only because it
  ships with the rest of `chess/`.

So, as a rule of thumb for where a bug lives: illegal-move or
check/checkmate detection → `movegen.rs`/`rules.rs`. Wrong SAN text on
export → `notation.rs`. Wrong SAN resolution on import → `chess/pgn.rs`
(its own `resolve_san`, not `notation.rs`, which only goes one
direction). A variation, comment, or NAG reconstructed incorrectly →
`game_tree.rs`/`history.rs`, or the call site in `game_blob.rs`/
`chess/pgn.rs` that walks them.

## 7. Feature gating (`chess-extras`)

The `chess-extras` Cargo feature (on by default) draws a line through
almost every *interactive-editing* piece of the vendored engine:
`GameState::undo`/`play_variation`/`position_at`, `GameTree::
promote_to_mainline`/`remove_subtree`/`is_mainline`/`flatten`,
`History::branch_at`, `chess::polyglot` entirely, `chess::pgn::
import_pgn`/`import_pgn_trusted`, and — because they all parse PGN via
`import_pgn` — the entire si4/si5 **write** path
(`create`/`add_game`/`update_game`/`delete_game`/`undelete_game`/
`is_deleted`/`compact`/`save`, and `pgn_ingest` itself).

With `chess-extras` off, what's left is exactly what reading a SCID
database and producing PGN text requires: `Si4Database`/
`Si5Database::open`/`game_count`/`game_pgn`, `game_blob::
decode_mainline`, `pgn_build::build_pgn`, `chess::pgn::export_pgn`, and
enough of `game.rs`/`game_tree.rs`/`history.rs` to construct a
`GameState` and append moves to its main line. In short:
`chess-extras` is "the GUI-facing half of the engine" — not needed for
pure SCID → PGN decoding, required for everything that writes or
interactively edits a game.

## 8. Error types — which layer raises what

See `docs/api-reference.md` §8 for the full per-variant table; the
architectural shape is:

- `ScidError` — raised only by `si4::index::read_header`/
  `si5::namebase`/`LoadedDatabase::load`/`save`: file-level, fatal.
- `GameDecodeError` — raised by `game_blob::decode_mainline` (a
  corrupted or unrecognized move stream) and by
  `LoadedDatabase::game_pgn`/`set_deleted` (an out-of-bounds or
  out-of-range game index/offset): per-game, non-fatal.
- `GameEncodeError` — raised only by `game_blob::encode_mainline`: an
  internal inconsistency between a `GameTree` and the position it
  claims to represent (should never happen for a tree built by legal
  play or `import_pgn`).
- `StorageLimitError` — raised only by `LoadedDatabase::add_game`: a
  size limit of the on-disk format itself (game too large, games file
  too large for the format's offset width).
- `AddGameError` — the top-level error `si4::database`/
  `si5::database::add_game`/`update_game` return; a plain sum of the
  three above (`Pgn`, `Encode`, `Storage`) plus `NotFound` (raised by
  `LoadedDatabase::update_game` when `n` doesn't exist).

## 9. Where do I touch code? — a quick lookup

| I want to... | Look at |
|---|---|
| Fix how a specific move type decodes/encodes | `moves.rs` (decode table) and `game_blob.rs` (encode + the piece-index bookkeeping around it) |
| Add support for a new PGN tag on read | `pgn_ingest.rs` (`parse_tags`) — and `entry::IndexEntry` if the value needs a permanent home, and both `si4::index`/`si5::index` if it needs an on-disk field |
| Add support for a new PGN tag on export | `pgn_build.rs` (`build_pgn`/`splice_extra_tags`) |
| Fix a wrong SAN move being generated on export | `chess/notation.rs` |
| Fix a PGN move failing (or wrongly succeeding) to parse on import | `chess/pgn.rs` (`resolve_san`, `parse_mainline`/`parse_variation`) |
| Fix a variation/comment/NAG being lost or misplaced | `game_tree.rs`/`history.rs`, or the reconstruction logic in `game_blob.rs`/`chess/pgn.rs` that walks them |
| Change how si4's on-disk bit layout is read/written | `si4/index.rs` (index records), `si4/namebase.rs` (names) |
| Change how si5's on-disk bit layout is read/written | `si5/index.rs` (index records), `si5/namebase.rs` (names) |
| Add a new public method to `Si4Database`/`Si5Database` | `si4/database.rs` and `si5/database.rs` (thin wrappers) — the actual logic almost always belongs in `scid_common::LoadedDatabase` so both formats share it |
| Change what counts as a size-limit violation on write | `error::StorageLimitError` + `scid_common::LoadedDatabase::add_game` |
| Understand/change legal-move or check/mate logic | `chess/movegen.rs` (generation, attacks) and `chess/rules.rs` (status: checkmate/stalemate/draw) |
| Add a new interactive-editing capability (undo, promote variation, ...) | `chess/game_tree.rs`/`chess/history.rs`/`chess/game.rs`, gated behind `chess-extras` like the existing ones |

## 10. Tests as a map of the codebase

Every module above has its own `#[cfg(test)] mod tests` covering its
own responsibility in isolation (round-tripping a `.si4` index record,
round-tripping a `.sg5` blob, parsing a PGN tag, ...) — there is no
single "integration test suite" file to read instead; the tests
colocated with each module are the best place to see that module's
contract exercised concretely. `si4/database.rs`/`si5/database.rs`'s
own test modules are the exception worth reading first: they exercise
the full `Si4Database`/`Si5Database` surface end to end (in memory, no
file I/O), which is the closest thing to a single entry point for
understanding intended behavior. `tests/pure_functions.rs` (outside
`src/`, a real Cargo integration test) only ever uses the public API —
see `docs/reading-examples.md`.
