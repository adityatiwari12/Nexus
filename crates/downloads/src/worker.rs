use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, OpenOptions},
    io,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use jiff::{Timestamp, tz::TimeZone};
use nexus_filesystem::{Target, is_cloud_only, is_directory, is_hidden};
use nexus_index::FileKey;
use nexus_platform_win::{DirectoryItem, WatchEvent, Watcher, file_key, read_directory, verbatim};
use nexus_shared_types::{DownloadsChange, ErrorCode, NexusError, RuleMode};

use crate::{
    Shared,
    evidence::{How, examine, source_of},
    host::{self, Report},
    lock,
    rules::{self, Decision, Facts},
    store::{Record, Settings, State, Store},
};

/// A file counts as finished when nothing changed for this long.
const SETTLE: Duration = Duration::from_secs(3);
/// Looks at files that are still changing this often.
const LOOK: Duration = Duration::from_millis(500);
/// Several changes at once are handled together.
const GATHER: Duration = Duration::from_millis(150);
/// In case a change was missed.
const CHECK: Duration = Duration::from_secs(600);
/// While the folder can't be watched, for example because it is missing.
const RETRY: Duration = Duration::from_secs(15);
/// How long a report may be ahead of its file.
const REPORT_PATIENCE: Duration = Duration::from_secs(120);
/// `FILE_SHARE_READ | FILE_SHARE_DELETE`
const SHARE_WITHOUT_WRITING: u32 = 0x1 | 0x4;
/// Set once the files that were there before are recorded.
pub const BASELINE: &str = "baseline";
pub const LAST_REPORT: &str = "last_report_ms";

/// Endings browsers and download managers use for unfinished files.
const UNFINISHED: &[&str] = &[
    "aria2",
    "crdownload",
    "download",
    "downloading",
    "opdownload",
    "part",
    "partial",
    "tmp",
    "nexus-partial",
];

pub type Reply = Sender<Result<(), NexusError>>;

pub enum Message {
    Change(DownloadsChange, Reply),
    /// The user says where files came from.
    Assign(Vec<PathBuf>, Option<String>, Reply),
    /// Something changed, possibly below the folder and not just in it.
    Changed {
        below: bool,
    },
    /// A folder can't be watched any more, for example because it is gone.
    Unwatched,
    Stop,
}

struct Unsettled {
    size: u64,
    modified: i64,
    since: Instant,
}

pub struct Worker {
    pub shared: Arc<Shared>,
    pub sender: Sender<Message>,
    pub receiver: Receiver<Message>,
    unsettled: HashMap<FileKey, Unsettled>,
    reports: Vec<(Instant, Report)>,
    watchers: Vec<Watcher>,
    unwatched: bool,
}

fn failed(error: impl std::fmt::Display) -> NexusError {
    let _ = error;
    NexusError::new(
        ErrorCode::IoError,
        "Nexus can’t save what it knows about downloads.",
    )
}

fn is_unfinished(name: &str) -> bool {
    let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    end.is_some_and(|end| UNFINISHED.contains(&end.as_str())) || name.starts_with("~$")
}

fn is_download(item: &DirectoryItem) -> bool {
    !is_directory(item.attributes)
        && !is_hidden(item.attributes)
        && !item.link
        && item.size > 0
        && item.name.to_str().is_some_and(|name| !is_unfinished(name))
}

/// Fails while a program has the file open for writing.
fn is_released(path: &Path) -> bool {
    OpenOptions::new()
        .read(true)
        .share_mode(SHARE_WITHOUT_WRITING)
        .open(verbatim(path))
        .is_ok()
}

fn same_path(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Creates folders below `root` one by one, and refuses to pass a link.
fn prepare(root: &Path, folders: &[String]) -> Result<PathBuf, NexusError> {
    let mut path = root.to_path_buf();
    for folder in folders {
        nexus_filesystem::validate_name(folder)?;
        path.push(folder);
        match fs::create_dir(verbatim(&path)) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
                return Err(NexusError::from_io(&e));
            }
            _ => {}
        }
        let metadata =
            fs::symlink_metadata(verbatim(&path)).map_err(|e| NexusError::from_io(&e))?;
        if !metadata.is_dir() {
            return Err(NexusError::new(
                ErrorCode::Conflict,
                format!("“{folder}” is a file or a link, not a folder."),
            ));
        }
    }
    Ok(path)
}

impl Worker {
    pub fn new(shared: Arc<Shared>, sender: Sender<Message>, receiver: Receiver<Message>) -> Self {
        Self {
            shared,
            sender,
            receiver,
            unsettled: HashMap::new(),
            reports: Vec::new(),
            watchers: Vec::new(),
            unwatched: false,
        }
    }

