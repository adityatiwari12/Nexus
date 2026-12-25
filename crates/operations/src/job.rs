use std::{
    sync::{
        Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use nexus_shared_types::{
    Conflict, ConflictAction, Failure, ItemDetails, NexusError, Operation, OperationState,
    ResolveRequest,
};

/// Progress is sent at most this often.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
const MAX_REPORTED_FAILURES: usize = 50;

pub type Notify = Box<dyn Fn(&Operation) + Send + Sync>;

struct Progress {
    operation: Operation,
    /// The answer to the current conflict.
    answer: Option<(ConflictAction, bool)>,
    conflicts: u32,
    sent: Instant,
}

/// The live side of an operation: progress, questions and cancellation.
pub struct Job {
    progress: Mutex<Progress>,
    answered: Condvar,
    cancelled: AtomicBool,
    notify: Notify,
}

/// The user stopped the operation.
#[derive(Debug, PartialEq, Eq)]
pub struct Cancelled;

impl Job {
    pub fn new(operation: Operation, notify: Notify) -> Self {
        Self {
            progress: Mutex::new(Progress {
                operation,
                answer: None,
                conflicts: 0,
                sent: Instant::now(),
            }),
            answered: Condvar::new(),
            cancelled: AtomicBool::new(false),
            notify,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Progress> {
        self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn operation(&self) -> Operation {
        self.lock().operation.clone()
    }

    pub fn cancel(&self) {
        // Taking the lock avoids a wake-up between a waiter's check and wait.
        let _guard = self.lock();
        self.cancelled.store(true, Ordering::Relaxed);
        self.answered.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn check(&self) -> Result<(), Cancelled> {
        if self.is_cancelled() {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }

    /// Changes the operation and tells the interface at once.
    pub fn update(&self, change: impl FnOnce(&mut Operation)) {
        let operation = {
            let mut progress = self.lock();
            change(&mut progress.operation);
            progress.sent = Instant::now();
            progress.operation.clone()
        };
        (self.notify)(&operation);
    }

    /// Changes the operation and tells the interface if enough time passed.
    pub fn advance(&self, change: impl FnOnce(&mut Operation)) {
        let operation = {
            let mut progress = self.lock();
            change(&mut progress.operation);
            if progress.sent.elapsed() < PROGRESS_INTERVAL {
                return;
            }
            progress.sent = Instant::now();
            progress.operation.clone()
        };
        (self.notify)(&operation);
    }

    pub fn fail(&self, name: String, error: NexusError) {
        self.advance(|operation| {
            operation.failed += 1;
            if operation.failures.len() < MAX_REPORTED_FAILURES {
                operation.failures.push(Failure { name, error });
            }
        });
    }

    /// Asks the user and waits. Returns the action and whether it also answers
    /// later conflicts.
    pub fn ask(
        &self,
        name: String,
        incoming: ItemDetails,
        existing: ItemDetails,
    ) -> Result<(ConflictAction, bool), Cancelled> {
        self.update_progress(|progress| {
            progress.answer = None;
            progress.conflicts += 1;
            progress.operation.state = OperationState::AwaitingDecision;
            progress.operation.conflict = Some(Conflict {
                id: progress.conflicts,
                name,
                incoming,
                existing,
            });
        });
        let answer = {
            let mut progress = self
                .answered
                .wait_while(self.lock(), |progress| {
                    progress.answer.is_none() && !self.is_cancelled()
                })
                .unwrap_or_else(PoisonError::into_inner);
            progress.answer.take()
        };
        self.update(|operation| {
            operation.state = OperationState::Running;
            operation.conflict = None;
        });
        self.check()?;
        answer.ok_or(Cancelled)
    }

    fn update_progress(&self, change: impl FnOnce(&mut Progress)) {
        let operation = {
            let mut progress = self.lock();
            change(&mut progress);
            progress.operation.clone()
        };
        (self.notify)(&operation);
    }

    /// Returns false if the question was already answered or is another one.
    pub fn resolve(&self, request: &ResolveRequest) -> bool {
        let mut progress = self.lock();
        let current = progress.operation.conflict.as_ref().map(|c| c.id);
        if current != Some(request.conflict_id) || progress.answer.is_some() {
            return false;
        }
        progress.answer = Some((request.action, request.apply_to_all));
        self.answered.notify_all();
        true
    }
}
