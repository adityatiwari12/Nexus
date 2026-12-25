use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError, RwLockReadGuard, RwLockWriteGuard,
        atomic::Ordering,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use nexus_filesystem::{is_hidden, is_same_or_inside};
use nexus_platform_win::{
    DirectoryItem, Journal, WatchEvent, Watcher, lower_thread_priority, read_directory,
};
use nexus_shared_types::{ErrorCode, IndexRoot, NexusError, RootState, VolumeKind};

use crate::{
    Change, Shared,
    locations::Locations,
    lock,
    store::{Checkpoint, SavedRoot, Store},
    tree::{Applied, Tree},
};

const READERS: usize = 4;
/// Folders handed to the readers at once, which bounds the results waiting.
const MAX_IN_FLIGHT: usize = 32;
/// Changes are collected for this long, so that a burst is one update.
const SETTLE: Duration = Duration::from_millis(250);
/// After a busy update, rest this many times as long as it took.
const REST_FACTOR: u32 = 10;
const MAX_REST: Duration = Duration::from_secs(10);
const SAVE_INTERVAL: Duration = Duration::from_secs(1);
const SAVE_ROWS: usize = 50_000;
const STATUS_INTERVAL: Duration = Duration::from_millis(250);
const OFFLINE_CHECK: Duration = Duration::from_secs(5);
/// How often the change journal is read, where there is one. This finds what a
/// watcher missed, and keeps the next start short.
const CHECK_JOURNAL: Duration = Duration::from_secs(10 * 60);
/// Even with a journal everything is compared with the disk this often, in
/// seconds.
const FULL_CHECK: i64 = 7 * 24 * 3600;
/// How often everything is compared with the disk without a journal.
const CHECK_WATCHED: Duration = Duration::from_secs(6 * 3600);
const CHECK_UNWATCHED: Duration = Duration::from_secs(30 * 60);
/// A full check never follows another sooner than this.
const MIN_CHECK_GAP: Duration = Duration::from_secs(2);

type Reply = Sender<Result<(), NexusError>>;

pub enum Message {
    Change(Change, Reply),
    /// From the watcher with this number.
    Watch(u64, WatchEvent),
    Read(Job, io::Result<Vec<DirectoryItem>>),
    Stop,
}

/// One folder to read.
pub struct Job {
    slot: u32,
    generation: u32,
    root: u32,
    /// Changes when outstanding answers are no longer wanted.
    epoch: u64,
    path: PathBuf,
    /// Part of a check of everything below, rather than of one folder.
    deep: bool,
    /// The check of the whole root that waits for it.
    scan: Option<u64>,
}

struct Pending {
    slot: u32,
    generation: u32,
    root: u32,
    deep: bool,
    scan: Option<u64>,
}

struct Scan {
    number: u64,
    outstanding: usize,
    started: Instant,
    /// Reads every folder, not only those the journal names.
    full: bool,
    /// What the root reflects once this is done.
    checkpoint: Option<Checkpoint>,
}

struct Root {
    path: PathBuf,
    slot: u32,
    watcher: Option<(u64, Watcher)>,
    scan: Option<Scan>,
    /// Has been read completely at least once.
    complete: bool,
    /// Generations of the folders that cannot be read, by slot.
    unreadable: HashMap<u32, u32>,
    checkpoint: Option<Checkpoint>,
    /// When everything was last compared, in seconds since 1970.
    checked: i64,
    /// The next check must not rely on the journal.
    full: bool,
    offline: bool,
    items: i64,
    next_check: Instant,
}

pub struct Worker {
    shared: Arc<Shared>,
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    readers: Sender<Job>,
    data: PathBuf,
    skipped: Vec<PathBuf>,
    locations: Locations,
    store: Option<Store>,
    roots: Vec<Root>,
    epoch: u64,
    /// Numbers given to watchers and checks so far.
    numbers: u64,
    /// Removed names should also leave the saved file.
    erase: bool,
    /// Folders the watchers reported, each at most once.
    dirty: VecDeque<Pending>,
    dirty_slots: HashSet<u32>,
    dirty_since: Option<Instant>,
    dirty_after: Instant,
    checks: VecDeque<Pending>,
    in_flight: HashSet<u32>,
    unsaved: HashSet<u32>,
    save_at: Option<Instant>,
    status_at: Option<Instant>,
    /// Results could differ since the last status.
    altered: bool,
    offline_check: Instant,
}