    pub fn run(mut self) {
        self.shared.link.refresh();
        self.start();
        let mut due = Some(Instant::now());
        let mut below = true;
        loop {
            let now = Instant::now();
            let look = !self.unsettled.is_empty() || !self.reports.is_empty();
            let wait = match due {
                Some(due) => due.saturating_duration_since(now),
                None if look => LOOK,
                None if self.unwatched => RETRY,
                None => CHECK,
            };
            match self.receiver.recv_timeout(wait) {
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Message::Changed { below: more }) => {
                    below |= more;
                    due.get_or_insert(Instant::now() + GATHER);
                    continue;
                }
                Ok(Message::Unwatched) => {
                    self.unwatched = true;
                    due.get_or_insert(Instant::now() + GATHER);
                    continue;
                }
                Ok(Message::Change(change, reply)) => {
                    let _ = reply.send(self.change(change));
                    self.shared.announce();
                    due.get_or_insert(Instant::now());
                    continue;
                }
                Ok(Message::Assign(paths, source, reply)) => {
                    let _ = reply.send(self.assign(&paths, source));
                    self.shared.announce();
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {
                    below |= due.is_none() && !look;
                }
            }
            due = None;
            if self.synchronize(std::mem::take(&mut below)) {
                self.shared.announce();
            }
        }
    }

    /// Opens what is needed to follow the folder, if the user wants that.
    fn start(&mut self) {
        self.watchers.clear();
        self.unsettled.clear();
        let (enabled, root) = {
            let state = lock(&self.shared.state);
            (state.settings.enabled, self.shared.root(&state.settings))
        };
        if enabled {
            let store = Store::open(&self.shared.records());
            let inbox = host::inbox(&self.shared.data);
            let _ = fs::create_dir_all(&inbox);
            {
                let mut state = lock(&self.shared.state);
                state.problem = store.as_ref().err().map(|e| failed(e).message);
                state.store = store.ok();
            }
            self.watch_all(root);
        }
        self.shared.announce();
    }

    fn watch(&mut self, folder: &Path) {
        let sender = self.sender.clone();
        let watcher = Watcher::new(folder, true, move |event| {
            let below = |folders: &[PathBuf]| folders.iter().any(|p| !p.as_os_str().is_empty());
            let _ = sender.send(match event {
                WatchEvent::Changed(folders) => Message::Changed {
                    below: below(&folders),
                },
                WatchEvent::Lost => Message::Changed { below: true },
                WatchEvent::Ended => Message::Unwatched,
            });
        });
        match watcher {
            Ok(watcher) => self.watchers.push(watcher),
            Err(_) => self.unwatched = true,
        }
    }

    fn watch_all(&mut self, root: Option<PathBuf>) {
        self.watchers.clear();
        self.unwatched = false;
        for folder in [Some(host::inbox(&self.shared.data)), root]
            .into_iter()
            .flatten()
        {
            self.watch(&folder);
        }
    }

    /// Compares the records with the folder. Returns whether anything changed.
    fn synchronize(&mut self, below: bool) -> bool {
        let root = {
            let state = lock(&self.shared.state);
            let root = self.shared.root(&state.settings);
            let Some(root) = root.filter(|_| state.store.is_some()) else {
                return false;
            };
            root
        };
        let arrived = host::collect(&host::inbox(&self.shared.data));
        let mut changed = !arrived.is_empty();
        if let Some(last) = arrived.iter().map(|report| report.finished_ms).max() {
            let state = lock(&self.shared.state);
            if let Some(store) = &state.store {
                let _ = store.set_fact(LAST_REPORT, last);
            }
        }
        let now = Instant::now();
        self.reports.extend(arrived.into_iter().map(|r| (now, r)));

        let items = read_directory(&root, true);
        let problem = items.as_ref().err().map(|e| NexusError::from_io(e).message);
        {
            let mut state = lock(&self.shared.state);
            changed |= state.problem != problem;
            state.problem = problem;
        }
        let Ok(items) = items else {
            return changed;
        };
        if self.unwatched {
            self.watch_all(Some(root.clone()));
        }
        let items: HashMap<FileKey, DirectoryItem> = items
            .into_iter()
            .filter(is_download)
            .map(|item| ((item.file_id, item.created), item))
            .collect();
        changed |= self.follow(&root, &items, below);
        self.unsettled.retain(|key, _| items.contains_key(key));
        let fresh = self.arrivals(&root, items);
        changed |= !fresh.is_empty();
        for key in fresh {
            self.evaluate(&root, key);
        }
        self.reports
            .retain(|(since, _)| since.elapsed() < REPORT_PATIENCE);
        changed
    }

