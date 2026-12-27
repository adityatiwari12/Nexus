//! What had to be made is kept on disk, within a limit.

use std::{
    fs, io,
    os::windows::ffi::OsStrExt,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OptionalExtension, params};

use crate::File;

/// Changes when kept files would no longer be understood.
const VERSION: i64 = 1;
const SCHEMA: &str = "
CREATE TABLE kept (
    -- A hash: the names of files are not kept.
    key BLOB PRIMARY KEY,
    bytes BLOB NOT NULL,
    -- Seconds since the Unix epoch.
    used INTEGER NOT NULL
);
CREATE INDEX kept_used ON kept (used);
";
/// Reading does not need to be recorded more exactly.
const USE_INTERVAL: i64 = 60 * 60;

pub type Key = [u8; 32];

/// What is kept about a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Image(u32),
    Duration,
}

pub fn key(file: &File, part: Part) -> Key {
    let mut hasher = blake3::Hasher::new();
    for unit in file.path.as_os_str().encode_wide() {
        hasher.update(&unit.to_le_bytes());
    }
    // No path contains this, so nothing after it can be part of one.
    hasher.update(&[0, 0]);
    hasher.update(&file.size.to_le_bytes());
    hasher.update(&file.modified_ms.unwrap_or(i64::MIN).to_le_bytes());
    let part = match part {
        Part::Image(size) => size,
        Part::Duration => 0,
    };
    hasher.update(&part.to_le_bytes());
    *hasher.finalize().as_bytes()
}

pub struct Cache {
    database: Connection,
    /// Bytes of everything kept. Counted when something is first added, because
    /// that takes longer than finding the images of a whole screen.
    total: Option<u64>,
    limit: u64,
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_secs().cast_signed())
}

fn connect(path: &Path) -> rusqlite::Result<Connection> {
    let database = Connection::open(path)?;
    // It can all be made again, so a crash may cost the latest additions.
    database.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = OFF;")?;
    let version: i64 = database.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    match version {
        VERSION => {}
        0 => database.execute_batch(&format!(
            "BEGIN; {SCHEMA} PRAGMA user_version = {VERSION}; COMMIT;"
        ))?,
        _ => return Err(rusqlite::Error::InvalidQuery),
    }
    Ok(database)
}

