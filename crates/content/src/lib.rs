//! Searches the text of documents in the folders the user made searchable.
//! Off until the user turns it on. Everything stays on this computer, and
//! turning it off deletes it.

#![cfg(windows)]

mod ledger;
mod texts;
mod worker;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
};

use nexus_index::{Index, TextMatch};
use nexus_search::Query;
use nexus_shared_types::ContentStatus;

use texts::Texts;
use worker::{Message, Worker};

/// More would not be looked at.
const MAX_RESULTS: usize = 10_000;

type Listener = Box<dyn Fn(ContentStatus) + Send>;

#[derive(Default)]
struct Shared {
    status: Mutex<ContentStatus>,
    listener: Mutex<Option<Listener>>,
    texts: Mutex<Option<Texts>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Content {
    shared: Arc<Shared>,
    sender: Sender<Message>,
    worker: Option<JoinHandle<()>>,
}

impl Content {
    /// `program` must call [`nexus_extract::serve`] when it is started with
    /// `argument`.
    pub fn open(
        data: &Path,
        index: Arc<Index>,
        program: PathBuf,
        argument: &'static str,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared::default());
        lock(&shared.status).enabled = worker::is_enabled(data);
        let (sender, receiver) = mpsc::channel();
        let worker = Worker::new(
            Arc::clone(&shared),
            index,
            data,
            program,
            argument,
            receiver,
        );
        Ok(Self {
            shared,
            sender,
            worker: Some(
                thread::Builder::new()
                    .name("content".into())
                    .spawn(move || worker.run())?,
            ),
        })
    }

    pub fn status(&self) -> ContentStatus {
        lock(&self.shared.status).clone()
    }

    /// Calls `listener` with every new status, starting now. Replaces the
    /// previous listener.
    pub fn listen(&self, listener: Listener) {
        listener(self.status());
        *lock(&self.shared.listener) = Some(listener);
    }

    /// Turning it off deletes everything that was read.
    pub fn enable(&self, enabled: bool) {
        let _ = self.sender.send(Message::Enable(enabled));
    }

    pub fn rebuild(&self) {
        let _ = self.sender.send(Message::Rebuild);
    }

    fn texts(&self) -> Option<Texts> {
        lock(&self.shared.texts).clone()
    }

    /// Documents whose text has all the terms, best first. Empty when this is
    /// turned off, or for a search without words.
    pub fn search(&self, query: &Query) -> Vec<TextMatch> {
        if query.terms.is_empty() {
            return Vec::new();
        }
        self.texts()
            .and_then(|texts| texts.search(query, MAX_RESULTS).ok())
            .unwrap_or_default()
    }

    /// The part of a file's text where the terms are, if it was read.
    pub fn excerpt(&self, path: &Path, terms: &[String]) -> Option<String> {
        let texts = self.texts()?;
        // The file as it is now. Whoever cannot open it sees nothing of it.
        let file = nexus_platform_win::file_key(path).ok()?;
        texts.excerpt(file, terms).ok()?
    }
}

impl Drop for Content {
    fn drop(&mut self) {
        let _ = self.sender.send(Message::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
