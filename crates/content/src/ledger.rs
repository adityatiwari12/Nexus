use std::{collections::HashMap, path::Path};

use nexus_index::Document;
use rusqlite::{Connection, params};

const SCHEMA_VERSION: i64 = 1;
const SCHEMA: &str = "
CREATE TABLE documents (
    file_id INTEGER NOT NULL,
    created INTEGER NOT NULL,
    size INTEGER NOT NULL,
    modified INTEGER NOT NULL,
    outcome INTEGER NOT NULL,
    -- Bytes of text in the search index.
    text_size INTEGER NOT NULL,
    PRIMARY KEY (file_id, created)
) WITHOUT ROWID;
";

type Result<T> = rusqlite::Result<T>;

/// What came of reading a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Read,
    /// Has no text, like a scanned page.
    NoText,
    Encrypted,
    Damaged,
    TooLarge,
}

impl Outcome {
    const ALL: [Self; 5] = [
        Self::Read,
        Self::NoText,
        Self::Encrypted,
        Self::Damaged,
        Self::TooLarge,
    ];

    fn code(self) -> i64 {
        self as i64
    }
}

/// Names a document for as long as it exists.
pub type Key = (u64, i64);

pub fn key(document: &Document) -> Key {
    (document.file_id, document.created)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub size: u64,
    pub modified: i64,
    pub outcome: Outcome,
    pub text_size: u64,
}

impl Entry {
    pub fn is_current(&self, document: &Document) -> bool {
        (self.size, self.modified) == (document.size, document.modified)
    }
}

/// Remembers which version of each document is in the search index. It is
/// written after the search index, so a crash only means reading some
/// documents again.
pub struct Ledger {
    db: Connection,
    pub entries: HashMap<Key, Entry>,
}

impl Ledger {
    /// Starts empty if the file is damaged or from another version.
    pub fn open(folder: &Path) -> Result<Self> {
        let db = Connection::open(folder.join("documents.db"))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "trusted_schema", false)?;
        let version = SCHEMA_VERSION * 1000 + i64::from(nexus_extract::VERSION);
        let found: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if found == 0 {
            db.execute_batch(SCHEMA)?;
            db.pragma_update(None, "user_version", version)?;
        } else if found != version {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let entries = {
            let mut statement = db.prepare("SELECT * FROM documents")?;
            let rows = statement.query_map([], |row| {
                let outcome: i64 = row.get(4)?;
                let outcome = Outcome::ALL.into_iter().find(|o| o.code() == outcome);
                Ok((
                    (row.get::<_, i64>(0)?.cast_unsigned(), row.get(1)?),
                    Entry {
                        size: row.get::<_, i64>(2)?.cast_unsigned(),
                        modified: row.get(3)?,
                        outcome: outcome.ok_or(rusqlite::Error::InvalidQuery)?,
                        text_size: row.get::<_, i64>(5)?.cast_unsigned(),
                    },
                ))
            })?;
            rows.collect::<Result<_>>()?
        };
        Ok(Self { db, entries })
    }

    /// Nothing means that the document is gone.
    pub fn record(&mut self, changes: &[(Key, Option<Entry>)]) -> Result<()> {
        let transaction = self.db.transaction()?;
        {
            let mut put = transaction.prepare_cached(
                "INSERT OR REPLACE INTO documents VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            let mut delete = transaction
                .prepare_cached("DELETE FROM documents WHERE file_id = ?1 AND created = ?2")?;
            for &((file_id, created), entry) in changes {
                let file_id = file_id.cast_signed();
                match entry {
                    Some(entry) => put.execute(params![
                        file_id,
                        created,
                        entry.size.cast_signed(),
                        entry.modified,
                        entry.outcome.code(),
                        entry.text_size.cast_signed(),
                    ])?,
                    None => delete.execute(params![file_id, created])?,
                };
            }
        }
        transaction.commit()?;
        for &(key, entry) in changes {
            match entry {
                Some(entry) => self.entries.insert(key, entry),
                None => self.entries.remove(&key),
            };
        }
        Ok(())
    }

    pub fn text_size(&self) -> u64 {
        self.entries.values().map(|entry| entry.text_size).sum()
    }
}
