//! Minimal example: open a si4 or si5 database and print each game's PGN.
//!
//! ```text
//! cargo run --example dump_games -- path/to/base.si4
//! cargo run --example dump_games -- path/to/base.si5
//! ```
//!
//! The two other files of the triplet (`.sn4`/`.sg4` or `.sn5`/`.sg5`) are
//! expected next to the given file, with the same base name — see
//! [`chess_scid_rw::Si4Paths::from_index_path`]/[`chess_scid_rw::Si5Paths::from_index_path`].

use std::env;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: dump_games <path/to/base.si4|.si5>");
        return ExitCode::FAILURE;
    };
    let path = Path::new(&path);

    let is_si5 = path.extension().is_some_and(|e| e == "si5");

    let result = if is_si5 {
        run_si5(path)
    } else {
        run_si4(path)
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run_si4(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let paths = chess_scid_rw::Si4Paths::from_index_path(path);
    let db = chess_scid_rw::Si4Database::open(&paths)?;
    println!("{} games", db.game_count());
    for n in 0..db.game_count() {
        match db.game_pgn(n) {
            Ok(pgn) => println!("{pgn}"),
            Err(e) => eprintln!("game {n}: skipped ({e})"),
        }
    }
    Ok(())
}

fn run_si5(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let paths = chess_scid_rw::Si5Paths::from_index_path(path);
    let db = chess_scid_rw::Si5Database::open(&paths)?;
    println!("{} games", db.game_count());
    for n in 0..db.game_count() {
        match db.game_pgn(n) {
            Ok(pgn) => println!("{pgn}"),
            Err(e) => eprintln!("game {n}: skipped ({e})"),
        }
    }
    Ok(())
}
