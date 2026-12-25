//! Finds files that have the same content. Reads files, and never changes one.
#![cfg(windows)]

mod compare;

use std::{
    os::windows::fs::MetadataExt,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use nexus_filesystem::{CancelFlag, Found};
use nexus_platform_win::{lower_thread_priority, verbatim};
use nexus_shared_types::{DuplicatesStatus, NexusError};

/// Copies of small files hardly take up space, and there are very many.
pub const LEAST_BYTES: u64 = 100_000;
/// The list never has more files. Groups that waste the most are kept.
const MAX_LISTED: usize = 10_000;
/// A user cannot follow more changes per second.
const STATUS_INTERVAL: Duration = Duration::from_millis(250);

type Listener = Box<dyn Fn(DuplicatesStatus) + Send>;

#[derive(Default)]
struct State {
    status: DuplicatesStatus,
    listener: Option<Listener>,
    /// Files with the same content.
    groups: Vec<Vec<Found>>,
    cancel: CancelFlag,
}

impl State {
    fn publish(&mut self) {
        self.status.generation = self.status.generation.wrapping_add(1);
        if let Some(listener) = &self.listener {
            listener(self.status.clone());
        }
    }
}

/// Compares files in the background, one request at a time.
#[derive(Default)]
pub struct Duplicates {
    state: Arc<Mutex<State>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

/// A panic while holding a lock cannot leave this state inconsistent.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn path_of(found: &Found) -> PathBuf {
    found.folder.join(&found.name)
}

fn wasted(group: &[Found]) -> u64 {
    group.iter().skip(1).map(|found| found.size).sum()
}

/// Whether the file on the disk is still the one that was compared.
fn is_unchanged(found: &Found) -> bool {
    std::fs::symlink_metadata(verbatim(&path_of(found))).is_ok_and(|live| {
        live.file_size() == found.size
            && live.creation_time() == found.created
            && nexus_filesystem::ms_from_filetime(live.last_write_time().cast_signed())
                == found.modified_ms
    })
}

impl Duplicates {
    /// Calls `listener` with every new status, starting now. Replaces the
    /// previous listener.
    pub fn listen(&self, listener: Listener) {
        let mut state = lock(&self.state);
        listener(state.status.clone());
        state.listener = Some(listener);
    }

    /// Compares files that have the same size, group by group. Forgets what
    /// was found before.
    pub fn start(
        &self,
        folder: Option<String>,
        candidates: Vec<Vec<Found>>,
    ) -> std::io::Result<()> {
        let mut worker = lock(&self.worker);
        self.stop();
        if let Some(worker) = worker.take() {
            let _ = worker.join();
        }
        let cancel = CancelFlag::default();
        {
            let mut state = lock(&self.state);
            state.cancel = cancel.clone();
            state.groups.clear();
            state.status = DuplicatesStatus {
                running: true,
                folder,
                least_bytes: LEAST_BYTES,
                total_bytes: candidates.iter().flatten().map(|found| found.size).sum(),
                generation: state.status.generation,
                ..DuplicatesStatus::default()
            };
            state.publish();
        }
        let state = Arc::clone(&self.state);
        *worker = Some(
            thread::Builder::new()
                .name("duplicates".into())
                .spawn(move || run(&state, candidates, &cancel))?,
        );
        Ok(())
    }

    /// Keeps what was found so far.
    pub fn stop(&self) {
        lock(&self.state).cancel.cancel();
    }

    /// Files with copies, the most wasteful first and copies next to each
    /// other. Leaves out what changed since it was compared.
    pub fn files(&self, cancel: &CancelFlag) -> Result<Vec<Found>, NexusError> {
        let mut groups = lock(&self.state).groups.clone();
        groups.sort_by_key(|group| std::cmp::Reverse(wasted(group)));
        let mut files = Vec::new();
        for (number, group) in (0..).zip(groups) {
            cancel.check()?;
            if files.len() >= MAX_LISTED {
                break;
            }
            let left: Vec<Found> = group.into_iter().filter(is_unchanged).collect();
            if left.len() > 1 {
                files.extend(left.into_iter().map(|found| Found {
                    group: Some(number),
                    ..found
                }));
            }
        }
        Ok(files)
    }
}

impl Drop for Duplicates {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = lock(&self.worker).take() {
            let _ = worker.join();
        }
    }
}

fn run(state: &Mutex<State>, candidates: Vec<Vec<Found>>, cancel: &CancelFlag) {
    lower_thread_priority();
    let mut published = Instant::now();
    let mut done = 0;
    for group in candidates {
        let size: u64 = group.iter().map(|found| found.size).sum();
        let result = compare::split(group, cancel, &mut |bytes| {
            if published.elapsed() < STATUS_INTERVAL {
                return;
            }
            published = Instant::now();
            let mut state = lock(state);
            state.status.checked_bytes = done + bytes.min(size);
            state.publish();
        });
        if cancel.check().is_err() {
            break;
        }
        done += size;
        let mut state = lock(state);
        state.status.checked_bytes = done;
        state.status.skipped += result.skipped;
        for group in result.groups {
            state.status.groups += 1;
            state.status.extra_bytes += wasted(&group);
            state.groups.push(group);
        }
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let mut state = lock(state);
    state.status.running = false;
    state.status.stopped = cancel.check().is_err();
    state.status.finished_ms = now.ok().and_then(|now| now.as_millis().try_into().ok());
    state.publish();
}