fn read(shared: &Shared) -> RwLockReadGuard<'_, Tree> {
    shared.tree.read().unwrap_or_else(PoisonError::into_inner)
}

fn write(shared: &Shared) -> RwLockWriteGuard<'_, Tree> {
    shared.tree.write().unwrap_or_else(PoisonError::into_inner)
}

fn start_readers(answers: &Sender<Message>) -> Sender<Job> {
    let (sender, receiver) = mpsc::channel::<Job>();
    let jobs = Arc::new(Mutex::new(receiver));
    for _ in 0..READERS {
        let (jobs, answers) = (Arc::clone(&jobs), answers.clone());
        // With fewer readers everything still works, only slower.
        let _ = thread::Builder::new().name("reader".into()).spawn(move || {
            lower_thread_priority();
            loop {
                let next = lock(&jobs).recv();
                let Ok(job) = next else { return };
                // Only the location itself may be a link: the user chose it.
                let result = read_directory(&job.path, job.slot == job.root);
                if answers.send(Message::Read(job, result)).is_err() {
                    return;
                }
            }
        });
    }
    sender
}

/// Changes are reported by the drive itself only for fixed local drives.
/// Watching a removable one would keep it from being ejected.
fn can_watch(path: &Path) -> bool {
    volume_kind(path).is_some_and(|kind| matches!(kind, VolumeKind::Fixed | VolumeKind::Ram))
}

fn volume_kind(path: &Path) -> Option<VolumeKind> {
    let volumes = nexus_platform_win::volumes();
    let found = volumes
        .iter()
        .find(|volume| is_same_or_inside(path, Path::new(&volume.path)));
    found.map(|volume| volume.kind)
}

fn unix_time() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs().cast_signed())
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

impl Worker {
    pub fn new(
        shared: Arc<Shared>,
        sender: Sender<Message>,
        receiver: Receiver<Message>,
        data: PathBuf,
        skipped: Vec<PathBuf>,
    ) -> Self {
        let now = Instant::now();
        Self {
            readers: start_readers(&sender),
            shared,
            sender,
            receiver,
            data,
            skipped,
            locations: Locations::default(),
            store: None,
            roots: Vec::new(),
            epoch: 0,
            numbers: 0,
            erase: false,
            dirty: VecDeque::new(),
            dirty_slots: HashSet::new(),
            dirty_since: None,
            dirty_after: now,
            checks: VecDeque::new(),
            in_flight: HashSet::new(),
            unsaved: HashSet::new(),
            save_at: None,
            status_at: None,
            altered: false,
            offline_check: now,
        }
    }

    pub fn run(mut self) {
        self.load();
        self.publish();
        loop {
            let wait = self
                .next_deadline()
                .saturating_duration_since(Instant::now());
            match self.receiver.recv_timeout(wait) {
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(message) => self.handle(message),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.tend();
        }
        self.roots.clear();
        self.save();
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::Change(change, reply) => {
                let result = self.change(change);
                self.publish();
                let _ = reply.send(result);
            }
            Message::Watch(watcher, event) => self.on_event(watcher, event),
            Message::Read(job, result) => self.on_read(job, result),
            Message::Stop => {}
        }
    }

    /// Everything that depends on time or on work having finished.
    fn tend(&mut self) {
        let now = Instant::now();
        if self.offline_check <= now {
            self.offline_check = now + OFFLINE_CHECK;
            self.look_for_offline_roots();
            self.look_for_removed_drives();
        }
        if !self.locations.paused {
            for index in 0..self.roots.len() {
                let root = &self.roots[index];
                if root.next_check <= now && root.scan.is_none() && !root.offline {
                    self.start_check(index);
                }
            }
        }
        self.dispatch();
        if self.is_idle() && read(&self.shared).has_detached() {
            let forgotten = write(&self.shared).forget_detached();
            self.mark_unsaved(forgotten);
        }
        if self.save_at.is_some_and(|at| at <= now) || self.unsaved.len() >= SAVE_ROWS {
            self.save();
        }
        if self.erase && self.is_idle() {
            self.erase = false;
            self.save();
            if let Some(store) = &mut self.store {
                // Only the space is at stake; the rows are already gone.
                let _ = store.erase_removed();
            }
        }
        if self.status_at.is_some_and(|at| at <= now) {
            self.publish();
        }
    }

