//! Decides what is looked up or made next.

use std::{
    collections::{HashSet, VecDeque},
    fs,
    os::windows::fs::MetadataExt,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::{self, JoinHandle},
    time::Duration,
};

use nexus_filesystem::is_cloud_only;
use nexus_platform_win::{
    Apartment, cached_thumbnail, is_network, lower_thread_priority, verbatim,
};
use nexus_search::Kind;

use crate::{
    File,
    cache::{Cache, Key, Part, key},
    process::Maker,
    size_for,
};

/// More would only compete with the interface for the processor.
const WORKERS: usize = 2;
/// Files that could not be shown and are not tried again before they change.
const MAX_FAILED: usize = 20_000;

pub struct Options {
    /// Where made thumbnails are kept.
    pub store: PathBuf,
    /// Bytes kept at most.
    pub limit: u64,
    /// Must call [`crate::serve`] when it is started with `argument`.
    pub program: PathBuf,
    pub argument: &'static str,
    /// For one file.
    pub timeout: Duration,
    /// How long the process stays when there is nothing to do.
    pub rest_after: Duration,
}

/// What became of one wanted file.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    /// A JPEG or PNG file.
    Image(Vec<u8>),
    /// There is no thumbnail.
    None,
    /// The length of a video in milliseconds, if it says so.
    Duration(Option<u64>),
}

type Listener = Arc<dyn Fn(u32, Answer) + Send + Sync>;

/// What one part of the window shows.
pub struct Want {
    /// Which part. A new set of files replaces the earlier one.
    pub pane: u8,
    /// Requests can overtake each other; lower numbers than before are ignored.
    pub sequence: u64,
    /// Most urgent first, with numbers that `answer` gets back.
    pub files: Vec<(u32, File)>,
    /// The longest side on screen.
    pub pixels: u32,
    pub answer: Box<dyn Fn(u32, Answer) + Send + Sync>,
}

struct Pane {
    sequence: u64,
    images: VecDeque<(u32, File)>,
    /// Less urgent than any image.
    videos: VecDeque<(u32, File)>,
    size: u32,
    answer: Listener,
}

struct Job {
    id: u32,
    file: File,
    part: Part,
    answer: Listener,
}

#[derive(Default)]
struct State {
    panes: [Option<Pane>; 2],
    ended: bool,
}

impl State {
    fn next(&mut self) -> Option<Job> {
        let panes = self.panes.iter_mut().flatten();
        // The pane with the most left goes first, so that both make progress.
        let images = panes.max_by_key(|pane| pane.images.len());
        if let Some(pane) = images
            && let Some((id, file)) = pane.images.pop_front()
        {
            return Some(Job {
                id,
                file,
                part: Part::Image(pane.size),
                answer: Arc::clone(&pane.answer),
            });
        }
        self.panes.iter_mut().flatten().find_map(|pane| {
            let (id, file) = pane.videos.pop_front()?;
            Some(Job {
                id,
                file,
                part: Part::Duration,
                answer: Arc::clone(&pane.answer),
            })
        })
    }
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    cache: Mutex<Option<Cache>>,
    failed: Mutex<HashSet<Key>>,
    options: Options,
}