    /// Updates files that were renamed, moved, changed or deleted.
    fn follow(&self, root: &Path, items: &HashMap<FileKey, DirectoryItem>, below: bool) -> bool {
        let mut state = lock(&self.shared.state);
        let Some(store) = &mut state.store else {
            return false;
        };
        let mut updates = Vec::new();
        for record in store.records.values() {
            let mut now = record.clone();
            if let Some(item) = items.get(&record.key) {
                let path = root.join(&item.name);
                now.path = path.to_str().unwrap_or_default().to_owned();
                now.attributes = item.attributes;
                now.size = item.size;
                now.modified = item.modified;
                if record.state == State::Moved {
                    // The user undid the move. Rules don't try again.
                    now.state = State::Kept;
                }
            } else if record.is_present() {
                let path = Path::new(&record.path);
                let direct = path.parent() == Some(root);
                let gone = direct || (below && file_key(path).ok() != Some(record.key));
                if gone {
                    now.path.clear();
                    now.folder.clear();
                    now.note = None;
                    if now.state == State::Waiting {
                        now.state = State::Idle;
                    }
                }
            }
            if now != *record {
                updates.push(now);
            }
        }
        let changed = !updates.is_empty();
        let _ = store.together(|store| updates.into_iter().try_for_each(|r| store.put(r)));
        changed
    }

    /// Records new files and what browsers said about files. Returns the ones
    /// that rules have to look at.
    fn arrivals(&mut self, root: &Path, items: HashMap<FileKey, DirectoryItem>) -> Vec<FileKey> {
        let mut state = lock(&self.shared.state);
        let Some(store) = &mut state.store else {
            return Vec::new();
        };
        let baseline = store.fact(BASELINE).is_none();
        let mut fresh = Vec::new();
        let mut additions = Vec::new();
        for (key, item) in items {
            let path = root.join(&item.name);
            let (Some(text), Some(name)) = (path.to_str(), item.name.to_str()) else {
                continue;
            };
            let report = self.reports.iter().position(|(_, report)| {
                same_path(&report.path, text) && report.size.is_none_or(|size| size == item.size)
            });
            let report = report.map(|index| self.reports.swap_remove(index).1);
            let source = report
                .as_ref()
                .map(|r| source_of(r.page.as_deref(), r.host.as_deref()));
            if let Some(known) = store.records.get(&key) {
                let Some(source) = source else { continue };
                let mut record = known.clone();
                record.complete = true;
                if record.how < How::User && source.is_some() {
                    record.source = source;
                    record.how = How::Browser;
                }
                if matches!(record.state, State::Idle | State::Waiting) {
                    fresh.push(key);
                }
                additions.push(record);
                continue;
            }
            if report.is_none() && !baseline {
                let seen = self.unsettled.entry(key).or_insert(Unsettled {
                    size: item.size,
                    modified: item.modified,
                    since: Instant::now(),
                });
                if (seen.size, seen.modified) != (item.size, item.modified) {
                    *seen = Unsettled {
                        size: item.size,
                        modified: item.modified,
                        since: Instant::now(),
                    };
                }
                if seen.since.elapsed() < SETTLE
                    || (!is_cloud_only(item.attributes) && !is_released(&path))
                {
                    continue;
                }
            }
            self.unsettled.remove(&key);
            let evidence = examine(&path, name);
            let complete = source.is_some();
            let (source, how) = match source.flatten() {
                Some(source) => (Some(source), How::Browser),
                None => (evidence.source, evidence.how),
            };
            additions.push(Record {
                id: 0,
                key,
                path: text.to_owned(),
                attributes: item.attributes,
                size: item.size,
                modified: item.modified,
                source,
                how,
                complete,
                state: State::Idle,
                folder: String::new(),
                note: None,
                seen_ms: Timestamp::now().as_millisecond(),
            });
            if !baseline {
                fresh.push(key);
            }
        }
        let saved = store.together(|store| {
            additions.into_iter().try_for_each(|r| store.put(r))?;
            store.set_fact(BASELINE, 1)
        });
        if saved.is_err() {
            return Vec::new();
        }
        if baseline {
            // Shows the files that were there before.
            state.generation = state.generation.wrapping_add(1);
        }
        fresh
    }

