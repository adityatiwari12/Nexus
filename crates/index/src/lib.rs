//! Knows the names, dates and sizes of everything in the folders the user
//! made searchable. Nothing in this crate changes user files or reads their
//! contents.

#![cfg(windows)]

mod locations;
mod query;
mod storage;
mod store;
mod tree;
mod worker;

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, RwLock,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
};

use jiff::ZonedDateTime;
use nexus_filesystem::{CancelFlag, Found, ms_from_filetime};
use nexus_search::{Context, MAX_QUERY_LENGTH, Query, parse};
use nexus_shared_types::{Chip, ErrorCode, IndexStatus, NexusError, StorageReport};

pub use nexus_search::Place;
use query::Limits;
use tree::Tree;
use worker::{Message, Worker};

/// Results that can be paged. The rest are only counted.
const MAX_RESULTS: usize = 10_000;

type Listener = Box<dyn Fn(IndexStatus) + Send>;

/// What requests and the worker share.
#[derive(Default)]
struct Shared {
    tree: RwLock<Tree>,
    status: Mutex<IndexStatus>,
    listener: Mutex<Option<Listener>>,
    folders_read: AtomicU64,
}

/// A panic while holding a lock cannot leave this state unusable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Options {
    /// Where the index and the list of locations are saved.
    pub data: PathBuf,
    /// Folders that are never read, such as the one Windows is in.
    pub skipped: Vec<PathBuf>,
    /// Folders that programs are installed in. What is in them is searchable,
    /// but does not belong to the user.
    pub programs: Vec<PathBuf>,
    /// Folders the user can name in a search.
    pub places: Vec<Place>,
}

/// What the user asks of the index.
#[derive(Clone, Debug)]
pub enum Change {
    Include(PathBuf),
    Exclude(PathBuf),
    Remove(PathBuf),
    Pause,
    Resume,
    Rescan,
}

/// A file whose text could be read. It is the version the index knows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    pub file_id: u64,
    pub created: i64,
    pub size: u64,
    pub modified: i64,
    /// Lowercase, without the dot.
    pub extension: String,
    pub slot: u32,
    pub generation: u32,
}

/// A version of a file whose text has what was searched for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextMatch {
    pub file_id: u64,
    pub created: i64,
    pub size: u64,
    pub modified: i64,
}

/// Names a file for as long as it exists: its identifier and creation time.
pub type FileKey = (u64, i64);

/// What other parts of Nexus know that a name does not tell.
#[derive(Debug, Default)]
pub struct Known {
    /// Files whose text has the terms, best first.
    pub texts: Vec<TextMatch>,
    /// For each source of the query, the files that came from there.
    pub sources: Vec<HashSet<FileKey>>,
}

#[derive(Debug)]
pub struct Outcome {
    /// Best first.
    pub found: Vec<Found>,
    pub total: usize,
    /// Further matches left out because they belong to programs.
    pub tool_files: usize,
    pub chips: Vec<Chip>,
    pub terms: Vec<String>,
    pub similar: bool,
    /// Whether every folder the search is limited to is searchable.
    pub scope_covered: bool,
}

pub struct Index {
    shared: Arc<Shared>,
    sender: Sender<Message>,
    places: Vec<Place>,
    programs: Vec<PathBuf>,
    worker: Option<JoinHandle<()>>,
}