    fn next_deadline(&self) -> Instant {
        let checks = self
            .roots
            .iter()
            .filter(|root| root.scan.is_none() && !root.offline && !self.locations.paused)
            .map(|root| root.next_check);
        let offline = self
            .roots
            .iter()
            .any(|root| root.offline || (root.watcher.is_none() && !self.locations.paused))
            .then_some(self.offline_check);
        let dirty =
            (!self.dirty.is_empty() && self.in_flight.is_empty()).then_some(self.dirty_after);
        checks
            .chain(offline)
            .chain(dirty)
            .chain(self.save_at)
            .chain(self.status_at)
            .min()
            .unwrap_or_else(|| Instant::now() + CHECK_WATCHED)
    }

    fn is_idle(&self) -> bool {
        self.dirty.is_empty() && self.checks.is_empty() && self.in_flight.is_empty()
    }

    // Loading, saving and status

    fn load(&mut self) {
        self.locations = Locations::load(&self.data);
        self.store = Store::open(&self.data);
        let loaded = self.store.as_mut().map(Store::load);
        let (tree, saved) = match loaded {
            Some(Ok(loaded)) => loaded,
            Some(Err(_)) => {
                self.store = None;
                self.store = Store::reset(&self.data);
                Default::default()
            }
            None => Default::default(),
        };
        *write(&self.shared) = tree;
        self.match_roots(&saved);
        lock(&self.shared.status).loaded = true;
        self.altered = true;
    }

    /// Returns whether the saved index is now up to date.
    fn save(&mut self) -> bool {
        self.save_at = None;
        if let Some(store) = &mut self.store {
            let mut slots: Vec<u32> = self.unsaved.iter().copied().collect();
            slots.sort_unstable();
            if store.save(&read(&self.shared), &slots).is_err() {
                // The disk may be full. Search goes on, and the next start
                // compares everything with the disk anyway.
                self.save_at = Some(Instant::now() + MAX_REST);
                return false;
            }
        }
        self.unsaved.clear();
        true
    }

    fn mark_unsaved(&mut self, slots: Vec<u32>) {
        if slots.is_empty() {
            return;
        }
        self.altered = true;
        self.want_status();
        if self.store.is_some() {
            self.unsaved.extend(slots);
            self.save_at
                .get_or_insert_with(|| Instant::now() + SAVE_INTERVAL);
        }
    }

    fn want_status(&mut self) {
        self.status_at
            .get_or_insert_with(|| Instant::now() + STATUS_INTERVAL);
    }

    fn publish(&mut self) {
        self.status_at = None;
        let status = {
            let mut status = lock(&self.shared.status);
            if std::mem::take(&mut self.altered) {
                status.generation = status.generation.wrapping_add(1);
            }
            status.paused = self.locations.paused;
            status.excluded = self
                .locations
                .excluded
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            status.roots = self.roots.iter().map(|root| self.describe(root)).collect();
            status.clone()
        };
        if let Some(listener) = &*lock(&self.shared.listener) {
            listener(status);
        }
    }

    fn unreadable(&self, root: &Root) -> Vec<u32> {
        let tree = read(&self.shared);
        let live = root.unreadable.iter();
        live.filter(|&(&slot, &generation)| tree.live(slot, generation))
            .map(|(&slot, _)| slot)
            .collect()
    }

    fn describe(&self, root: &Root) -> IndexRoot {
        let unreadable = self.unreadable(root).len();
        let state = if root.offline {
            RootState::Offline
        } else if self.locations.paused {
            RootState::Paused
        } else if !root.complete {
            RootState::Scanning
        } else if root.scan.is_some() {
            RootState::Checking
        } else if unreadable > 0 {
            RootState::Partial
        } else {
            RootState::Ready
        };
        IndexRoot {
            path: root.path.display().to_string(),
            name: display_name(&root.path),
            state,
            items: u32::try_from(root.items.max(0)).unwrap_or(u32::MAX),
            unreadable: u32::try_from(unreadable).unwrap_or(u32::MAX),
            watched: root.watcher.is_some(),
        }
    }

    // Locations

