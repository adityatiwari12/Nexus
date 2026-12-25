use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
    },
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use nexus_platform_win::FileIdentity;
use nexus_shared_types::{Operation, OperationKind, OperationState};
use rusqlite::{Connection, Row, params};
use serde::{Serialize, de::DeserializeOwned};

const SCHEMA_VERSION: i64 = 1;
const KEPT_OPERATIONS: i64 = 500;
const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
const DELETE_ACCESS: u32 = 0x0001_0000;

const SCHEMA: &str = "
CREATE TABLE operations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- The running copy of Nexus that owns the operation.
    session TEXT NOT NULL,
    kind TEXT NOT NULL,
    state TEXT NOT NULL,
    name TEXT NOT NULL,
    destination TEXT,
    total_items INTEGER NOT NULL,
    done_items INTEGER NOT NULL DEFAULT 0,
    skipped INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0,
    failures TEXT NOT NULL DEFAULT '[]',
    started_ms INTEGER NOT NULL,
    finished_ms INTEGER
);
-- Paths are UTF-16 so that every Windows name is stored exactly.
CREATE TABLE items (
    operation_id INTEGER NOT NULL REFERENCES operations (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    status INTEGER NOT NULL,
    source BLOB NOT NULL,
    target BLOB,
    recycled BLOB,
    replaced BLOB,
    identity BLOB,
    fingerprint INTEGER,
    PRIMARY KEY (operation_id, position)
) WITHOUT ROWID;
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
/// Zero in the database means that work on the item never began.
pub enum ItemStatus {
    /// Work began; if Nexus stopped now, the outcome is unknown.
    Started = 1,
    /// Finished, and can be undone.
    Done = 2,
    Failed = 3,
    Skipped = 4,
    Undone = 5,
    /// Finished, but not safely reversible.
    Final = 6,
}

/// What an operation did to one item: everything undo needs to know.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Effect {
    /// Where the item is now, unless it is in the Recycle Bin.
    pub target: Option<PathBuf>,
    /// Where the item is inside the Recycle Bin.
    pub recycled: Option<PathBuf>,
    /// An item that made way for this one, inside the Recycle Bin.
    pub replaced: Option<PathBuf>,
    pub identity: Option<FileIdentity>,
    pub fingerprint: Option<u64>,
}

#[derive(Debug)]
pub struct DoneItem {
    pub position: u32,
    pub source: PathBuf,
    pub effect: Effect,
}

type Result<T> = rusqlite::Result<T>;

pub struct Journal {
    db: Connection,
    session: String,
    /// Exists, and cannot be opened by others, for as long as Nexus runs.
    _alive: File,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(0))
}

fn io_failure(error: std::io::Error) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(error))
}

/// Fieldless enums are stored under their contract names.
fn text<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn parse<T: DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

fn path_bytes(path: &Path) -> Vec<u8> {
    let units = path.as_os_str().encode_wide();
    units.flat_map(u16::to_le_bytes).collect()
}

