//! Runs real file operations inside folders created for each test. Recycled
//! items go to a stand-in folder, never to the user's Recycle Bin.
#![cfg(windows)]
#![expect(clippy::unwrap_used, reason = "panicking is how a test helper fails")]

use std::{
    fs::{self, OpenOptions},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{Receiver, channel},
    },
    time::Duration,
};

use nexus_filesystem::Target;
use nexus_operations::{Operations, RecycleBin, TransferMode};
use nexus_platform_win::{identity, verbatim};
use nexus_shared_types::{
    ConflictAction, ErrorCode, NexusError, Operation, OperationEvent, OperationKind,
    OperationState, ResolveRequest,
};
use tempfile::TempDir;

struct FolderBin {
    folder: PathBuf,
    next: AtomicU32,
}

impl RecycleBin for FolderBin {
    fn recycle(&self, path: &Path) -> Result<PathBuf, NexusError> {
        if path.to_string_lossy().contains("unrecyclable") {
            return Err(NexusError::new(ErrorCode::RecycleUnavailable, "no bin"));
        }
        let to = self
            .folder
            .join(self.next.fetch_add(1, Ordering::Relaxed).to_string());
        fs::rename(path, &to).map_err(|e| NexusError::from_io(&e))?;
        Ok(to)
    }

    fn forget(&self, _recycled: &Path) {}
}

struct Finished {
    operation: Operation,
    folders: Vec<String>,
    created: Vec<String>,
}

struct Bench {
    root: TempDir,
    operations: Operations,
    events: Receiver<OperationEvent>,
}

impl Bench {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        for name in ["bin", "from", "to"] {
            fs::create_dir(root.path().join(name)).unwrap();
        }
        let bin = FolderBin {
            folder: root.path().join("bin"),
            next: AtomicU32::new(0),
        };
        let operations = Operations::open(&root.path().join("db"), Box::new(bin)).unwrap();
        let (sender, events) = channel();
        operations.listen(Box::new(move |event| {
            let _ = sender.send(event);
        }));
        Self {
            root,
            operations,
            events,
        }
    }

    fn path(&self, path: &str) -> PathBuf {
        self.root.path().join(path.replace('/', "\\"))
    }

    fn write(&self, path: &str, content: &str) -> PathBuf {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.path(path)).unwrap()
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.path(folder))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn start(&self, mode: TransferMode, sources: &[&PathBuf]) -> i64 {
        let sources = sources.iter().map(|p| p.to_path_buf()).collect();
        self.operations
            .transfer(mode, sources, self.path("to"), false)
            .unwrap()
    }

    fn event(&self) -> OperationEvent {
        self.events.recv_timeout(Duration::from_secs(20)).unwrap()
    }

    fn finish(&self, id: i64) -> Finished {
        loop {
            if let OperationEvent::Changed {
                operation,
                folders,
                created,
            } = self.event()
                && operation.id == id
                && operation.state.is_finished()
            {
                return Finished {
                    operation: *operation,
                    folders,
                    created,
                };
            }
        }
    }

    fn answer(&self, id: i64, action: ConflictAction, apply_to_all: bool) {
        loop {
            if let OperationEvent::Changed { operation, .. } = self.event()
                && let Some(conflict) = operation.conflict
            {
                let request = ResolveRequest {
                    operation_id: id,
                    conflict_id: conflict.id,
                    action,
                    apply_to_all,
                };
                return self.operations.resolve(&request).unwrap();
            }
        }
    }

    fn undo(&self, id: i64) -> Finished {
        self.finish(self.operations.undo(id).unwrap())
    }
}

fn target(path: &Path) -> Target {
    let metadata = fs::symlink_metadata(path).unwrap();
    Target {
        path: path.to_path_buf(),
        directory: metadata.is_dir(),
        created: metadata.creation_time(),
    }
}

