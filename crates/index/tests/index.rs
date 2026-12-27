//! Follows real folders created for each test.
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "panicking is how a test helper fails")]

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use nexus_filesystem::CancelFlag;
use nexus_index::{Change, Index, Known, Options, Outcome};
use nexus_platform_win::file_key;
use nexus_shared_types::{ErrorCode, RootState};
use tempfile::TempDir;

struct Fixture {
    dir: TempDir,
    index: Option<Index>,
}

impl Fixture {
    /// A folder "files" that is not searchable yet.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("files")).unwrap();
        let mut fixture = Self { dir, index: None };
        fixture.start();
        fixture
    }

    fn started(files: &[&str]) -> Self {
        let fixture = Self::new();
        for file in files {
            fixture.write(file, "x");
        }
        fixture
            .index()
            .change(Change::Include(fixture.files()))
            .unwrap();
        fixture.wait_until_ready();
        fixture
    }

    fn start(&mut self) {
        let options = Options {
            data: self.dir.path().join("data"),
            skipped: vec![self.dir.path().join("files").join("skipped")],
            programs: vec![self.dir.path().join("files").join("Installed")],
            places: Vec::new(),
        };
        self.index = Some(Index::open(options).unwrap());
    }

    fn stop(&mut self) {
        self.index = None;
    }

    fn index(&self) -> &Index {
        self.index.as_ref().unwrap()
    }

    fn files(&self) -> PathBuf {
        self.dir.path().join("files")
    }

    fn path(&self, name: &str) -> PathBuf {
        self.files().join(name)
    }

    fn write(&self, name: &str, content: &str) {
        fs::create_dir_all(self.path(name).parent().unwrap()).unwrap();
        fs::write(self.path(name), content).unwrap();
    }

    fn state(&self) -> Option<RootState> {
        self.index().status().roots.first().map(|root| root.state)
    }

    fn wait_until_ready(&self) {
        self.eventually("the index is ready", || {
            self.state() == Some(RootState::Ready)
        });
    }

    fn search(&self, text: &str) -> Outcome {
        self.index()
            .search(text, None, &CancelFlag::default())
            .unwrap()
    }

    /// Paths below "files", sorted.
    fn found(&self, text: &str) -> Vec<String> {
        let files = self.files();
        let mut found: Vec<String> = self
            .search(text)
            .found
            .iter()
            .map(|item| {
                let path = item.folder.join(&item.name);
                let below = path.strip_prefix(&files).unwrap();
                below.to_str().unwrap().replace('\\', "/")
            })
            .collect();
        found.sort();
        found
    }

    fn eventually(&self, what: &str, check: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !check() {
            assert!(
                Instant::now() < deadline,
                "not in time: {what}\n{:?}",
                self.index().status()
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn expect(&self, text: &str, paths: &[&str]) {
        self.eventually(&format!("{text:?} finds {paths:?}"), || {
            self.found(text) == paths
        });
    }
}

fn run(program: &str, args: &[&str]) {
    let output = Command::new(program).args(args).output().unwrap();
    assert!(output.status.success(), "{program} {args:?}: {output:?}");
}

#[test]
fn nothing_is_searchable_until_the_user_says_so() {
    let fixture = Fixture::new();
    fixture.write("report.txt", "x");
    fixture.eventually("loaded", || fixture.index().status().loaded);
    assert!(fixture.index().status().roots.is_empty());
    assert!(fixture.found("report").is_empty());
}

#[test]
fn finds_files_at_any_depth_with_their_details() {
    let fixture = Fixture::started(&["a/b/c/Übersicht 2026.PDF", "notes.txt"]);
    let outcome = fixture.search("übersicht pdf");
    assert_eq!((outcome.total, outcome.chips.len()), (1, 1));
    let found = &outcome.found[0];
    assert_eq!(&*found.folder, fixture.path("a\\b\\c"));
    assert_eq!(found.name, "Übersicht 2026.PDF");
    let metadata = fs::metadata(fixture.path("a/b/c/Übersicht 2026.PDF")).unwrap();
    assert_eq!(found.size, 1);
    assert_eq!(found.modified_ms, nexus_filesystem::modified_ms(&metadata));
    use std::os::windows::fs::MetadataExt;
    assert_eq!(found.created, metadata.creation_time());
    assert_eq!(fixture.index().status().roots[0].items, 5);
}

#[test]
fn follows_changes_as_they_happen() {
    let fixture = Fixture::started(&["old.txt", "folder/deep/inside.txt"]);
    fixture.write("new.txt", "x");
    fixture.expect("new", &["new.txt"]);
    fs::rename(fixture.path("new.txt"), fixture.path("folder/renamed.txt")).unwrap();
    fixture.expect("renamed", &["folder/renamed.txt"]);
    fixture.expect("new", &[]);
    fs::rename(fixture.path("folder"), fixture.path("moved")).unwrap();
    fixture.expect("inside", &["moved/deep/inside.txt"]);
    // Changes below a renamed folder are still noticed.
    fixture.write("moved/deep/later.txt", "x");
    fixture.expect("later", &["moved/deep/later.txt"]);
    fs::remove_dir_all(fixture.path("moved")).unwrap();
    fixture.expect("inside", &[]);
    fixture.write("old.txt", &"x".repeat(5000));
    fixture.expect("old over 4 KB", &["old.txt"]);
    fixture.eventually("the count is right", || {
        fixture.index().status().roots[0].items == 1
    });
}

#[test]
fn a_folder_that_is_moved_and_changed_at_once_ends_up_right() {
    let fixture = Fixture::started(&["one/x/a.txt", "two/keep.txt"]);
    for round in 0..15 {
        let (from, to) = if round % 2 == 0 {
            ("one", "two")
        } else {
            ("two", "one")
        };
        fixture.write(&format!("{from}/x/before {round}.txt"), "x");
        fs::rename(
            fixture.path(&format!("{from}/x")),
            fixture.path(&format!("{to}/x")),
        )
        .unwrap();
        fixture.write(&format!("{to}/x/after {round}.txt"), "x");
        thread::sleep(Duration::from_millis(round * 23));
    }
    fixture.eventually("every file is found once, in place", || {
        let found = fixture.found("txt");
        found.len() == 32 && found.iter().filter(|p| p.starts_with("two/x/")).count() == 31
    });
}

#[test]
fn a_burst_of_changes_is_complete_in_the_end() {
    let fixture = Fixture::started(&[]);
    // Far more than one notification buffer holds.
    for i in 0..60 {
        for j in 0..50 {
            fixture.write(&format!("d{i}/file {i} {j} {}.txt", "y".repeat(120)), "");
        }
    }
    for i in 0..30 {
        fs::remove_dir_all(fixture.path(&format!("d{i}"))).unwrap();
    }
    fixture.eventually("all remaining files are found", || {
        fixture.search("file").total == 1500
    });
}

#[test]
fn changes_made_while_nexus_was_closed_are_found_at_the_next_start() {
    let mut fixture = Fixture::started(&["stays.txt", "gone.txt", "old/a.txt"]);
    fixture.stop();
    fs::remove_file(fixture.path("gone.txt")).unwrap();
    fs::rename(fixture.path("old"), fixture.path("fresh")).unwrap();
    fixture.write("added.txt", "x");
    fixture.start();
    fixture.expect(".txt", &["added.txt", "fresh/a.txt", "stays.txt"]);
}

#[test]
fn the_saved_index_answers_before_the_disk_was_checked() {
    let mut fixture = Fixture::started(&["saved.txt"]);
    fixture.stop();
    // Pausing keeps the disk from being read at all.
    let file = fixture.dir.path().join("data/search-locations.json");
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("\"paused\": false", "\"paused\": true")).unwrap();
    fs::remove_file(fixture.path("saved.txt")).unwrap();
    fixture.start();
    fixture.expect("saved", &["saved.txt"]);
    assert_eq!(fixture.state(), Some(RootState::Paused));
    fixture.index().change(Change::Resume).unwrap();
    fixture.expect("saved", &[]);
}

#[test]
fn hidden_items_links_and_skipped_folders_are_left_out() {
    let fixture = Fixture::new();
    for name in [
        "plain.txt",
        "secret/in.txt",
        "skipped/in.txt",
        "real/in.txt",
    ] {
        fixture.write(name, "x");
    }
    let path = |name: &str| fixture.path(name).to_str().unwrap().to_owned();
    run("attrib", &["+h", &path("secret")]);
    run("cmd", &["/c", "mklink", "/J", &path("loop"), &path("")]);
    fixture
        .index()
        .change(Change::Include(fixture.files()))
        .unwrap();
    fixture.wait_until_ready();
    assert_eq!(fixture.found(".txt"), ["plain.txt", "real/in.txt"]);
    // The link itself can be found, but is not entered.
    assert_eq!(fixture.found("loop"), ["loop"]);
}

#[test]
fn excluded_folders_disappear_and_come_back() {
    let fixture = Fixture::started(&["work/a.txt", "private/b.txt"]);
    let private = fixture.path("private");
    fixture
        .index()
        .change(Change::Exclude(private.clone()))
        .unwrap();
    assert_eq!(fixture.found(".txt"), ["work/a.txt"]);
    fixture.write("private/c.txt", "x");
    fixture.write("work/d.txt", "x");
    fixture.expect(".txt", &["work/a.txt", "work/d.txt"]);
    fixture.index().change(Change::Remove(private)).unwrap();
    fixture.expect(
        ".txt",
        &["private/b.txt", "private/c.txt", "work/a.txt", "work/d.txt"],
    );
}

#[test]
fn removing_a_location_erases_its_names_from_the_disk() {
    let mut fixture = Fixture::started(&["confidential-name.txt"]);
    fixture.eventually("the index is saved", || {
        data_contains(&fixture, "confidential-name")
    });
    fixture
        .index()
        .change(Change::Remove(fixture.files()))
        .unwrap();
    assert!(fixture.found("confidential").is_empty());
    fixture.stop();
    assert!(!data_contains(&fixture, "confidential-name"));
}

fn data_contains(fixture: &Fixture, text: &str) -> bool {
    fs::read_dir(fixture.dir.path().join("data"))
        .unwrap()
        .filter_map(|entry| fs::read(entry.unwrap().path()).ok())
        .any(|bytes| {
            bytes
                .windows(text.len())
                .any(|part| part == text.as_bytes())
        })
}

#[test]
fn a_missing_location_is_reported_and_recovers() {
    let mut fixture = Fixture::started(&["a.txt"]);
    fixture.stop();
    let away = fixture.dir.path().join("away");
    fs::rename(fixture.files(), &away).unwrap();
    fixture.start();
    fixture.eventually("offline", || fixture.state() == Some(RootState::Offline));
    assert!(fixture.found("a").is_empty());
    fs::rename(&away, fixture.files()).unwrap();
    fixture.expect("a", &["a.txt"]);
    fixture.wait_until_ready();
}

#[test]
fn unreadable_folders_make_the_index_partial() {
    let fixture = Fixture::new();
    fixture.write("open/a.txt", "x");
    fixture.write("closed/b.txt", "x");
    let closed = fixture.path("closed").to_str().unwrap().to_owned();
    // SDDL names for "everyone", in any language.
    run("icacls", &[&closed, "/deny", "*S-1-1-0:(RD)"]);
    fixture
        .index()
        .change(Change::Include(fixture.files()))
        .unwrap();
    fixture.eventually("partial", || fixture.state() == Some(RootState::Partial));
    let unreadable = fixture.index().status().roots[0].unreadable;
    let found = fixture.found(".txt");
    run("icacls", &[&closed, "/remove:d", "*S-1-1-0"]);
    assert_eq!((unreadable, found), (1, vec!["open/a.txt".to_owned()]));
}

#[test]
fn searches_can_be_limited_to_a_folder() {
    let fixture = Fixture::started(&["one/report.txt", "two/report.txt"]);
    let search = |scope: &Path| {
        fixture
            .index()
            .search("report", Some(scope), &CancelFlag::default())
            .unwrap()
    };
    let inside = search(&fixture.path("ONE"));
    assert_eq!((inside.total, inside.scope_covered), (1, true));
    let outside = search(Path::new(r"C:\Windows"));
    assert_eq!((outside.total, outside.scope_covered), (0, false));
    // The name of a location can be used in the text.
    assert_eq!(fixture.search("report in files").total, 2);
}

#[test]
fn tool_files_are_hidden_without_a_name_and_come_last_with_one() {
    let fixture = Fixture::started(&[
        "a config.toml",
        ".profile/config.toml",
        "app/node_modules/lib/config.toml",
        "app/.gitignore",
        "build/target/CACHEDIR.TAG",
        "build/target/config.toml",
        "plans/target/config.toml",
    ]);
    let names = ["a config.toml", "plans/target/config.toml"];
    assert_eq!(fixture.found(".toml"), names);
    let outcome = fixture.search(".toml");
    assert_eq!((outcome.total, outcome.tool_files), (2, 3));

    let all = fixture.search(".toml including tool files");
    assert_eq!((all.total, all.tool_files), (5, 0));
    // The folders themselves count as well as what is in them.
    let today = fixture.found("modified today");
    for tool in ["app/.gitignore", "app/node_modules", "build/target"] {
        assert!(!today.contains(&tool.to_owned()), "{today:?}");
    }
    assert!(today.contains(&"plans/target".to_owned()), "{today:?}");

    // With a name nothing is hidden, but the user's own files come first, even
    // if their names match less well.
    let named = fixture.search("config.toml");
    assert_eq!((named.total, named.tool_files), (5, 0));
    let own: Vec<bool> = named
        .found
        .iter()
        .map(|item| item.name == "a config.toml" || item.folder.ends_with(r"plans\target"))
        .collect();
    assert_eq!(own, [true, true, false, false, false]);
}

#[test]
fn installed_programs_are_tool_files_only_in_their_own_place() {
    let fixture = Fixture::started(&[
        "installed/Updater/updater.log",
        "mine/installed/diary.log",
        "work.log",
    ]);
    let outcome = fixture.search(".log");
    assert_eq!((outcome.total, outcome.tool_files), (2, 1));
    assert_eq!(fixture.found("updater.log").len(), 1);
    let inside = fixture.path("installed");
    let inside = fixture
        .index()
        .search(".log", Some(&inside), &CancelFlag::default())
        .unwrap();
    assert_eq!((inside.total, inside.tool_files), (1, 0));
}

#[test]
fn searches_inside_a_tool_folder_show_everything_in_it() {
    let fixture = Fixture::started(&[".profile/sub/a.txt", ".profile/.cache/b.txt", "c.txt"]);
    let search = |scope: &str| {
        fixture
            .index()
            .search(".txt", Some(&fixture.path(scope)), &CancelFlag::default())
            .unwrap()
    };
    for (scope, total) in [(".profile", 2), (".profile/sub", 1), (".profile/.cache", 1)] {
        let outcome = search(scope);
        assert_eq!((outcome.total, outcome.tool_files), (total, 0), "{scope}");
    }
    let outcome = search("");
    assert_eq!((outcome.total, outcome.tool_files), (1, 2));
}

#[test]
fn better_and_newer_names_come_first() {
    let fixture = Fixture::started(&[
        "sub/report.txt",
        "my report.txt",
        "reporting.txt",
        "xreport",
    ]);
    let order: Vec<_> = fixture
        .search("report")
        .found
        .iter()
        .map(|f| f.name.clone())
        .collect();
    assert_eq!(
        order,
        ["report.txt", "reporting.txt", "my report.txt", "xreport"]
    );
    let similar = fixture.search("reprot");
    assert!(similar.similar);
    assert_eq!(similar.total, 2, "{similar:?}");
    assert!(!fixture.search("report").similar);
}

#[test]
fn locations_that_cannot_be_searched_are_refused() {
    let fixture = Fixture::started(&["a/b.txt"]);
    let code = |path: PathBuf| {
        let result = fixture.index().change(Change::Include(path));
        result.unwrap_err().code
    };
    assert_eq!(code(fixture.path("a")), ErrorCode::Unsupported);
    assert_eq!(code(fixture.path("skipped")), ErrorCode::Unsupported);
    assert_eq!(code(r"\\server\share".into()), ErrorCode::Unsupported);
    assert_eq!(code(fixture.dir.path().join("none")), ErrorCode::NotFound);
}

#[test]
fn a_second_copy_searches_without_touching_the_saved_index() {
    let fixture = Fixture::started(&["a.txt"]);
    let second = Index::open(Options {
        data: fixture.dir.path().join("data"),
        skipped: Vec::new(),
        programs: Vec::new(),
        places: Vec::new(),
    })
    .unwrap();
    fixture.eventually("the second copy finds the file", || {
        second
            .search("a", None, &CancelFlag::default())
            .unwrap()
            .total
            == 1
    });
}

#[test]
fn searching_works_while_locations_are_read_and_removed() {
    let fixture = Fixture::new();
    for i in 0..40 {
        for j in 0..25 {
            fixture.write(&format!("{i}/{j}.txt"), "");
        }
    }
    for _ in 0..5 {
        fixture
            .index()
            .change(Change::Include(fixture.files()))
            .unwrap();
        assert!(fixture.search(".txt").total <= 1000);
        thread::sleep(Duration::from_millis(5));
        fixture
            .index()
            .change(Change::Remove(fixture.files()))
            .unwrap();
        assert_eq!(fixture.search(".txt").total, 0);
    }
    fixture
        .index()
        .change(Change::Include(fixture.files()))
        .unwrap();
    fixture.eventually("complete", || fixture.search(".txt").total == 1000);
    fixture.wait_until_ready();
    assert_eq!(fixture.index().status().roots[0].items, 1040);
}

/// Twenty folders, then changes of every kind while Nexus is closed.
fn changed_while_closed() -> Fixture {
    let names: Vec<String> = (0..20).map(|i| format!("folder {i}/a.txt")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut fixture = Fixture::started(&names);
    fixture.stop();
    fixture.write("folder 1/new.txt", "x");
    fixture.write("folder 2/inside/deep/deeper.txt", "x");
    fs::rename(fixture.path("folder 3"), fixture.path("folder 4/moved")).unwrap();
    fs::remove_file(fixture.path("folder 5/a.txt")).unwrap();
    fs::remove_dir_all(fixture.path("folder 6")).unwrap();
    fixture.write("folder 7/a.txt", &"x".repeat(5000));
    fixture.write("top.txt", "x");
    fixture
}

fn expect_changes(fixture: &Fixture) {
    fixture.expect("new", &["folder 1/new.txt"]);
    fixture.expect("deeper", &["folder 2/inside/deep/deeper.txt"]);
    fixture.expect("moved", &["folder 4/moved"]);
    fixture.expect("larger than 4 kb", &["folder 7/a.txt"]);
    fixture.expect("top", &["top.txt"]);
    // Twenty, without the two that were deleted.
    fixture.eventually("the rest is right", || {
        fixture.search("a.txt").total == 18 && fixture.search("\"folder\"").total == 18
    });
}

fn has_journal(fixture: &Fixture) -> bool {
    let journal = nexus_platform_win::Journal::open(&fixture.files());
    let found = journal.is_ok_and(|journal| journal.position().is_ok());
    if !found {
        eprintln!("skipped: this volume has no change journal");
    }
    found
}

#[test]
fn a_restart_reads_only_the_folders_that_changed() {
    let mut fixture = changed_while_closed();
    if !has_journal(&fixture) {
        return;
    }
    fixture.start();
    expect_changes(&fixture);
    fixture.wait_until_ready();
    let read = fixture.index().folders_read();
    assert!(read < 15, "read {read} folders");
    // Asking for a check reads everything all the same.
    fixture.index().change(Change::Rescan).unwrap();
    fixture.eventually("everything is read", || {
        fixture.index().folders_read() >= read + 20
    });
    fixture.wait_until_ready();
    expect_changes(&fixture);
}

#[test]
fn a_gap_in_the_journal_leads_to_a_complete_check() {
    for damage in [
        "UPDATE roots SET journal = journal + 1",
        "UPDATE roots SET next_usn = -1",
        "UPDATE roots SET folder_id = folder_id + 1",
        "UPDATE roots SET volume = NULL",
        "UPDATE roots SET checked = 0",
    ] {
        let mut fixture = changed_while_closed();
        let saved = fixture.dir.path().join("data").join("index.db");
        let saved = rusqlite::Connection::open(saved).unwrap();
        assert_eq!(saved.execute(damage, []).unwrap(), 1);
        drop(saved);
        fixture.start();
        expect_changes(&fixture);
        fixture.eventually(damage, || fixture.index().folders_read() >= 20);
    }
}

#[test]
fn folders_that_cannot_be_read_are_remembered_and_noticed_when_they_can() {
    let mut fixture = Fixture::started(&["open/a.txt", "closed/secret.txt"]);
    let closed = fixture.path("closed").display().to_string();
    run("icacls", &[&closed, "/deny", "*S-1-1-0:(RD)"]);
    fixture.index().change(Change::Rescan).unwrap();
    fixture.eventually("one folder is unreadable", || {
        fixture.state() == Some(RootState::Partial)
    });
    fixture.stop();
    fixture.start();
    fixture.eventually("it is still unreadable", || {
        fixture.state() == Some(RootState::Partial)
    });
    fixture.stop();
    run("icacls", &[&closed, "/remove:d", "*S-1-1-0"]);
    fixture.start();
    fixture.expect("secret", &["closed/secret.txt"]);
    fixture.wait_until_ready();
}

#[test]
fn sources_match_by_name_folder_or_what_is_known() {
    let fixture = Fixture::started(&["whatsapp 1.jpg", "WhatsApp/2.jpg", "3.jpg", "4.jpg"]);
    let key = file_key(&fixture.path("3.jpg")).unwrap();
    let known = |query: &nexus_search::Query| Known {
        sources: query.sources.iter().map(|_| [key].into()).collect(),
        ..Known::default()
    };
    let outcome = fixture
        .index()
        .search_with("whatsapp images", None, &CancelFlag::default(), known)
        .unwrap();
    let mut names: Vec<_> = outcome.found.iter().map(|f| f.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["2.jpg", "3.jpg", "whatsapp 1.jpg"]);
}

#[test]
fn reports_what_takes_up_space() {
    let fixture = Fixture::started(&["a/deep/one.bin", "a/two.bin", "b/three.bin", "four.bin"]);
    fixture.write("a/deep/one.bin", &"1".repeat(5000));
    fixture.write("b/three.bin", &"3".repeat(700));
    fixture.eventually("sizes are known", || {
        fixture.index().storage(None).unwrap().bytes == 5702
    });
    let index = fixture.index();
    let overview = index.storage(None).unwrap();
    assert_eq!((overview.files, overview.items.len()), (4, 1));

    let inside = index.storage(Some(&fixture.files())).unwrap();
    let items: Vec<_> = inside
        .items
        .iter()
        .map(|item| (item.name.as_str(), item.bytes, item.files, item.directory))
        .collect();
    assert_eq!(
        items,
        [
            ("a", 5001, 2, true),
            ("b", 700, 1, true),
            ("four.bin", 1, 1, false)
        ]
    );
    assert_eq!(inside.parent, None);
    let deeper = index.storage(Some(&fixture.path("a"))).unwrap();
    assert_eq!(deeper.parent.as_deref(), fixture.files().to_str());
    assert!(index.storage(Some(fixture.dir.path())).is_none());
}

#[test]
fn groups_files_that_could_be_equal() {
    let fixture = Fixture::started(&["a/one.pdf", "a/two.pdf", "b/three.pdf"]);
    for name in ["a/one.pdf", "b/three.pdf"] {
        fixture.write(name, &"x".repeat(50));
    }
    fixture.write("a/two.pdf", &"x".repeat(60));
    fixture.eventually("sizes are known", || {
        fixture.index().storage(None).unwrap().bytes == 160
    });
    let index = fixture.index();
    let groups = index.same_size(None, 10).unwrap();
    let names = |group: &Vec<nexus_filesystem::Found>| {
        let mut names: Vec<_> = group.iter().map(|f| f.name.clone()).collect();
        names.sort();
        names
    };
    assert_eq!(groups.len(), 1);
    assert_eq!(names(&groups[0]), ["one.pdf", "three.pdf"]);
    assert!(index.same_size(None, 51).unwrap().is_empty());
    let inside = index.same_size(Some(&fixture.path("a")), 1).unwrap();
    assert!(inside.is_empty());
}

#[test]
fn only_personal_files_outside_tool_folders_could_be_copies() {
    let personal = ["a.pdf", "b.docx", "c.xlsx", "d.pptx", "e.jpg", "f.mp4"];
    let fixture = Fixture::started(&personal);
    for name in [
        "code.js",
        "library.dll",
        "setup.exe",
        "song.mp3",
        "backup.zip",
        "no ending",
        ".hidden.png",
        "app/node_modules/logo.png",
        ".cache/deep/picture.png",
        "installed/App/manual.pdf",
    ] {
        fixture.write(name, "x");
    }
    fixture.eventually("all files are known", || {
        fixture.index().storage(None).unwrap().files == 16
    });
    let names = |folder: Option<&str>| {
        let folder = folder.map(|name| fixture.path(name));
        let groups = fixture.index().same_size(folder.as_deref(), 1).unwrap();
        let mut names: Vec<_> = groups
            .into_iter()
            .flatten()
            .map(|file| file.name.into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    assert_eq!(names(None), personal);

    // A folder that is asked for is looked at, even if a program fills it.
    fixture.write(".cache/deep/again.png", "x");
    fixture.eventually("the copy is known", || {
        names(Some(".cache")) == ["again.png", "picture.png"]
    });
}
