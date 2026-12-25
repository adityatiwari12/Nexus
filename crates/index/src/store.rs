use std::{
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
    },
    path::Path,
};

use nexus_platform_win::{DirectoryItem, JournalPosition};
use rusqlite::{Connection, Transaction, params, types::ValueRef};

use crate::tree::{Row, Tree};

const FILE: &str = "index.db";
const SCHEMA_VERSION: i64 = 2;
const SCHEMA: &str = "
-- One row per file or folder. Roots have no parent, and a full path as name.
-- Names are text, or UTF-16 bytes if they are not valid Unicode.
CREATE TABLE items (
    slot INTEGER PRIMARY KEY,
    parent INTEGER,
    name NOT NULL,
    file_id INTEGER NOT NULL,
    attributes INTEGER NOT NULL,
    link INTEGER NOT NULL,
    size INTEGER NOT NULL,
    modified INTEGER NOT NULL,
    created INTEGER NOT NULL
);
";
const SCHEMA_ROOTS: &str = "
-- Roots that have been read completely at least once.
CREATE TABLE roots (
    slot INTEGER PRIMARY KEY,
    -- Seconds since 1970 when everything was last compared with the disk.
    checked INTEGER NOT NULL,
    -- Up to where the change journal is reflected here, if there is one.
    volume INTEGER,
    folder_id INTEGER,
    journal INTEGER,
    next_usn INTEGER
);
-- Folders that Windows does not let the user read.
CREATE TABLE unreadable (slot INTEGER PRIMARY KEY, root INTEGER NOT NULL);
";
/// Version 1 knew no journal. Its roots are checked completely once more.
const UPGRADE_FROM_1: &str = "
INSERT INTO roots (slot, checked) SELECT slot, 0 FROM complete;
DROP TABLE complete;
";

/// Up to where a root reflects the change journal of its volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    /// Tells whether the path still leads to the same folder.
    pub volume: u64,
    pub folder_id: u64,
    pub position: JournalPosition,
}

/// What is known about a root that was read completely.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedRoot {
    pub slot: u32,
    pub checked: i64,
    pub checkpoint: Option<Checkpoint>,
    pub unreadable: Vec<u32>,
}

type Result<T> = rusqlite::Result<T>;

/// The saved copy of the index. It can always be rebuilt from the disk, so a
/// file that cannot be used is replaced.
pub struct Store {
    db: Connection,
    /// Only one running Nexus saves the index.
    _lock: File,
}

fn save_name(name: &OsStr) -> rusqlite::types::Value {
    match name.to_str() {
        Some(text) => text.to_owned().into(),
        None => name
            .encode_wide()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<u8>>()
            .into(),
    }
}

fn load_name(value: ValueRef) -> OsString {
    match value {
        ValueRef::Text(text) => String::from_utf8_lossy(text).into_owned().into(),
        ValueRef::Blob(bytes) => {
            let (units, _) = bytes.as_chunks::<2>();
            let units: Vec<u16> = units.iter().map(|&pair| u16::from_le_bytes(pair)).collect();
            OsString::from_wide(&units)
        }
        _ => OsString::new(),
    }
}

impl Store {
    /// Returns nothing if another running Nexus uses the file or the disk
    /// refuses it. The index then lives only in memory.
    pub fn open(folder: &Path) -> Option<Self> {
        fs::create_dir_all(folder).ok()?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(folder.join("index.lock"))
            .ok()?;
        let path = folder.join(FILE);
        let db = Self::connect(&path).or_else(|_| {
            remove(&path).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
            Self::connect(&path)
        });
        Some(Self {
            db: db.ok()?,
            _lock: lock,
        })
    }

    /// Starts over after the saved index turned out to be damaged.
    pub fn reset(folder: &Path) -> Option<Self> {
        remove(&folder.join(FILE)).ok()?;
        Self::open(folder)
    }

