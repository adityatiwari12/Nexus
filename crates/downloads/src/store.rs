use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

use nexus_index::FileKey;
use nexus_shared_types::{DownloadRule, FileSource};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::evidence::How;

const SETTINGS: &str = "downloads.json";
const SCHEMA_VERSION: i64 = 1;
const SCHEMA: &str = "
CREATE TABLE files (
    id INTEGER PRIMARY KEY,
    file_id INTEGER NOT NULL,
    created INTEGER NOT NULL,
    -- Empty when the file is gone. Its source still helps if it only moved.
    path TEXT NOT NULL,
    attributes INTEGER NOT NULL,
    size INTEGER NOT NULL,
    modified INTEGER NOT NULL,
    source TEXT,
    how INTEGER NOT NULL,
    complete INTEGER NOT NULL,
    state INTEGER NOT NULL,
    -- Below the downloads folder, while a proposal waits.
    folder TEXT NOT NULL,
    note TEXT,
    seen_ms INTEGER NOT NULL,
    UNIQUE (file_id, created)
);
CREATE TABLE facts (name TEXT PRIMARY KEY, value INTEGER NOT NULL) WITHOUT ROWID;
";

/// What the user chose. Survives when everything else is forgotten.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub enabled: bool,
    /// The folder downloads go to, if it is not the one Windows uses.
    pub folder: Option<PathBuf>,
    pub rules: Vec<DownloadRule>,
}

impl Settings {
    pub fn load(data: &Path) -> Self {
        fs::read(data.join(SETTINGS))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Replaces the file in one step, so that it is never half written.
    pub fn save(&self, data: &Path) -> io::Result<()> {
        fs::create_dir_all(data)?;
        let temporary = data.join(format!("{SETTINGS}.new"));
        fs::write(&temporary, serde_json::to_vec_pretty(self)?)?;
        fs::rename(temporary, data.join(SETTINGS))
    }
}

/// What became of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No rule applied, or it was there before.
    Idle,
    /// Waits for the user to agree with `folder`.
    Waiting,
    /// Moved by a rule.
    Moved,
    /// The user wants it to stay, or put it back.
    Kept,
}

impl State {
    fn from_code(code: i64) -> Self {
        let all = [Self::Idle, Self::Waiting, Self::Moved, Self::Kept];
        let found = all.into_iter().find(|state| *state as i64 == code);
        found.unwrap_or(Self::Idle)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub id: u32,
    pub key: FileKey,
    pub path: String,
    pub attributes: u32,
    pub size: u64,
    pub modified: i64,
    pub source: Option<String>,
    pub how: How,
    pub complete: bool,
    pub state: State,
    pub folder: String,
    pub note: Option<String>,
    pub seen_ms: i64,
}

impl Record {
    pub fn is_present(&self) -> bool {
        !self.path.is_empty()
    }

    pub fn name(&self) -> &str {
        self.path.rsplit('\\').next().unwrap_or_default()
    }

    pub fn file_source(&self) -> Option<FileSource> {
        Some(FileSource {
            label: self.source.clone()?,
            confidence: self.how.confidence()?,
        })
    }
}

type Result<T> = rusqlite::Result<T>;

pub struct Store {
    db: Connection,
    pub records: HashMap<FileKey, Record>,
}

impl Store {
    /// Starts empty if the file is damaged. Everything in it but the choices
    /// of the user about single files can be found out again.
    pub fn open(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        let file = folder.join("files.db");
        Self::load(&file).or_else(|_| {
            for end in ["", "-wal", "-shm"] {
                let _ = fs::remove_file(folder.join(format!("files.db{end}")));
            }
            Self::load(&file).map_err(io::Error::other)
        })
    }