    fn change(&mut self, change: Change) -> Result<(), NexusError> {
        let mut next = self.locations.clone();
        let mut erase = false;
        match change {
            Change::Include(path) => {
                self.check_new_location(&path)?;
                next.include(path)?;
            }
            Change::Exclude(path) => {
                next.exclude(path)?;
                erase = true;
            }
            Change::Remove(path) => {
                next.remove(&path);
                erase = true;
            }
            Change::Pause => next.paused = true,
            Change::Resume => next.paused = false,
            Change::Rescan => {
                let now = Instant::now();
                for root in &mut self.roots {
                    root.next_check = now;
                    root.full = true;
                }
                return Ok(());
            }
        }
        next.save(&self.data).map_err(|e| NexusError::from_io(&e))?;
        let before = std::mem::replace(&mut self.locations, next);
        self.match_roots(&[]);
        self.match_exclusions(&before.excluded);
        match (before.paused, self.locations.paused) {
            (false, true) => self.stop_all(),
            (true, false) => self.start_all(),
            _ => {}
        }
        self.erase |= erase;
        Ok(())
    }

    fn check_new_location(&self, path: &Path) -> Result<(), NexusError> {
        let refuse = |message| Err(NexusError::new(ErrorCode::Unsupported, message));
        if self
            .skipped
            .iter()
            .any(|skipped| is_same_or_inside(path, skipped))
        {
            return refuse("Nexus does not search this folder.");
        }
        match volume_kind(path) {
            None | Some(VolumeKind::Network) => {
                return refuse("Only folders on drives of this computer can be searchable.");
            }
            Some(_) => {}
        }
        read_directory(path, true)
            .map(drop)
            .map_err(|e| NexusError::from_io(&e))
    }

    /// Makes the roots match the locations the user chose.
    fn match_roots(&mut self, saved: &[SavedRoot]) {
        let known = read(&self.shared).roots();
        let mut wanted = self.locations.included.clone();
        for slot in known {
            let path = read(&self.shared).path(slot);
            if let Some(index) = wanted.iter().position(|root| *root == path) {
                let path = wanted.remove(index);
                if self.roots.iter().all(|root| root.slot != slot) {
                    let items = read(&self.shared).count_below(slot);
                    let saved = saved.iter().find(|root| root.slot == slot);
                    self.add_root(path, slot, items as i64, saved);
                }
                continue;
            }
            self.roots.retain(|root| root.slot != slot);
            let removed = write(&self.shared).remove(slot);
            if let Some(store) = &mut self.store {
                let _ = store.forget_root(slot);
            }
            self.mark_unsaved(removed);
        }
        for path in wanted {
            let slot = write(&self.shared).insert_root(path.as_os_str());
            self.mark_unsaved(vec![slot]);
            self.add_root(path, slot, 0, None);
        }
        self.note_offline();
    }

    fn add_root(&mut self, path: PathBuf, slot: u32, items: i64, saved: Option<&SavedRoot>) {
        let unreadable = {
            let tree = read(&self.shared);
            let slots = saved.into_iter().flat_map(|root| &root.unreadable);
            slots
                .filter_map(|&slot| Some((slot, tree.get(slot)?.generation)))
                .collect()
        };
        self.roots.push(Root {
            path,
            slot,
            watcher: None,
            scan: None,
            complete: saved.is_some(),
            unreadable,
            checkpoint: saved.and_then(|root| root.checkpoint),
            checked: saved.map_or(0, |root| root.checked),
            full: false,
            offline: false,
            items,
            next_check: Instant::now(),
        });
    }

    fn match_exclusions(&mut self, before: &[PathBuf]) {
        let added: Vec<PathBuf> = self
            .locations
            .excluded
            .iter()
            .filter(|path| !before.contains(path))
            .cloned()
            .collect();
        for path in added {
            let Some(slot) = crate::locate(&read(&self.shared), &path) else {
                continue;
            };
            let root = read(&self.shared).root_of(slot);
            let removed = write(&self.shared).remove(slot);
            if let Some(root) = self.roots.iter_mut().find(|r| r.slot == root) {
                root.items -= removed.len() as i64;
            }
            self.mark_unsaved(removed);
        }
        for path in before {
            if self.locations.excluded.contains(path) {
                continue;
            }
            // Reading its parent finds the folder again.
            let parent = path
                .parent()
                .and_then(|p| crate::locate(&read(&self.shared), p));
            if let Some(parent) = parent {
                self.mark_dirty(parent);
            }
        }
    }

    fn stop_all(&mut self) {
        self.epoch += 1;
        self.dirty.clear();
        self.dirty_slots.clear();
        self.checks.clear();
        self.in_flight.clear();
        for root in &mut self.roots {
            root.watcher = None;
            root.scan = None;
        }
    }