    fn connect(path: &Path) -> Result<Connection> {
        let mut db = Connection::open(path)?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        // Losing the last moments is harmless: every start checks the disk.
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.pragma_update(None, "trusted_schema", false)?;
        match db.pragma_query_value(None, "user_version", |row| row.get(0))? {
            SCHEMA_VERSION => {}
            0 => Self::migrate(db.transaction()?, &[SCHEMA, SCHEMA_ROOTS])?,
            1 => Self::migrate(db.transaction()?, &[SCHEMA_ROOTS, UPGRADE_FROM_1])?,
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
        Ok(db)
    }

    fn migrate(transaction: Transaction, steps: &[&str]) -> Result<()> {
        for step in steps {
            transaction.execute_batch(step)?;
        }
        transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        transaction.commit()
    }

    /// Loads the tree and the roots that were read completely.
    pub fn load(&mut self) -> Result<(Tree, Vec<SavedRoot>)> {
        let mut failure = None;
        let (tree, dropped) = {
            let mut statement = self.db.prepare(
                "SELECT slot, parent, name, file_id, attributes, link, size, modified, created
                 FROM items ORDER BY slot",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(Row {
                    slot: row.get(0)?,
                    parent: row.get(1)?,
                    item: DirectoryItem {
                        name: load_name(row.get_ref(2)?),
                        file_id: row.get::<_, i64>(3)?.cast_unsigned(),
                        attributes: row.get(4)?,
                        link: row.get(5)?,
                        size: row.get::<_, i64>(6)?.cast_unsigned(),
                        modified: row.get(7)?,
                        created: row.get(8)?,
                    },
                })
            })?;
            Tree::restore(rows.map_while(|row| row.map_err(|error| failure = Some(error)).ok()))
        };
        if let Some(error) = failure {
            return Err(error);
        }
        self.save(&tree, &dropped)?;
        Ok((tree, self.load_roots()?))
    }

    fn load_roots(&self) -> Result<Vec<SavedRoot>> {
        let mut unreadable = self
            .db
            .prepare("SELECT slot FROM unreadable WHERE root = ?1")?;
        let mut statement = self
            .db
            .prepare("SELECT slot, checked, volume, folder_id, journal, next_usn FROM roots")?;
        let rows = statement.query_map([], |row| {
            let number = |column| row.get::<_, Option<i64>>(column);
            let checkpoint = match (number(2)?, number(3)?, number(4)?, number(5)?) {
                (Some(volume), Some(folder_id), Some(journal), Some(next)) => Some(Checkpoint {
                    volume: volume.cast_unsigned(),
                    folder_id: folder_id.cast_unsigned(),
                    position: JournalPosition {
                        journal: journal.cast_unsigned(),
                        next,
                    },
                }),
                _ => None,
            };
            let slot = row.get(0)?;
            Ok(SavedRoot {
                slot,
                checked: row.get(1)?,
                checkpoint,
                unreadable: unreadable
                    .query_map([slot], |row| row.get(0))?
                    .collect::<Result<_>>()?,
            })
        })?;
        rows.collect()
    }

    /// Makes the saved rows of these slots match the tree.
    pub fn save(&mut self, tree: &Tree, slots: &[u32]) -> Result<()> {
        if slots.is_empty() {
            return Ok(());
        }
        let transaction = self.db.transaction()?;
        {
            let mut put = transaction.prepare_cached(
                "INSERT OR REPLACE INTO items VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            let mut delete = transaction.prepare_cached("DELETE FROM items WHERE slot = ?1")?;
            for &slot in slots {
                match tree.row(slot) {
                    Some(Row { parent, item, .. }) => put.execute(params![
                        slot,
                        parent,
                        save_name(&item.name),
                        item.file_id.cast_signed(),
                        item.attributes,
                        item.link,
                        item.size.cast_signed(),
                        item.modified,
                        item.created,
                    ])?,
                    None => delete.execute([slot])?,
                };
            }
        }
        transaction.commit()
    }

    /// To be called after the rows it vouches for were saved.
    pub fn save_root(&mut self, root: &SavedRoot) -> Result<()> {
        let transaction = self.db.transaction()?;
        let checkpoint = root.checkpoint;
        transaction.execute(
            "INSERT OR REPLACE INTO roots VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                root.slot,
                root.checked,
                checkpoint.map(|c| c.volume.cast_signed()),
                checkpoint.map(|c| c.folder_id.cast_signed()),
                checkpoint.map(|c| c.position.journal.cast_signed()),
                checkpoint.map(|c| c.position.next),
            ],
        )?;
        transaction.execute("DELETE FROM unreadable WHERE root = ?1", [root.slot])?;
        for slot in &root.unreadable {
            transaction.execute(
                "INSERT OR REPLACE INTO unreadable VALUES (?1, ?2)",
                [slot, &root.slot],
            )?;
        }
        transaction.commit()
    }

    pub fn forget_root(&mut self, root: u32) -> Result<()> {
        self.db
            .execute("DELETE FROM roots WHERE slot = ?1", [root])?;
        self.db
            .execute("DELETE FROM unreadable WHERE root = ?1", [root])
            .map(drop)
    }

    /// Returns the space of removed rows to the disk, so that names from
    /// locations the user removed do not linger in the file.
    pub fn erase_removed(&mut self) -> Result<()> {
        self.db
            .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
    }
}

