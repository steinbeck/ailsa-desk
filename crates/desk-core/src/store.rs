//! The project file: one SQLite database, described in `docs/project-format.md`.
//!
//! Every committed step is on disk before anyone sees it as done, so a crash loses nothing that was confirmed.

use crate::journal::Entry;
use crate::text;
use crate::text::Text;
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

/// `ADSK`, written to the SQLite header so that tools can tell the file from other databases.
const APPLICATION_ID: i32 = 0x4144_534b;
/// Version of the file format. Raise it with every change older versions of the app cannot read, add the way there to
/// [`UPGRADES`], and keep a sample of the old one in `tests/data`.
pub const FORMAT: i32 = 2;

/// From format 1 to 2, from 2 to 3, and so on.
const UPGRADES: &[fn(&Connection) -> Result<()>] = &[with_checksums];

/// Nothing in a project is larger when unpacked. A file from a stranger may claim or contain anything.
const MOST: u64 = 2 << 30;

const JOURNAL: &str = "CREATE TABLE journal (
                 step INTEGER PRIMARY KEY,
                 at TEXT NOT NULL,
                 command TEXT NOT NULL,
                 entry TEXT NOT NULL,
                 sha256 TEXT NOT NULL
             )";

/// What was said in AI runs, one JSON object per line.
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
    #[error("the project was written by an older version of Ailsa-Desk (format {found}) and has to be upgraded")]
    Old { found: i32 },
    #[error("the project file is damaged: {0}")]
    Damaged(String),
    #[error("the project file cannot be written or read: {0}")]
    Io(String),
    #[error("the disk is full")]
    Full,
}

impl StoreError {
    /// For people, as part of a sentence: without the words of the database, which knows one language, and without paths.
    pub fn reason(&self) -> Text {
        match self {
            Self::NotAProject => text!("this is not an Ailsa-Desk project", "das ist kein Ailsa-Desk-Projekt"),
            Self::TooNew { .. } => {
                text!("it comes from a newer version of the app", "es stammt aus einer neueren Fassung der App")
            }
            Self::Old { .. } => {
                text!("it comes from an older version of the app", "es stammt aus einer älteren Fassung der App")
            }
            Self::Damaged(_) => text!("the project file is damaged", "die Projektdatei ist beschädigt"),
            Self::Io(_) => {
                text!("the app cannot write to its own folder", "die App kann nicht in ihren eigenen Ordner schreiben")
            }
            Self::Full => text!("the disk is full", "der Datenträger ist voll"),
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error_code() {
            Some(rusqlite::ErrorCode::NotADatabase) => Self::NotAProject,
            Some(rusqlite::ErrorCode::DatabaseCorrupt) => Self::Damaged(number(&e)),
            Some(rusqlite::ErrorCode::DiskFull) => Self::Full,
            _ => Self::Io(e.to_string()),
        }
    }
}

/// The number under which the documentation of SQLite explains an error. Its words are English only.
fn number(e: &rusqlite::Error) -> String {
    e.sqlite_error().map_or_else(|| e.to_string(), |code| format!("SQLite {}", code.extended_code))
}

pub(crate) type Result<T, E = StoreError> = std::result::Result<T, E>;

pub struct Store {
    db: Connection,
    path: Option<PathBuf>,
    format: i32,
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
        Ok(Self { db, path: None, format: FORMAT })
    }

    /// Creates a new file; an existing one is not touched.
    pub fn create(path: &Path) -> Result<Self> {
        if path.exists() {
            return Err(StoreError::Io("a file with this name already exists".into()));
        }
        let db = Connection::open(path)?;
        Self::set_up(&db)?;
        Ok(Self { db, path: Some(path.to_owned()), format: FORMAT })
    }

