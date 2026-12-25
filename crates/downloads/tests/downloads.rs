//! Follows folders created for each test, never the user's downloads.
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "panicking is how a test helper fails")]

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use nexus_downloads::{Downloads, Link, host};
use nexus_operations::{Operations, RecycleBin};
use nexus_shared_types::{
    Confidence, DownloadRule, DownloadsChange, DownloadsStatus, FileType, NexusError,
    OperationState, RuleMode,
};
use tempfile::TempDir;

struct NoBin;

impl RecycleBin for NoBin {
    fn recycle(&self, _: &Path) -> Result<PathBuf, NexusError> {
        panic!("nothing here may be recycled");
    }

    fn forget(&self, _: &Path) {}
}

struct Fixture {
    dir: TempDir,
    operations: Arc<Operations>,
    downloads: Option<Downloads>,
}

fn rule(source: Option<&str>, types: &[FileType], mode: RuleMode, folder: &str) -> DownloadRule {
    DownloadRule {
        id: 0,
        enabled: true,
        source: source.map(str::to_owned),
        confirmed_only: false,
        types: types.to_vec(),
        extensions: Vec::new(),
        mode,
        folder: folder.to_owned(),
    }
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("files")).unwrap();
        let data = dir.path().join("data");
        let operations = Arc::new(Operations::open(&data, Box::new(NoBin)).unwrap());
        let mut fixture = Self {
            dir,
            operations,
            downloads: None,
        };
        fixture.open();
        fixture
    }

    fn started(rules: Vec<DownloadRule>) -> Self {
        let fixture = Self::new();
        for rule in rules {
            fixture.change(DownloadsChange::SaveRule { rule });
        }
        fixture.enable();
        fixture
    }

    fn open(&mut self) {
        let data = self.dir.path().join("data");
        let link = Link {
            folder: data.join("browser"),
            program: "nexus.exe".into(),
            host: "io.github.adityatiwari12.nexus.never-connected".into(),
        };
        let operations = Some(Arc::clone(&self.operations));
        self.downloads = Some(Downloads::open(&data, operations, link).unwrap());
    }

    fn enable(&self) {
        let folder = Some(self.path("").to_str().unwrap().to_owned());
        self.change(DownloadsChange::Enable { folder });
        self.expect("the first look", |_, s| {
            s.problem.is_none() && self.baseline()
        });
    }

    fn baseline(&self) -> bool {
        let present = fs::read_dir(self.path("")).unwrap().count() as u32;
        self.status().total == present
    }

    fn downloads(&self) -> &Downloads {
        self.downloads.as_ref().unwrap()
    }

    fn status(&self) -> DownloadsStatus {
        self.downloads().status()
    }

    fn change(&self, change: DownloadsChange) {
        self.downloads().change(change).unwrap();
    }

    fn path(&self, name: &str) -> PathBuf {
        let files = self.dir.path().join("files");
        if name.is_empty() {
            files
        } else {
            files.join(name.replace('/', "\\"))
        }
    }

    fn write(&self, name: &str, content: &str) {
        fs::write(self.path(name), content).unwrap();
    }

    fn mark(&self, name: &str, address: &str) {
        let mut stream: OsString = self.path(name).into();
        stream.push(":Zone.Identifier");
        fs::write(stream, format!("[ZoneTransfer]\r\nHostUrl={address}\r\n")).unwrap();
    }

    /// Speaks to Nexus the way a browser does.
    fn report(&self, name: &str, page: &str, size: usize) {
        let message = serde_json::json!({
            "version": 1, "path": self.path(name), "page": page, "host": null,
            "size": size, "finishedMs": 1_766_700_000_000_i64,
        })
        .to_string();
        let mut input = (message.len() as u32).to_le_bytes().to_vec();
        input.extend(message.as_bytes());
        let mut answer = Vec::new();
        let origin = format!("chrome-extension://{}/", host::EXTENSION);
        host::serve(&self.dir.path().join("data"), &origin, &*input, &mut answer).unwrap();
        assert!(answer.ends_with(b"{\"ok\":true}"));
    }

    #[track_caller]
    fn expect(&self, what: &str, check: impl Fn(&Self, &DownloadsStatus) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !check(self, &self.status()) {
            assert!(Instant::now() < deadline, "{what}: {:#?}", self.status());
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn exists(&self, name: &str) -> bool {
        self.path(name).exists()
    }

    fn proposals(&self) -> Vec<(String, String)> {
        let proposals = self.status().proposals.into_iter();
        proposals.map(|p| (p.name, p.folder)).collect()
    }
}

#[test]
fn nothing_is_followed_until_the_user_wants_it() {
    let mut fixture = Fixture::new();
    fixture.write("a.pdf", "x");
    let everything = rule(None, &[], RuleMode::Move, "Sorted");
    fixture.change(DownloadsChange::SaveRule { rule: everything });
    thread::sleep(Duration::from_millis(300));
    assert_eq!(fixture.status().total, 0);
    assert!(!fixture.dir.path().join("data/downloads").exists());

    fixture.mark("a.pdf", "https://claude.ai/chat/secret-id?token=1");
    fixture.enable();
    let status = fixture.status();
    assert_eq!(status.sources[0].label.as_deref(), Some("Claude"));
    let found = fixture.downloads().files(None);
    let source = found[0].source.clone().unwrap();
    assert_eq!(source.confidence, Confidence::Inferred);
    // Files that were there before are never moved by a rule.
    assert_eq!(status.waiting, 0);
    assert!(fixture.exists("a.pdf"));

    // Everything but the rules is forgotten, and rules survive a restart.
    fixture.change(DownloadsChange::Disable);
    assert!(!fixture.dir.path().join("data/downloads").exists());
    fixture.downloads = None;
    fixture.open();
    assert_eq!(fixture.status().rules.len(), 1);
    assert_eq!(fixture.status().total, 0);
}

#[test]
fn a_reported_download_is_moved_and_undone_only_once() {
    let pdfs = rule(
        Some("ChatGPT"),
        &[FileType::Pdf],
        RuleMode::Move,
        "{source}/PDFs",
    );
    let fixture = Fixture::started(vec![pdfs]);
    fs::create_dir_all(fixture.path("ChatGPT/PDFs")).unwrap();
    fixture.write("ChatGPT/PDFs/paper.pdf", "older");

    // Browsers write under another name first.
    fixture.write("paper.pdf.crdownload", "unfinished");
    thread::sleep(Duration::from_millis(500));
    assert_eq!(fixture.status().total, 0);
    fs::rename(
        fixture.path("paper.pdf.crdownload"),
        fixture.path("paper.pdf"),
    )
    .unwrap();
    fixture.report("paper.pdf", "chatgpt.com", 10);
    fixture.expect("the move", |f, _| f.exists("ChatGPT/PDFs/paper (2).pdf"));
    assert_eq!(
        fs::read_to_string(fixture.path("ChatGPT/PDFs/paper.pdf")).unwrap(),
        "older"
    );
    // The record follows the file a moment later.
    fixture.expect("the record", |f, s| {
        let found = f.downloads().files(Some("ChatGPT"));
        s.total == 1 && found.iter().any(|file| file.name == "paper (2).pdf")
    });
    assert!(!fixture.exists("paper.pdf"));
    let found = &fixture.downloads().files(Some("ChatGPT"))[0];
    assert_eq!(
        found.source.as_ref().unwrap().confidence,
        Confidence::Confirmed
    );
    assert!(fixture.status().last_report_ms.is_some());

    let history = fixture.operations.history().unwrap();
    assert_eq!(history[0].state, OperationState::Succeeded);
    fixture.operations.undo(history[0].id).unwrap();
    fixture.expect("the undo", |f, _| f.exists("paper.pdf"));
    // The rule leaves it alone from now on.
    thread::sleep(Duration::from_secs(4));
    assert!(fixture.exists("paper.pdf"));
    assert_eq!(fixture.status().waiting, 0);
    assert_eq!(fixture.operations.history().unwrap().len(), 2);
}

#[test]
fn without_a_report_the_user_decides() {
    let rules = vec![rule(None, &[], RuleMode::Move, "{type}")];
    let fixture = Fixture::started(rules);
    for name in ["a.pdf", "b.png", "c.zip"] {
        fixture.write(name, "x");
    }
    fixture.expect("three proposals", |_, s| s.waiting == 3);
    assert!(fixture.exists("a.pdf"));
    let status = fixture.status();
    assert!(status.proposals.iter().all(|p| p.note.is_some()));
    let id = |name: &str| status.proposals.iter().find(|p| p.name == name).unwrap().id;
    fixture.change(DownloadsChange::Accept {
        ids: vec![id("a.pdf")],
    });
    assert!(fixture.exists("PDFs/a.pdf"));
    fixture.change(DownloadsChange::Dismiss {
        ids: vec![id("b.png")],
    });
    assert_eq!(fixture.proposals(), [("c.zip".into(), "Archives".into())]);

    // A late report settles what was only a proposal.
    fixture.report("c.zip", "example.com", 1);
    fixture.expect("the move", |f, _| f.exists("Archives/c.zip"));
    assert!(fixture.exists("b.png"));
    assert_eq!(fixture.status().waiting, 0);
}

#[test]
fn reports_must_describe_the_file() {
    let fixture = Fixture::started(vec![rule(None, &[], RuleMode::Move, "Sorted")]);
    fs::write(fixture.dir.path().join("outside.pdf"), "x").unwrap();
    fixture.write("a.pdf", "four");
    fixture.report("a.pdf", "example.com", 999);
    fixture.report("../outside.pdf", "example.com", 1);
    fixture.expect("a proposal", |_, s| s.waiting == 1);
    let proposal = &fixture.status().proposals[0];
    assert_eq!((proposal.name.as_str(), &proposal.source), ("a.pdf", &None));
    assert!(fixture.dir.path().join("outside.pdf").exists());
    assert!(!fixture.exists("Sorted"));
}

#[test]
fn a_rule_can_be_tried_without_moving_anything() {
    let fixture = Fixture::new();
    for name in ["a.pdf", "b.pdf", "c.txt"] {
        fixture.write(name, "x");
    }
    fixture.enable();
    let pdfs = rule(None, &[FileType::Pdf], RuleMode::Move, "PDFs");
    let preview = fixture.downloads().preview(pdfs.clone()).unwrap();
    assert_eq!(preview.matches, 2);
    assert_eq!(preview.examples[0].folder, "PDFs");
    assert!(fixture.status().rules.is_empty());
    assert!(
        fixture
            .downloads()
            .preview(rule(None, &[], RuleMode::Move, ".."))
            .is_err()
    );

    // Files that were there before wait for the user, whatever the rule says.
    fixture.change(DownloadsChange::SaveRule { rule: pdfs });
    assert_eq!(fixture.status().waiting, 0);
    fixture.change(DownloadsChange::Propose { rule_id: 1 });
    assert_eq!(fixture.status().waiting, 2);
    assert!(fixture.exists("a.pdf") && fixture.exists("b.pdf"));
}

#[test]
fn never_moves_through_a_link_or_over_a_file() {
    let rules = vec![
        rule(None, &[FileType::Pdf], RuleMode::Review, "Link/PDFs"),
        rule(None, &[], RuleMode::Review, "taken"),
    ];
    let fixture = Fixture::started(rules);
    let outside = fixture.dir.path().join("outside");
    fs::create_dir(&outside).unwrap();
    let link = fixture.path("Link");
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([&link, &outside])
        .output()
        .unwrap();
    assert!(made.status.success());
    fixture.write("a.pdf", "x");
    fixture.write("taken", "a file");
    fixture.write("b.txt", "x");
    fixture.expect("proposals", |_, s| s.waiting == 3);
    let ids = fixture.status().proposals.iter().map(|p| p.id).collect();
    let refused = fixture.downloads().change(DownloadsChange::Accept { ids });
    assert!(refused.is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    for name in ["a.pdf", "b.txt", "taken"] {
        assert!(fixture.path(name).is_file(), "{name}");
    }
    assert!(fixture.status().proposals.iter().all(|p| p.note.is_some()));
}

#[test]
fn the_source_follows_a_file_and_can_be_corrected() {
    let mut fixture = Fixture::new();
    fixture.write("WhatsApp Image 1.jpeg", "x");
    fixture.enable();
    assert_eq!(fixture.downloads().files_from("whatsapp").len(), 1);
    fs::rename(
        fixture.path("WhatsApp Image 1.jpeg"),
        fixture.path("cat.jpeg"),
    )
    .unwrap();
    fixture.expect("the new name", |f, _| {
        f.downloads()
            .files(None)
            .iter()
            .any(|found| found.name == "cat.jpeg")
    });
    assert_eq!(fixture.downloads().files_from("WhatsApp").len(), 1);

    let paths = vec![fixture.path("cat.jpeg")];
    let assign = |source: &str| {
        fixture
            .downloads()
            .assign(paths.clone(), Some(source.into()))
    };
    assert!(assign(r"..\x").is_err());
    assign("telegram").unwrap();
    let source = fixture.downloads().files(None)[0].source.clone().unwrap();
    assert_eq!(
        (source.label.as_str(), source.confidence),
        ("Telegram", Confidence::Assigned)
    );
    // Nothing overrules the user, not even a browser.
    fixture.report("cat.jpeg", "example.com", 1);
    fixture.expect("the report", |_, s| s.last_report_ms.is_some());
    fixture.downloads = None;
    fixture.open();
    fixture.expect("a restart", |_, s| s.total == 1);
    assert_eq!(fixture.downloads().files(Some("Telegram")).len(), 1);

    // Its source stays known after it left the folder, but not its name.
    fs::rename(
        fixture.path("cat.jpeg"),
        fixture.dir.path().join("cat.jpeg"),
    )
    .unwrap();
    fixture.expect("the file to be gone", |_, s| s.total == 0);
    assert_eq!(fixture.downloads().files_from("Telegram").len(), 1);
}
