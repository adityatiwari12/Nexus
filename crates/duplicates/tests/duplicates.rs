//! Compares real files created for each test.
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "panicking is how a test helper fails")]

use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::Path,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use nexus_duplicates::Duplicates;
use nexus_filesystem::{CancelFlag, Found, ms_from_filetime};
use nexus_shared_types::DuplicatesStatus;

fn found(folder: &Path, name: &str) -> Found {
    let live = fs::metadata(folder.join(name)).unwrap();
    Found {
        folder: Arc::from(folder),
        name: name.into(),
        attributes: live.file_attributes(),
        link: false,
        size: live.file_size(),
        modified_ms: ms_from_filetime(live.last_write_time().cast_signed()),
        created: live.creation_time(),
        in_text: false,
        source: None,
        group: None,
    }
}

fn wait(duplicates: &Duplicates) -> DuplicatesStatus {
    let (sender, receiver) = std::sync::mpsc::channel();
    duplicates.listen(Box::new(move |status| {
        let _ = sender.send(status);
    }));
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let status = receiver.recv_timeout(left).unwrap();
        if !status.running {
            return status;
        }
    }
}

fn names(duplicates: &Duplicates) -> Vec<(Option<u32>, String)> {
    let files = duplicates.files(&CancelFlag::default()).unwrap();
    let mut names: Vec<_> = files
        .into_iter()
        .map(|found| (found.group, found.name.into_string().unwrap()))
        .collect();
    names.sort();
    names
}

#[test]
fn only_files_with_the_same_content_are_copies() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    // They differ only in the middle, which a quick look does not see.
    let mut content = vec![7u8; 3_000_000];
    fs::write(folder.join("a.bin"), &content).unwrap();
    fs::write(folder.join("copy of a.bin"), &content).unwrap();
    content[1_500_000] = 8;
    fs::write(folder.join("changed.bin"), &content).unwrap();
    fs::hard_link(folder.join("a.bin"), folder.join("a, again.bin")).unwrap();
    fs::write(folder.join("small.txt"), "same").unwrap();
    fs::write(folder.join("small too.txt"), "same").unwrap();
    fs::write(folder.join("gone.txt"), "same").unwrap();
    let group = |names: &[&str]| names.iter().map(|name| found(folder, name)).collect();
    let candidates = vec![
        group(&["a.bin", "changed.bin", "copy of a.bin", "a, again.bin"]),
        group(&["small.txt", "small too.txt", "gone.txt"]),
    ];
    fs::remove_file(folder.join("gone.txt")).unwrap();

    let duplicates = Duplicates::default();
    duplicates.start(None, candidates).unwrap();
    let status = wait(&duplicates);
    assert_eq!((status.groups, status.skipped), (2, 1));
    assert_eq!(status.extra_bytes, 3_000_004);
    assert_eq!(status.checked_bytes, status.total_bytes);
    assert!(!status.stopped && status.finished_ms.is_some());
    let list = [
        (Some(0), "a.bin".to_owned()),
        (Some(0), "copy of a.bin".to_owned()),
        (Some(1), "small too.txt".to_owned()),
        (Some(1), "small.txt".to_owned()),
    ];
    assert_eq!(names(&duplicates), list);

    // A file that changed is no longer known to be a copy.
    fs::write(folder.join("small.txt"), "diff").unwrap();
    assert_eq!(names(&duplicates), list[..2]);
    fs::remove_file(folder.join("a.bin")).unwrap();
    assert!(names(&duplicates).is_empty());
}

#[test]
fn stops_when_asked_and_starts_again() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path();
    let content = vec![1u8; 40_000_000];
    for name in ["a", "b", "c", "d"] {
        fs::write(folder.join(name), &content).unwrap();
    }
    let candidates = || {
        vec![
            ["a", "b", "c", "d"]
                .iter()
                .map(|name| found(folder, name))
                .collect(),
        ]
    };
    let duplicates = Duplicates::default();
    duplicates.start(None, candidates()).unwrap();
    duplicates.stop();
    let started = Instant::now();
    assert!(wait(&duplicates).stopped);
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(names(&duplicates).is_empty());

    duplicates
        .start(Some("C:\\x".into()), candidates())
        .unwrap();
    let status = wait(&duplicates);
    assert_eq!((status.groups, status.stopped), (1, false));
    assert_eq!(status.folder.as_deref(), Some("C:\\x"));
    thread::yield_now();
}