    fn start_all(&mut self) {
        let now = Instant::now();
        for root in &mut self.roots {
            root.next_check = now;
        }
    }

    // Disconnected locations

    fn note_offline(&mut self) {
        let offline = self
            .roots
            .iter()
            .filter(|r| r.offline)
            .map(|r| r.slot)
            .collect();
        write(&self.shared).offline = offline;
        self.altered = true;
        self.want_status();
    }

    fn set_offline(&mut self, slot: u32) {
        let Some(root) = self.roots.iter_mut().find(|root| root.slot == slot) else {
            return;
        };
        if root.offline {
            return;
        }
        root.offline = true;
        root.watcher = None;
        root.scan = None;
        self.checks.retain(|pending| pending.root != slot);
        let dirty_slots = &mut self.dirty_slots;
        self.dirty.retain(|pending| {
            let keep = pending.root != slot;
            if !keep {
                dirty_slots.remove(&pending.slot);
            }
            keep
        });
        self.note_offline();
    }

    fn look_for_offline_roots(&mut self) {
        let mut found = false;
        for root in self.roots.iter_mut().filter(|root| root.offline) {
            if read_directory(&root.path, true).is_ok() {
                root.offline = false;
                root.next_check = Instant::now();
                found = true;
            }
        }
        if found {
            self.note_offline();
        }
    }

    /// Watchers notice a missing drive themselves.
    fn look_for_removed_drives(&mut self) {
        let gone: Vec<u32> = self
            .roots
            .iter()
            .filter(|root| root.watcher.is_none() && !root.offline)
            .filter(|root| {
                std::fs::metadata(&root.path)
                    .is_err_and(|error| is_gone(NexusError::from_io(&error).code))
            })
            .map(|root| root.slot)
            .collect();
        for slot in gone {
            self.set_offline(slot);
        }
    }

    // Reading folders

    fn start_check(&mut self, index: usize) {
        let root = &mut self.roots[index];
        // Watching first means that no change falls between the two.
        if root.watcher.is_none() && can_watch(&root.path) {
            self.numbers += 1;
            let (number, sender) = (self.numbers, self.sender.clone());
            root.watcher = Watcher::new(&root.path, move |event| {
                let _ = sender.send(Message::Watch(number, event));
            })
            .ok()
            .map(|watcher| (number, watcher));
        }
        self.numbers += 1;
        let (slot, number) = (root.slot, Some(self.numbers));
        // Also before reading, for the same reason.
        let started = Instant::now();
        let journal = Journal::open(&root.path).ok();
        let forced = std::mem::take(&mut root.full);
        let due = !(0..FULL_CHECK).contains(&(unix_time() - root.checked));
        let changes = match (&journal, root.checkpoint) {
            (Some(journal), Some(since)) if root.complete && !forced && !due => {
                changes_since(journal, since)
            }
            _ => None,
        };
        let (changed, checkpoint) = match changes {
            Some((folders, checkpoint)) => (Some(folders), Some(checkpoint)),
            None => (None, journal.as_ref().and_then(checkpoint_now)),
        };
        root.scan = Some(Scan {
            number: self.numbers,
            // Released below, when everything to read is counted.
            outstanding: 1,
            started,
            full: changed.is_none(),
            checkpoint,
        });
        match changed {
            None => self.want_check(slot, slot, number, true),
            Some(ids) => {
                let mut folders = read(&self.shared).folders_with(slot, &ids);
                if checkpoint.is_some_and(|c| ids.contains(&c.folder_id)) {
                    folders.push(slot);
                }
                for folder in folders {
                    self.want_check(folder, slot, number, false);
                }
            }
        }
        self.finish(slot, number);
        self.want_status();
    }

    fn want_check(&mut self, slot: u32, root: u32, scan: Option<u64>, deep: bool) {
        let Some(generation) = read(&self.shared).get(slot).map(|r| r.generation) else {
            return;
        };
        if let Some(running) = self.scan(root, scan) {
            running.outstanding += 1;
        }
        self.checks.push_back(Pending {
            slot,
            generation,
            root,
            deep,
            scan,
        });
    }

    /// The running check of a root, if it is the one with this number.
    fn scan(&mut self, root: u32, number: Option<u64>) -> Option<&mut Scan> {
        let root = self.roots.iter_mut().find(|r| r.slot == root)?;
        root.scan
            .as_mut()
            .filter(|scan| Some(scan.number) == number)
    }