/// A panic while holding a lock cannot leave any of this inconsistent.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Finds or makes thumbnails of the files on screen, and of nothing else.
pub struct Thumbnails {
    shared: Arc<Shared>,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl Thumbnails {
    /// Does nothing until the first request.
    pub fn new(options: Options) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::default(),
                wake: Condvar::new(),
                cache: Mutex::new(None),
                failed: Mutex::default(),
                options,
            }),
            workers: Mutex::default(),
        }
    }

    /// Replaces what a pane waits for. What is being made is still answered.
    pub fn want(&self, want: Want) {
        let answer: Listener = want.answer.into();
        let mut images = VecDeque::new();
        let mut videos = VecDeque::new();
        for (id, file) in want.files {
            match file.kind() {
                Some(kind) => {
                    if kind == Kind::Video {
                        videos.push_back((id, file.clone()));
                    }
                    images.push_back((id, file));
                }
                None => answer(id, Answer::None),
            }
        }
        let nothing = images.is_empty();
        {
            let mut state = lock(&self.shared.state);
            let pane = &mut state.panes[usize::from(want.pane & 1)];
            if pane
                .as_ref()
                .is_some_and(|pane| want.sequence < pane.sequence)
            {
                return;
            }
            *pane = Some(Pane {
                sequence: want.sequence,
                images,
                videos,
                size: size_for(want.pixels),
                answer,
            });
        }
        if !nothing {
            self.start();
            self.shared.wake.notify_all();
        }
    }

    fn start(&self) {
        let mut workers = lock(&self.workers);
        if !workers.is_empty() {
            return;
        }
        let options = &self.shared.options;
        *lock(&self.shared.cache) = Cache::open(&options.store, options.limit);
        for _ in 0..WORKERS {
            let shared = Arc::clone(&self.shared);
            let run = move || work(&shared);
            // Without a thread, files keep their icons.
            workers.extend(thread::Builder::new().name("thumbnails".into()).spawn(run));
        }
    }
}

impl Drop for Thumbnails {
    fn drop(&mut self) {
        lock(&self.shared.state).ended = true;
        self.shared.wake.notify_all();
        for worker in lock(&self.workers).drain(..) {
            let _ = worker.join();
        }
    }
}

fn work(shared: &Shared) {
    lower_thread_priority();
    let apartment = Apartment::enter();
    let options = &shared.options;
    let mut maker = Maker::new(options.program.clone(), options.argument, options.timeout);
    while let Some(job) = wait(shared, &mut maker) {
        let found = find(shared, &apartment, &mut maker, &job);
        let answer = match (job.part, found) {
            (Part::Image(_), Some(bytes)) => Answer::Image(bytes),
            (Part::Image(_), None) => Answer::None,
            (Part::Duration, found) => Answer::Duration(
                found
                    .and_then(|bytes| bytes.as_slice().try_into().ok())
                    .map(u64::from_le_bytes),
            ),
        };
        (job.answer)(job.id, answer);
    }
}

/// The next job, or nothing when Nexus ends.
fn wait(shared: &Shared, maker: &mut Maker) -> Option<Job> {
    let mut state = lock(&shared.state);
    let mut resting = false;
    loop {
        if state.ended {
            return None;
        }
        if let Some(job) = state.next() {
            return Some(job);
        }
        if resting {
            state = shared
                .wake
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
            continue;
        }
        let (next, waited) = shared
            .wake
            .wait_timeout(state, shared.options.rest_after)
            .unwrap_or_else(PoisonError::into_inner);
        state = next;
        if waited.timed_out() {
            resting = true;
            drop(state);
            maker.rest();
            state = lock(&shared.state);
        }
    }
}

fn find(shared: &Shared, apartment: &Apartment, maker: &mut Maker, job: &Job) -> Option<Vec<u8>> {
    let Job { file, part, .. } = job;
    let key = key(file, *part);
    if lock(&shared.failed).contains(&key) {
        return None;
    }
    let kept = lock(&shared.cache)
        .as_ref()
        .and_then(|cache| cache.get(&key));
    if kept.is_some() {
        return kept;
    }
    if let Part::Image(size) = *part
        && let Ok(bytes) = cached_thumbnail(apartment, &file.path, size)
    {
        return Some(bytes);
    }
    // It may have changed, or been moved online, since it was listed.
    let metadata = fs::symlink_metadata(verbatim(&file.path)).ok()?;
    if metadata.file_size() != file.size || is_cloud_only(metadata.file_attributes()) {
        return None;
    }
    // Reading every file of a folder over the network would take it over.
    let made = if is_network(&file.path) {
        None
    } else {
        maker.make(&file.path, *part)
    };
    match &made {
        Some(bytes) => {
            if let Some(cache) = lock(&shared.cache).as_mut() {
                cache.put(&key, bytes);
            }
        }
        None => {
            let mut failed = lock(&shared.failed);
            if failed.len() >= MAX_FAILED {
                failed.clear();
            }
            failed.insert(key);
        }
    }
    made
}
