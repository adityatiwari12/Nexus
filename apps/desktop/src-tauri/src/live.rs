//! Tells the interface when a folder it shows has changed.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use nexus_platform_win::{Watcher, can_watch};

type Notify = Box<dyn Fn() + Send>;

struct Followed {
    path: PathBuf,
    /// Asked for last, by whoever shows the folder now.
    notify: Arc<Mutex<Notify>>,
    /// Missing if the folder can't be watched; it is then read on request.
    _watcher: Option<Watcher>,
}

/// The folders on screen, by the pane that shows them, with the number of the
/// latest request.
#[derive(Default)]
pub struct LiveFolders {
    panes: Mutex<HashMap<u8, (u64, Option<Followed>)>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn watch(path: &Path, notify: &Arc<Mutex<Notify>>) -> Option<Watcher> {
    let notify = Arc::clone(notify);
    can_watch(path)
        .then(|| Watcher::new(path, false, move |_| lock(&notify)()).ok())
        .flatten()
}

impl LiveFolders {
    /// Calls `notify` after every change directly in the folder, until the
    /// pane shows something else. Requests can overtake each other; one with a
    /// lower number than an earlier one is ignored.
    pub fn follow(&self, pane: u8, number: u64, path: Option<PathBuf>, notify: Notify) {
        let mut panes = lock(&self.panes);
        let (latest, followed) = panes.entry(pane).or_default();
        if number < *latest {
            return;
        }
        *latest = number;
        let Some(path) = path else {
            *followed = None;
            return;
        };
        if let Some(followed) = followed.as_ref().filter(|followed| followed.path == path) {
            *lock(&followed.notify) = notify;
            return;
        }
        let notify = Arc::new(Mutex::new(notify));
        let watcher = watch(&path, &notify);
        *followed = Some(Followed {
            path,
            notify,
            _watcher: watcher,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::mpsc::{self, Receiver},
        time::Duration,
    };

    use super::*;

    fn follow(folders: &LiveFolders, number: u64, path: &Path) -> Receiver<()> {
        let (sender, receiver) = mpsc::channel();
        let notify = move || {
            let _ = sender.send(());
        };
        folders.follow(0, number, Some(path.to_owned()), Box::new(notify));
        receiver
    }

    #[test]
    fn reports_changes_to_whoever_asked_last() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let folders = LiveFolders::default();
        let first = follow(&folders, 1, a.path());
        fs::write(a.path().join("1"), "").unwrap();
        first.recv_timeout(Duration::from_secs(5)).unwrap();

        let again = follow(&folders, 2, a.path());
        assert!(first.try_iter().count() < 10 && first.recv().is_err());
        fs::write(a.path().join("2"), "").unwrap();
        again.recv_timeout(Duration::from_secs(5)).unwrap();

        let other = follow(&folders, 4, b.path());
        let late = follow(&folders, 3, a.path());
        assert!(late.recv().is_err());
        fs::write(a.path().join("3"), "").unwrap();
        assert!(other.recv_timeout(Duration::from_millis(300)).is_err());
        folders.follow(0, 5, None, Box::new(|| ()));
        assert!(other.recv().is_err());
    }
}
