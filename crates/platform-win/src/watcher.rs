#![expect(unsafe_code, reason = "Windows change notification API")]

use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io,
    mem::offset_of,
    os::windows::{
        ffi::OsStringExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
};

use windows::Win32::{
    Foundation::{HANDLE, WAIT_OBJECT_0},
    Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
        FILE_NOTIFY_CHANGE_ATTRIBUTES, FILE_NOTIFY_CHANGE_CREATION, FILE_NOTIFY_CHANGE_DIR_NAME,
        FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
        FILE_NOTIFY_INFORMATION, ReadDirectoryChangesW,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects},
    },
};

use crate::verbatim;

/// In 4-byte units, because records are aligned to 4 bytes. 64 KB in all, the
/// most that every filesystem accepts.
const BUFFER_UNITS: usize = 16 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum WatchEvent {
    /// Something directly inside these folders changed. Paths are relative to
    /// the watched folder; an empty path is the folder itself.
    Changed(Vec<PathBuf>),
    /// Changes came faster than they could be reported, so any may be missing.
    Lost,
    /// Watching stopped, for example because the drive was removed.
    Ended,
}

/// Reports changes in a folder until it is dropped.
pub struct Watcher {
    stop: OwnedHandle,
    thread: Option<JoinHandle<()>>,
}