fn junction(link: &Path, to: &Path) {
    let output = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([link, to])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn copies_files_and_folders_and_undoes_it() {
    let bench = Bench::new();
    let file = bench.write("from/数据.txt", "one");
    bench.write("from/folder/deep/two.txt", "two");
    let folder = bench.path("from/folder");

    let id = bench.start(TransferMode::Copy, &[&file, &folder]);
    let done = bench.finish(id);
    assert_eq!(done.operation.state, OperationState::Succeeded);
    assert_eq!(done.operation.done_bytes, 6);
    assert_eq!(done.created, ["数据.txt", "folder"]);
    assert_eq!(done.folders, [bench.path("to").display().to_string()]);
    assert_eq!(bench.read("to/folder/deep/two.txt"), "two");
    assert_eq!(bench.names("to"), ["folder", "数据.txt"]);
    assert_eq!(bench.names("from"), ["folder", "数据.txt"]);

    assert!(done.operation.can_undo);
    let undone = bench.undo(id);
    assert_eq!(undone.operation.state, OperationState::Succeeded);
    assert!(!undone.operation.can_undo);
    assert!(bench.names("to").is_empty());
    assert_eq!(
        bench.names("bin").len(),
        2,
        "copies are recycled, not deleted"
    );
    assert_eq!(
        bench.operations.undo(id).unwrap_err().code,
        ErrorCode::Unsupported
    );
}

#[test]
fn undo_keeps_a_copy_that_was_edited() {
    let bench = Bench::new();
    bench.write("from/folder/a.txt", "a");
    let id = bench.start(TransferMode::Copy, &[&bench.path("from/folder")]);
    bench.finish(id);
    bench.write("to/folder/new work.txt", "mine");
    let undone = bench.undo(id);
    assert_eq!(undone.operation.state, OperationState::Failed);
    assert_eq!(
        undone.operation.failures[0].error.code,
        ErrorCode::StaleEntry
    );
    assert_eq!(bench.read("to/folder/new work.txt"), "mine");
}

#[test]
fn moves_within_a_volume_and_undoes_it() {
    let bench = Bench::new();
    let folder = bench.path("from/folder");
    bench.write("from/folder/a.txt", "a");
    let before = identity(&folder).unwrap();
    let id = bench.start(TransferMode::Move, &[&folder]);
    let done = bench.finish(id);
    assert_eq!(done.operation.state, OperationState::Succeeded);
    assert_eq!(done.folders.len(), 2);
    assert!(!folder.exists());
    assert_eq!(identity(&bench.path("to/folder")).unwrap(), before);
    bench.write("to/folder/b.txt", "added later");
    assert_eq!(bench.undo(id).operation.state, OperationState::Succeeded);
    assert_eq!(bench.names("from/folder"), ["a.txt", "b.txt"]);
}

#[test]
fn moves_across_volumes() {
    let bench = Bench::new();
    let elsewhere = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let volume = |path: &Path| identity(path).unwrap().volume;
    if volume(elsewhere.path()) == volume(bench.root.path()) {
        eprintln!("skipped: only one volume is available");
        return;
    }
    let source = elsewhere.path().join("folder");
    fs::create_dir_all(source.join("sub")).unwrap();
    fs::write(source.join("sub/read only.txt"), "data").unwrap();
    let read_only = source.join("sub/read only.txt");
    let mut permissions = fs::metadata(&read_only).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&read_only, permissions).unwrap();

    let id = bench.start(TransferMode::Move, &[&source]);
    let done = bench.finish(id);
    assert_eq!(
        done.operation.state,
        OperationState::Succeeded,
        "{:?}",
        done.operation.failures
    );
    assert!(!source.exists());
    assert_eq!(bench.read("to/folder/sub/read only.txt"), "data");

    assert_eq!(bench.undo(id).operation.state, OperationState::Succeeded);
    assert_eq!(fs::read_to_string(&read_only).unwrap(), "data");
    assert!(bench.names("to").is_empty());

    // One unreadable file: nothing is moved and nothing is lost.
    fs::write(source.join("locked.txt"), "x").unwrap();
    let held = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(source.join("locked.txt"))
        .unwrap();
    let failed = bench.finish(bench.start(TransferMode::Move, &[&source]));
    assert_eq!(failed.operation.state, OperationState::Failed);
    assert_eq!(failed.operation.failures[0].error.code, ErrorCode::InUse);
    assert!(bench.names("to").is_empty(), "no partial copy is left");
    assert!(read_only.exists());
    drop(held);
}

