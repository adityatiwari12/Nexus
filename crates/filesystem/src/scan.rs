use std::{
    ffi::OsString,
    fs::{self, DirEntry, Metadata},
    io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use nexus_shared_types::{ErrorCode, NexusError};

const ATTRIBUTE_HIDDEN: u32 = 0x2;
const ATTRIBUTE_DIRECTORY: u32 = 0x10;
/// `OFFLINE`, `RECALL_ON_OPEN` and `RECALL_ON_DATA_ACCESS`.
const ATTRIBUTES_CLOUD_ONLY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;

/// 1601-01-01 to 1970-01-01 in 100-nanosecond intervals.
const UNIX_EPOCH_AS_FILETIME: i64 = 116_444_736_000_000_000;

/// Shared flag that asks a running enumeration to stop.
#[derive(Clone, Debug, Default)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn check(&self) -> Result<(), NexusError> {
        if self.0.load(Ordering::Relaxed) {
            return Err(NexusError::new(
                ErrorCode::Cancelled,
                "The request was cancelled.",
            ));
        }
        Ok(())
    }
}

pub fn is_directory(attributes: u32) -> bool {
    attributes & ATTRIBUTE_DIRECTORY != 0
}

pub fn is_cloud_only(attributes: u32) -> bool {
    attributes & ATTRIBUTES_CLOUD_ONLY != 0
}

/// One directory entry as the filesystem reported it.
#[derive(Debug)]
pub struct RawEntry {
    pub name: OsString,
    /// Lowercase display name, kept so that re-sorting needs no allocation.
    pub sort_name: String,
    pub extension: String,
    pub attributes: u32,
    pub link: bool,
    pub size: u64,
    pub modified_ms: Option<i64>,
    /// Raw creation time, used to notice that a name now means another item.
    pub created: u64,
}

impl RawEntry {
    pub fn is_directory(&self) -> bool {
        is_directory(self.attributes)
    }

    pub fn is_hidden(&self) -> bool {
        self.attributes & ATTRIBUTE_HIDDEN != 0
    }

    fn read(entry: &DirEntry) -> io::Result<Self> {
        // On Windows both calls reuse the enumeration record: no file is opened.
        let metadata = entry.metadata()?;
        let link = entry.file_type()?.is_symlink();
        let name = entry.file_name();
        let attributes = metadata.file_attributes();
        let extension = if is_directory(attributes) {
            String::new()
        } else {
            Path::new(&name)
                .extension()
                .map_or_else(String::new, |e| e.to_string_lossy().to_lowercase())
        };
        Ok(Self {
            sort_name: name.to_string_lossy().to_lowercase(),
            name,
            extension,
            attributes,
            link,
            size: metadata.file_size(),
            modified_ms: modified_ms(&metadata),
            created: metadata.creation_time(),
        })
    }
}

/// Some filesystems report zero when they do not record a time.
pub fn modified_ms(metadata: &Metadata) -> Option<i64> {
    let filetime = i64::try_from(metadata.last_write_time()).ok()?;
    (filetime != 0).then(|| (filetime - UNIX_EPOCH_AS_FILETIME).div_euclid(10_000))
}

#[derive(Debug)]
pub struct Snapshot {
    pub path: PathBuf,
    pub entries: Vec<RawEntry>,
    pub unreadable: u32,
}

/// Reads one directory level. Never recurses and never opens the entries.
pub fn scan(path: &Path, cancel: &CancelFlag) -> Result<Snapshot, NexusError> {
    cancel.check()?;
    let mut snapshot = Snapshot {
        path: path.to_path_buf(),
        entries: Vec::new(),
        unreadable: 0,
    };
    for entry in fs::read_dir(path).map_err(|e| NexusError::from_io(&e))? {
        cancel.check()?;
        // Enumeration itself failed, for example because the drive was removed.
        // Reporting a partial folder as complete would be misleading.
        let entry = entry.map_err(|e| NexusError::from_io(&e))?;
        match RawEntry::read(&entry) {
            Ok(entry) => snapshot.entries.push(entry),
            Err(_) => snapshot.unreadable += 1,
        }
    }
    Ok(snapshot)
}
