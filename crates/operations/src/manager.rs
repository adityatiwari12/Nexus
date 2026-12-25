use std::{
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Component, Path, PathBuf, Prefix},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread,
    time::Duration,
};

use nexus_filesystem::{Target, validate_name};
use nexus_shared_types::{
    ConflictAction, ErrorCode, NexusError, Operation, OperationEvent, OperationKind,
    OperationState, ResolveRequest,
};

use crate::{
    bin::RecycleBin,
    execute::{Item, Run, Work, display_name},
    job::Job,
    journal::{Journal, now_ms},
};

const MAX_HISTORY: u32 = 100;

type Listener = Box<dyn Fn(OperationEvent) + Send + Sync>;
type Queue = mpsc::Sender<(Arc<Job>, Work)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferMode {
    Copy,
    Move,
}

struct Shared {
    journal: Mutex<Journal>,
    bin: Box<dyn RecycleBin>,
    active: Mutex<HashMap<i64, Arc<Job>>>,
    idle: Condvar,
    listener: Mutex<Option<Listener>>,
}

/// Runs file operations and remembers them.
///
/// Copies and moves run one after another, so that they do not compete for the
/// disk. Everything else has a queue of its own and never waits for a copy.
pub struct Operations {
    shared: Arc<Shared>,
    transfers: Queue,
    others: Queue,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn journal_error(_: rusqlite::Error) -> NexusError {
    NexusError::new(
        ErrorCode::IoError,
        "Nexus can’t use its operation history, so it can’t change files.",
    )
}

impl From<Target> for Item {
    fn from(target: Target) -> Self {
        Self {
            path: target.path,
            created: Some(target.created),
        }
    }
}

impl Operations {
    /// `folder` holds the journal and must be private to the user.
    pub fn open(folder: &Path, bin: Box<dyn RecycleBin>) -> Result<Self, NexusError> {
        let shared = Arc::new(Shared {
            journal: Mutex::new(Journal::open(folder).map_err(journal_error)?),
            bin,
            active: Mutex::default(),
            idle: Condvar::new(),
            listener: Mutex::new(None),
        });
        Ok(Self {
            transfers: start_queue("nexus-transfer", &shared)?,
            others: start_queue("nexus-operation", &shared)?,
            shared,
        })
    }

    /// Replaces the receiver of events and sends it what is running now.
    pub fn listen(&self, listener: Listener) {
        *lock(&self.shared.listener) = Some(listener);
        let running: Vec<_> = lock(&self.shared.active)
            .values()
            .map(|job| job.operation())
            .collect();
        for operation in running {
            self.shared.send(changed(&operation));
        }
    }

    pub fn transfer(
        &self,
        mode: TransferMode,
        sources: Vec<PathBuf>,
        folder: PathBuf,
        allow_hydration: bool,
    ) -> Result<i64, NexusError> {
        // Sources can come from any program that uses the clipboard.
        if !sources.iter().all(|path| is_plain(path)) {
            return Err(NexusError::new(
                ErrorCode::InvalidPath,
                "The clipboard contains an item that is not an ordinary file.",
            ));
        }
        let kind = match mode {
            TransferMode::Copy => OperationKind::Copy,
            TransferMode::Move => OperationKind::Move,
        };
        let destination = Some(display_name(&folder));
        let job = self.begin(kind, &sources, destination)?;
        let items = sources
            .into_iter()
            .map(|path| Item {
                path,
                created: None,
            })
            .collect();
        let work = Work::Transfer {
            mode,
            folder,
            items,
            allow_hydration,
            conflicts: None,
        };
        enqueue(&self.transfers, job, work)
    }

    /// Moves items at once, on the calling thread, and never asks: if a name
    /// is taken, the item gets a numbered one. Tells for each item where it
    /// is now, or why it was not moved.
    pub fn file_away(
        &self,
        targets: Vec<Target>,
        folder: PathBuf,
    ) -> Result<Vec<Result<PathBuf, NexusError>>, NexusError> {
        let paths = paths(&targets);
        let job = self.begin(OperationKind::Move, &paths, Some(display_name(&folder)))?;
        let work = Work::Transfer {
            mode: TransferMode::Move,
            folder,
            items: targets.into_iter().map(Item::from).collect(),
            allow_hydration: false,
            conflicts: Some(ConflictAction::KeepBoth),
        };
        let operation = self.shared.run(&job, work);
        let done = lock(&self.shared.journal).done_items(operation.id);
        let mut moved: HashMap<PathBuf, PathBuf> = done
            .unwrap_or_default()
            .into_iter()
            .filter_map(|item| Some((item.source, item.effect.target?)))
            .collect();
        let explain = |path: &Path| {
            let name = display_name(path);
            let failure = operation.failures.iter().find(|f| f.name == name);
            failure.map_or_else(
                || NexusError::new(ErrorCode::StaleEntry, "It was not moved."),
                |failure| failure.error.clone(),
            )
        };
        Ok(paths
            .iter()
            .map(|path| moved.remove(path).ok_or_else(|| explain(path)))
            .collect())
    }

