//! Runs the separate process for real.
#![cfg(windows)]

use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, UNIX_EPOCH},
};

use nexus_thumbnails::{Answer, File, Options, Thumbnails, Want};

const LONG: Duration = Duration::from_secs(20);

fn thumbnails(store: &Path, argument: &'static str, timeout: Duration) -> Thumbnails {
    Thumbnails::new(Options {
        store: store.join("thumbnails.db"),
        limit: 1 << 20,
        program: PathBuf::from(env!("CARGO_BIN_EXE_make-thumbnails")),
        argument,
        timeout,
        rest_after: Duration::from_millis(200),
    })
}

/// An uncompressed image of one color.
fn bmp(side: u32, color: [u8; 3]) -> Vec<u8> {
    let stride = (side * 3).next_multiple_of(4);
    let mut file = b"BM".to_vec();
    for number in [54 + stride * side, 0, 54, 40, side, side, 1 | 24 << 16] {
        file.extend(number.to_le_bytes());
    }
    file.resize(54, 0);
    for _ in 0..side {
        let start = file.len();
        for _ in 0..side {
            file.extend(color);
        }
        file.resize(start + stride as usize, 0);
    }
    file
}

fn file(path: &Path) -> File {
    let metadata = fs::metadata(path).expect("the file exists");
    let modified = metadata.modified().expect("NTFS keeps it");
    let modified = modified.duration_since(UNIX_EPOCH);
    File {
        path: path.to_owned(),
        size: metadata.len(),
        modified_ms: Some(modified.expect("it is new").as_millis() as i64),
    }
}

fn ask(from: &Thumbnails, sequence: u64, files: Vec<File>) -> Receiver<(u32, Answer)> {
    let (sender, receiver) = mpsc::channel();
    from.want(Want {
        pane: 0,
        sequence,
        files: (0..).zip(files).collect(),
        pixels: 90,
        answer: Box::new(move |id, answer| {
            let _ = sender.send((id, answer));
        }),
    });
    receiver
}

fn image(answer: (u32, Answer)) -> Vec<u8> {
    match answer {
        (_, Answer::Image(bytes)) => bytes,
        other => panic!("{other:?}"),
    }
}

#[test]
fn makes_and_keeps_thumbnails_without_touching_the_files() {
    let (dir, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let good = dir.path().join("Größe 写真.bmp");
    fs::write(&good, bmp(300, [0, 0, 255])).unwrap();
    let damaged = dir.path().join("damaged.jpg");
    fs::write(&damaged, "nonsense").unwrap();
    let text = dir.path().join("text.txt");
    fs::write(&text, "text").unwrap();
    let files = || vec![file(&damaged), file(&good), file(&text)];

    let first = {
        let working = thumbnails(store.path(), "--make-thumbnails", LONG);
        let answers = ask(&working, 1, files());
        let mut answers: Vec<_> = (0..3)
            .map(|_| answers.recv_timeout(LONG).unwrap())
            .collect();
        answers.sort_by_key(|(id, _)| *id);
        assert_eq!(answers.remove(2), (2, Answer::None));
        assert_eq!(answers.remove(0), (0, Answer::None));
        // The process ends when idle, and starts again when needed.
        std::thread::sleep(Duration::from_millis(600));
        fs::write(&good, bmp(310, [255, 0, 0])).unwrap();
        let changed = image(
            ask(&working, 2, vec![file(&good)])
                .recv_timeout(LONG)
                .unwrap(),
        );
        let first = image(answers.remove(0));
        assert_ne!(first, changed);
        changed
    };
    assert_eq!(first[..3], [0xff, 0xd8, 0xff]);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);

    // Kept: a program that only crashes is not needed for it.
    let broken = thumbnails(store.path(), "--crash", LONG);
    let again = ask(&broken, 1, vec![file(&good)]);
    assert_eq!(image(again.recv_timeout(LONG).unwrap()), first);
}

#[test]
fn a_file_that_hangs_or_crashes_its_reader_is_given_up_once() {
    let (dir, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let path = dir.path().join("a.bmp");
    fs::write(&path, bmp(200, [0, 255, 0])).unwrap();
    for argument in ["--hang", "--crash"] {
        let broken = thumbnails(store.path(), argument, Duration::from_millis(500));
        let started = Instant::now();
        let answer = ask(&broken, 1, vec![file(&path)]).recv_timeout(LONG);
        assert_eq!(answer.unwrap(), (0, Answer::None), "{argument}");
        assert!(started.elapsed() < Duration::from_secs(10));
        let started = Instant::now();
        let answer = ask(&broken, 2, vec![file(&path)]).recv_timeout(LONG);
        assert_eq!(answer.unwrap(), (0, Answer::None));
        assert!(started.elapsed() < Duration::from_millis(400));
    }
}

#[test]
fn a_new_request_replaces_what_was_not_started() {
    let (dir, store) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let files: Vec<File> = (0..40)
        .map(|number| {
            let path = dir.path().join(format!("{number}.bmp"));
            fs::write(&path, bmp(200, [number, 0, 0])).unwrap();
            file(&path)
        })
        .collect();
    let slow = thumbnails(store.path(), "--hang", Duration::from_millis(300));
    let old = ask(&slow, 5, files.clone());
    let new = ask(&slow, 6, Vec::new());
    let late = ask(&slow, 4, files);
    // Only what was being made is still answered; then nobody can answer.
    assert!(old.iter().count() <= 2);
    assert_eq!(new.recv_timeout(Duration::ZERO).ok(), None);
    assert_eq!(late.iter().count(), 0);
}

#[test]
fn cannot_change_files_once_it_reads_images() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("a.bmp");
    fs::write(&path, bmp(200, [1, 2, 3])).expect("writable");
    let written = std::env::temp_dir().join("nexus-make-thumbnails.txt");
    let _ = fs::remove_file(&written);
    let store = tempfile::tempdir().expect("a folder");
    let thumbnails = thumbnails(store.path(), "--write", LONG);

    let answers = ask(&thumbnails, 1, vec![file(&path)]);
    let answer = answers.recv_timeout(LONG).expect("an answer");
    assert!(matches!(answer, (0, Answer::Image(_))));
    let last = fs::read_to_string(&written).expect("it could write before");
    // The process stays for 200 ms, and tries again every millisecond.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(fs::read_to_string(&written).expect("still there"), last);
    fs::remove_file(written).expect("this test made it");
}
