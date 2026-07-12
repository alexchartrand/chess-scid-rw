# Writing SCID databases — write examples

Complete, standalone example programs covering everything that can be
done to create and modify a SCID database using `chess-scid-rw`'s public API
exclusively. Every example is a full, self-contained program (imports,
`main`, error handling included), not a partial snippet.

Every write method used here — `create`, `open` (for appending),
`add_game`, `update_game`, `delete_game`, `undelete_game`, `compact`,
`save` — requires the `chess-extras` Cargo feature. It is on by default,
so nothing to configure unless the calling project explicitly disabled
default features.

Part One covers si4, Part Two covers si5 — the two parts are identical
in every way except the types and file extensions involved
(`Si4Database`/`Si4Paths`/`.si4` vs. `Si5Database`/`Si5Paths`/`.si5`),
since both formats expose the same write API with the same behavior.

## Before the examples: what input `add_game`/`update_game` expect

There is no builder struct in this API — no `GameBuilder`, no struct of
fields to fill in one by one. The only input `add_game`/`update_game`
accept is a full PGN text `String`/`&str`, built by the caller (or
produced elsewhere, e.g. by another PGN tool). A minimal valid input
looks like this:

```text
[White "Alice"]
[Black "Bob"]
[Result "*"]

1. e4 e5 2. Nf3 Nc6 *
```

A blank line must separate the `[Key "Value"]` tag block from the move
text. A missing or malformed tag is never an error — it falls back to
an "unknown" default (see `docs/api-reference.md`, §4) — but the move
text itself must be syntactically valid and every move legal.

The tag parser is deliberately simple (it splits a tag line on the
first `[`, `]`, and `"` it finds) and has no escape syntax. If a value
being embedded in a tag — most commonly a player name — comes from a
free-form or untrusted source and might itself contain `"`, `[`, `]`,
or a line break, run it through `chess_scid_rw::chess::pgn::sanitize_tag_value`
first (see `docs/api-reference.md`, §7, and Example 2 below); a fixed
string literal already known not to contain those characters needs no
such treatment.

## Part One — si4

### 1. Creating a brand new database and adding one game

`create` never touches disk by itself — the three files are only
written once `save()` is called.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let mut db = Si4Database::create(&paths);

    let pgn = "[White \"Carlsen, Magnus\"]\n[Black \"Nepomniachtchi, Ian\"]\n\
               [Result \"1-0\"]\n\n1. e4 e5 2. Nf3 Nc6 3. Bb5 1-0\n";
    let n = db.add_game(pgn)?;
    println!("added game {n}");

    db.save()?;
    Ok(())
}
```

### 2. Building a tag value safely from untrusted input

`sanitize_tag_value` strips the characters that would otherwise break
the hand-built tag line — see the note above.

```rust
use chess_scid_rw::chess::pgn::sanitize_tag_value;
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let mut db = Si4Database::create(&paths);

    // Untrusted/free-form input — e.g. typed into a GUI — may contain
    // characters ('"', '[', ']') that would break a hand-built tag line
    // if embedded as-is.
    let raw_white_name = "O'Kelly \"The Bishop\" [GM]";
    let white = sanitize_tag_value(raw_white_name);

    let pgn = format!("[White \"{white}\"]\n[Black \"NN\"]\n[Result \"*\"]\n\n1. e4 *\n");
    let n = db.add_game(&pgn)?;
    println!("added game {n} for {white}");

    db.save()?;
    Ok(())
}
```

### 3. Adding a game with a custom starting position (FEN)

A `[SetUp "1"]` + `[FEN "..."]` pair is recognized and produces a game
that does not start from the standard position.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let mut db = Si4Database::create(&paths);

    let pgn = "[White \"A\"]\n[Black \"B\"]\n[SetUp \"1\"]\n\
               [FEN \"8/P7/8/8/8/8/8/4K2k w - - 0 1\"]\n\n1. a8=Q+ *\n";
    let n = db.add_game(pgn)?;
    println!("added game {n} with a custom starting position");

    db.save()?;
    Ok(())
}
```

### 4. Adding a game with an ECO classification

A valid `[ECO "..."]` base code (`"A00"`..`"E99"`) is recognized and
kept — `chess-scid-rw` never computes one on its own.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let mut db = Si4Database::create(&paths);

    let pgn = "[White \"A\"]\n[Black \"B\"]\n[ECO \"B90\"]\n\n\
               1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6 *\n";
    let n = db.add_game(pgn)?;
    println!("added game {n} classified as B90");

    db.save()?;
    Ok(())
}
```

### 5. Opening an existing database and appending a game to it

Unlike Example 1, `open` requires the three files to already exist on
disk.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let mut db = Si4Database::open(&paths)?;

    let pgn = "[White \"C\"]\n[Black \"D\"]\n\n1. d4 d5 *\n";
    let n = db.add_game(pgn)?;
    println!("appended as game {n}, database now has {} games", db.game_count());

    db.save()?;
    Ok(())
}
```

### 6. Updating (replacing) an existing game