    pub fn delete(&self, targets: Vec<Target>, permanent: bool) -> Result<i64, NexusError> {
        let kind = if permanent {
            OperationKind::Delete
        } else {
            OperationKind::Recycle
        };
        let job = self.begin(kind, &paths(&targets), None)?;
        let items = targets.into_iter().map(Item::from).collect();
        let work = if permanent {
            Work::Delete(items)
        } else {
            Work::Recycle(items)
        };
        enqueue(&self.others, job, work)
    }

    /// Renames at once, on the calling thread.
    pub fn rename(&self, target: Target, name: String) -> Result<Operation, NexusError> {
        validate_name(&name)?;
        let paths = std::slice::from_ref(&target.path);
        let job = self.begin(OperationKind::Rename, paths, Some(name.clone()))?;
        let item = target.into();
        self.now(&job, Work::Rename { item, name })
    }

    /// Creates a folder with a free default name, on the calling thread. The
    /// result carries the name that was used.
    pub fn create_folder(&self, folder: PathBuf) -> Result<Operation, NexusError> {
        let paths = [folder.join("New folder")];
        let job = self.begin(OperationKind::CreateFolder, &paths, None)?;
        self.now(&job, Work::CreateFolder(folder))
    }

    pub fn undo(&self, id: i64) -> Result<i64, NexusError> {
        let (original, items) = {
            let journal = lock(&self.shared.journal);
            let missing = |_| {
                NexusError::new(
                    ErrorCode::NotFound,
                    "This operation is no longer in the history.",
                )
            };
            let original = journal.operation(id).map_err(missing)?;
            (original, journal.done_items(id).map_err(missing)?)
        };
        if !original.can_undo {
            return Err(NexusError::new(
                ErrorCode::Unsupported,
                "This can’t be undone.",
            ));
        }
        let now_at: Vec<PathBuf> = items
            .into_iter()
            .map(|item| item.effect.target.unwrap_or(item.source))
            .collect();
        let job = self.begin(OperationKind::Undo, &now_at, None)?;
        let queue = match original.kind {
            OperationKind::Copy | OperationKind::Move => &self.transfers,
            _ => &self.others,
        };
        enqueue(queue, job, Work::Undo(original.kind, id))
    }

    pub fn cancel(&self, id: i64) {
        if let Some(job) = lock(&self.shared.active).get(&id) {
            job.cancel();
        }
    }

    pub fn resolve(&self, request: &ResolveRequest) -> Result<(), NexusError> {
        let job = lock(&self.shared.active)
            .get(&request.operation_id)
            .cloned();
        if job.is_some_and(|job| job.resolve(request)) {
            return Ok(());
        }
        Err(NexusError::new(
            ErrorCode::StaleEntry,
            "This question was already answered.",
        ))
    }

    pub fn history(&self) -> Result<Vec<Operation>, NexusError> {
        lock(&self.shared.journal)
            .history(MAX_HISTORY)
            .map_err(journal_error)
    }

    pub fn clear_history(&self) -> Result<(), NexusError> {
        lock(&self.shared.journal).clear().map_err(journal_error)
    }

    pub fn is_busy(&self) -> bool {
        !lock(&self.shared.active).is_empty()
    }

    /// Tells the interface that closing has to wait for the user.
    pub fn announce_close_request(&self) {
        self.shared.send(OperationEvent::CloseRequested);
    }

