//! Knows where downloads came from, and files them away by rules of the user.
//!
//! Nothing is followed until the user turns it on. Files are only ever moved
//! inside the downloads folder, through the same journal as every other
//! operation, and never over another file.
#![cfg(windows)]

mod browser;
mod evidence;
pub mod host;
mod rules;
mod store;
mod worker;

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
};

use nexus_filesystem::{Found, ms_from_filetime};
use nexus_index::FileKey;
use nexus_operations::Operations;
use nexus_shared_types::{
    DownloadRule, DownloadsChange, DownloadsStatus, ErrorCode, KnownFolderKind, NexusError,
    Proposal, RulePreview, SourceCount,
};

pub use browser::Link;
use store::{Record, Settings, State as FileState, Store};
use worker::{LAST_REPORT, Message, Worker};

const MAX_PROPOSALS: usize = 200;
const MAX_EXAMPLES: usize = 20;

type Listener = Box<dyn Fn(DownloadsStatus) + Send + Sync>;

#[derive(Default)]
struct State {
    settings: Settings,
    store: Option<Store>,
    problem: Option<String>,
    generation: u32,
}

struct Shared {
    data: PathBuf,
    operations: Option<Arc<Operations>>,
    link: Link,
    state: Mutex<State>,
    listener: Mutex<Option<Listener>>,
}

/// A panic while holding a lock cannot leave this state unusable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn proposal(record: &Record, folder: String) -> Proposal {
    Proposal {
        id: record.id,
        name: record.name().to_owned(),
        source: record.file_source(),
        folder,
        note: record.note.clone(),
    }
}

impl Shared {
    fn records(&self) -> PathBuf {
        self.data.join("downloads")
    }

    fn root(&self, settings: &Settings) -> Option<PathBuf> {
        settings.folder.clone().or_else(|| {
            nexus_platform_win::known_folders()
                .into_iter()
                .find(|folder| folder.kind == KnownFolderKind::Downloads)
                .map(|folder| folder.path.into())
        })
    }

    /// Refuses folders whose files are certainly not just downloads.
    fn check_folder(&self, text: &str) -> Result<PathBuf, NexusError> {
        let path = nexus_filesystem::parse_user_path(text)?;
        let refuse = |message| Err(NexusError::new(ErrorCode::Unsupported, message));
        let metadata = fs::metadata(nexus_platform_win::verbatim(&path));
        let metadata = metadata.map_err(|e| NexusError::from_io(&e))?;
        if !metadata.is_dir() || path.to_str().is_none() {
            return refuse("Choose a folder.");
        }
        let windows = std::env::var_os("SystemRoot").map(PathBuf::from);
        let system = windows.is_some_and(|w| nexus_filesystem::is_same_or_inside(&path, &w));
        if path.parent().is_none() || system {
            return refuse("Choose the folder your browser saves downloads in.");
        }
        Ok(path)
    }

    fn status(&self) -> DownloadsStatus {
        let state = lock(&self.state);
        let mut counts: HashMap<Option<&str>, u32> = HashMap::new();
        let mut waiting: Vec<&Record> = Vec::new();
        let mut total = 0;
        for record in state.store.iter().flat_map(|store| store.records.values()) {
            if record.is_present() {
                *counts.entry(record.source.as_deref()).or_default() += 1;
                total += 1;
                if record.state == FileState::Waiting {
                    waiting.push(record);
                }
            }
        }
        let mut sources: Vec<SourceCount> = counts
            .into_iter()
            .map(|(label, files)| SourceCount {
                label: label.map(str::to_owned),
                files,
            })
            .collect();
        sources.sort_by(|a, b| {
            let order = |s: &SourceCount| (s.label.is_none(), Reverse(s.files));
            order(a).cmp(&order(b)).then_with(|| a.label.cmp(&b.label))
        });
        waiting.sort_by_key(|record| record.id);
        let connected = self.link.is_connected();
        DownloadsStatus {
            enabled: state.settings.enabled,
            folder: self
                .root(&state.settings)
                .map(|folder| folder.display().to_string()),
            problem: state.problem.clone(),
            total,
            sources,
            proposals: waiting
                .iter()
                .take(MAX_PROPOSALS)
                .map(|record| proposal(record, record.folder.clone()))
                .collect(),
            waiting: waiting.len() as u32,
            rules: state.settings.rules.clone(),
            browsers: self.link.status(),
            extension_folder: connected.then(|| self.link.extension().display().to_string()),
            last_report_ms: state.store.as_ref().and_then(|s| s.fact(LAST_REPORT)),
            generation: state.generation,
        }
    }