fn event() -> io::Result<OwnedHandle> {
    // SAFETY: creates an unnamed manual-reset event; no pointers are passed.
    let handle =
        unsafe { CreateEventW(None, true, false, None) }.map_err(|_| io::Error::last_os_error())?;
    // SAFETY: the handle is new, valid and owned by nothing else.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

impl Watcher {
    /// Changes are recorded from the moment this returns, with `deep` also
    /// those anywhere below the folder. `notify` runs on a thread of its own.
    pub fn new(
        path: &Path,
        deep: bool,
        mut notify: impl FnMut(WatchEvent) + Send + 'static,
    ) -> io::Result<Self> {
        let folder = OpenOptions::new()
            .access_mode(FILE_LIST_DIRECTORY.0)
            .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED).0)
            .open(verbatim(path))?;
        let stop = event()?;
        let stopped = stop.try_clone()?;
        let mut request = Request::new(folder, deep)?;
        request.start()?;
        let thread = thread::Builder::new()
            .name("watcher".into())
            .spawn(move || {
                while let Some(result) = request.wait(&stopped) {
                    let event = match result {
                        Ok(0) => WatchEvent::Lost,
                        Ok(length) => WatchEvent::Changed(folders(&request.buffer, length)),
                        Err(_) => WatchEvent::Ended,
                    };
                    let ended = event == WatchEvent::Ended;
                    // Windows keeps recording while the event is handled.
                    let next = if ended { Ok(()) } else { request.start() };
                    notify(event);
                    if ended {
                        return;
                    }
                    if next.is_err() {
                        notify(WatchEvent::Ended);
                        return;
                    }
                }
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: the event handle is open for as long as `self` exists.
        let _ = unsafe { SetEvent(HANDLE(self.stop.as_raw_handle())) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// One outstanding request. Windows writes to `buffer` and `overlapped` until
/// it completes, so both stay in place on the heap and `drop` waits for it.
struct Request {
    folder: File,
    deep: bool,
    done: OwnedHandle,
    buffer: Box<[u32]>,
    overlapped: Box<OVERLAPPED>,
    pending: bool,
}

// SAFETY: the raw handles and pointers inside `OVERLAPPED` refer only to the
// other fields, which move to the new thread together with it.
unsafe impl Send for Request {}

impl Request {
    fn new(folder: File, deep: bool) -> io::Result<Self> {
        Ok(Self {
            folder,
            deep,
            done: event()?,
            buffer: vec![0; BUFFER_UNITS].into(),
            overlapped: Box::default(),
            pending: false,
        })
    }

    fn folder(&self) -> HANDLE {
        HANDLE(self.folder.as_raw_handle())
    }

    fn start(&mut self) -> io::Result<()> {
        *self.overlapped = OVERLAPPED {
            hEvent: HANDLE(self.done.as_raw_handle()),
            ..Default::default()
        };
        // SAFETY: the buffer and `overlapped` are heap allocations that live
        // until the request has completed; see `drop`.
        unsafe {
            ReadDirectoryChangesW(
                self.folder(),
                self.buffer.as_mut_ptr().cast(),
                (BUFFER_UNITS * size_of::<u32>()) as u32,
                self.deep,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_ATTRIBUTES
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_CREATION,
                None,
                Some(&raw mut *self.overlapped),
                None,
            )
        }
        .map_err(|_| io::Error::last_os_error())?;
        self.pending = true;
        Ok(())
    }

    /// The bytes received, or `None` when asked to stop.
    fn wait(&mut self, stop: &OwnedHandle) -> Option<io::Result<usize>> {
        let handles = [stop, &self.done].map(|handle| HANDLE(handle.as_raw_handle()));
        // SAFETY: both handles stay open for the whole call.
        let signalled = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        if signalled == WAIT_OBJECT_0 {
            return None;
        }
        Some(self.finish())
    }

    fn finish(&mut self) -> io::Result<usize> {
        let mut length = 0;
        // SAFETY: `overlapped` belongs to a request started on this handle.
        let result = unsafe {
            GetOverlappedResult(
                self.folder(),
                &raw const *self.overlapped,
                &mut length,
                true,
            )
        }
        .map_err(|_| io::Error::last_os_error());
        self.pending = false;
        result.map(|()| length as usize)
    }
}

impl Drop for Request {
    fn drop(&mut self) {
        if self.pending {
            // SAFETY: cancels only the request described by `overlapped`.
            // Whether or not that succeeds, `finish` waits for its end.
            let _ = unsafe { CancelIoEx(self.folder(), Some(&raw const *self.overlapped)) };
            let _ = self.finish();
        }
    }
}

/// The folders that contain the changed items, each once.
fn folders(buffer: &[u32], length: usize) -> Vec<PathBuf> {
    const NAME: usize = offset_of!(FILE_NOTIFY_INFORMATION, FileName);
    let base = buffer.as_ptr().cast::<u8>();
    let length = length.min(size_of_val(buffer));
    let mut found: Vec<PathBuf> = Vec::new();
    let mut offset = 0;
    while offset + NAME <= length {
        // SAFETY: the three fields before the name lie inside the initialised
        // buffer, and Windows aligns records to 4 bytes, like the buffer.
        let (next, name_length) = unsafe {
            let record = base.add(offset).cast::<FILE_NOTIFY_INFORMATION>();
            (
                (&raw const (*record).NextEntryOffset).read(),
                (&raw const (*record).FileNameLength).read(),
            )
        };
        let units = name_length as usize / 2;
        if offset + NAME + units * 2 > length {
            break;
        }
        // SAFETY: the name consists of UTF-16 units and was just checked to
        // end inside the buffer.
        let name =
            unsafe { std::slice::from_raw_parts(base.add(offset + NAME).cast::<u16>(), units) };
        let end = name.iter().rposition(|&unit| unit == 0x5c).unwrap_or(0);
        let folder = PathBuf::from(OsString::from_wide(&name[..end]));
        if found.last() != Some(&folder) && !found.contains(&folder) {
            found.push(folder);
        }
        if next == 0 {
            break;
        }
        offset += next as usize;
    }
    found
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::mpsc::{self, Receiver},
        time::{Duration, Instant},
    };

    use super::*;

    fn watch(path: &Path) -> (Watcher, Receiver<WatchEvent>) {
        let (sender, receiver) = mpsc::channel();
        let watcher = Watcher::new(path, true, move |event| {
            let _ = sender.send(event);
        });
        (watcher.unwrap(), receiver)
    }

    fn wait_for(events: &Receiver<WatchEvent>, folder: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while let Ok(event) = events.recv_timeout(deadline - Instant::now()) {
            if matches!(&event, WatchEvent::Changed(paths) if paths.contains(&folder.into())) {
                return;
            }
        }
        panic!("no change was reported in {folder:?}");
    }

    #[test]
    fn reports_the_folder_of_every_kind_of_change() {
        let dir = tempfile::tempdir().unwrap();
        let deep = dir.path().join("a").join("ü 😀");
        fs::create_dir_all(&deep).unwrap();
        let (_watcher, events) = watch(dir.path());
        fs::write(deep.join("file"), "1").unwrap();
        wait_for(&events, "a\\ü 😀");
        fs::rename(deep.join("file"), dir.path().join("file")).unwrap();
        wait_for(&events, "");
        fs::remove_dir(&deep).unwrap();
        wait_for(&events, "a");
    }

    #[test]
    fn changes_made_while_an_event_is_handled_are_not_missed() {
        let dir = tempfile::tempdir().unwrap();
        let (sender, events) = mpsc::channel();
        let _watcher = Watcher::new(dir.path(), true, move |event| {
            thread::sleep(Duration::from_millis(50));
            let _ = sender.send(event);
        })
        .unwrap();
        for i in 0..20 {
            fs::create_dir(dir.path().join(i.to_string())).unwrap();
            fs::write(dir.path().join(i.to_string()).join("x"), "").unwrap();
        }
        let mut seen = std::collections::HashSet::new();
        while seen.len() < 21 {
            match events.recv_timeout(Duration::from_secs(5)).unwrap() {
                WatchEvent::Changed(paths) => seen.extend(paths),
                event => panic!("{event:?}"),
            }
        }
    }

    #[test]
    fn a_shallow_watcher_ignores_what_is_below() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/b")).unwrap();
        let (sender, events) = mpsc::channel();
        let _watcher = Watcher::new(dir.path(), false, move |event| {
            let _ = sender.send(event);
        })
        .unwrap();
        fs::write(dir.path().join("a/b/deep"), "").unwrap();
        fs::write(dir.path().join("here"), "").unwrap();
        let WatchEvent::Changed(paths) = events.recv_timeout(Duration::from_secs(5)).unwrap()
        else {
            panic!("nothing was reported");
        };
        assert_eq!(paths, [PathBuf::new()]);
    }

    #[test]
    fn overflow_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let (sender, events) = mpsc::channel();
        let _watcher = Watcher::new(dir.path(), true, move |event| {
            if sender.send(event).is_ok() {
                thread::sleep(Duration::from_millis(700));
            }
        })
        .unwrap();
        for i in 0..1500 {
            fs::write(dir.path().join(format!("{i} {}", "x".repeat(150))), "").unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        while events.recv_timeout(deadline - Instant::now()).unwrap() != WatchEvent::Lost {}
    }

    #[test]
    fn stops_promptly_and_releases_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (watcher, _events) = watch(dir.path());
        let started = Instant::now();
        drop(watcher);
        assert!(started.elapsed() < Duration::from_secs(1));
        dir.close().unwrap();
    }
}