fn path_from(bytes: &[u8]) -> PathBuf {
    let (units, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = units.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
    OsString::from_wide(&units).into()
}

fn identity_bytes(identity: FileIdentity) -> Vec<u8> {
    [&identity.volume.to_le_bytes()[..], &identity.id].concat()
}

fn identity_from(bytes: &[u8]) -> Option<FileIdentity> {
    Some(FileIdentity {
        volume: u64::from_le_bytes(*bytes.first_chunk()?),
        id: bytes.get(8..)?.try_into().ok()?,
    })
}

impl Journal {
    /// Opens or creates the journal in a folder only the user can read.
    pub fn open(folder: &Path) -> Result<Self> {
        fs::create_dir_all(folder).map_err(io_failure)?;
        let mut db = Connection::open(folder.join("operations.db"))?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "foreign_keys", true)?;

        let transaction = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = transaction.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        match version {
            0 => {
                transaction.execute_batch(SCHEMA)?;
                transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            SCHEMA_VERSION => {}
            // Written by a newer Nexus: do not guess what it means.
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
        transaction.commit()?;

        let session = format!("{}-{}", std::process::id(), now_ms());
        let alive = OpenOptions::new()
            .access_mode(DELETE_ACCESS)
            .create_new(true)
            .write(true)
            .share_mode(0)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
            .open(lock_path(folder, &session))
            .map_err(io_failure)?;
        let journal = Self {
            db,
            session,
            _alive: alive,
        };
        journal.settle_interrupted(folder)?;
        journal.db.execute(
            "DELETE FROM operations WHERE finished_ms IS NOT NULL
             AND id <= (SELECT max(id) FROM operations) - ?1",
            [KEPT_OPERATIONS],
        )?;
        Ok(journal)
    }

    /// Marks what a crashed copy of Nexus left behind. Nothing is retried.
    fn settle_interrupted(&self, folder: &Path) -> Result<()> {
        let sessions: Vec<String> = self
            .db
            .prepare("SELECT DISTINCT session FROM operations WHERE finished_ms IS NULL")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_>>()?;
        for session in sessions {
            // The file vanishes with its process; after a power failure it may
            // remain, but then it can be opened.
            let lock = lock_path(folder, &session);
            if session == self.session || (lock.exists() && File::open(&lock).is_err()) {
                continue;
            }
            let _ = fs::remove_file(&lock);
            self.db.execute(
                "UPDATE operations SET state = ?1, finished_ms = ?2,
                     done_items = (SELECT count(*) FROM items
                         WHERE operation_id = id AND status IN (2, 6))
                 WHERE session = ?3 AND finished_ms IS NULL",
                params![text(&OperationState::Interrupted), now_ms(), session],
            )?;
        }
        Ok(())
    }

    /// Records the intent. Returns the operation's identifier.
    pub fn begin(&mut self, operation: &Operation, sources: &[PathBuf]) -> Result<i64> {
        // The intent reaches the disk before the files are touched. Progress
        // survives a crash of Nexus either way. After a power failure the
        // latest progress may be missing, and the operation then counts as
        // interrupted, so it need not wait for the disk after every item.
        self.db.pragma_update(None, "synchronous", "FULL")?;
        let transaction = self.db.transaction()?;
        transaction.execute(
            "INSERT INTO operations
                 (session, kind, state, name, destination, total_items, started_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                self.session,
                text(&operation.kind),
                text(&operation.state),
                operation.name,
                operation.destination,
                operation.total_items,
                operation.started_ms,
            ],
        )?;
        let id = transaction.last_insert_rowid();
        {
            let mut insert = transaction.prepare(
                "INSERT INTO items (operation_id, position, status, source)
                 VALUES (?1, ?2, 0, ?3)",
            )?;
            for (position, source) in (0u32..).zip(sources) {
                insert.execute(params![id, position, path_bytes(source)])?;
            }
        }
        transaction.commit()?;
        self.db.pragma_update(None, "synchronous", "NORMAL")?;
        Ok(id)
    }

    pub fn start_item(&self, id: i64, position: u32, target: Option<&Path>) -> Result<()> {
        self.db
            .prepare_cached(
                "UPDATE items SET status = ?3, target = ?4
                 WHERE operation_id = ?1 AND position = ?2",
            )?
            .execute(params![
                id,
                position,
                ItemStatus::Started as i64,
                target.map(path_bytes)
            ])?;
        Ok(())
    }

    pub fn finish_item(
        &self,
        id: i64,
        position: u32,
        status: ItemStatus,
        effect: &Effect,
    ) -> Result<()> {
        let path = |path: &Option<PathBuf>| path.as_deref().map(path_bytes);
        self.db
            .prepare_cached(
                "UPDATE items SET status = ?3, target = coalesce(?4, target), recycled = ?5,
                     replaced = ?6, identity = ?7, fingerprint = ?8
                 WHERE operation_id = ?1 AND position = ?2",
            )?
            .execute(params![
                id,
                position,
                status as i64,
                path(&effect.target),
                path(&effect.recycled),
                path(&effect.replaced),
                effect.identity.map(identity_bytes),
                effect.fingerprint.map(u64::cast_signed),
            ])?;
        Ok(())
    }

    pub fn set_status(&self, id: i64, position: u32, status: ItemStatus) -> Result<()> {
        self.db.execute(
            "UPDATE items SET status = ?3 WHERE operation_id = ?1 AND position = ?2",
            params![id, position, status as i64],
        )?;
        Ok(())
    }

    pub fn finish(&self, operation: &Operation) -> Result<()> {
        self.db.execute(
            "UPDATE operations SET state = ?2, name = ?3, done_items = ?4, skipped = ?5,
                 failed = ?6, failures = ?7, finished_ms = ?8
             WHERE id = ?1",
            params![
                operation.id,
                text(&operation.state),
                operation.name,
                operation.done_items,
                operation.skipped,
                operation.failed,
                text(&operation.failures),
                operation.finished_ms,
            ],
        )?;
        Ok(())
    }

    pub fn can_undo(&self, id: i64) -> Result<bool> {
        self.db.query_row(
            &format!("SELECT {CAN_UNDO} FROM operations WHERE id = ?1"),
            [id],
            |row| row.get(0),
        )
    }

    pub fn operation(&self, id: i64) -> Result<Operation> {
        self.db.query_row(
            &format!("SELECT *, {CAN_UNDO} AS can_undo FROM operations WHERE id = ?1"),
            [id],
            read_operation,
        )
    }

    /// Finished operations, newest first.
    pub fn history(&self, limit: u32) -> Result<Vec<Operation>> {
        self.db
            .prepare(&format!(
                "SELECT *, {CAN_UNDO} AS can_undo FROM operations
                 WHERE finished_ms IS NOT NULL ORDER BY id DESC LIMIT ?1"
            ))?
            .query_map([limit], read_operation)?
            .collect()
    }

    /// Items that can be undone, last first.
    pub fn done_items(&self, id: i64) -> Result<Vec<DoneItem>> {
        let path = |row: &Row<'_>, column: &str| -> Result<Option<PathBuf>> {
            Ok(row
                .get::<_, Option<Vec<u8>>>(column)?
                .map(|b| path_from(&b)))
        };
        self.db
            .prepare(
                "SELECT * FROM items WHERE operation_id = ?1 AND status = 2
                 ORDER BY position DESC",
            )?
            .query_map([id], |row| {
                Ok(DoneItem {
                    position: row.get("position")?,
                    source: path(row, "source")?.unwrap_or_default(),
                    effect: Effect {
                        target: path(row, "target")?,
                        recycled: path(row, "recycled")?,
                        replaced: path(row, "replaced")?,
                        identity: row
                            .get::<_, Option<Vec<u8>>>("identity")?
                            .and_then(|b| identity_from(&b)),
                        fingerprint: row
                            .get::<_, Option<i64>>("fingerprint")?
                            .map(i64::cast_unsigned),
                    },
                })
            })?
            .collect()
    }

    /// Forgets finished operations. They can no longer be undone.
    pub fn clear(&self) -> Result<()> {
        self.db
            .execute("DELETE FROM operations WHERE finished_ms IS NOT NULL", [])?;
        // Paths are private: do not leave them in unused pages.
        self.db
            .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
    }
}

const CAN_UNDO: &str = "(finished_ms IS NOT NULL
    AND kind NOT IN ('\"undo\"', '\"delete\"') AND state <> '\"interrupted\"'
    AND EXISTS (SELECT 1 FROM items WHERE operation_id = operations.id AND status = 2))";