`update_game` replaces a game's tags and moves entirely — there is no
way to change a single field in place. The game's deleted status (see
Example 7) is left untouched either way.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let mut db = Si4Database::open(&paths)?;

    let n = 0;
    let new_pgn = "[White \"A\"]\n[Black \"B\"]\n[Result \"0-1\"]\n\n\
                   1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 0-1\n";
    db.update_game(n, new_pgn)?;
    println!("game {n} replaced");

    db.save()?;
    Ok(())
}
```

### 7. Deleting and undeleting a game

Deleting a game only sets a flag — it is never removed from the file,
and stays fully readable via `game_pgn`.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let mut db = Si4Database::open(&paths)?;

    let n = 0;
    db.delete_game(n)?;
    println!("game {n} deleted: {:?}", db.is_deleted(n));

    db.undelete_game(n)?;
    println!("game {n} deleted: {:?}", db.is_deleted(n));

    db.save()?;
    Ok(())
}
```

### 8. Reclaiming dead space after updates (`compact`)

Every `update_game` call leaves the old, now-unreachable content behind
in the games file. `compact` is never automatic — it must be called
deliberately, and `save()` afterward to persist the result.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let mut db = Si4Database::open(&paths)?;

    // Replacing a game with a shorter one leaves dead space behind.
    db.update_game(0, "[White \"A\"]\n[Black \"B\"]\n\n1. e4 *\n")?;

    let reclaimed = db.compact();
    println!("{reclaimed} bytes of dead space reclaimed");

    db.save()?;
    Ok(())
}
```

## Part Two — si5

### 1. Creating a brand new database and adding one game

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let mut db = Si5Database::create(&paths);

    let pgn = "[White \"Carlsen, Magnus\"]\n[Black \"Nepomniachtchi, Ian\"]\n\
               [Result \"1-0\"]\n\n1. e4 e5 2. Nf3 Nc6 3. Bb5 1-0\n";
    let n = db.add_game(pgn)?;
    println!("added game {n}");

    db.save()?;
    Ok(())
}
```

### 2. Building a tag value safely from untrusted input

```rust
use chess_scid_rw::chess::pgn::sanitize_tag_value;
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let mut db = Si5Database::create(&paths);

    let raw_white_name = "O'Kelly \"The Bishop\" [GM]";
    let white = sanitize_tag_value(raw_white_name);

    let pgn = format!("[White \"{white}\"]\n[Black \"NN\"]\n[Result \"*\"]\n\n1. e4 *\n");
    let n = db.add_game(&pgn)?;
    println!("added game {n} for {white}");

    db.save()?;
    Ok(())
}
```

### 3. Adding a game with a custom starting position (FEN)

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let mut db = Si5Database::create(&paths);

    let pgn = "[White \"A\"]\n[Black \"B\"]\n[SetUp \"1\"]\n\
               [FEN \"8/P7/8/8/8/8/8/4K2k w - - 0 1\"]\n\n1. a8=Q+ *\n";
    let n = db.add_game(pgn)?;
    println!("added game {n} with a custom starting position");

    db.save()?;
    Ok(())
}
```

### 4. Adding a game with an ECO classification

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let mut db = Si5Database::create(&paths);

    let pgn = "[White \"A\"]\n[Black \"B\"]\n[ECO \"B90\"]\n\n\
               1. e4 c5 2. Nf3 d6 3. d4 cxd4 4. Nxd4 Nf6 5. Nc3 a6 *\n";
    let n = db.add_game(pgn)?;
    println!("added game {n} classified as B90");

    db.save()?;
    Ok(())
}
```

### 5. Opening an existing database and appending a game to it

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let mut db = Si5Database::open(&paths)?;

    let pgn = "[White \"C\"]\n[Black \"D\"]\n\n1. d4 d5 *\n";
    let n = db.add_game(pgn)?;
    println!("appended as game {n}, database now has {} games", db.game_count());

    db.save()?;
    Ok(())
}
```

### 6. Updating (replacing) an existing game

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let mut db = Si5Database::open(&paths)?;

    let n = 0;
    let new_pgn = "[White \"A\"]\n[Black \"B\"]\n[Result \"0-1\"]\n\n\
                   1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 0-1\n";
    db.update_game(n, new_pgn)?;
    println!("game {n} replaced");

    db.save()?;
    Ok(())
}
```

### 7. Deleting and undeleting a game

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let mut db = Si5Database::open(&paths)?;

    let n = 0;
    db.delete_game(n)?;
    println!("game {n} deleted: {:?}", db.is_deleted(n));

    db.undelete_game(n)?;
    println!("game {n} deleted: {:?}", db.is_deleted(n));

    db.save()?;
    Ok(())
}
```

### 8. Reclaiming dead space after updates (`compact`)

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let mut db = Si5Database::open(&paths)?;

    // Replacing a game with a shorter one leaves dead space behind.
    db.update_game(0, "[White \"A\"]\n[Black \"B\"]\n\n1. e4 *\n")?;

    let reclaimed = db.compact();
    println!("{reclaimed} bytes of dead space reclaimed");

    db.save()?;
    Ok(())
}
```
