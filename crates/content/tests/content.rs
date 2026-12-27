//! Reads real documents created for each test, in the separate process.
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "panicking is how a test helper fails")]

use std::{
    fs,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use nexus_content::Content;
use nexus_filesystem::CancelFlag;
use nexus_index::{Change, Index, Known, Options};
use nexus_shared_types::ContentState;
use tempfile::TempDir;

struct Fixture {
    dir: TempDir,
    running: Option<(Content, Arc<Index>)>,
}

impl Fixture {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("files")).unwrap();
        let mut fixture = Self { dir, running: None };
        for (name, text) in files {
            fixture.write(name, text);
        }
        fixture.start();
        fixture
            .index()
            .change(Change::Include(fixture.files()))
            .unwrap();
        fixture
    }

    fn start(&mut self) {
        let data = self.dir.path().join("data");
        let index = Arc::new(
            Index::open(Options {
                data: data.clone(),
                skipped: Vec::new(),
                programs: Vec::new(),
                places: Vec::new(),
            })
            .unwrap(),
        );
        let program = PathBuf::from(env!("CARGO_BIN_EXE_content-extract"));
        let content = Content::open(&data, Arc::clone(&index), program, "--extract-text").unwrap();
        self.running = Some((content, index));
    }

    fn content(&self) -> &Content {
        &self.running.as_ref().unwrap().0
    }

    fn index(&self) -> &Index {
        &self.running.as_ref().unwrap().1
    }

    fn files(&self) -> PathBuf {
        self.dir.path().join("files")
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.files().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// Names, and whether each was found by its text.
    fn found(&self, text: &str) -> Vec<(String, bool)> {
        let outcome = self
            .index()
            .search_with(text, None, &CancelFlag::default(), |query| Known {
                texts: self.content().search(query),
                ..Known::default()
            })
            .unwrap();
        let name =
            |found: nexus_filesystem::Found| (found.name.into_string().unwrap(), found.in_text);
        outcome.found.into_iter().map(name).collect()
    }

    fn expect(&self, text: &str, expected: &[(&str, bool)]) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let found = self.found(text);
            let found: Vec<_> = found.iter().map(|(n, t)| (n.as_str(), *t)).collect();
            if found == expected {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "{text:?} found {found:?}\n{:?}",
                self.content().status()
            );
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn data_contains(&self, text: &str) -> bool {
        let mut folders = vec![self.dir.path().join("data")];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if fs::read(&path)
                    .is_ok_and(|bytes| bytes.windows(text.len()).any(|w| w == text.as_bytes()))
                {
                    return true;
                }
            }
        }
        false
    }
}

/// Reading waits while a laptop runs on its battery.
fn on_battery() -> bool {
    let battery = nexus_platform_win::on_battery();
    if battery {
        eprintln!("skipped: the computer runs on its battery");
    }
    battery
}

#[test]
fn nothing_is_read_until_the_user_wants_it() {
    let fixture = Fixture::new(&[("a.txt", "watermelon")]);
    fixture.expect("a.txt", &[("a.txt", false)]);
    thread::sleep(Duration::from_secs(2));
    assert!(!fixture.content().status().enabled);
    assert!(fixture.found("watermelon").is_empty());
    assert!(!fixture.dir.path().join("data/content").exists());
}

#[test]
fn finds_text_after_names_and_follows_changes() {
    if on_battery() {
        return;
    }
    let fixture = Fixture::new(&[
        ("watermelon.md", "nothing"),
        ("notes.txt", "a ripe Watermelon"),
        ("photo.png", "watermelon"),
        ("large.log", "x"),
    ]);
    fixture.content().enable(true);
    fixture.expect(
        "watermelon",
        &[("watermelon.md", false), ("notes.txt", true)],
    );
    // Everything else that is searched for applies as well.
    assert!(fixture.found("watermelon larger than 1 kb").is_empty());
    assert_eq!(fixture.found("watermelon -notes").len(), 1);
    let excerpt = fixture
        .content()
        .excerpt(&fixture.files().join("notes.txt"), &["watermelon".into()]);
    assert_eq!(excerpt.as_deref(), Some("a ripe Watermelon"));

    fixture.write("notes.txt", "now a cucumber");
    fixture.expect("cucumber", &[("notes.txt", true)]);
    assert_eq!(fixture.found("watermelon").len(), 1);
    fs::rename(
        fixture.files().join("notes.txt"),
        fixture.files().join("renamed.txt"),
    )
    .unwrap();
    fixture.expect("cucumber", &[("renamed.txt", true)]);
    fs::remove_file(fixture.files().join("renamed.txt")).unwrap();
    fixture.expect("cucumber", &[]);
}

#[test]
fn a_restart_keeps_what_was_read_and_turning_it_off_deletes_it() {
    if on_battery() {
        return;
    }
    let mut fixture = Fixture::new(&[("a.txt", "watermelon"), ("bad.pdf", "%PDF broken")]);
    fixture.content().enable(true);
    fixture.expect("watermelon", &[("a.txt", true)]);
    let deadline = Instant::now() + Duration::from_secs(20);
    while fixture.content().status().unread.damaged != 1 {
        assert!(
            Instant::now() < deadline,
            "{:?}",
            fixture.content().status()
        );
        thread::sleep(Duration::from_millis(50));
    }
    fixture.running = None;
    fixture.start();
    fixture.expect("watermelon", &[("a.txt", true)]);
    let status = fixture.content().status();
    assert_eq!((status.documents, status.pending), (2, 0));
    assert_eq!(status.state, ContentState::Ready);

    fixture.content().enable(false);
    fixture.expect("watermelon", &[]);
    let folder = fixture.dir.path().join("data/content");
    let deadline = Instant::now() + Duration::from_secs(5);
    while folder.exists() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn text_of_places_that_are_taken_out_leaves_the_disk() {
    if on_battery() {
        return;
    }
    let fixture = Fixture::new(&[
        ("open/a.txt", "watermelon"),
        ("private/b.txt", "supercalifragilistic"),
    ]);
    fixture.content().enable(true);
    fixture.expect("supercalifragilistic", &[("b.txt", true)]);
    assert!(fixture.data_contains("supercalifragilistic"));
    fixture
        .index()
        .change(Change::Exclude(fixture.files().join("private")))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while fixture.data_contains("supercalifragilistic") {
        assert!(Instant::now() < deadline, "the text is still on the disk");
        thread::sleep(Duration::from_millis(100));
    }
    fixture.expect("watermelon", &[("a.txt", true)]);
}
