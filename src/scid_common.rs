//! Private plumbing shared by `si4::database` and `si5::database`.
//!
//! The two formats' orchestration code is identical apart from two
//! things: the namebase/games file extensions, and how the index bytes
//! are decoded/encoded (si4 has a header to read/write first, si5 does
//! not). Both `Si4Database`/`Si5Database::open` pass in their
//! format-specific index reader as a closure and their namebase reader as
//! a function pointer; `save` symmetrically takes format-specific writer
//! closures. Everything else (reading/writing the three files,
//! `game_count`, `add_game`'s offset bookkeeping, and the offset/length ->
//! blob -> `pgn_build::build_pgn` logic of `game_pgn`) lives here once.
//! `Si4Paths`/`Si5Paths`/`Si4Database`/`Si5Database` stay the crate's
//! public types — this module is not part of the public API and its
//! shape may change freely.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::entry::IndexEntry;
use crate::error::{GameDecodeError, ScidError, StorageLimitError};
use crate::names::NameTables;
use crate::pgn_build;

#[cfg(feature = "chess-extras")]
use crate::error::AddGameError;

/// Derives the three sibling file paths of a SCID database from its
/// index file path, given the target format's namebase/games
/// extensions (`"sn4"`/`"sg4"` for si4, `"sn5"`/`"sg5"` for si5).
pub(crate) fn derive_paths(index_path: &Path, namebase_ext: &str, games_ext: &str) -> (PathBuf, PathBuf, PathBuf) {
    (
        index_path.to_path_buf(),
        index_path.with_extension(namebase_ext),
        index_path.with_extension(games_ext),
    )
}

/// The games file (`.sg4`/`.sg5`), seen as one logical byte sequence: the
/// file as it was on disk when the database was opened, followed by every
/// blob appended since (by `add_game`/`update_game`), which stay in memory
/// until `save`. Blobs from the file are read on demand rather than loaded
/// up front, so opening a database costs memory proportional to its index,
/// not to its games file (which can be several GB).
struct GamesStore {
    /// The games file as opened, `None` for a database created in memory
    /// (or after `compact`, which moves every live blob into `appended`).
    file: Option<File>,
    /// Length of `file` when it was opened; bytes past it are not used.
    file_len: u64,
    /// Bytes logically at offsets `file_len..`.
    appended: Vec<u8>,
}

impl GamesStore {
    fn empty() -> Self {
        Self { file: None, file_len: 0, appended: Vec::new() }
    }

    fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let file_len = file.metadata()?.len();
        Ok(Self { file: Some(file), file_len, appended: Vec::new() })
    }

    /// Logical length: file part plus appended bytes.
    fn len(&self) -> u64 {
        self.file_len + self.appended.len() as u64
    }

    fn append(&mut self, blob: &[u8]) {
        self.appended.extend_from_slice(blob);
    }

    /// The `len` bytes at logical offset `start`, or `None` if that span
    /// is out of bounds or the file can no longer be read.
    fn read(&self, start: u64, len: usize) -> Option<Vec<u8>> {
        let end = start.checked_add(len as u64)?;
        if end > self.len() {
            return None;
        }
        let mut out = vec![0u8; len];
        // Part of the span that lies in the file, then in `appended`.
        let in_file = usize::try_from(self.file_len.saturating_sub(start)).map_or(len, |n| n.min(len));
        if in_file > 0 {
            read_exact_at(self.file.as_ref()?, &mut out[..in_file], start).ok()?;
        }
        if in_file < len {
            let from = usize::try_from(start + in_file as u64 - self.file_len).ok()?;
            out[in_file..].copy_from_slice(&self.appended[from..from + (len - in_file)]);
        }
        Some(out)
    }

    /// Writes the whole logical content to `out`, streaming the file part.
    fn write_to(&self, out: &mut impl Write) -> io::Result<()> {
        if let Some(file) = &self.file {
            let mut part = file.take(self.file_len);
            // `take` reads from the handle's cursor; `read` never moves it
            // (positioned reads), so it is still at 0 unless a previous
            // `write_to` moved it: rewind first.
            io::Seek::rewind(part.get_mut())?;
            let copied = io::copy(&mut part, out)?;
            if copied != self.file_len {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "games file shrank while open"));
            }
        }
        out.write_all(&self.appended)
    }
}

/// Positioned read that does not use (or move) the handle's cursor, so
/// `&File` reads stay safe to share.
#[cfg(unix)]
fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, buf, offset)
}