    fn announce(&self) {
        {
            let mut state = lock(&self.state);
            state.generation = state.generation.wrapping_add(1);
        }
        if let Some(listener) = &*lock(&self.listener) {
            listener(self.status());
        }
    }
}

pub struct Downloads {
    shared: Arc<Shared>,
    sender: Sender<Message>,
    worker: Option<JoinHandle<()>>,
}

impl Downloads {
    /// Returns at once. Without `operations`, files are never moved.
    pub fn open(data: &Path, operations: Option<Arc<Operations>>, link: Link) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            data: data.to_owned(),
            operations,
            link,
            state: Mutex::new(State {
                settings: Settings::load(data),
                ..State::default()
            }),
            listener: Mutex::new(None),
        });
        let (sender, receiver) = mpsc::channel();
        let worker = Worker::new(Arc::clone(&shared), sender.clone(), receiver);
        Ok(Self {
            shared,
            sender,
            worker: Some(
                thread::Builder::new()
                    .name("downloads".into())
                    .spawn(move || worker.run())?,
            ),
        })
    }

    pub fn status(&self) -> DownloadsStatus {
        self.shared.status()
    }

    /// Calls `listener` with every new status, starting now. Replaces the
    /// previous listener.
    pub fn listen(&self, listener: Listener) {
        listener(self.status());
        *lock(&self.shared.listener) = Some(listener);
    }

    pub fn change(&self, change: DownloadsChange) -> Result<(), NexusError> {
        self.ask(|reply| Message::Change(change, reply))
    }

    /// Records where the user says files came from.
    pub fn assign(&self, paths: Vec<PathBuf>, source: Option<String>) -> Result<(), NexusError> {
        self.ask(|reply| Message::Assign(paths, source, reply))
    }

    fn ask(&self, message: impl FnOnce(worker::Reply) -> Message) -> Result<(), NexusError> {
        let gone = || NexusError::new(ErrorCode::IoError, "Nexus can’t follow downloads.");
        let (reply, answer) = mpsc::channel();
        self.sender.send(message(reply)).map_err(|_| gone())?;
        answer.recv().map_err(|_| gone())?
    }

    /// Followed files, newest first. An empty source stands for unknown.
    pub fn files(&self, source: Option<&str>) -> Vec<Found> {
        let state = lock(&self.shared.state);
        let records = state.store.iter().flat_map(|store| store.records.values());
        let mut records: Vec<&Record> = records
            .filter(|record| record.is_present())
            .filter(|record| {
                source.is_none_or(|wanted| record.source.as_deref().unwrap_or_default() == wanted)
            })
            .collect();
        records.sort_by_key(|record| Reverse((record.modified, record.id)));
        let mut folders: HashMap<&Path, Arc<Path>> = HashMap::new();
        records
            .into_iter()
            .filter_map(|record| {
                let path = Path::new(&record.path);
                let folder = path.parent()?;
                Some(Found {
                    folder: Arc::clone(folders.entry(folder).or_insert_with(|| folder.into())),
                    name: path.file_name()?.to_owned(),
                    attributes: record.attributes,
                    link: false,
                    size: record.size,
                    modified_ms: ms_from_filetime(record.modified),
                    created: record.key.1.cast_unsigned(),
                    in_text: false,
                    source: record.file_source(),
                    group: None,
                })
            })
            .collect()
    }

    /// Files known to be from a source, wherever they are now.
    pub fn files_from(&self, source: &str) -> HashSet<FileKey> {
        let state = lock(&self.shared.state);
        let records = state.store.iter().flat_map(|store| store.records.values());
        records
            .filter(|record| {
                let known = record.source.as_deref();
                known.is_some_and(|known| known.eq_ignore_ascii_case(source))
            })
            .map(|record| record.key)
            .collect()
    }

    /// What a rule would do now, whether or not it is saved. Moves nothing.
    pub fn preview(&self, rule: DownloadRule) -> Result<RulePreview, NexusError> {
        let mut rule = rules::check(rule)?;
        rule.enabled = true;
        let state = lock(&self.shared.state);
        let mut rules = state.settings.rules.clone();
        rules::save(&mut rules, rule.clone())?;
        let id = if rule.id == 0 {
            rules.last().map_or(0, |rule| rule.id)
        } else {
            rule.id
        };
        let root = self.shared.root(&state.settings).unwrap_or_default();
        let found = worker::matches(&rules, id, state.store.as_ref(), &root);
        Ok(RulePreview {
            matches: found.len() as u32,
            examples: found
                .iter()
                .take(MAX_EXAMPLES)
                .map(|(record, folders)| proposal(record, folders.join("\\")))
                .collect(),
        })
    }
}

impl Drop for Downloads {
    fn drop(&mut self) {
        let _ = self.sender.send(Message::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