    /// Lets the rules decide about a file, and does what they say.
    fn evaluate(&self, root: &Path, key: FileKey) {
        let (record, decision) = {
            let state = lock(&self.shared.state);
            let Some(record) = state.store.as_ref().and_then(|s| s.records.get(&key)) else {
                return;
            };
            let decision = decide(&state.settings.rules, record).1;
            (record.clone(), decision)
        };
        match decision {
            Decision::Nothing => {}
            Decision::Propose(folders, note) => {
                self.propose(record, folders.join("\\"), note.map(str::to_owned));
            }
            Decision::Move(folders) => {
                let _ = self.move_to(root, vec![record], &folders);
            }
        }
    }

    fn propose(&self, mut record: Record, folder: String, note: Option<String>) {
        record.state = State::Waiting;
        record.folder = folder;
        record.note = note;
        self.put(record);
    }

    fn put(&self, record: Record) {
        if let Some(store) = &mut lock(&self.shared.state).store {
            // The record in memory is right even if it can't be saved.
            let key = record.key;
            if store.put(record.clone()).is_err() {
                store.records.insert(key, record);
            }
        }
    }

    /// Moves files, or explains in the list of proposals why not. Returns the
    /// first problem.
    fn move_to(
        &self,
        root: &Path,
        records: Vec<Record>,
        folders: &[String],
    ) -> Result<(), NexusError> {
        // The name may belong to another file by now.
        let (same, replaced): (Vec<Record>, Vec<Record>) = records
            .into_iter()
            .partition(|record| file_key(Path::new(&record.path)).is_ok_and(|k| k == record.key));
        let targets = same.iter().map(|record| Target {
            path: PathBuf::from(&record.path),
            directory: false,
            created: record.key.1.cast_unsigned(),
        });
        let moved = match &self.shared.operations {
            _ if same.is_empty() => Ok(Vec::new()),
            Some(operations) => prepare(root, folders)
                .and_then(|folder| operations.file_away(targets.collect(), folder)),
            None => Err(NexusError::new(
                ErrorCode::IoError,
                "Nexus can’t change files at the moment.",
            )),
        };
        let moved = moved.unwrap_or_else(|error| vec![Err(error); same.len()]);
        let gone = NexusError::new(
            ErrorCode::StaleEntry,
            "The file is gone, or another one has taken its place.",
        );
        let gone = replaced
            .into_iter()
            .map(|record| (record, Err(gone.clone())));
        let mut result = Ok(());
        for (mut record, moved) in same.into_iter().zip(moved).chain(gone) {
            match moved {
                Ok(path) => {
                    record.path = path.to_str().unwrap_or_default().to_owned();
                    record.state = State::Moved;
                    record.folder.clear();
                    record.note = None;
                    self.put(record);
                }
                Err(error) => {
                    self.propose(record, folders.join("\\"), Some(error.message.clone()));
                    result = result.and(Err(error));
                }
            }
        }
        result
    }

    fn assign(&self, paths: &[PathBuf], source: Option<String>) -> Result<(), NexusError> {
        let source = source.map(|s| rules::check_source(&s)).transpose()?;
        let mut state = lock(&self.shared.state);
        let Some(store) = &mut state.store else {
            return Err(NexusError::new(
                ErrorCode::Unsupported,
                "Nexus does not follow downloads.",
            ));
        };
        let keys: Vec<FileKey> = paths.iter().filter_map(|p| file_key(p).ok()).collect();
        store
            .together(|store| {
                for key in keys {
                    let Some(record) = store.records.get(&key) else {
                        continue;
                    };
                    let mut record = record.clone();
                    record.how = if source.is_some() {
                        How::User
                    } else {
                        How::Unknown
                    };
                    record.source.clone_from(&source);
                    store.put(record)?;
                }
                Ok(())
            })
            .map_err(failed)
    }