    /// Cancels everything and waits until files are in a consistent state.
    /// Returns false if something did not stop in time.
    pub fn stop(&self, timeout: Duration) -> bool {
        let active = lock(&self.shared.active);
        for job in active.values() {
            job.cancel();
        }
        let (active, _) = self
            .shared
            .idle
            .wait_timeout_while(active, timeout, |active| !active.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        active.is_empty()
    }

    /// Records the intent and makes the operation visible.
    fn begin(
        &self,
        kind: OperationKind,
        sources: &[PathBuf],
        destination: Option<String>,
    ) -> Result<Arc<Job>, NexusError> {
        let first = sources.first().ok_or_else(|| {
            NexusError::new(ErrorCode::Unsupported, "There is nothing to work on.")
        })?;
        let mut operation = Operation {
            id: 0,
            kind,
            state: OperationState::Queued,
            name: display_name(first),
            destination,
            total_items: u32::try_from(sources.len()).unwrap_or(u32::MAX),
            done_items: 0,
            skipped: 0,
            total_bytes: 0,
            done_bytes: 0,
            conflict: None,
            failed: 0,
            failures: Vec::new(),
            can_undo: false,
            started_ms: now_ms(),
            finished_ms: None,
        };
        operation.id = lock(&self.shared.journal)
            .begin(&operation, sources)
            .map_err(journal_error)?;
        let id = operation.id;
        let shared = Arc::clone(&self.shared);
        let job = Arc::new(Job::new(
            operation,
            Box::new(move |operation| shared.send(changed(operation))),
        ));
        lock(&self.shared.active).insert(id, Arc::clone(&job));
        job.update(|_| {});
        Ok(job)
    }

    fn now(&self, job: &Arc<Job>, work: Work) -> Result<Operation, NexusError> {
        let operation = self.shared.run(job, work);
        match operation.failures.first() {
            Some(failure) => Err(failure.error.clone()),
            None => Ok(operation),
        }
    }
}

/// Whether a path names one item on a drive or share, without device
/// namespaces or steps that would have to be interpreted.
fn is_plain(path: &Path) -> bool {
    let mut components = path.components();
    let prefixed = matches!(
        components.next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::UNC(..))
    );
    prefixed
        && components.next() == Some(Component::RootDir)
        && components.all(|part| match part {
            // A colon would address an alternate data stream.
            Component::Normal(name) => !name.to_string_lossy().contains(':'),
            _ => false,
        })
        && path.file_name().is_some()
}

fn paths(targets: &[Target]) -> Vec<PathBuf> {
    targets.iter().map(|target| target.path.clone()).collect()
}

fn enqueue(queue: &Queue, job: Arc<Job>, work: Work) -> Result<i64, NexusError> {
    let id = job.operation().id;
    queue
        .send((job, work))
        .map_err(|_| NexusError::new(ErrorCode::IoError, "Nexus can’t start this operation."))?;
    Ok(id)
}

fn start_queue(name: &str, shared: &Arc<Shared>) -> Result<Queue, NexusError> {
    let (sender, receiver) = mpsc::channel::<(Arc<Job>, Work)>();
    let shared = Arc::clone(shared);
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            for (job, work) in receiver {
                shared.run(&job, work);
            }
        })
        .map_err(|e| NexusError::from_io(&e))?;
    Ok(sender)
}

fn changed(operation: &Operation) -> OperationEvent {
    OperationEvent::Changed {
        operation: Box::new(operation.clone()),
        folders: Vec::new(),
        created: Vec::new(),
    }
}

impl Shared {
    fn send(&self, event: OperationEvent) {
        if let Some(listener) = &*lock(&self.listener) {
            listener(event);
        }
    }

    /// Runs an operation to its end and records the result.
    fn run(&self, job: &Job, work: Work) -> Operation {
        let mut operation = job.operation();
        let mut run = Run {
            id: operation.id,
            job,
            journal: &self.journal,
            bin: &*self.bin,
            folders: Default::default(),
            created: Vec::new(),
            appeared: 0,
        };
        if !job.is_cancelled() {
            job.update(|operation| operation.state = OperationState::Running);
            // A defect in one operation must not end the queue for all others.
            let outcome = catch_unwind(AssertUnwindSafe(|| run.perform(work)));
            if outcome.is_err() {
                job.fail(
                    operation.name.clone(),
                    NexusError::new(ErrorCode::IoError, "Nexus stopped unexpectedly."),
                );
            }
        }
        operation = job.operation();
        operation.state = final_state(&operation, job.is_cancelled());
        operation.conflict = None;
        operation.finished_ms = Some(now_ms());
        {
            let journal = lock(&self.journal);
            // The files are already changed. If this cannot be recorded, the
            // next start reports the operation as interrupted.
            if journal.finish(&operation).is_ok() {
                operation.can_undo = journal.can_undo(operation.id).unwrap_or(false);
            }
        }
        lock(&self.active).remove(&operation.id);
        self.idle.notify_all();
        self.send(OperationEvent::Changed {
            operation: Box::new(operation.clone()),
            folders: run
                .folders
                .iter()
                .map(|folder| folder.display().to_string())
                .collect(),
            created: run.created,
        });
        operation
    }
}

fn final_state(operation: &Operation, cancelled: bool) -> OperationState {
    let all = operation.done_items + operation.skipped == operation.total_items;
    match (operation.failed, operation.done_items) {
        // A request to stop that came too late changes nothing.
        (0, 1..) if all => OperationState::Succeeded,
        _ if cancelled => OperationState::Cancelled,
        // Everything was skipped.
        (0, _) => OperationState::Cancelled,
        (_, 0) => OperationState::Failed,
        _ => OperationState::Partial,
    }
}