#[test]
fn keep_both_numbers_the_new_item() {
    let bench = Bench::new();
    let a = bench.write("from/a.txt", "new");
    let b = bench.write("from/b.txt", "new b");
    bench.write("to/a.txt", "old");
    bench.write("to/a (2).txt", "older");
    bench.write("to/b.txt", "old b");
    let id = bench.start(TransferMode::Copy, &[&a, &b]);
    bench.answer(id, ConflictAction::KeepBoth, true);
    let done = bench.finish(id);
    assert_eq!(done.created, ["a (3).txt", "b (2).txt"]);
    assert_eq!(bench.read("to/a.txt"), "old");
    assert_eq!(bench.read("to/a (3).txt"), "new");
}

#[test]
fn filing_away_never_asks_and_is_one_step_to_undo() {
    let bench = Bench::new();
    let a = bench.write("from/a.txt", "new");
    let b = bench.write("from/b.txt", "b");
    let gone = Target {
        path: bench.path("from/gone.txt"),
        ..target(&a)
    };
    bench.write("to/a.txt", "old");
    let targets = vec![target(&a), gone, target(&b)];
    let moved = bench
        .operations
        .file_away(targets, bench.path("to"))
        .unwrap();
    assert_eq!(moved[0].as_ref().unwrap(), &bench.path("to/a (2).txt"));
    assert_eq!(moved[1].as_ref().unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(moved[2].as_ref().unwrap(), &bench.path("to/b.txt"));
    assert_eq!(bench.read("to/a.txt"), "old");
    let history = bench.operations.history().unwrap();
    assert_eq!(history.len(), 1);
    bench.finish(bench.operations.undo(history[0].id).unwrap());
    assert_eq!(bench.read("from/a.txt"), "new");
    assert_eq!(bench.read("from/b.txt"), "b");
}

#[test]
fn replace_recycles_the_existing_item_and_undo_restores_it() {
    let bench = Bench::new();
    let a = bench.write("from/a.txt", "new");
    bench.write("to/a.txt", "old");
    let id = bench.start(TransferMode::Move, &[&a]);
    bench.answer(id, ConflictAction::Replace, false);
    assert_eq!(bench.finish(id).operation.state, OperationState::Succeeded);
    assert_eq!(bench.read("to/a.txt"), "new");
    assert_eq!(bench.names("bin").len(), 1);

    assert_eq!(bench.undo(id).operation.state, OperationState::Succeeded);
    assert_eq!(bench.read("to/a.txt"), "old");
    assert_eq!(bench.read("from/a.txt"), "new");
}

#[test]
fn replace_is_refused_when_the_existing_item_cannot_be_recycled() {
    let bench = Bench::new();
    let a = bench.write("from/unrecyclable.txt", "new");
    bench.write("to/unrecyclable.txt", "old");
    let id = bench.start(TransferMode::Copy, &[&a]);
    bench.answer(id, ConflictAction::Replace, false);
    let done = bench.finish(id);
    assert_eq!(
        done.operation.failures[0].error.code,
        ErrorCode::RecycleUnavailable
    );
    assert_eq!(bench.read("to/unrecyclable.txt"), "old");
    assert_eq!(bench.names("to").len(), 1, "no partial copy is left");
}

#[test]
fn replacing_a_folder_that_contains_the_item_is_refused() {
    let bench = Bench::new();
    let inner = bench.path("to/a/a");
    bench.write("to/a/a/x.txt", "x");
    let id = bench.start(TransferMode::Move, &[&inner]);
    bench.answer(id, ConflictAction::Replace, false);
    assert_eq!(bench.finish(id).operation.state, OperationState::Failed);
    assert_eq!(bench.read("to/a/a/x.txt"), "x");
}

#[test]
fn skip_and_cancel_leave_items_alone() {
    let bench = Bench::new();
    let a = bench.write("from/a.txt", "new");
    let b = bench.write("from/b.txt", "b");
    bench.write("to/a.txt", "old");
    let id = bench.start(TransferMode::Copy, &[&a, &b]);
    bench.answer(id, ConflictAction::Skip, false);
    let done = bench.finish(id).operation;
    assert_eq!((done.done_items, done.skipped), (1, 1));
    assert_eq!(bench.read("to/a.txt"), "old");

    let id = bench.start(TransferMode::Copy, &[&a, &b]);
    while !matches!(bench.event(), OperationEvent::Changed { operation, .. } if operation.conflict.is_some())
    {
    }
    bench.operations.cancel(id);
    let done = bench.finish(id).operation;
    assert_eq!(
        (done.state, done.done_items),
        (OperationState::Cancelled, 0)
    );
}

#[test]
fn cancelling_a_large_copy_leaves_nothing_behind() {
    let bench = Bench::new();
    let big = bench.path("from/big.bin");
    fs::write(&big, vec![1; 200 << 20]).unwrap();
    let id = bench.start(TransferMode::Copy, &[&big]);
    while !matches!(bench.event(), OperationEvent::Changed { operation, .. } if operation.total_bytes > 0)
    {
    }
    assert!(bench.operations.is_busy());
    assert!(bench.operations.stop(Duration::from_secs(10)));
    let done = bench.finish(id).operation;
    // A very fast disk may finish first; both outcomes must be consistent.
    if done.state == OperationState::Cancelled {
        assert!(bench.names("to").is_empty());
    } else {
        assert_eq!(bench.names("to"), ["big.bin"]);
    }
    assert!(big.exists());
}

#[test]
fn duplicating_in_place_picks_a_name_without_asking() {
    let bench = Bench::new();
    let a = bench.write("to/a.txt", "a");
    for expected in ["a - Copy.txt", "a - Copy (2).txt"] {
        let done = bench.finish(bench.start(TransferMode::Copy, &[&a]));
        assert_eq!(done.created, [expected]);
    }
    let moved = bench
        .finish(bench.start(TransferMode::Move, &[&a]))
        .operation;
    assert_eq!((moved.skipped, moved.done_items), (1, 0));
    assert_eq!(bench.read("to/a.txt"), "a");
}

#[test]
fn a_folder_cannot_go_inside_itself_even_through_a_junction() {
    let bench = Bench::new();
    let to = bench.path("to");
    bench.write("to/keep.txt", "x");
    fs::create_dir(bench.path("to/inner")).unwrap();
    junction(&bench.path("alias"), &bench.path("to/inner"));
    for destination in ["to", "to/inner", "alias"] {
        for mode in [TransferMode::Copy, TransferMode::Move] {
            let id = bench
                .operations
                .transfer(mode, vec![to.clone()], bench.path(destination), false)
                .unwrap();
            let done = bench.finish(id).operation;
            assert_eq!(done.state, OperationState::Failed, "{destination} {mode:?}");
        }
    }
    assert_eq!(bench.names("to"), ["inner", "keep.txt"]);
}

#[test]
fn links_inside_a_folder_are_never_followed() {
    let bench = Bench::new();
    let outside = bench.write("outside/precious.txt", "keep");
    bench.write("from/folder/a.txt", "a");
    junction(&bench.path("from/folder/link"), &bench.path("outside"));

    let copied = bench.finish(bench.start(TransferMode::Copy, &[&bench.path("from/folder")]));
    assert_eq!(copied.operation.state, OperationState::Partial);
    assert_eq!(copied.operation.failures[0].name, r"folder\link");
    assert_eq!(bench.names("to/folder"), ["a.txt"]);

    let folder = target(&bench.path("from/folder"));
    let id = bench.operations.delete(vec![folder], true).unwrap();
    let done = bench.finish(id).operation;
    assert_eq!(done.state, OperationState::Succeeded);
    assert!(!done.can_undo);
    assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");

    junction(&bench.path("from/direct"), &bench.path("outside"));
    let link = target(&bench.path("from/direct"));
    let id = bench.operations.delete(vec![link], true).unwrap();
    assert_eq!(bench.finish(id).operation.state, OperationState::Succeeded);
    assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");
}

#[test]
fn recycles_and_restores_and_reports_what_cannot_be_recycled() {
    let bench = Bench::new();
    let a = bench.write("from/a.txt", "a");
    let b = bench.write("from/unrecyclable.txt", "b");
    let id = bench
        .operations
        .delete(vec![target(&a), target(&b)], false)
        .unwrap();
    let done = bench.finish(id).operation;
    assert_eq!(done.state, OperationState::Partial);
    assert_eq!(done.failures[0].error.code, ErrorCode::RecycleUnavailable);
    assert!(b.exists() && !a.exists());

    // The old place is taken: nothing is overwritten, and undo can be retried.
    bench.write("from/a.txt", "newer");
    let undone = bench.undo(id).operation;
    assert_eq!(undone.failures[0].error.code, ErrorCode::Conflict);
    assert_eq!(bench.read("from/a.txt"), "newer");
    fs::remove_file(&a).unwrap();
    assert_eq!(bench.undo(id).operation.state, OperationState::Succeeded);
    assert_eq!(bench.read("from/a.txt"), "a");
}

#[test]
fn an_item_that_was_swapped_is_not_deleted() {
    let bench = Bench::new();
    let a = bench.write("from/a.txt", "seen by the user");
    let mut seen = target(&a);
    seen.created -= 1;
    let id = bench.operations.delete(vec![seen], true).unwrap();
    let done = bench.finish(id).operation;
    assert_eq!(done.failures[0].error.code, ErrorCode::StaleEntry);
    assert!(a.exists());
}

#[test]
fn renames_validates_and_undoes() {
    let bench = Bench::new();
    let a = bench.write("from/a.txt", "a");
    bench.write("from/b.txt", "b");
    let rename = |name: &str| bench.operations.rename(target(&a), name.into());
    assert_eq!(rename("b.txt").unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(
        rename(r"..\c.txt").unwrap_err().code,
        ErrorCode::InvalidPath
    );
    let renamed = rename("A.TXT").unwrap();
    assert_eq!(bench.names("from"), ["A.TXT", "b.txt"]);
    assert_eq!(renamed.kind, OperationKind::Rename);
    assert_eq!(
        bench.undo(renamed.id).operation.state,
        OperationState::Succeeded
    );
    assert_eq!(bench.names("from"), ["a.txt", "b.txt"]);
}

#[test]
fn a_new_folder_is_removed_by_undo_only_while_empty() {
    let bench = Bench::new();
    let first = bench.operations.create_folder(bench.path("to")).unwrap();
    let second = bench.operations.create_folder(bench.path("to")).unwrap();
    assert_eq!(
        (&*first.name, &*second.name),
        ("New folder", "New folder (2)")
    );
    bench.write("to/New folder/work.txt", "x");
    let undone = bench.undo(first.id).operation;
    assert_eq!(undone.failures[0].error.code, ErrorCode::Conflict);
    assert_eq!(
        bench.undo(second.id).operation.state,
        OperationState::Succeeded
    );
    assert_eq!(bench.names("to"), ["New folder"]);
}

#[test]
fn long_paths_and_trailing_dots_survive() {
    let bench = Bench::new();
    let mut deep = verbatim(&bench.path("from/deep"));
    for _ in 0..12 {
        deep.push("d".repeat(40));
    }
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("odd."), "x").unwrap();
    let source = bench.path("from/deep");
    let copied = bench.finish(bench.start(TransferMode::Copy, &[&source]));
    assert_eq!(copied.operation.state, OperationState::Succeeded);
    let relative = deep.strip_prefix(verbatim(&bench.path("from"))).unwrap();
    let odd = verbatim(&bench.path("to")).join(relative).join("odd.");
    assert_eq!(fs::read_to_string(odd).unwrap(), "x");
    let id = bench
        .operations
        .delete(vec![target(&source)], true)
        .unwrap();
    assert_eq!(bench.finish(id).operation.state, OperationState::Succeeded);
    assert!(!source.exists());
}

#[test]
fn a_missing_destination_is_reported() {
    let bench = Bench::new();
    let a = bench.write("from/a.txt", "a");
    for mode in [TransferMode::Copy, TransferMode::Move] {
        let id = bench
            .operations
            .transfer(mode, vec![a.clone()], bench.path("gone"), false)
            .unwrap();
        let done = bench.finish(id).operation;
        assert_eq!(done.failures[0].error.code, ErrorCode::NotFound);
    }
    assert!(a.exists());
}

#[test]
fn a_denied_folder_is_reported_and_the_rest_is_copied() {
    let bench = Bench::new();
    bench.write("from/folder/open.txt", "x");
    bench.write("from/folder/denied/secret.txt", "x");
    let denied = bench.path("from/folder/denied");
    let icacls = |args: &[&str]| {
        let output = Command::new("icacls").arg(&denied).args(args).output();
        assert!(output.unwrap().status.success());
    };
    icacls(&["/deny", "*S-1-1-0:(RD)"]);
    let done = bench.finish(bench.start(TransferMode::Copy, &[&bench.path("from/folder")]));
    icacls(&["/remove:d", "*S-1-1-0"]);
    assert_eq!(done.operation.state, OperationState::Partial);
    assert_eq!(
        done.operation.failures[0].error.code,
        ErrorCode::AccessDenied
    );
    assert_eq!(bench.names("to/folder"), ["open.txt"]);
}

#[test]
fn clipboard_paths_must_name_ordinary_items() {
    let bench = Bench::new();
    for path in [
        r"\.\PhysicalDrive0",
        r"\?\C:\a",
        r"relative\a",
        r"C:a",
        r"C:\",
        r"C:\a\..\b",
        r"C:\a.txt:stream",
    ] {
        let error = bench
            .operations
            .transfer(
                TransferMode::Copy,
                vec![path.into()],
                bench.path("to"),
                false,
            )
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidPath, "{path}");
    }
    assert!(bench.operations.history().unwrap().is_empty());
}

#[test]
fn cloud_only_files_are_not_downloaded_without_consent() {
    let bench = Bench::new();
    bench.write("from/folder/local.txt", "x");
    let online = bench.write("from/folder/online.txt", "x");
    // FILE_ATTRIBUTE_OFFLINE marks the file without a cloud provider.
    nexus_platform_win::set_attributes(&online, 0x1000).unwrap();
    let sources = vec![bench.path("from/folder")];
    let copy = |allow| {
        let to = bench.path("to");
        let id = bench
            .operations
            .transfer(TransferMode::Copy, sources.clone(), to, allow);
        bench.finish(id.unwrap()).operation
    };
    let refused = copy(false);
    assert_eq!(refused.state, OperationState::Failed);
    assert_eq!(refused.failures[0].error.code, ErrorCode::HydrationRequired);
    assert!(bench.names("to").is_empty());
    assert_eq!(copy(true).state, OperationState::Succeeded);
}