/// Windows' `seek_read` moves the cursor, but `write_to` rewinds before
/// using it, and every other read goes through here.
#[cfg(windows)]
fn read_exact_at(file: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
    while !buf.is_empty() {
        match std::os::windows::fs::FileExt::seek_read(file, buf, offset) {
            Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "games file truncated")),
            Ok(n) => {
                buf = &mut buf[n..];
                offset += n as u64;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn read_exact_at(file: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
    use std::io::Seek;
    let mut f = file;
    f.seek(io::SeekFrom::Start(offset))?;
    f.read_exact(buf)
}

/// A SCID database (si4 or si5): index decoded and names resolved in
/// memory, games file read on demand (individual blobs are extracted by
/// `game_pgn`, see [`GamesStore`]). Shared body of `Si4Database`/
/// `Si5Database`, which each wrap one of these.
pub(crate) struct LoadedDatabase {
    entries: Vec<IndexEntry>,
    names:   NameTables,
    games:   GamesStore,
}

impl LoadedDatabase {
    /// Reads the three files and decodes the index/namebase via the
    /// format-specific readers supplied by the caller — the only two
    /// steps that actually differ between si4 and si5.
    ///
    /// # Errors
    /// See [`ScidError`]: I/O error on one of the three files, or
    /// whatever `read_entries`/`read_names` return (invalid magic,
    /// truncated file, ...).
    pub(crate) fn load(
        index_path: &Path,
        namebase_path: &Path,
        games_path: &Path,
        read_entries: impl FnOnce(&[u8]) -> Result<Vec<IndexEntry>, ScidError>,
        read_names: impl FnOnce(&[u8]) -> Result<NameTables, ScidError>,
    ) -> Result<Self, ScidError> {
        let index_bytes = std::fs::read(index_path)?;
        let names_bytes = std::fs::read(namebase_path)?;
        let games = GamesStore::open(games_path)?;

        let entries = read_entries(&index_bytes)?;
        drop(index_bytes);
        let names   = read_names(&names_bytes)?;

        Ok(Self { entries, names, games })
    }

    /// Number of games in the database.
    pub(crate) fn game_count(&self) -> usize {
        self.entries.len()
    }

    /// Decodes game number `n` (0-based) into full PGN text.
    ///
    /// # Errors
    /// [`GameDecodeError::BadOffset`] if `n` is out of bounds or if
    /// `(offset, length)` exceeds the size of the games file; the other
    /// variants of [`GameDecodeError`] come from decoding the blob
    /// itself (see `game_blob`/`pgn_build`).
    pub(crate) fn game_pgn(&self, n: usize) -> Result<String, GameDecodeError> {
        let entry = self.entries.get(n).ok_or(GameDecodeError::BadOffset)?;
        // Note: `entry.non_standard_start` is informational only — no
        // early filtering on it here, `game_blob` decodes non-standard
        // starting positions normally (see its module doc).

        // An I/O error reading the games file is reported as `BadOffset`
        // too: either way the blob the entry points to can't be read.
        let blob = self
            .games
            .read(entry.offset, entry.length as usize)
            .ok_or(GameDecodeError::BadOffset)?;

        pgn_build::build_pgn(entry, &self.names, &blob)
    }

    // -----------------------------------------------------------------------
    // Writing
    // -----------------------------------------------------------------------

    /// Creates a new, empty in-memory database (no disk I/O) — the shared
    /// body of `Si4Database::create`/`Si5Database::create`.
    pub(crate) fn empty() -> Self {
        Self { entries: Vec::new(), names: NameTables::default(), games: GamesStore::empty() }
    }

    /// Mutable access to the name tables, for the caller to resolve/create
    /// player/event/site/round IDs before building the `IndexEntry` passed
    /// to [`Self::add_game`] (see `crate::names::NameTables::player_id_or_insert`
    /// and its siblings).
    pub(crate) fn names_mut(&mut self) -> &mut NameTables {
        &mut self.names
    }

    /// Appends `blob` to the games file and `entry` to the index —
    /// `entry.offset`/`entry.length` are computed here (any value the
    /// caller set on those two fields is overwritten), everything else on
    /// `entry` is used as provided.
    ///
    /// `max_offset_bits` is the width of the target format's `offset`
    /// field (see `si4::index::OFFSET_BITS`/`si5::index::OFFSET_BITS`,
    /// which callers pass in) — the two formats' index encodings can
    /// address very different games-file sizes (si4: ~4 GB, si5: ~140 TB),
    /// so this bound cannot be a single constant shared by both.
    ///
    /// # Errors
    /// [`StorageLimitError`] if `blob` or the resulting games file would
    /// exceed what the target format's on-disk index can address — checked
    /// BEFORE any mutation, so a failed call leaves the database
    /// completely unchanged.
    pub(crate) fn add_game(
        &mut self,
        mut entry: IndexEntry,
        blob: &[u8],
        max_offset_bits: u32,
    ) -> Result<(), StorageLimitError> {
        let length = u32::try_from(blob.len()).map_err(|_| StorageLimitError::GameTooLarge)?;
        if length > 0x1_FFFF {
            return Err(StorageLimitError::GameTooLarge);
        }
        let offset = self.games.len();
        if offset >= (1u64 << max_offset_bits) {
            return Err(StorageLimitError::DatabaseTooLarge);
        }

        entry.offset = offset;
        entry.length = length;
        self.games.append(blob);
        self.entries.push(entry);
        Ok(())
    }

    /// Sets game `n`'s (0-based) `deleted` status — the shared body of
    /// `Si4Database`/`Si5Database`'s `delete_game`/`undelete_game`. Setting
    /// the same status again (deleting an already-deleted game, or
    /// undeleting one that is not deleted) is not an error.
    ///
    /// # Errors
    /// [`GameDecodeError::BadOffset`] if `n` is out of bounds — reused here
    /// rather than a dedicated error type, exactly as [`Self::game_pgn`]
    /// already does for the same kind of out-of-bounds `n`.
    pub(crate) fn set_deleted(&mut self, n: usize, deleted: bool) -> Result<(), GameDecodeError> {
        let entry = self.entries.get_mut(n).ok_or(GameDecodeError::BadOffset)?;
        entry.deleted = deleted;
        Ok(())
    }

    /// Whether game `n` (0-based) is marked deleted — `None` if `n` is out
    /// of bounds, rather than an error: this is a query, not an operation
    /// that can meaningfully fail.
    pub(crate) fn is_deleted(&self, n: usize) -> Option<bool> {
        self.entries.get(n).map(|entry| entry.deleted)
    }

    /// Replaces game `n`'s (0-based) `IndexEntry`/blob entirely — the
    /// shared body of `Si4Database`/`Si5Database`'s `update_game`.
    ///
    /// Like [`Self::add_game`], `entry.offset`/`entry.length` are computed
    /// here (any value the caller set on those two fields is overwritten),
    /// and the new blob is appended to the games file rather than spliced
    /// in place — the old blob's bytes become unreachable dead space,
    /// reclaimable via [`Self::compact`] (not automatic). Unlike
    /// `add_game`, `entry.deleted` is ALSO overwritten here — with game
    /// `n`'s CURRENT status, regardless of what the caller set — since
    /// updating a game's tags/moves is not meant to also silently change
    /// whether it is deleted; use [`Self::set_deleted`] for that,
    /// independently.
    ///
    /// Returns [`AddGameError`] (rather than [`StorageLimitError`] like
    /// `add_game`) because, unlike an append, an update can also fail with
    /// [`AddGameError::NotFound`] if `n` does not exist — checked BEFORE
    /// any mutation (and before the storage-limit checks below), so a
    /// failed call leaves the database completely unchanged.
    ///
    /// Gated behind `chess-extras`: [`AddGameError`] itself is (it
    /// composes [`crate::chess::pgn::PgnError`]), so this method — unlike
    /// every other method of [`LoadedDatabase`] — cannot be compiled
    /// without the feature either.
    ///
    /// # Errors
    /// See [`AddGameError`]: `n` out of bounds, or the same
    /// [`StorageLimitError`] conditions as [`Self::add_game`].
    #[cfg(feature = "chess-extras")]
    pub(crate) fn update_game(
        &mut self,
        n: usize,
        mut entry: IndexEntry,
        blob: &[u8],
        max_offset_bits: u32,
    ) -> Result<(), AddGameError> {
        if n >= self.entries.len() {
            return Err(AddGameError::NotFound);
        }

        let length = u32::try_from(blob.len()).map_err(|_| StorageLimitError::GameTooLarge)?;
        if length > 0x1_FFFF {
            return Err(StorageLimitError::GameTooLarge.into());
        }
        let offset = self.games.len();
        if offset >= (1u64 << max_offset_bits) {
            return Err(StorageLimitError::DatabaseTooLarge.into());
        }

        entry.offset = offset;
        entry.length = length;
        entry.deleted = self.entries[n].deleted;
        self.games.append(blob);
        self.entries[n] = entry;
        Ok(())
    }

    /// Rewrites the games file compactly in memory, dropping any bytes not
    /// referenced by a current entry's `(offset, length)` span — reclaims
    /// the dead space [`Self::update_game`] (and any future
    /// permanent-delete) leaves behind. Every game's numbering (its
    /// position in the index, used everywhere else in this crate's API),
    /// PGN content, and deleted status (see [`Self::set_deleted`]) are
    /// completely unaffected: only each `IndexEntry`'s internal `offset`
    /// changes.
    ///
    /// A deleted-but-not-yet-updated game is NOT dead space and is kept
    /// as-is: soft-delete (see [`Self::set_deleted`]) never orphans a
    /// game's bytes, it only flags the (still fully valid) entry that
    /// already points to them — only a game's PREVIOUS blob, left behind
    /// by [`Self::update_game`], is ever reclaimed here.
    ///
    /// A no-op (returns 0, no reallocation of meaningfully different
    /// content) if there is no dead space to reclaim — safe to call
    /// unconditionally, e.g. before every [`Self::save`]. Manual rather
    /// than automatic: unlike every other method here, its cost is
    /// proportional to the TOTAL size of the games file rather than to
    /// the size of what actually changed, so this crate never pays it
    /// without being explicitly asked to.
    ///
    /// Call [`Self::save`] afterward to persist the result; like every
    /// other mutation in this crate, `compact` only touches the in-memory
    /// copy.
    ///
    /// Returns the number of bytes reclaimed.
    pub(crate) fn compact(&mut self) -> usize {
        // Builds the compacted file in memory (the old one is still the
        // read source until `save` replaces it).
        let mut new_games = Vec::new();
        for entry in &mut self.entries {
            let blob = self.games.read(entry.offset, entry.length as usize).unwrap_or_default();
            debug_assert_eq!(
                blob.len(),
                entry.length as usize,
                "une IndexEntry existante doit toujours pointer vers un intervalle valide de `games`"
            );

            let new_offset = new_games.len();
            new_games.extend_from_slice(&blob);
            entry.offset = u64::try_from(new_offset).unwrap_or(u64::MAX);
        }

        let old_len = usize::try_from(self.games.len()).unwrap_or(usize::MAX);
        let reclaimed = old_len.saturating_sub(new_games.len());
        self.games = GamesStore { file: None, file_len: 0, appended: new_games };
        reclaimed
    }

    /// Serializes the three files (via the format-specific writers
    /// supplied by the caller) and writes them to disk atomically (each
    /// file: write to a sibling temporary file, then rename over the
    /// final path) — a crash or I/O error partway through leaves the
    /// previous, still-valid files in place rather than a half-written
    /// database.
    ///
    /// # Errors
    /// [`ScidError::Io`] on any I/O failure. Note: if writing succeeds for
    /// some of the three files but fails partway through the others, those
    /// already-written files ARE left updated (this method does not roll
    /// back earlier successful writes) — full transactional all-or-nothing
    /// semantics across three separate files would need a journal/lock
    /// file this crate does not implement; each INDIVIDUAL file's write is
    /// still atomic, which is what protects against a torn/partial file.
    pub(crate) fn save(
        &self,
        index_path: &Path,
        namebase_path: &Path,
        games_path: &Path,
        write_entries: impl FnOnce(&[IndexEntry]) -> Vec<u8>,
        write_names: impl FnOnce(&NameTables) -> Vec<u8>,
    ) -> Result<(), ScidError> {
        write_atomically(index_path, |out| out.write_all(&write_entries(&self.entries)))?;
        write_atomically(namebase_path, |out| out.write_all(&write_names(&self.names)))?;
        write_atomically(games_path, |out| self.games.write_to(out))?;
        Ok(())
    }
}

/// Writes `data` to `path` atomically: written in full to a sibling
/// temporary file first, then renamed over `path` (a rename is atomic on
/// the same filesystem) — a process crash or I/O error during the write
/// itself leaves the previous file at `path` untouched rather than
/// truncated/corrupted.
fn write_atomically(path: &Path, write: impl FnOnce(&mut io::BufWriter<File>) -> io::Result<()>) -> io::Result<()> {
    let tmp_name = format!("{}.tmp", path.file_name().and_then(|n| n.to_str()).unwrap_or("scid"));
    let tmp_path = path.with_file_name(tmp_name);
    let mut out = io::BufWriter::new(File::create(&tmp_path)?);
    write(&mut out)?;
    out.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
    std::fs::rename(&tmp_path, path)
}