    fn set_up(db: &Connection) -> Result<()> {
        db.execute_batch(&format!(
            "PRAGMA application_id = {APPLICATION_ID};
             PRAGMA user_version = {FORMAT};
             PRAGMA journal_mode = DELETE;
             PRAGMA synchronous = FULL;
             BEGIN;
             CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
             {JOURNAL};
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

    /// Opens a project of the present format to work on.
    pub fn open(path: &Path) -> Result<Self> {
        let store = Self::connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        if store.format < FORMAT {
            return Err(StoreError::Old { found: store.format });
        }
        store.db.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA synchronous = FULL;")?;
        Ok(store)
    }

    /// Opens a project of any known format without changing it.
    pub fn look(path: &Path) -> Result<Self> {
        Self::connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
    }

    /// Brings a file of an older format to the present one, in one step or not at all, and returns the format it had. Meant for
    /// a working copy: the user's file stays as it is until the app has made sure that a backup exists.
    pub fn upgrade(path: &Path) -> Result<i32> {
        let store = Self::connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let found = store.format;
        if found < FORMAT {
            store.db.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA synchronous = FULL;")?;
            store.together(|store| {
                for upgrade in UPGRADES.iter().skip(usize::try_from(found - 1).unwrap_or(usize::MAX)) {
                    upgrade(&store.db)?;
                }
                store.db.execute(
                    "INSERT OR REPLACE INTO meta VALUES (?1, ?2)",
                    params![
                        format!("upgraded from format {found}"),
                        format!("Ailsa-Desk {}", env!("CARGO_PKG_VERSION"))
                    ],
                )?;
                Ok(store.db.execute_batch(&format!("PRAGMA user_version = {FORMAT}"))?)
            })?;
        }
        Ok(found)
    }

    fn connect(path: &Path, access: OpenFlags) -> Result<Self> {
        if !path.is_file() {
            return Err(StoreError::Io("there is no such file".into()));
        }
        let db = Connection::open_with_flags(path, access | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        // The file may come from anybody. Nothing written into its schema is carried out.
        for (setting, on) in [
            (DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true),
            (DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false),
            (DbConfig::SQLITE_DBCONFIG_ENABLE_TRIGGER, false),
            (DbConfig::SQLITE_DBCONFIG_ENABLE_VIEW, false),
        ] {
            db.set_db_config(setting, on)?;
        }
        let id: i32 = db.query_row("PRAGMA application_id", [], |r| r.get(0))?;
        let format: i32 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if id != APPLICATION_ID || format < 1 {
            return Err(StoreError::NotAProject);
        }
        if format > FORMAT {
            return Err(StoreError::TooNew { found: format });
        }
        Ok(Self { db, path: Some(path.to_owned()), format })
    }

    /// Whether the database holds together. This does not look at the contents, which have checksums of their own.
    pub fn check(&self) -> Result<()> {
        let said: String = self.db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        if said == "ok" { Ok(()) } else { Err(StoreError::Damaged(said)) }
    }

    /// Whether everything in this project is also in `other`, which may have gone on from there. Only for the present format,
    /// whose steps have checksums. Words of an AI count as well: they come without a step.
    pub fn is_contained_in(&self, other: &Self) -> Result<bool> {
        if self.format < 2 || other.format < 2 {
            return Ok(false);
        }
        let rows = |store: &Self, sql: &str| -> Result<HashSet<String>> {
            let mut statement = store.db.prepare(sql)?;
            let rows = statement.query_map([], |r| r.get(0))?;
            Ok(rows.collect::<std::result::Result<_, _>>()?)
        };
        for sql in
            ["SELECT step || ' ' || sha256 FROM journal", "SELECT run || ' ' || line || ' ' || json FROM transcript"]
        {
            if !rows(self, sql)?.is_subset(&rows(other, sql)?) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Version of the format of this file.
    pub fn format(&self) -> i32 {
        self.format
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn append(&self, entry: &Entry) -> Result<()> {
        let json = serde_json::to_string(entry).map_err(|e| StoreError::Io(e.to_string()))?;
        self.db.execute(
            "INSERT INTO journal (step, at, command, entry, sha256) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                i64::try_from(entry.step).unwrap_or(i64::MAX),
                entry.at,
                entry.command.name(),
                json,
                sha256_hex(json.as_bytes())
            ],
        )?;
        Ok(())
    }

    /// Reads the journal as far as it is intact.
    pub fn load(&self) -> Result<Loaded> {
        let sum = if self.format < 2 { "NULL" } else { "sha256" };
        let mut statement = self.db.prepare(&format!("SELECT step, entry, {sum} FROM journal ORDER BY step"))?;
        let mut rows = statement.query([])?;
        let mut entries: Vec<Entry> = Vec::new();
        loop {
            let row = match rows.next() {
                Ok(Some(row)) => row,
                Ok(None) => return Ok(Loaded { entries, damage: None }),
                Err(e) => return Ok(Loaded { entries, damage: Some(number(&e)) }),
            };
            let expected = entries.len() as u64 + 1;
            let read = (row.get(1).and_then(|json: String| Ok((json, row.get(2)?))))
                .map_err(|e| e.to_string())
                .and_then(|(json, sum)| read_entry(&json, sum));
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

    /// One number for everything that happened up to a step, to recognise it by: another project, or one whose past was
    /// changed, has another one. What comes later does not matter.
    pub fn seal(&self, step: u64) -> Result<String> {
        let mut steps = self.db.prepare("SELECT entry FROM journal WHERE step <= ?1 ORDER BY step")?;
        let mut rows = steps.query([i64::try_from(step).unwrap_or(i64::MAX)])?;
        let mut sums = String::new();
        while let Some(row) = rows.next()? {
            sums.push_str(&sha256_hex(row.get::<_, String>(0)?.as_bytes()));
        }
        Ok(sha256_hex(sums.as_bytes()))
    }

    /// Stores a file under its SHA-256 and returns the hash. The same content is kept once.
    pub fn put_file(&self, content: &[u8]) -> Result<String> {
        let hash = sha256_hex(content);
        if !self.has_file(&hash)? {
            let packed = zstd::encode_all(content, 3).map_err(|e| StoreError::Io(e.to_string()))?;
            self.db.execute(
                "INSERT INTO files (sha256, bytes, zstd) VALUES (?1, ?2, ?3)",
                params![hash, i64::try_from(content.len()).unwrap_or(i64::MAX), packed],
            )?;
        }
        Ok(hash)
    }

    pub fn has_file(&self, sha256: &str) -> Result<bool> {
        Ok(self.db.query_row("SELECT 1 FROM files WHERE sha256 = ?1", [sha256], |_| Ok(())).optional()?.is_some())
    }

    pub fn file(&self, sha256: &str) -> Result<Vec<u8>> {
        let packed: Option<(i64, Vec<u8>)> = self
            .db
            .query_row("SELECT bytes, zstd FROM files WHERE sha256 = ?1", [sha256], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let (bytes, packed) = packed.ok_or_else(|| StoreError::Damaged("a source file is missing".into()))?;
        let content = unpack(&packed, bytes.unsigned_abs().min(MOST)).map_err(StoreError::Damaged)?;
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
        packed.map(|p| unpack(&p, MOST).map_err(StoreError::Damaged)).transpose()
    }

    /// Adds a line to the transcript of an AI run and returns its number, counted from 1.
    pub fn add_line(&self, run: &str, json: &str) -> Result<u64> {
        let sql = "INSERT INTO transcript (run, line, json)
                   SELECT ?1, COALESCE(MAX(line), 0) + 1, ?2 FROM transcript WHERE run = ?1 RETURNING line";
        let line: i64 = self.db.query_row(sql, [run, json], |r| r.get(0))?;
        Ok(line.unsigned_abs())
    }

    /// Puts a line back at its place.
    pub(crate) fn put_line(&self, run: &str, line: u64, json: &str) -> Result<()> {
        let line = i64::try_from(line).unwrap_or(i64::MAX);
        self.db.execute(
            "INSERT OR REPLACE INTO transcript (run, line, json) VALUES (?1, ?2, ?3)",
            params![run, line, json],
        )?;
        Ok(())
    }

    /// The lines of a transcript after the given number, with their numbers.
    pub fn lines(&self, run: &str, after: u64) -> Result<Vec<(u64, String)>> {
        // Projects of format 1 may be without.
        if !self.db.table_exists(None, "transcript")? {
            return Ok(Vec::new());
        }
        let mut statement =
            self.db.prepare_cached("SELECT line, json FROM transcript WHERE run = ?1 AND line > ?2 ORDER BY line")?;
        let rows = statement.query_map(params![run, i64::try_from(after).unwrap_or(i64::MAX)], |r| {
            Ok((r.get::<_, i64>(0)?.unsigned_abs(), r.get(1)?))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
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

/// Reads a step as stored. `sum` is missing in files of format 1.
pub(crate) fn read_entry(json: &str, sum: Option<String>) -> Result<Entry, String> {
    if sum.is_some_and(|sum| sum != sha256_hex(json.as_bytes())) {
        return Err("the step does not match its checksum".into());
    }
    let entry: Entry = serde_json::from_str(json).map_err(|e| e.to_string())?;
    // No command writes such a step, but files of format 1 have no checksum that would show the fault.
    let mut seen = std::collections::BTreeSet::new();
    for change in &entry.changes {
        let named = change.before.iter().chain(&change.after).all(|entity| entity.id() == &change.id);
        if !named || !seen.insert(&change.id) {
            return Err(format!("the step says two things about {}", change.id));
        }
    }
    Ok(entry)
}

/// Unpacks at most so many bytes: a few kilobytes can stand for terabytes.
pub(crate) fn unpack(packed: &[u8], most: u64) -> Result<Vec<u8>, String> {
    let mut content = Vec::new();
    let mut from = zstd::Decoder::new(packed).map_err(|e| e.to_string())?.take(most + 1);
    from.read_to_end(&mut content).map_err(|e| e.to_string())?;
    if content.len() as u64 > most {
        return Err("a part of the project is larger than it says".into());
    }
    Ok(content)
}

/// Format 2: each step has a checksum, so that a step changed by a fault is noticed. The transcript has its table from the
/// beginning.
fn with_checksums(db: &Connection) -> Result<()> {
    db.execute_batch(&format!("ALTER TABLE journal RENAME TO journal_1; {JOURNAL}; {TRANSCRIPT}"))?;
    {
        let mut from = db.prepare("SELECT step, at, command, entry FROM journal_1 ORDER BY step")?;
        let mut to =
            db.prepare("INSERT INTO journal (step, at, command, entry, sha256) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        let mut rows = from.query([])?;
        while let Some(row) = rows.next()? {
            let (step, at, command, entry): (i64, String, String, String) =
                (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
            to.execute(params![step, at, command, entry, sha256_hex(entry.as_bytes())])?;
        }
    }
    Ok(db.execute_batch("DROP TABLE journal_1")?)
}

pub fn sha256_hex(content: &[u8]) -> String {
    Sha256::digest(content).iter().map(|b| format!("{b:02x}")).collect()
}