impl Index {
    /// Returns at once. The saved index loads in the background.
    pub fn open(options: Options) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        let (sender, receiver) = mpsc::channel();
        let Options {
            data,
            mut skipped,
            programs,
            places,
        } = options;
        // Saving the index must not count as a change worth saving.
        skipped.push(data.clone());
        let worker = Worker::new(Arc::clone(&shared), sender.clone(), receiver, data, skipped);
        Ok(Self {
            shared,
            sender,
            places,
            programs,
            worker: Some(
                thread::Builder::new()
                    .name("index".into())
                    .spawn(move || worker.run())?,
            ),
        })
    }

    pub fn status(&self) -> IndexStatus {
        lock(&self.shared.status).clone()
    }

    /// How many folders were read from the disk since this was opened.
    pub fn folders_read(&self) -> u64 {
        self.shared.folders_read.load(Ordering::Relaxed)
    }

    /// Files that have one of the wanted extensions and are stored on this
    /// computer.
    pub fn documents(&self, wanted: impl Fn(&str) -> bool) -> Vec<Document> {
        let tree = self.shared.tree.read();
        let tree = tree.unwrap_or_else(PoisonError::into_inner);
        let document = |(slot, record): (u32, &tree::Record)| {
            if !record.is_live()
                || record.is_directory()
                || record.link
                || record.size == 0
                || nexus_filesystem::is_cloud_only(record.attributes)
            {
                return None;
            }
            let (_, extension) = tree.lower_name(record).rsplit_once('.')?;
            wanted(extension).then(|| Document {
                file_id: record.file_id,
                created: record.created,
                size: record.size,
                modified: record.modified,
                extension: extension.to_owned(),
                slot,
                generation: record.generation,
            })
        };
        (0..).zip(tree.records()).filter_map(document).collect()
    }

    /// What takes up space in a folder, or in all searchable places. Nothing
    /// if the folder is not searchable.
    pub fn storage(&self, folder: Option<&Path>) -> Option<StorageReport> {
        let tree = self.shared.tree.read();
        storage::report(&tree.unwrap_or_else(PoisonError::into_inner), folder)
    }

    /// Documents, pictures and videos that could be equal, because they have
    /// the same size and at least `least` bytes. The largest come first. Leaves
    /// out what belongs to programs.
    pub fn same_size(&self, folder: Option<&Path>, least: u64) -> Option<Vec<Vec<Found>>> {
        let tree = self.shared.tree.read();
        let tree = tree.unwrap_or_else(PoisonError::into_inner);
        storage::same_size(&tree, &self.program_folders(&tree), folder, least)
    }

    fn program_folders(&self, tree: &Tree) -> Vec<u32> {
        self.programs
            .iter()
            .filter_map(|path| locate(tree, path))
            .collect()
    }

    /// Nothing if the file is gone or its drive is not connected.
    pub fn document_path(&self, document: &Document) -> Option<PathBuf> {
        let tree = self.shared.tree.read();
        let tree = tree.unwrap_or_else(PoisonError::into_inner);
        let known = tree.live(document.slot, document.generation)
            && !tree.offline.contains(&tree.root_of(document.slot));
        known.then(|| tree.path(document.slot))
    }

    /// Calls `listener` with every new status, starting now. Replaces the
    /// previous listener.
    pub fn listen(&self, listener: Listener) {
        listener(self.status());
        *lock(&self.shared.listener) = Some(listener);
    }

    pub fn change(&self, change: Change) -> Result<(), NexusError> {
        let (reply, answer) = mpsc::channel();
        let gone = |_| NexusError::new(ErrorCode::IoError, "Search is not running.");
        self.sender
            .send(Message::Change(change, reply))
            .map_err(|_| gone(mpsc::RecvError))?;
        answer.recv().map_err(gone)?
    }

    pub fn search(
        &self,
        text: &str,
        scope: Option<&Path>,
        cancel: &CancelFlag,
    ) -> Result<Outcome, NexusError> {
        self.search_at(text, scope, &ZonedDateTime::now(), cancel, |_| {
            Known::default()
        })
    }

    /// Also finds files by what `known` returns, if they match everything else
    /// that is searched for.
    pub fn search_with(
        &self,
        text: &str,
        scope: Option<&Path>,
        cancel: &CancelFlag,
        known: impl FnOnce(&Query) -> Known,
    ) -> Result<Outcome, NexusError> {
        self.search_at(text, scope, &ZonedDateTime::now(), cancel, known)
    }

    /// Searches as if it were `now`.
    pub fn search_at(
        &self,
        text: &str,
        scope: Option<&Path>,
        now: &ZonedDateTime,
        cancel: &CancelFlag,
        known: impl FnOnce(&Query) -> Known,
    ) -> Result<Outcome, NexusError> {
        if text.len() > MAX_QUERY_LENGTH {
            return Err(NexusError::new(
                ErrorCode::Unsupported,
                "This search is too long.",
            ));
        }
        let mut places = self.places.clone();
        for root in lock(&self.shared.status).roots.iter() {
            places.push(Place {
                name: root.name.clone(),
                path: root.path.clone(),
            });
        }
        let context = Context {
            today: now.date(),
            zone: now.time_zone().clone(),
            places: &places,
        };
        let (query, chips) = parse(text, &context);
        // Before the tree is locked, because this reads from the disk.
        let known = known(&query);

        let tree = self.shared.tree.read();
        let tree = tree.unwrap_or_else(PoisonError::into_inner);
        let scopes: Option<Vec<u32>> = scope
            .into_iter()
            .chain(query.place.as_deref().map(Path::new))
            .map(|path| locate(&tree, path))
            .collect();
        let mut outcome = Outcome {
            found: Vec::new(),
            total: 0,
            tool_files: 0,
            chips,
            terms: query.terms.clone(),
            similar: false,
            scope_covered: scopes.is_some(),
        };
        let Some(scopes) = scopes else {
            return Ok(outcome);
        };
        let programs = self.program_folders(&tree);
        let limits = Limits {
            scopes: &scopes,
            programs: &programs,
            results: MAX_RESULTS,
        };
        let matches = query::run(&tree, &query, &known, &limits, cancel)?;
        outcome.total = matches.total;
        outcome.tool_files = matches.tool_files;
        outcome.similar = matches.similar;
        let mut folders: HashMap<u32, Arc<Path>> = HashMap::new();
        outcome.found = matches
            .slots
            .into_iter()
            .map(|(slot, in_text)| Found {
                in_text,
                ..found(&tree, slot, &mut folders)
            })
            .collect();
        Ok(outcome)
    }
}

impl Drop for Index {
    /// Saves what is known. Everything else is found again at the next start.
    fn drop(&mut self) {
        let _ = self.sender.send(Message::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// `folders` keeps the paths that many items share.
fn found(tree: &Tree, slot: u32, folders: &mut HashMap<u32, Arc<Path>>) -> Found {
    let record = &tree.records()[slot as usize];
    let folder = folders
        .entry(record.parent)
        .or_insert_with(|| tree.path(record.parent).into());
    Found {
        folder: Arc::clone(folder),
        name: tree.exact_name(slot),
        attributes: record.attributes,
        link: record.link,
        size: record.size,
        modified_ms: ms_from_filetime(record.modified),
        created: record.created.cast_unsigned(),
        in_text: false,
        source: None,
        group: None,
    }
}

/// The slot of an indexed folder.
fn locate(tree: &Tree, path: &Path) -> Option<u32> {
    tree.roots().into_iter().find_map(|root| {
        let base = tree.path(root);
        if !nexus_filesystem::is_same_or_inside(path, &base) {
            return None;
        }
        let below = path.components().skip(base.components().count());
        let slot = tree.find(root, below.map(|part| part.as_os_str()))?;
        tree.get(slot)?.has_contents().then_some(slot)
    })
}
