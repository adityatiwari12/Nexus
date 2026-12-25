use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use nexus_extract::{Extractor, Failure, Format, MAX_FILE, MAX_TEXT};
use nexus_filesystem::is_cloud_only;
use nexus_index::{Document, Index};
use nexus_platform_win::{lower_thread_priority, on_battery, verbatim};
use nexus_shared_types::{ContentState, ContentStatus, UnreadCounts};
use tantivy::IndexWriter;

use crate::{
    Shared,
    ledger::{Entry, Key, Ledger, Outcome, key},
    lock,
    texts::Texts,
};

const FOLDER: &str = "content";
/// `FILE_FLAG_OPEN_NO_RECALL`: never downloads a file that is stored online.
const NO_RECALL: u32 = 0x0010_0000;
const TIMEOUT: Duration = Duration::from_secs(20);
/// How often changes to the index of names are looked at.
const TICK: Duration = Duration::from_secs(1);
const MIN_SYNC_GAP: Duration = Duration::from_secs(2);
const COMMIT_AFTER: Duration = Duration::from_secs(5);
const COMMIT_COUNT: usize = 500;
const POWER_CHECK: Duration = Duration::from_secs(20);
/// Files in use by other programs are tried again after this long.
const RETRY: Duration = Duration::from_secs(10 * 60);
const PURGE_GAP: Duration = Duration::from_secs(10 * 60);
/// Bounds the space on disk. Newer documents come first.
const MAX_TOTAL_TEXT: u64 = 2 * 1024 * 1024 * 1024;

pub enum Message {
    Enable(bool),
    /// Reads every document again.
    Rebuild,
    Stop,
}

struct Open {
    ledger: Ledger,
    texts: Texts,
    writer: Option<IndexWriter>,
    /// Only one running Nexus writes the index.
    _lock: File,
}

pub struct Worker {
    shared: Arc<Shared>,
    index: Arc<Index>,
    folder: PathBuf,
    extractor: Extractor,
    receiver: Receiver<Message>,
    open: Option<Open>,
    /// Last first.
    pending: Vec<Document>,
    /// Read, but not saved yet.
    batch: Vec<(Key, Option<Entry>)>,
    batch_since: Option<Instant>,
    retry: HashMap<Key, Instant>,
    seen: Option<u32>,
    next_sync: Instant,
    places: Vec<String>,
    purge_at: Option<Instant>,
    battery: bool,
    power_check: Instant,
    full: bool,
}

/// The state on disk is all there is: the folder exists exactly while the
/// user wants this.
pub fn is_enabled(data: &Path) -> bool {
    data.join(FOLDER).is_dir()
}

impl Worker {
    pub fn new(
        shared: Arc<Shared>,
        index: Arc<Index>,
        data: &Path,
        program: PathBuf,
        argument: &'static str,
        receiver: Receiver<Message>,
    ) -> Self {
        let now = Instant::now();
        Self {
            shared,
            index,
            folder: data.join(FOLDER),
            extractor: Extractor::new(program, argument, TIMEOUT).in_background(),
            receiver,
            open: None,
            pending: Vec::new(),
            batch: Vec::new(),
            batch_since: None,
            retry: HashMap::new(),
            seen: None,
            next_sync: now,
            places: Vec::new(),
            purge_at: None,
            battery: false,
            power_check: now,
            full: false,
        }
    }

