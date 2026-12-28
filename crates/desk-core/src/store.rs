//! The project file: one SQLite database, described in `docs/project-format.md`.
//!
//! Every committed step is on disk before anyone sees it as done, so a crash loses nothing that was confirmed.

use crate::journal::Entry;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// `ADSK`, written to the SQLite header so that tools can tell the file from other databases.
const APPLICATION_ID: i32 = 0x4144_534b;
/// Version of the file format. Raise it with every change older versions of the app cannot read.
pub const FORMAT: i32 = 1;

/// What was said in AI runs, one JSON object per line. Projects from before it existed get the table when it is needed.
const TRANSCRIPT: &str = "CREATE TABLE IF NOT EXISTS transcript (
                 run TEXT NOT NULL,
                 line INTEGER NOT NULL,
                 json TEXT NOT NULL,
                 PRIMARY KEY (run, line)
             ) WITHOUT ROWID";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("this is not an Ailsa-Desk project")]
    NotAProject,
    #[error(
        "the project was written by a newer version of Ailsa-Desk (format {found}, this version reads up to {FORMAT})"
    )]
    TooNew { found: i32 },
    #[error("the project file is damaged: {0}")]
    Damaged(String),
    #[error("the project file cannot be written or read: {0}")]
    Io(String),
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error_code() {
            Some(rusqlite::ErrorCode::NotADatabase) => Self::NotAProject,
            Some(rusqlite::ErrorCode::DatabaseCorrupt) => Self::Damaged(e.to_string()),
            _ => Self::Io(e.to_string()),
        }
    }
}

type Result<T, E = StoreError> = std::result::Result<T, E>;

pub struct Store {
    db: Connection,
    path: Option<PathBuf>,
}

/// Journal entries read from a file, and what is wrong with the rest if not all could be read.
pub struct Loaded {
    pub entries: Vec<Entry>,
    pub damage: Option<String>,
}

impl Store {
    pub fn in_memory() -> Result<Self> {
        let db = Connection::open_in_memory()?;
        Self::set_up(&db)?;
        Ok(Self { db, path: None })
    }

    /// Creates a new file; an existing one is not touched.
    pub fn create(path: &Path) -> Result<Self> {
        if path.exists() {
            return Err(StoreError::Io("a file with this name already exists".into()));
        }
        let db = Connection::open(path)?;
        Self::set_up(&db)?;
        Ok(Self { db, path: Some(path.to_owned()) })
    }

    fn set_up(db: &Connection) -> Result<()> {
        db.execute_batch(&format!(
            "PRAGMA application_id = {APPLICATION_ID};
             PRAGMA user_version = {FORMAT};
             PRAGMA journal_mode = DELETE;
             PRAGMA synchronous = FULL;
             BEGIN;
             CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
             CREATE TABLE journal (
                 step INTEGER PRIMARY KEY,
                 at TEXT NOT NULL,
                 command TEXT NOT NULL,
                 entry TEXT NOT NULL
             );
             CREATE TABLE files (
                 sha256 TEXT PRIMARY KEY,
                 bytes INTEGER NOT NULL,
                 zstd BLOB NOT NULL
             ) WITHOUT ROWID;
             CREATE TABLE artefacts (
                 owner TEXT NOT NULL,
                 name TEXT NOT NULL,
                 media TEXT NOT NULL,
                 zstd BLOB NOT NULL,
                 PRIMARY KEY (owner, name)
             ) WITHOUT ROWID;
             {TRANSCRIPT};
             INSERT INTO meta VALUES ('app', 'Ailsa-Desk {}');
             COMMIT;",
            env!("CARGO_PKG_VERSION")
        ))?;
        Ok(())
    }

    pub fn open(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(StoreError::Io("there is no such file".into()));
        }
        let db =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        let id: i32 = db.query_row("PRAGMA application_id", [], |r| r.get(0))?;
        if id != APPLICATION_ID {
            return Err(StoreError::NotAProject);
        }
        let found: i32 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if found > FORMAT {
            return Err(StoreError::TooNew { found });
        }
        db.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA synchronous = FULL;")?;
        Ok(Self { db, path: Some(path.to_owned()) })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn append(&self, entry: &Entry) -> Result<()> {
        let json = serde_json::to_string(entry).map_err(|e| StoreError::Io(e.to_string()))?;
        self.db.execute(
            "INSERT INTO journal (step, at, command, entry) VALUES (?1, ?2, ?3, ?4)",
            params![i64::try_from(entry.step).unwrap_or(i64::MAX), entry.at, entry.command.name(), json],
        )?;
        Ok(())
    }

    /// Reads the journal as far as it is intact.
    pub fn load(&self) -> Result<Loaded> {
        let mut statement = self.db.prepare("SELECT step, entry FROM journal ORDER BY step")?;
        let mut rows = statement.query([])?;
        let mut entries: Vec<Entry> = Vec::new();
        loop {
            let row = match rows.next() {
                Ok(Some(row)) => row,
                Ok(None) => return Ok(Loaded { entries, damage: None }),
                Err(e) => return Ok(Loaded { entries, damage: Some(e.to_string()) }),
            };
            let expected = entries.len() as u64 + 1;
            let read = row
                .get::<_, String>(1)
                .map_err(|e| e.to_string())
                .and_then(|json| serde_json::from_str::<Entry>(&json).map_err(|e| e.to_string()));
            match read {
                Ok(entry) if entry.step == expected => entries.push(entry),
                Ok(entry) => {
                    let damage = Some(format!("step {expected} is missing, step {} follows", entry.step));
                    return Ok(Loaded { entries, damage });
                }
                Err(e) => return Ok(Loaded { entries, damage: Some(format!("step {expected}: {e}")) }),
            }
        }
    }