/// Deletes the database and its companion files.
fn remove(path: &Path) -> io::Result<()> {
    for suffix in ["", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        match fs::remove_file(&name) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Tree, u32) {
        let mut tree = Tree::default();
        let root = tree.insert_root(OsStr::new(r"C:\"));
        let items = ["a 😀.txt", "b"].map(|name| DirectoryItem {
            name: name.into(),
            file_id: u64::MAX,
            attributes: 0x20,
            link: false,
            size: 5,
            modified: -3,
            created: 7,
        });
        tree.apply(root, &items);
        (tree, root)
    }

    #[test]
    fn saves_and_loads_exactly() {
        let dir = tempfile::tempdir().unwrap();
        let (mut tree, root) = sample();
        let mut store = Store::open(dir.path()).unwrap();
        store.save(&tree, &[0, 1, 2]).unwrap();
        let saved = SavedRoot {
            slot: root,
            checked: 12,
            checkpoint: Some(Checkpoint {
                volume: u64::MAX,
                folder_id: 3,
                position: JournalPosition {
                    journal: u64::MAX - 1,
                    next: 5,
                },
            }),
            unreadable: vec![2],
        };
        store.save_root(&saved).unwrap();
        tree.remove(1);
        store.save(&tree, &[1]).unwrap();
        drop(store);

        let mut store = Store::open(dir.path()).unwrap();
        let (loaded, roots) = store.load().unwrap();
        assert_eq!(roots, [saved]);
        assert_eq!(loaded.path(2), tree.path(2));
        assert_eq!(loaded.row(2).unwrap().item, tree.row(2).unwrap().item);
        assert!(loaded.row(1).is_none());
        store.forget_root(root).unwrap();
        assert!(store.load().unwrap().1.is_empty());
    }

    #[test]
    fn an_index_of_the_first_version_is_kept_and_checked_again() {
        let dir = tempfile::tempdir().unwrap();
        let (tree, root) = sample();
        let mut store = Store::open(dir.path()).unwrap();
        store.save(&tree, &[0, 1, 2]).unwrap();
        store
            .db
            .execute_batch(
                "DROP TABLE roots; DROP TABLE unreadable;
                 CREATE TABLE complete (slot INTEGER PRIMARY KEY);
                 INSERT INTO complete VALUES (0);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        drop(store);
        let (loaded, roots) = Store::open(dir.path()).unwrap().load().unwrap();
        assert_eq!(loaded.path(2), tree.path(2));
        let expected = SavedRoot {
            slot: root,
            checked: 0,
            checkpoint: None,
            unreadable: Vec::new(),
        };
        assert_eq!(roots, [expected]);
    }

    #[test]
    fn a_second_copy_does_not_share_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let first = Store::open(dir.path()).unwrap();
        assert!(Store::open(dir.path()).is_none());
        drop(first);
        assert!(Store::open(dir.path()).is_some());
    }

    #[test]
    fn damaged_and_unknown_files_are_replaced() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), "not a database".repeat(500)).unwrap();
        let mut store = Store::open(dir.path()).unwrap();
        assert!(store.load().unwrap().0.roots().is_empty());
        store.db.pragma_update(None, "user_version", 99).unwrap();
        drop(store);
        assert!(Store::open(dir.path()).unwrap().load().is_ok());
    }
}