    fn change(&mut self, change: DownloadsChange) -> Result<(), NexusError> {
        match change {
            DownloadsChange::Enable { folder } => {
                let folder = folder
                    .map(|text| self.shared.check_folder(&text))
                    .transpose()?;
                // Keeps following that one when Windows moves it.
                let usual = self.shared.root(&Settings::default());
                self.settings(|settings| {
                    settings.enabled = true;
                    settings.folder = folder.filter(|folder| Some(folder) != usual.as_ref());
                    Ok(())
                })?;
                self.forget()?;
                self.start();
            }
            DownloadsChange::Disable => {
                self.settings(|settings| {
                    settings.enabled = false;
                    Ok(())
                })?;
                self.forget()?;
                self.start();
                self.shared.link.disconnect()?;
            }
            DownloadsChange::Connect => self.shared.link.connect()?,
            DownloadsChange::Disconnect => self.shared.link.disconnect()?,
            DownloadsChange::SaveRule { rule } => {
                let rule = rules::check(rule)?;
                self.settings(|settings| rules::save(&mut settings.rules, rule))?;
            }
            DownloadsChange::DeleteRule { id } => self.settings(|settings| {
                settings.rules.retain(|rule| rule.id != id);
                Ok(())
            })?,
            DownloadsChange::RaiseRule { id } => self.settings(|settings| {
                let place = settings.rules.iter().position(|rule| rule.id == id);
                if let Some(place @ 1..) = place {
                    settings.rules.swap(place - 1, place);
                }
                Ok(())
            })?,
            DownloadsChange::Propose { rule_id } => {
                let found = {
                    let state = lock(&self.shared.state);
                    let root = self.shared.root(&state.settings).unwrap_or_default();
                    matches(&state.settings.rules, rule_id, state.store.as_ref(), &root)
                };
                for (record, folders) in found {
                    self.propose(record, folders.join("\\"), None);
                }
            }
            DownloadsChange::Accept { ids } => {
                let root = {
                    let state = lock(&self.shared.state);
                    self.shared.root(&state.settings).unwrap_or_default()
                };
                // Everything for one folder can be undone together.
                let mut groups: BTreeMap<String, Vec<Record>> = BTreeMap::new();
                for record in self.waiting(&ids) {
                    groups
                        .entry(record.folder.clone())
                        .or_default()
                        .push(record);
                }
                let mut result = Ok(());
                for (folder, records) in groups {
                    let folders: Vec<String> = folder.split('\\').map(str::to_owned).collect();
                    result = result.and(self.move_to(&root, records, &folders));
                }
                return result;
            }
            DownloadsChange::Dismiss { ids } => {
                for mut record in self.waiting(&ids) {
                    record.state = State::Kept;
                    record.folder.clear();
                    record.note = None;
                    self.put(record);
                }
            }
        }
        Ok(())
    }

    fn waiting(&self, ids: &[u32]) -> Vec<Record> {
        let state = lock(&self.shared.state);
        let records = state.store.iter().flat_map(|store| store.records.values());
        records
            .filter(|record| record.state == State::Waiting && ids.contains(&record.id))
            .cloned()
            .collect()
    }

    fn settings(
        &self,
        change: impl FnOnce(&mut Settings) -> Result<(), NexusError>,
    ) -> Result<(), NexusError> {
        let mut state = lock(&self.shared.state);
        let mut settings = state.settings.clone();
        change(&mut settings)?;
        settings.save(&self.shared.data).map_err(failed)?;
        state.settings = settings;
        Ok(())
    }

    /// Deletes everything that was learned about files.
    fn forget(&mut self) -> Result<(), NexusError> {
        self.watchers.clear();
        self.reports.clear();
        lock(&self.shared.state).store = None;
        match fs::remove_dir_all(self.shared.records()) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(failed(e)),
            _ => Ok(()),
        }
    }
}

pub fn decide<'a>(
    rules: &'a [nexus_shared_types::DownloadRule],
    record: &Record,
) -> (Option<&'a nexus_shared_types::DownloadRule>, Decision) {
    let name = record.name().to_lowercase();
    let seen = Timestamp::from_millisecond(record.seen_ms).unwrap_or_default();
    let seen = seen.to_zoned_datetime(TimeZone::system());
    let facts = Facts {
        name: &name,
        source: record.source.as_deref(),
        how: record.how,
        complete: record.complete,
        year: seen.year(),
        month: seen.month(),
    };
    rules::decide(rules, &facts)
}

/// Files directly in the downloads folder that a rule applies to, newest
/// first, and where they would go.
pub fn matches(
    rules: &[nexus_shared_types::DownloadRule],
    id: u32,
    store: Option<&Store>,
    root: &Path,
) -> Vec<(Record, Vec<String>)> {
    let records = store.into_iter().flat_map(|store| store.records.values());
    let mut found: Vec<_> = records
        .filter(|record| Path::new(&record.path).parent() == Some(root))
        .filter_map(|record| {
            let (rule, decision) = decide(rules, record);
            rule.filter(|rule| rule.id == id && rule.mode != RuleMode::Leave)?;
            match decision {
                Decision::Propose(folders, _) | Decision::Move(folders) => {
                    Some((record.clone(), folders))
                }
                Decision::Nothing => None,
            }
        })
        .collect();
    found.sort_by_key(|(record, _)| std::cmp::Reverse(record.modified));
    found
}