    pub fn run(mut self) {
        lower_thread_priority();
        if self.folder.is_dir() {
            self.open();
        }
        self.publish();
        loop {
            let wait = if self.open.is_none() {
                Duration::from_secs(3600)
            } else if self.can_work() && !self.pending.is_empty() {
                Duration::ZERO
            } else {
                TICK
            };
            match self.receiver.recv_timeout(wait) {
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Message::Enable(true)) => self.enable(),
                Ok(Message::Enable(false)) => self.disable(),
                Ok(Message::Rebuild) => {
                    self.disable();
                    self.enable();
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.open.is_some() && self.step().is_err() {
                // The index is damaged or the disk is full. What was read
                // can always be read again.
                self.close();
                lock(&self.shared.status).state = ContentState::Unavailable;
                self.announce();
            }
        }
        let _ = self.commit();
    }

    // Turning it on and off

    fn open(&mut self) {
        let opened = self.try_open().or_else(|error| {
            // In use by another running Nexus: leave it alone.
            if error.kind() == io::ErrorKind::ResourceBusy {
                return Err(error);
            }
            fs::remove_dir_all(&self.folder)?;
            self.try_open()
        });
        self.seen = None;
        self.next_sync = Instant::now();
        if let Ok(open) = opened {
            *lock(&self.shared.texts) = Some(open.texts.clone());
            self.open = Some(open);
        } else {
            lock(&self.shared.status).state = ContentState::Unavailable;
        }
    }

    fn try_open(&self) -> io::Result<Open> {
        fs::create_dir_all(&self.folder)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(self.folder.join("lock"))
            .map_err(|_| io::ErrorKind::ResourceBusy)?;
        let mut open = Open {
            ledger: Ledger::open(&self.folder).map_err(io::Error::other)?,
            texts: Texts::open(&self.folder.join("texts")).map_err(io::Error::other)?,
            writer: None,
            _lock: lock,
        };
        // Its own lock is left behind after a crash, but ours is not.
        open.writer = Some(open.texts.writer().map_err(io::Error::other)?);
        Ok(open)
    }

    fn close(&mut self) {
        *lock(&self.shared.texts) = None;
        self.extractor.rest();
        self.open = None;
        self.pending.clear();
        self.batch.clear();
        self.batch_since = None;
        self.retry.clear();
        self.purge_at = None;
        self.full = false;
    }

    fn enable(&mut self) {
        if self.open.is_none() {
            self.open();
        }
        self.publish();
    }

    /// Forgets everything that was read.
    fn disable(&mut self) {
        self.close();
        // A search may still hold a file for a moment.
        for _ in 0..20 {
            match fs::remove_dir_all(&self.folder) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    std::thread::sleep(Duration::from_millis(100));
                }
                _ => break,
            }
        }
        *lock(&self.shared.status) = ContentStatus::default();
        self.publish();
    }

    // Working

    fn can_work(&self) -> bool {
        !self.battery && !self.full && !self.index.status().paused
    }

    fn step(&mut self) -> io::Result<()> {
        let now = Instant::now();
        if self.power_check <= now {
            self.power_check = now + POWER_CHECK;
            let battery = on_battery();
            if battery != self.battery {
                self.battery = battery;
                self.publish();
            }
        }
        let status = self.index.status();
        if status.loaded && self.next_sync <= now && self.seen != Some(status.generation) {
            self.seen = Some(status.generation);
            self.sync()?;
            self.next_sync = Instant::now() + (now.elapsed() * 20).max(MIN_SYNC_GAP);
        }
        if self.can_work()
            && let Some(document) = self.pending.pop()
        {
            self.read(document)?;
        }
        let due = self
            .batch_since
            .is_some_and(|since| since.elapsed() >= COMMIT_AFTER || self.pending.is_empty());
        if due || self.batch.len() >= COMMIT_COUNT {
            self.commit()?;
        }
        if self.pending.is_empty() && self.batch.is_empty() {
            self.extractor.rest();
            if self.purge_at.is_some_and(|at| at <= Instant::now()) {
                self.purge()?;
            }
            // Gives its memory back.
            if let Some(open) = &mut self.open {
                open.writer = None;
            }
        }
        Ok(())
    }

    /// Compares what was read with the documents there are now.
    fn sync(&mut self) -> io::Result<()> {
        let status = self.index.status();
        let places: Vec<String> = status
            .roots
            .iter()
            .map(|root| root.path.clone())
            .chain(status.excluded)
            .collect();
        let documents = self.index.documents(|ending| Format::of(ending).is_some());
        let Some(open) = &self.open else {
            return Ok(());
        };
        let now = Instant::now();
        self.retry.retain(|_, at| *at > now);
        let known: HashSet<Key> = documents.iter().map(key).collect();
        let gone: Vec<Key> = open
            .ledger
            .entries
            .keys()
            .filter(|key| !known.contains(key))
            .copied()
            .collect();
        let batched: HashMap<Key, Option<Entry>> = self.batch.iter().copied().collect();
        self.pending = documents
            .into_iter()
            .filter(|document| {
                let key = key(document);
                let entry = batched
                    .get(&key)
                    .copied()
                    .flatten()
                    .or_else(|| open.ledger.entries.get(&key).copied());
                !entry.is_some_and(|entry| entry.is_current(document))
                    && !self.retry.contains_key(&key)
            })
            .collect();
        self.pending
            .sort_unstable_by_key(|document| document.modified);
        self.full = open.ledger.text_size() >= MAX_TOTAL_TEXT;
        if !gone.is_empty() {
            for &key in &gone {
                self.with_writer(|texts, writer| {
                    texts.remove(writer, key);
                    Ok(())
                })?;
                self.batch.push((key, None));
            }
            self.commit()?;
            // At once if the user took a place out, otherwise some time.
            let gap = if self.places == places {
                PURGE_GAP
            } else {
                Duration::ZERO
            };
            let at = now + gap;
            self.purge_at = Some(self.purge_at.map_or(at, |planned| planned.min(at)));
        }
        self.places = places;
        self.publish();
        Ok(())
    }

    fn with_writer(
        &mut self,
        work: impl FnOnce(&Texts, &mut IndexWriter) -> tantivy::Result<()>,
    ) -> io::Result<()> {
        let Some(open) = &mut self.open else {
            return Ok(());
        };
        if open.writer.is_none() {
            open.writer = Some(open.texts.writer().map_err(io::Error::other)?);
        }
        match &mut open.writer {
            Some(writer) => work(&open.texts, writer).map_err(io::Error::other),
            None => Ok(()),
        }
    }

    fn read(&mut self, document: Document) -> io::Result<()> {
        let key = key(&document);
        let Some((text, outcome)) = self.text_of(&document) else {
            // Changed, in use or disconnected.
            self.retry.insert(key, Instant::now() + RETRY);
            return Ok(());
        };
        let entry = Entry {
            size: document.size,
            modified: document.modified,
            outcome,
            text_size: text.len() as u64,
        };
        self.with_writer(|texts, writer| {
            if text.is_empty() {
                texts.remove(writer, key);
                return Ok(());
            }
            texts.put(writer, &document, &text)
        })?;
        self.batch.push((key, Some(entry)));
        self.batch_since.get_or_insert_with(Instant::now);
        Ok(())
    }

    fn text_of(&mut self, document: &Document) -> Option<(String, Outcome)> {
        let nothing = |outcome| Some((String::new(), outcome));
        if document.size > MAX_FILE {
            return nothing(Outcome::TooLarge);
        }
        let format = Format::of(&document.extension)?;
        let path = self.index.document_path(document)?;
        let bytes = read_exactly(&path, document).ok()??;
        match self.extractor.extract(format, &bytes, MAX_TEXT) {
            Ok(found) if found.text.trim().is_empty() => nothing(Outcome::NoText),
            Ok(found) => Some((found.text, Outcome::Read)),
            Err(Failure::Encrypted) => nothing(Outcome::Encrypted),
            Err(Failure::Damaged) => nothing(Outcome::Damaged),
            Err(Failure::LimitReached) => nothing(Outcome::TooLarge),
            Err(Failure::Unavailable) => None,
        }
    }

    fn commit(&mut self) -> io::Result<()> {
        self.batch_since = None;
        if self.batch.is_empty() {
            return Ok(());
        }
        self.with_writer(|texts, writer| texts.commit(writer))?;
        let batch = std::mem::take(&mut self.batch);
        if let Some(open) = &mut self.open {
            open.ledger.record(&batch).map_err(io::Error::other)?;
        }
        {
            let mut status = lock(&self.shared.status);
            status.generation = status.generation.wrapping_add(1);
        }
        self.publish();
        Ok(())
    }

    fn purge(&mut self) -> io::Result<()> {
        self.purge_at = None;
        self.with_writer(|texts, writer| texts.purge(writer))
    }

    // Telling

    fn publish(&self) {
        let count = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);
        if let Some(open) = &self.open {
            let mut unread = UnreadCounts::default();
            for entry in open.ledger.entries.values() {
                match entry.outcome {
                    Outcome::Read => {}
                    Outcome::NoText => unread.no_text += 1,
                    Outcome::Encrypted => unread.encrypted += 1,
                    Outcome::Damaged => unread.damaged += 1,
                    Outcome::TooLarge => unread.too_large += 1,
                }
            }
            let mut status = lock(&self.shared.status);
            status.enabled = true;
            status.documents = count(open.ledger.entries.len());
            status.pending = count(self.pending.len());
            status.unread = unread;
            status.state = if self.full {
                ContentState::Full
            } else if self.pending.is_empty() {
                ContentState::Ready
            } else if self.battery {
                ContentState::Battery
            } else {
                ContentState::Reading
            };
        }
        self.announce();
    }

    fn announce(&self) {
        let status = lock(&self.shared.status).clone();
        if let Some(listener) = &*lock(&self.shared.listener) {
            listener(status);
        }
    }
}

/// The bytes of exactly the version the index of names knows, or nothing.
fn read_exactly(path: &Path, document: &Document) -> io::Result<Option<Vec<u8>>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(NO_RECALL)
        .open(verbatim(path))?;
    let is_same = |file: &File| -> io::Result<bool> {
        let live = file.metadata()?;
        Ok(live.is_file()
            && !is_cloud_only(live.file_attributes())
            && live.file_size() == document.size
            && live.last_write_time().cast_signed() == document.modified
            && live.creation_time().cast_signed() == document.created)
    };
    if !is_same(&file)? {
        return Ok(None);
    }
    let mut bytes = Vec::with_capacity(document.size as usize);
    (&file).take(document.size).read_to_end(&mut bytes)?;
    // Another program may have written in the meantime.
    Ok(is_same(&file)?.then_some(bytes))
}