    fn mark_dirty(&mut self, slot: u32) {
        let (generation, root) = {
            let tree = read(&self.shared);
            let Some(record) = tree.get(slot).filter(|r| r.is_live()) else {
                return;
            };
            (record.generation, tree.root_of(slot))
        };
        if !self.dirty_slots.insert(slot) {
            return;
        }
        if self.dirty.is_empty() {
            self.dirty_after = self.dirty_after.max(Instant::now() + SETTLE);
        }
        self.dirty.push_back(Pending {
            slot,
            generation,
            root,
            deep: false,
            scan: None,
        });
    }

    fn on_event(&mut self, watcher: u64, event: WatchEvent) {
        let found = self
            .roots
            .iter_mut()
            .find(|root| root.watcher.as_ref().is_some_and(|(n, _)| *n == watcher));
        let Some(root) = found else { return };
        match event {
            WatchEvent::Changed(folders) => {
                let slot = root.slot;
                let changed: Vec<u32> = {
                    let tree = read(&self.shared);
                    // Folders that are not known are either left out, or will
                    // be read after this moment anyway.
                    folders
                        .iter()
                        .filter_map(|path| tree.find(slot, path.iter()))
                        .collect()
                };
                for slot in changed {
                    self.mark_dirty(slot);
                }
            }
            WatchEvent::Lost => {
                root.next_check = root.next_check.min(Instant::now());
                // A running check may already have passed the changed folder.
                if let Some(scan) = &root.scan {
                    root.next_check = Instant::now() + scan.started.elapsed();
                }
            }
            WatchEvent::Ended => {
                root.watcher = None;
                root.next_check = Instant::now();
            }
        }
    }

    fn dispatch(&mut self) {
        if self.dirty.is_empty()
            && let Some(since) = self.dirty_since.take()
        {
            let rest = (since.elapsed() * REST_FACTOR).clamp(SETTLE, MAX_REST);
            self.dirty_after = Instant::now() + rest;
        }
        while self.in_flight.len() < MAX_IN_FLIGHT {
            let ready = self.dirty_after <= Instant::now();
            let from_dirty = ready && !self.dirty.is_empty();
            let queue = if from_dirty {
                &mut self.dirty
            } else {
                &mut self.checks
            };
            let Some(next) = queue.pop_front() else {
                return;
            };
            // Two answers about one folder could arrive in the wrong order.
            if self.in_flight.contains(&next.slot) {
                queue.push_back(next);
                return;
            }
            if from_dirty {
                self.dirty_slots.remove(&next.slot);
                self.dirty_since.get_or_insert_with(Instant::now);
            }
            let path = {
                let tree = read(&self.shared);
                tree.live(next.slot, next.generation)
                    .then(|| tree.path(next.slot))
            };
            let Some(path) = path else {
                self.finish(next.root, next.scan);
                continue;
            };
            self.in_flight.insert(next.slot);
            let _ = self.readers.send(Job {
                slot: next.slot,
                generation: next.generation,
                root: next.root,
                epoch: self.epoch,
                path,
                deep: next.deep,
                scan: next.scan,
            });
        }
    }

    fn on_read(&mut self, job: Job, result: io::Result<Vec<DirectoryItem>>) {
        if job.epoch != self.epoch {
            return;
        }
        self.in_flight.remove(&job.slot);
        if !read(&self.shared).live(job.slot, job.generation) {
            self.finish(job.root, job.scan);
            return;
        }
        self.shared.folders_read.fetch_add(1, Ordering::Relaxed);
        let (items, unreadable) = match result {
            Ok(items) => (self.visible(&job.path, items), false),
            Err(error) => {
                let code = NexusError::from_io(&error).code;
                if code == ErrorCode::Offline || (job.slot == job.root && is_gone(code)) {
                    self.set_offline(job.root);
                    return;
                }
                if is_gone(code) {
                    let (path, parent) = {
                        let tree = read(&self.shared);
                        (tree.path(job.slot), tree.get(job.slot).map(|r| r.parent))
                    };
                    if path == job.path {
                        // Its parent knows what became of it.
                        parent.into_iter().for_each(|slot| self.mark_dirty(slot));
                    } else {
                        // A folder above was renamed in the meantime.
                        self.want_check(job.slot, job.root, job.scan, job.deep);
                    }
                    self.finish(job.root, job.scan);
                    return;
                }
                // What Windows does not show the user is not kept either.
                (Vec::new(), true)
            }
        };
        let applied = write(&self.shared).apply(job.slot, &items);
        self.absorb(&job, applied, unreadable);
    }