fn lock_path(folder: &Path, session: &str) -> PathBuf {
    folder.join(OsStr::new(&format!("session-{session}.lock")))
}

fn read_operation(row: &Row<'_>) -> Result<Operation> {
    Ok(Operation {
        id: row.get("id")?,
        kind: parse::<OperationKind>(&row.get::<_, String>("kind")?)?,
        state: parse(&row.get::<_, String>("state")?)?,
        name: row.get("name")?,
        destination: row.get("destination")?,
        total_items: row.get("total_items")?,
        done_items: row.get("done_items")?,
        skipped: row.get("skipped")?,
        total_bytes: 0,
        done_bytes: 0,
        conflict: None,
        failed: row.get("failed")?,
        failures: parse(&row.get::<_, String>("failures")?)?,
        can_undo: row.get("can_undo")?,
        started_ms: row.get("started_ms")?,
        finished_ms: row.get("finished_ms")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn operation(kind: OperationKind) -> Operation {
        Operation {
            id: 0,
            kind,
            state: OperationState::Running,
            name: "a".into(),
            destination: None,
            total_items: 1,
            done_items: 0,
            skipped: 0,
            total_bytes: 0,
            done_bytes: 0,
            conflict: None,
            failed: 0,
            failures: Vec::new(),
            can_undo: false,
            started_ms: 1,
            finished_ms: None,
        }
    }

    #[test]
    fn effects_are_stored_exactly() {
        let dir = tempfile::tempdir().unwrap();
        let mut journal = Journal::open(dir.path()).unwrap();
        let odd: PathBuf = OsString::from_wide(&[0x43, 0x3a, 0x5c, 0xd800]).into();
        let mut op = operation(OperationKind::Move);
        op.id = journal.begin(&op, std::slice::from_ref(&odd)).unwrap();
        let effect = Effect {
            target: Some(odd.join("数据")),
            recycled: None,
            replaced: Some(r"C:\$Recycle.Bin\$Rx".into()),
            identity: Some(FileIdentity {
                volume: u64::MAX,
                id: [9; 16],
            }),
            fingerprint: Some(u64::MAX),
        };
        journal
            .finish_item(op.id, 0, ItemStatus::Done, &effect)
            .unwrap();
        assert!(!journal.can_undo(op.id).unwrap(), "still running");
        op.finished_ms = Some(2);
        op.state = OperationState::Succeeded;
        journal.finish(&op).unwrap();
        assert!(journal.can_undo(op.id).unwrap());
        let items = journal.done_items(op.id).unwrap();
        assert_eq!((&items[0].source, &items[0].effect), (&odd, &effect));
        op.can_undo = true;
        assert_eq!(journal.history(10).unwrap(), [op]);
    }

    #[test]
    fn a_crash_is_reported_and_never_undoable() {
        let dir = tempfile::tempdir().unwrap();
        let mut crashed = Journal::open(dir.path()).unwrap();
        let op = operation(OperationKind::Move);
        let id = crashed
            .begin(&op, &["C:\\a".into(), "C:\\b".into()])
            .unwrap();
        crashed
            .finish_item(id, 0, ItemStatus::Done, &Effect::default())
            .unwrap();
        crashed.start_item(id, 1, None).unwrap();

        // A second window must not declare a running operation dead.
        let other = Journal::open(dir.path()).unwrap();
        assert!(other.history(10).unwrap().is_empty());
        drop((crashed, other));

        let restarted = Journal::open(dir.path()).unwrap();
        let history = restarted.history(10).unwrap();
        assert_eq!(history[0].state, OperationState::Interrupted);
        assert_eq!((history[0].done_items, history[0].can_undo), (1, false));
    }

    #[test]
    fn clearing_removes_paths_from_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut journal = Journal::open(dir.path()).unwrap();
        let mut op = operation(OperationKind::Recycle);
        op.name = "very-private-name".into();
        op.id = journal.begin(&op, &["C:\\x".into()]).unwrap();
        op.finished_ms = Some(2);
        journal.finish(&op).unwrap();
        journal.clear().unwrap();
        assert!(journal.history(10).unwrap().is_empty());
        for file in fs::read_dir(dir.path()).unwrap().flatten() {
            let bytes = fs::read(file.path()).unwrap_or_default();
            assert!(!bytes.windows(17).any(|w| w == b"very-private-name"));
        }
    }

    #[test]
    fn a_newer_schema_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        drop(Journal::open(dir.path()).unwrap());
        let db = Connection::open(dir.path().join("operations.db")).unwrap();
        db.pragma_update(None, "user_version", 99).unwrap();
        assert!(Journal::open(dir.path()).is_err());
    }
}
