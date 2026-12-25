//! Knows the names, dates and sizes of everything in the folders the user
//! made searchable. Nothing in this crate changes user files or reads their
//! contents.

#![cfg(windows)]

mod locations;
mod query;
mod store;
mod tree;
mod worker;

use std::{
    collections::HashMap,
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
use nexus_search::{Context, MAX_QUERY_LENGTH, parse};
use nexus_shared_types::{Chip, ErrorCode, IndexStatus, NexusError};

pub use nexus_search::Place;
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

#[derive(Debug)]
pub struct Outcome {
    /// Best first.
    pub found: Vec<Found>,
    pub total: usize,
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
            places,
        } = options;
        // Saving the index must not count as a change worth saving.
        skipped.push(data.clone());
        let worker = Worker::new(Arc::clone(&shared), sender.clone(), receiver, data, skipped);
        Ok(Self {
            shared,
            sender,
            places,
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
        self.search_at(text, scope, &ZonedDateTime::now(), cancel)
    }

    /// Searches as if it were `now`.
    pub fn search_at(
        &self,
        text: &str,
        scope: Option<&Path>,
        now: &ZonedDateTime,
        cancel: &CancelFlag,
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
            chips,
            terms: query.terms.clone(),
            similar: false,
            scope_covered: scopes.is_some(),
        };
        let Some(scopes) = scopes else {
            return Ok(outcome);
        };
        let matches = query::run(&tree, &query, &scopes, MAX_RESULTS, cancel)?;
        outcome.total = matches.total;
        outcome.similar = matches.similar;
        let mut folders: HashMap<u32, Arc<Path>> = HashMap::new();
        outcome.found = matches
            .slots
            .into_iter()
            .map(|slot| {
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
                }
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
