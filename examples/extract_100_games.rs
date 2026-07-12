//! Extracts the first 100 games (or fewer if the source has fewer) of a
//! si4 or si5 database into a brand new, small database named
//! `100partie.<ext>`, written next to the source file.
//!
//! ```text
//! cargo run --example extract_100_games -- path/to/base.si4
//! cargo run --example extract_100_games -- path/to/base.si5
//! ```
//!
//! Only [`chess_scid_rw`]'s public API is used (`open`/`create`/`game_pgn`/
//! `add_game`/`save`) — nothing internal to the crate.
//!
//! A game that fails to decode from the source, or fails to re-encode
//! into the new database, is skipped rather than aborting the whole
//! extraction — real-world databases can be partially corrupted; the
//! point here is to carry over as many of the first 100 games as
//! actually round-trip, not to require all of them to.
//!
//! The two other files of the source triplet (`.sn4`/`.sg4` or
//! `.sn5`/`.sg5`) are expected next to the given file, with the same base
//! name — see [`chess_scid_rw::Si4Paths::from_index_path`]/
//! [`chess_scid_rw::Si5Paths::from_index_path`].

use std::env;
use std::path::Path;
use std::process::ExitCode;

const MAX_GAMES: usize = 100;

fn main() -> ExitCode {
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: extract_100_games <path/to/base.si4|.si5>");
        return ExitCode::FAILURE;
    };
    let path = Path::new(&path);

    let is_si5 = path.extension().is_some_and(|e| e == "si5");
    let result = if is_si5 { run_si5(path) } else { run_si4(path) };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `path`'s directory, with the file name replaced by `100partie.<ext>`.
fn output_path(source: &Path, ext: &str) -> std::path::PathBuf {
    source.with_file_name(format!("100partie.{ext}"))
}

fn run_si4(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let src_paths = chess_scid_rw::Si4Paths::from_index_path(path);
    let src = chess_scid_rw::Si4Database::open(&src_paths)?;

    let out_paths = chess_scid_rw::Si4Paths::from_index_path(&output_path(path, "si4"));
    let mut out = chess_scid_rw::Si4Database::create(&out_paths);

    let n = src.game_count().min(MAX_GAMES);
    let mut ok = 0usize;
    for i in 0..n {
        match src.game_pgn(i).map_err(|e| e.to_string()).and_then(|pgn| out.add_game(&pgn).map_err(|e| e.to_string())) {
            Ok(_) => ok += 1,
            Err(e) => eprintln!("game {i}: skipped ({e})"),
        }
    }

    out.save()?;
    println!("{ok}/{n} games extracted to {}", out_paths.index.display());
    Ok(())
}

fn run_si5(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let src_paths = chess_scid_rw::Si5Paths::from_index_path(path);
    let src = chess_scid_rw::Si5Database::open(&src_paths)?;

    let out_paths = chess_scid_rw::Si5Paths::from_index_path(&output_path(path, "si5"));
    let mut out = chess_scid_rw::Si5Database::create(&out_paths);

    let n = src.game_count().min(MAX_GAMES);
    let mut ok = 0usize;
    for i in 0..n {
        match src.game_pgn(i).map_err(|e| e.to_string()).and_then(|pgn| out.add_game(&pgn).map_err(|e| e.to_string())) {
            Ok(_) => ok += 1,
            Err(e) => eprintln!("game {i}: skipped ({e})"),
        }
    }

    out.save()?;
    println!("{ok}/{n} games extracted to {}", out_paths.index.display());
    Ok(())
}