    fn load(file: &Path) -> Result<Self> {
        let db = Connection::open(file)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "secure_delete", true)?;
        db.pragma_update(None, "trusted_schema", false)?;
        let found: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if found == 0 {
            db.execute_batch(SCHEMA)?;
            db.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        } else if found != SCHEMA_VERSION {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let records = {
            let mut statement = db.prepare("SELECT * FROM files")?;
            let rows = statement.query_map([], |row| {
                Ok(Record {
                    id: row.get("id")?,
                    key: (
                        row.get::<_, i64>("file_id")?.cast_unsigned(),
                        row.get("created")?,
                    ),
                    path: row.get("path")?,
                    attributes: row.get("attributes")?,
                    size: row.get::<_, i64>("size")?.cast_unsigned(),
                    modified: row.get("modified")?,
                    source: row.get("source")?,
                    how: How::from_code(row.get("how")?),
                    complete: row.get("complete")?,
                    state: State::from_code(row.get("state")?),
                    folder: row.get("folder")?,
                    note: row.get("note")?,
                    seen_ms: row.get("seen_ms")?,
                })
            })?;
            rows.map(|row| row.map(|record| (record.key, record)))
                .collect::<Result<_>>()?
        };
        Ok(Self { db, records })
    }

    /// Several writes at once are much faster in one transaction.
    pub fn together<T>(&mut self, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.db.execute_batch("BEGIN")?;
        let result = work(self);
        let end = if result.is_ok() { "COMMIT" } else { "ROLLBACK" };
        self.db.execute_batch(end)?;
        result
    }

    /// Adds a file, or replaces what is known about it. New records get an
    /// identifier.
    pub fn put(&mut self, mut record: Record) -> Result<()> {
        if record.id == 0 {
            let used: Option<u32> = self
                .db
                .query_row("SELECT max(id) FROM files", [], |row| row.get(0))?;
            record.id = used.unwrap_or(0) + 1;
        }
        self.db
            .prepare_cached(
                "INSERT OR REPLACE INTO files
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            )?
            .execute(params![
                record.id,
                record.key.0.cast_signed(),
                record.key.1,
                record.path,
                record.attributes,
                record.size.cast_signed(),
                record.modified,
                record.source,
                record.how.code(),
                record.complete,
                record.state as i64,
                record.folder,
                record.note,
                record.seen_ms,
            ])?;
        self.records.insert(record.key, record);
        Ok(())
    }

    pub fn fact(&self, name: &str) -> Option<i64> {
        self.db
            .query_row("SELECT value FROM facts WHERE name = ?1", [name], |row| {
                row.get(0)
            })
            .optional()
            .ok()?
    }

    pub fn set_fact(&self, name: &str, value: i64) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO facts VALUES (?1, ?2)",
            params![name, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_choices_survive_a_restart_and_damage() {
        let dir = tempfile::tempdir().unwrap();
        let record = Record {
            id: 0,
            key: (u64::MAX, -5),
            path: r"C:\Downloads\Été.pdf".into(),
            attributes: 32,
            size: 9,
            modified: 7,
            source: Some("ChatGPT".into()),
            how: How::Browser,
            complete: true,
            state: State::Waiting,
            folder: "ChatGPT".into(),
            note: None,
            seen_ms: 1,
        };
        let mut store = Store::open(dir.path()).unwrap();
        store.put(record.clone()).unwrap();
        store.set_fact("a", 3).unwrap();
        drop(store);
        let store = Store::open(dir.path()).unwrap();
        let expected = Record { id: 1, ..record };
        assert_eq!(store.records[&expected.key], expected);
        assert_eq!((store.fact("a"), store.fact("b")), (Some(3), None));
        drop(store);
        fs::write(dir.path().join("files.db"), "damaged file, not a database").unwrap();
        assert!(Store::open(dir.path()).unwrap().records.is_empty());

        let settings = Settings {
            enabled: true,
            ..Settings::default()
        };
        settings.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path()), settings);
        fs::write(dir.path().join(SETTINGS), "{").unwrap();
        assert_eq!(Settings::load(dir.path()), Settings::default());
    }
}
