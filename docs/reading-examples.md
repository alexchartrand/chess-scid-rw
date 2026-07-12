# Reading SCID databases — read-only examples

Complete, standalone example programs covering everything that can be
done in read-only mode using `chess-scid-rw`'s public API exclusively — no
writing method (`create`, `add_game`, `update_game`, `delete_game`,
`undelete_game`, `compact`, `save`) is used anywhere in this document.
Every example is a full, self-contained program (imports, `main`, error
handling included), not a partial snippet.

Only four methods are involved throughout: `open`, `game_count`,
`game_pgn`, and `is_deleted`. `is_deleted` requires the `chess-extras`
Cargo feature — on by default, so nothing to configure unless the
calling project explicitly disabled default features. The other three
are always available.

Part One covers si4, Part Two covers si5 — the two parts are identical
in every way except the types and file extension involved
(`Si4Database`/`Si4Paths`/`.si4` vs. `Si5Database`/`Si5Paths`/`.si5`),
since both formats expose the same read API with the same behavior.

Note that `open` always loads the entire three-file trio into memory
before any of the examples below can read a single game — there is no
partial/lazy loading in this crate. This matters for very large
databases: even "read only the first 100 games" (Example 4) still pays
the cost of loading the whole database first.

## Part One — si4

### 1. Opening a database and counting games

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let db = Si4Database::open(&paths)?;

    println!("{} games in the database", db.game_count());
    Ok(())
}
```

### 2. Reading a single game by index

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let db = Si4Database::open(&paths)?;

    let n = 0; // first game, 0-based
    let pgn = db.game_pgn(n)?;
    println!("{pgn}");
    Ok(())
}
```

### 3. Reading every game, tolerant of individually corrupted games

A single unreadable game does not abort the whole database: `game_pgn`
only fails for that one game, so the loop keeps going and reports what
could and could not be read.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let db = Si4Database::open(&paths)?;

    let mut ok = 0usize;
    let mut failed = 0usize;
    for n in 0..db.game_count() {
        match db.game_pgn(n) {
            Ok(pgn) => {
                println!("{pgn}");
                ok += 1;
            }
            Err(e) => {
                eprintln!("game {n}: skipped ({e})");
                failed += 1;
            }
        }
    }
    println!("{ok} games read, {failed} skipped");
    Ok(())
}
```

### 4. Reading only the first N games

Useful against a very large database when only a sample is needed.
`db.game_count()` is still the true total game count — `open` already
loaded the whole database (see the note above); this only limits how
many games get individually decoded afterward.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

const MAX_GAMES: usize = 100;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let db = Si4Database::open(&paths)?;

    let n = db.game_count().min(MAX_GAMES);
    for i in 0..n {
        match db.game_pgn(i) {
            Ok(pgn) => println!("{pgn}"),
            Err(e) => eprintln!("game {i}: skipped ({e})"),
        }
    }
    Ok(())
}
```

### 5. Checking whether a specific game is deleted

`is_deleted` reports the standard SCID `DELETE` flag without decoding
the game's moves at all — a deleted game is never removed from the file
(see the API reference, §5), so `game_pgn` still succeeds on it.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let db = Si4Database::open(&paths)?;

    match db.is_deleted(0) {
        Some(true)  => println!("game 0 is marked deleted"),
        Some(false) => println!("game 0 is not deleted"),
        None        => println!("game 0 does not exist"),
    }
    Ok(())
}
```

### 6. Skipping deleted games while reading

Combines Examples 3 and 5: read every game, except those marked deleted.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let db = Si4Database::open(&paths)?;

    for n in 0..db.game_count() {
        if db.is_deleted(n) == Some(true) {
            continue;
        }
        match db.game_pgn(n) {
            Ok(pgn) => println!("{pgn}"),
            Err(e) => eprintln!("game {n}: skipped ({e})"),
        }
    }
    Ok(())
}
```

### 7. Searching games by player name

`chess-scid-rw` has no dedicated search function (no index by player, opening,
or date) — the only way to look for something is to decode games one by
one via `game_pgn` and inspect the resulting PGN text. This example
looks for a player name anywhere in the PGN text, which means it can
also match text that isn't the `White`/`Black` tag (e.g. the same name
appearing in a comment) — a real limitation of doing this with plain
text search rather than a real tag parser, worth knowing about rather
than hiding.

```rust
use chess_scid_rw::{Si4Database, Si4Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si4Paths::from_index_path(Path::new("base.si4"));
    let db = Si4Database::open(&paths)?;

    let player = "Carlsen";
    for n in 0..db.game_count() {
        if let Ok(pgn) = db.game_pgn(n) {
            if pgn.contains(player) {
                println!("game {n}:\n{pgn}");
            }
        }
    }
    Ok(())
}
```

## Part Two — si5

### 1. Opening a database and counting games

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let db = Si5Database::open(&paths)?;

    println!("{} games in the database", db.game_count());
    Ok(())
}
```

### 2. Reading a single game by index

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let db = Si5Database::open(&paths)?;

    let n = 0; // first game, 0-based
    let pgn = db.game_pgn(n)?;
    println!("{pgn}");
    Ok(())
}
```

### 3. Reading every game, tolerant of individually corrupted games

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let db = Si5Database::open(&paths)?;

    let mut ok = 0usize;
    let mut failed = 0usize;
    for n in 0..db.game_count() {
        match db.game_pgn(n) {
            Ok(pgn) => {
                println!("{pgn}");
                ok += 1;
            }
            Err(e) => {
                eprintln!("game {n}: skipped ({e})");
                failed += 1;
            }
        }
    }
    println!("{ok} games read, {failed} skipped");
    Ok(())
}
```

### 4. Reading only the first N games

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

const MAX_GAMES: usize = 100;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let db = Si5Database::open(&paths)?;

    let n = db.game_count().min(MAX_GAMES);
    for i in 0..n {
        match db.game_pgn(i) {
            Ok(pgn) => println!("{pgn}"),
            Err(e) => eprintln!("game {i}: skipped ({e})"),
        }
    }
    Ok(())
}
```

### 5. Checking whether a specific game is deleted

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let db = Si5Database::open(&paths)?;

    match db.is_deleted(0) {
        Some(true)  => println!("game 0 is marked deleted"),
        Some(false) => println!("game 0 is not deleted"),
        None        => println!("game 0 does not exist"),
    }
    Ok(())
}
```

### 6. Skipping deleted games while reading

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let db = Si5Database::open(&paths)?;

    for n in 0..db.game_count() {
        if db.is_deleted(n) == Some(true) {
            continue;
        }
        match db.game_pgn(n) {
            Ok(pgn) => println!("{pgn}"),
            Err(e) => eprintln!("game {n}: skipped ({e})"),
        }
    }
    Ok(())
}
```

### 7. Searching games by player name

```rust
use chess_scid_rw::{Si5Database, Si5Paths};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths = Si5Paths::from_index_path(Path::new("base.si5"));
    let db = Si5Database::open(&paths)?;

    let player = "Carlsen";
    for n in 0..db.game_count() {
        if let Ok(pgn) = db.game_pgn(n) {
            if pgn.contains(player) {
                println!("game {n}:\n{pgn}");
            }
        }
    }
    Ok(())
}
```