    /// Stores a file under its SHA-256 and returns the hash. The same content is kept once.
    pub fn put_file(&self, content: &[u8]) -> Result<String> {
        let hash = sha256_hex(content);
        let known: Option<i64> =
            self.db.query_row("SELECT 1 FROM files WHERE sha256 = ?1", [&hash], |r| r.get(0)).optional()?;
        if known.is_none() {
            let packed = zstd::encode_all(content, 3).map_err(|e| StoreError::Io(e.to_string()))?;
            self.db.execute(
                "INSERT INTO files (sha256, bytes, zstd) VALUES (?1, ?2, ?3)",
                params![hash, i64::try_from(content.len()).unwrap_or(i64::MAX), packed],
            )?;
        }
        Ok(hash)
    }

    pub fn file(&self, sha256: &str) -> Result<Vec<u8>> {
        let packed: Option<Vec<u8>> =
            self.db.query_row("SELECT zstd FROM files WHERE sha256 = ?1", [sha256], |r| r.get(0)).optional()?;
        let packed = packed.ok_or_else(|| StoreError::Damaged("a source file is missing".into()))?;
        let content = zstd::decode_all(packed.as_slice()).map_err(|e| StoreError::Damaged(e.to_string()))?;
        if sha256_hex(&content) != sha256 {
            return Err(StoreError::Damaged("a source file does not match its checksum".into()));
        }
        Ok(content)
    }

    /// Keeps something that belongs to an entity but not into the journal: engine files, candidate lists, transcripts.
    pub fn put_artefact(&self, owner: &str, name: &str, media: &str, content: &[u8]) -> Result<()> {
        let packed = zstd::encode_all(content, 3).map_err(|e| StoreError::Io(e.to_string()))?;
        self.db.execute(
            "INSERT OR REPLACE INTO artefacts (owner, name, media, zstd) VALUES (?1, ?2, ?3, ?4)",
            params![owner, name, media, packed],
        )?;
        Ok(())
    }

    pub fn artefact(&self, owner: &str, name: &str) -> Result<Option<Vec<u8>>> {
        let packed: Option<Vec<u8>> = self
            .db
            .query_row("SELECT zstd FROM artefacts WHERE owner = ?1 AND name = ?2", [owner, name], |r| r.get(0))
            .optional()?;
        packed.map(|p| zstd::decode_all(p.as_slice()).map_err(|e| StoreError::Damaged(e.to_string()))).transpose()
    }

    /// Adds a line to the transcript of an AI run and returns its number, counted from 1.
    pub fn add_line(&self, run: &str, json: &str) -> Result<u64> {
        let sql = "INSERT INTO transcript (run, line, json)
                   SELECT ?1, COALESCE(MAX(line), 0) + 1, ?2 FROM transcript WHERE run = ?1 RETURNING line";
        if !self.has_transcripts()? {
            self.db.execute_batch(TRANSCRIPT)?;
        }
        let line: i64 = self.db.query_row(sql, [run, json], |r| r.get(0))?;
        Ok(line.unsigned_abs())
    }

    /// The lines of a transcript after the given number, with their numbers.
    pub fn lines(&self, run: &str, after: u64) -> Result<Vec<(u64, String)>> {
        if !self.has_transcripts()? {
            return Ok(Vec::new());
        }
        let mut statement =
            self.db.prepare_cached("SELECT line, json FROM transcript WHERE run = ?1 AND line > ?2 ORDER BY line")?;
        let rows = statement.query_map(params![run, i64::try_from(after).unwrap_or(i64::MAX)], |r| {
            Ok((r.get::<_, i64>(0)?.unsigned_abs(), r.get(1)?))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn has_transcripts(&self) -> Result<bool> {
        Ok(self.db.table_exists(None, "transcript")?)
    }

    /// Writes a complete, compact copy to another file. The project stays where it is.
    pub fn copy_to(&self, path: &Path) -> Result<()> {
        let target = path.to_str().ok_or_else(|| StoreError::Io("this file name cannot be used".into()))?;
        if path.exists() {
            return Err(StoreError::Io("a file with this name already exists".into()));
        }
        self.db.execute("VACUUM INTO ?1", [target])?;
        Ok(())
    }

    /// Several writes that happen together or not at all.
    pub fn together<T>(&self, work: impl FnOnce(&Self) -> Result<T>) -> Result<T> {
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        match work(self) {
            Ok(value) => {
                self.db.execute_batch("COMMIT")?;
                Ok(value)
            }
            Err(e) => {
                // The original error matters more than a failing rollback, which SQLite does on its own anyway.
                let _ = self.db.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }
}

pub fn sha256_hex(content: &[u8]) -> String {
    Sha256::digest(content).iter().map(|b| format!("{b:02x}")).collect()
}