    fn absorb(&mut self, job: &Job, applied: Applied, unreadable: bool) {
        if let Some(root) = self.roots.iter_mut().find(|r| r.slot == job.root) {
            root.items += applied.difference;
            let before = root.unreadable.len();
            if unreadable || applied.truncated {
                root.unreadable.insert(job.slot, job.generation);
            } else {
                root.unreadable.remove(&job.slot);
            }
            if root.unreadable.len() != before {
                self.want_status();
            }
        }
        self.mark_unsaved(applied.changed);
        // Folders that were moved here are read again as well: changes just
        // before the move were reported under their old path.
        let next = if job.deep {
            applied.folders
        } else {
            applied.new_folders
        };
        for slot in next {
            self.want_check(slot, job.root, job.scan, true);
        }
        self.finish(job.root, job.scan);
    }

    /// Leaves out hidden items, and folders that are not to be searched.
    fn visible(&self, folder: &Path, items: Vec<DirectoryItem>) -> Vec<DirectoryItem> {
        let left_out = |name: &OsStr| {
            let mut out = self.skipped.iter().chain(&self.locations.excluded);
            out.any(|path| {
                path.file_name()
                    .is_some_and(|last| last.eq_ignore_ascii_case(name))
                    && is_same_or_inside(&folder.join(name), path)
            })
        };
        items
            .into_iter()
            .filter(|item| {
                !is_hidden(item.attributes)
                    && !(nexus_filesystem::is_directory(item.attributes) && left_out(&item.name))
            })
            .collect()
    }

    /// One counted folder is done; the last one completes the check.
    fn finish(&mut self, slot: u32, number: Option<u64>) {
        let Some(root) = self.roots.iter_mut().find(|r| r.slot == slot) else {
            return;
        };
        let Some(scan) = root.scan.as_mut().filter(|s| Some(s.number) == number) else {
            return;
        };
        scan.outstanding -= 1;
        if scan.outstanding > 0 {
            return;
        }
        let interval = if scan.checkpoint.is_some() {
            CHECK_JOURNAL
        } else if root.watcher.is_some() {
            CHECK_WATCHED
        } else {
            CHECK_UNWATCHED
        };
        let now = Instant::now();
        // Set while this check ran if changes were lost.
        let again = root.next_check > scan.started;
        root.next_check = if again {
            now + (scan.started.elapsed() * REST_FACTOR).max(MIN_CHECK_GAP)
        } else {
            now + interval
        };
        if scan.full {
            root.checked = unix_time();
        }
        root.checkpoint = scan.checkpoint;
        root.scan = None;
        root.complete = true;
        self.save_root(slot);
        self.publish();
    }

    /// Saves up to where the root reflects the disk, after the items that
    /// this vouches for. If that fails, the next start goes further back.
    fn save_root(&mut self, slot: u32) {
        if self.store.is_none() || !self.save() {
            return;
        }
        let Some(root) = self.roots.iter().find(|r| r.slot == slot) else {
            return;
        };
        let saved = SavedRoot {
            slot,
            checked: root.checked,
            checkpoint: root.checkpoint,
            unreadable: self.unreadable(root),
        };
        if let Some(store) = &mut self.store {
            let _ = store.save_root(&saved);
        }
    }
}

fn checkpoint_now(journal: &Journal) -> Option<Checkpoint> {
    journal.position().ok().map(|position| Checkpoint {
        volume: journal.serial,
        folder_id: journal.folder_id,
        position,
    })
}

/// Nothing if the journal cannot tell everything that changed since then.
fn changes_since(journal: &Journal, since: Checkpoint) -> Option<(HashSet<u64>, Checkpoint)> {
    if (journal.serial, journal.folder_id) != (since.volume, since.folder_id) {
        return None;
    }
    let (folders, position) = journal.changed_folders(since.position).ok()?;
    Some((folders, Checkpoint { position, ..since }))
}

fn is_gone(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::NotFound | ErrorCode::NotADirectory | ErrorCode::Offline
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_drives_are_their_letters() {
        assert_eq!(display_name(Path::new(r"D:\")), r"D:\");
        assert_eq!(display_name(Path::new(r"D:\Work")), "Work");
    }
}