fn remove(path: &Path) -> io::Result<()> {
    for suffix in ["", "-wal", "-shm"] {
        let mut file = path.as_os_str().to_owned();
        file.push(suffix);
        match fs::remove_file(file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

impl Cache {
    /// Starts over if the kept file can't be used.
    pub fn open(path: &Path, limit: u64) -> Option<Self> {
        let database = connect(path)
            .or_else(|_| {
                remove(path).map_err(|_| rusqlite::Error::InvalidQuery)?;
                connect(path)
            })
            .ok()?;
        Some(Self {
            database,
            total: None,
            limit,
        })
    }

    fn count(&self) -> rusqlite::Result<u64> {
        let sum = "SELECT TOTAL(LENGTH(bytes)) FROM kept";
        let total: f64 = self.database.query_row(sum, [], |row| row.get(0))?;
        Ok(total as u64)
    }

    pub fn get(&self, key: &Key) -> Option<Vec<u8>> {
        self.get_at(key, now())
    }

    fn get_at(&self, key: &Key, now: i64) -> Option<Vec<u8>> {
        let mut find = self
            .database
            .prepare_cached("SELECT bytes, used FROM kept WHERE key = ?1")
            .ok()?;
        let (bytes, used): (Vec<u8>, i64) = find
            .query_row([key], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()
            .ok()??;
        if (now - used).abs() > USE_INTERVAL {
            // Only decides what is removed first.
            let _ = self.database.execute(
                "UPDATE kept SET used = ?2 WHERE key = ?1",
                params![key, now],
            );
        }
        Some(bytes)
    }

    /// Failing to keep something only means making it again.
    pub fn put(&mut self, key: &Key, bytes: &[u8]) {
        let _ = self.put_at(key, bytes, now());
    }

    fn put_at(&mut self, key: &Key, bytes: &[u8], now: i64) -> rusqlite::Result<()> {
        let added = self.database.execute(
            "INSERT OR IGNORE INTO kept (key, bytes, used) VALUES (?1, ?2, ?3)",
            params![key, bytes, now],
        )?;
        if added == 0 {
            return Ok(());
        }
        let total = match self.total {
            Some(before) => before + bytes.len() as u64,
            None => self.count()?,
        };
        self.total = Some(total);
        if total <= self.limit {
            return Ok(());
        }
        // Some room to spare, so that this does not happen every time.
        let enough = total - self.limit / 10 * 9;
        let mut freed = 0;
        let mut chosen = Vec::new();
        {
            let mut oldest = self
                .database
                .prepare_cached("SELECT rowid, LENGTH(bytes) FROM kept ORDER BY used, rowid")?;
            let mut rows = oldest.query([])?;
            while freed < enough
                && let Some(row) = rows.next()?
            {
                chosen.push(row.get::<_, i64>(0)?);
                freed += row.get::<_, i64>(1)?.cast_unsigned();
            }
        }
        let transaction = self.database.transaction()?;
        for row in chosen {
            transaction
                .prepare_cached("DELETE FROM kept WHERE rowid = ?1")?
                .execute([row])?;
        }
        transaction.commit()?;
        self.total = Some(total.saturating_sub(freed));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64, modified: i64) -> File {
        File {
            path: name.into(),
            size,
            modified_ms: Some(modified),
        }
    }

    #[test]
    fn a_changed_file_is_another_one() {
        let first = key(&file(r"C:\a.jpg", 1, 1), Part::Image(96));
        for other in [
            key(&file(r"C:\a.jpg", 2, 1), Part::Image(96)),
            key(&file(r"C:\a.jpg", 1, 2), Part::Image(96)),
            key(&file(r"C:\b.jpg", 1, 1), Part::Image(96)),
            key(&file(r"C:\a.jpg", 1, 1), Part::Image(256)),
            key(&file(r"C:\a.jpg", 1, 1), Part::Duration),
        ] {
            assert_ne!(first, other);
        }
    }

    #[test]
    fn keeps_what_was_used_last_within_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("thumbnails.db");
        let mut cache = Cache::open(&path, 1000).unwrap();
        let key = |number: u8| [number; 32];
        for number in 0..10 {
            cache
                .put_at(&key(number), &[number; 100], number.into())
                .unwrap();
        }
        assert_eq!(cache.total, Some(1000));
        // Used again much later than the others.
        assert!(cache.get_at(&key(0), 100_000).is_some());
        cache.put_at(&key(10), &[10; 100], 100_000).unwrap();
        assert_eq!(cache.total, Some(900));
        drop(cache);

        let cache = Cache::open(&path, 1000).unwrap();
        let kept: Vec<u8> = (0..=10)
            .filter(|&number| cache.get(&key(number)).is_some())
            .collect();
        assert_eq!(kept, [0, 3, 4, 5, 6, 7, 8, 9, 10]);
    }

    #[test]
    fn the_limit_covers_what_an_earlier_run_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("thumbnails.db");
        let mut cache = Cache::open(&path, 1000).unwrap();
        cache.put_at(&[1; 32], &[1; 950], 1).unwrap();
        drop(cache);
        let mut cache = Cache::open(&path, 1000).unwrap();
        cache.put_at(&[2; 32], &[2; 100], 2).unwrap();
        assert_eq!(cache.total, Some(100));
        assert!(cache.get_at(&[1; 32], 2).is_none());
        assert!(cache.get_at(&[2; 32], 2).is_some());
    }

    #[test]
    fn starts_over_when_the_file_is_damaged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("thumbnails.db");
        fs::write(&path, vec![7; 10_000]).unwrap();
        let mut cache = Cache::open(&path, 1000).unwrap();
        cache.put(&[1; 32], b"x");
        assert_eq!(cache.get(&[1; 32]).unwrap(), b"x");
    }
}
