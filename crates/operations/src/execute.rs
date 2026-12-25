use std::{
    collections::BTreeSet,
    ffi::OsStr,
    fs::{self, Metadata},
    io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use nexus_filesystem::{is_directory, modified_ms};
use nexus_platform_win::{FileIdentity, identity, rename, verbatim};
use nexus_shared_types::{
    ConflictAction, EntryKind, ErrorCode, ItemDetails, NexusError, OperationKind,
};

use crate::{
    bin::RecycleBin,
    copy::{Manifest, Survey, copy_tree, delete_tree, fingerprint, remove_originals, survey},
    job::{Cancelled, Job},
    journal::{Effect, ItemStatus, Journal},
    manager::TransferMode,
    naming::{Numbering, alternative},
};

/// Beyond this, new items are not named one by one: see `created`.
const MAX_CREATED_NAMES: usize = 10_000;
const MAX_NAME_ATTEMPTS: u32 = 10_000;
const ERROR_NOT_SAME_DEVICE: i32 = 17;
const NEW_FOLDER: &str = "New folder";

/// Something to act on. `created` is its creation time when the user saw it.
#[derive(Clone, Debug)]
pub struct Item {
    pub path: PathBuf,
    pub created: Option<u64>,
}

pub enum Work {
    Transfer {
        mode: TransferMode,
        folder: PathBuf,
        items: Vec<Item>,
        allow_hydration: bool,
        /// Decides about names that are taken, instead of the user.
        conflicts: Option<ConflictAction>,
    },
    Recycle(Vec<Item>),
    Delete(Vec<Item>),
    Rename {
        item: Item,
        name: String,
    },
    CreateFolder(PathBuf),
    Undo(OperationKind, i64),
}

/// Why an item was not processed.
enum Stop {
    Cancelled,
    Skipped,
    Failed(NexusError),
}

impl From<Cancelled> for Stop {
    fn from(_: Cancelled) -> Self {
        Self::Cancelled
    }
}

impl From<NexusError> for Stop {
    fn from(error: NexusError) -> Self {
        Self::Failed(error)
    }
}

impl From<io::Error> for Stop {
    fn from(error: io::Error) -> Self {
        Self::Failed(NexusError::from_io(&error))
    }
}

type Outcome<T> = Result<T, Stop>;

fn error(code: ErrorCode, message: &str) -> NexusError {
    NexusError::new(code, message)
}

fn journal_failure<E>(_: E) -> NexusError {
    error(
        ErrorCode::IoError,
        "Nexus could not write its operation history, so it changed nothing.",
    )
}

pub fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn metadata(path: &Path) -> io::Result<Metadata> {
    fs::symlink_metadata(verbatim(path))
}

/// Whether anything has this name, including a broken link. An unreadable item
/// counts as existing.
fn exists(path: &Path) -> bool {
    !matches!(metadata(path), Err(e) if e.kind() == io::ErrorKind::NotFound)
}

fn details(metadata: &Metadata) -> ItemDetails {
    let directory = is_directory(metadata.file_attributes());
    ItemDetails {
        kind: if directory {
            EntryKind::Directory
        } else {
            EntryKind::File
        },
        size: (!directory).then(|| metadata.file_size()),
        modified_ms: modified_ms(metadata),
    }
}

/// Reads the live item and refuses one that merely has the expected name.
fn inspect(item: &Item) -> Result<Metadata, NexusError> {
    let metadata = metadata(&item.path).map_err(|e| NexusError::from_io(&e))?;
    if item
        .created
        .is_some_and(|created| created != metadata.creation_time())
    {
        return Err(error(
            ErrorCode::StaleEntry,
            "It was replaced by another item. Refresh the folder and try again.",
        ));
    }
    Ok(metadata)
}

/// Identities of a folder and everything above it, after following links, so
/// that every path to the same place gives the same answer.
fn lineage(folder: &Path) -> Vec<FileIdentity> {
    fs::canonicalize(verbatim(folder))
        .unwrap_or_else(|_| folder.to_path_buf())
        .ancestors()
        .filter_map(|path| identity(path).ok())
        .collect()
}

/// Whether `path` is `folder` or lies inside it. Identities also catch
/// aliases such as junctions and mapped drives; paths cover filesystems
/// without identities.
fn is_within(path: &Path, lineage: &[FileIdentity], folder: &Path) -> bool {
    if identity(folder).is_ok_and(|id| lineage.contains(&id)) {
        return true;
    }
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    Path::new(&lower(path)).starts_with(lower(folder))
}

pub struct Run<'a> {
    pub id: i64,
    pub job: &'a Job,
    pub journal: &'a Mutex<Journal>,
    pub bin: &'a dyn RecycleBin,
    /// Folders whose contents changed.
    pub folders: BTreeSet<PathBuf>,
    /// Names of new items, or nothing if there are too many to name them all.
    pub created: Vec<String>,
    pub appeared: usize,
}

impl Run<'_> {
    pub fn perform(&mut self, work: Work) -> Result<(), Cancelled> {
        match work {
            Work::Transfer {
                mode,
                folder,
                items,
                allow_hydration,
                conflicts,
            } => Transfer {
                lineage: lineage(&folder),
                mode,
                folder,
                allow_hydration,
                standing: conflicts,
            }
            .run(self, &items),
            Work::Recycle(items) => self.each(&items, |run, position, item| {
                inspect(item)?;
                let identity = identity(&item.path).ok();
                run.start(position, None)?;
                let recycled = run.bin.recycle(&item.path)?;
                run.touched(&item.path);
                Ok(Effect {
                    recycled: Some(recycled),
                    identity,
                    ..Effect::default()
                })
            }),
            Work::Delete(items) => self.each(&items, |run, position, item| {
                inspect(item)?;
                run.start(position, None)?;
                // A folder may be partly deleted even if this fails.
                run.touched(&item.path);
                delete_tree(&item.path)?;
                Ok(Effect::default())
            }),
            Work::Rename { item, name } => self.each(&[item], |run, position, item| {
                inspect(item)?;
                let target = item.path.with_file_name(&name);
                run.start(position, Some(&target))?;
                rename(&item.path, &target)?;
                run.appeared(&target);
                Ok(Effect {
                    identity: identity(&target).ok(),
                    target: Some(target),
                    ..Effect::default()
                })
            }),
            Work::CreateFolder(folder) => {
                let item = Item {
                    path: folder.join(NEW_FOLDER),
                    created: None,
                };
                self.each(&[item], |run, position, item| {
                    run.create_folder(position, &item.path)
                })
            }
            Work::Undo(kind, id) => self.undo(kind, id),
        }
    }

    fn journal(&self) -> std::sync::MutexGuard<'_, Journal> {
        self.journal.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records that an item is about to change. Must succeed first.
    fn start(&self, position: u32, target: Option<&Path>) -> Result<(), NexusError> {
        self.journal()
            .start_item(self.id, position, target)
            .map_err(journal_failure)
    }

    fn touched(&mut self, path: &Path) {
        if let Some(parent) = path.parent() {
            self.folders.insert(parent.to_path_buf());
        }
    }

    fn appeared(&mut self, path: &Path) {
        self.touched(path);
        self.appeared += 1;
        if self.appeared <= MAX_CREATED_NAMES {
            self.created.push(display_name(path));
        } else {
            self.created.clear();
        }
    }

    fn each(
        &mut self,
        items: &[Item],
        mut process: impl FnMut(&mut Self, u32, &Item) -> Outcome<Effect>,
    ) -> Result<(), Cancelled> {
        for (position, item) in (0..).zip(items) {
            self.job.check()?;
            let outcome = process(self, position, item);
            self.settle(position, &item.path, outcome)?;
        }
        Ok(())
    }

    fn settle(
        &mut self,
        position: u32,
        source: &Path,
        outcome: Outcome<Effect>,
    ) -> Result<(), Cancelled> {
        let (status, effect) = match outcome {
            Ok(effect) => {
                self.job.advance(|operation| operation.done_items += 1);
                // Undo must be able to recognize the item.
                let status = if effect.identity.is_some() {
                    ItemStatus::Done
                } else {
                    ItemStatus::Final
                };
                (status, effect)
            }
            Err(Stop::Skipped) => {
                self.job.advance(|operation| operation.skipped += 1);
                (ItemStatus::Skipped, Effect::default())
            }
            Err(Stop::Failed(error)) => {
                self.job.fail(display_name(source), error);
                (ItemStatus::Failed, Effect::default())
            }
            Err(Stop::Cancelled) => {
                self.record(position, ItemStatus::Skipped, &Effect::default());
                return Err(Cancelled);
            }
        };
        self.record(position, status, &effect);
        Ok(())
    }

    /// The change has happened, so a journal error cannot fail the item. It
    /// stays marked as started, which only means it cannot be undone.
    fn record(&self, position: u32, status: ItemStatus, effect: &Effect) {
        let _ = self
            .journal()
            .finish_item(self.id, position, status, effect);
    }

    fn create_folder(&mut self, position: u32, wanted: &Path) -> Outcome<Effect> {
        let mut target = wanted.to_path_buf();
        for attempt in 1..MAX_NAME_ATTEMPTS {
            self.start(position, Some(&target))?;
            match fs::create_dir(verbatim(&target)) {
                Ok(()) => {
                    self.appeared(&target);
                    let name = display_name(&target);
                    self.job.advance(|operation| operation.name = name);
                    return Ok(Effect {
                        identity: identity(&target).ok(),
                        target: Some(target),
                        ..Effect::default()
                    });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    let name = OsStr::new(NEW_FOLDER);
                    target.set_file_name(alternative(name, true, Numbering::Another, attempt));
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(no_free_name().into())
    }

    /// Moves an item to a path that must not exist, copying it if the path is
    /// on another volume. Nothing changes unless all of it can be moved.
    fn relocate(&self, from: &Path, to: &Path, staged: &Path) -> Outcome<()> {
        match rename(from, to) {
            Err(e) if e.raw_os_error() == Some(ERROR_NOT_SAME_DEVICE) => {}
            Err(e) => return Err(e.into()),
            Ok(()) => return Ok(()),
        }
        let manifest = self.stage(from, staged, true, true)?;
        if let Err(error) = rename(staged, to) {
            let _ = delete_tree(staged);
            return Err(error.into());
        }
        remove_originals(&manifest).map_err(original_remains)?;
        Ok(())
    }

    /// Copies to a temporary name. With `complete`, one problem anywhere
    /// discards the copy. Otherwise problems are reported and left out.
    fn stage(
        &self,
        source: &Path,
        staged: &Path,
        allow_hydration: bool,
        complete: bool,
    ) -> Outcome<Manifest> {
        if exists(staged) {
            return Err(error(
                ErrorCode::Conflict,
                "An unfinished copy from an earlier operation is in the way.",
            )
            .into());
        }
        let mut failures = Vec::new();
        let copied = copy_tree(source, staged, allow_hydration, self.job, &mut failures);
        let whole_item_failed = failures.iter().any(|(path, _)| path.as_os_str().is_empty());
        let discard = copied.is_err() || whole_item_failed || (complete && !failures.is_empty());
        if discard && exists(staged) {
            // Nexus created this copy under its own name just now.
            let _ = delete_tree(staged);
        }
        let manifest = copied?;
        if whole_item_failed {
            let (_, error) = failures.swap_remove(0);
            return Err(error.into());
        }
        let root = display_name(source);
        let count = failures.len();
        for (path, error) in failures {
            self.job.fail(format!("{root}\\{}", path.display()), error);
        }
        if discard {
            return Err(error(
                ErrorCode::IoError,
                &format!("{count} items inside could not be copied, so it was not moved."),
            )
            .into());
        }
        Ok(manifest)
    }

    fn undo(&mut self, kind: OperationKind, original: i64) -> Result<(), Cancelled> {
        // The items were recorded by the manager in the same order.
        let items = self.journal().done_items(original).unwrap_or_default();
        for (position, item) in (0..).zip(items) {
            self.job.check()?;
            let shown = item.effect.target.as_ref().unwrap_or(&item.source).clone();
            let outcome = self.undo_one(kind, position, &item.source, &item.effect);
            if outcome.is_ok() {
                let _ = self
                    .journal()
                    .set_status(original, item.position, ItemStatus::Undone);
            }
            self.settle(position, &shown, outcome)?;
        }
        Ok(())
    }

    fn undo_one(
        &mut self,
        kind: OperationKind,
        position: u32,
        source: &Path,
        effect: &Effect,
    ) -> Outcome<Effect> {
        let impossible = || error(ErrorCode::Unsupported, "This can’t be undone.");
        let now_at = if kind == OperationKind::Recycle {
            &effect.recycled
        } else {
            &effect.target
        };
        let now_at = now_at.as_deref().ok_or_else(impossible)?;
        let found = identity(now_at).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => error(
                ErrorCode::NotFound,
                "It was moved, renamed or deleted since.",
            ),
            _ => NexusError::from_io(&e),
        })?;
        if Some(found) != effect.identity {
            return Err(error(
                ErrorCode::StaleEntry,
                "Another item has taken its place since.",
            )
            .into());
        }
        self.start(position, Some(source))?;
        match kind {
            OperationKind::Recycle | OperationKind::Move | OperationKind::Rename => {
                self.relocate(now_at, source, &staging_path(source, self.id, position))?;
                self.appeared(source);
                if kind == OperationKind::Recycle {
                    self.bin.forget(now_at);
                    return Ok(Effect::default());
                }
            }
            OperationKind::Copy => {
                // Recycled, never deleted, and only if nobody worked on it.
                if Some(fingerprint(now_at)?) != effect.fingerprint {
                    return Err(error(
                        ErrorCode::StaleEntry,
                        "The copy was changed since, so it was kept.",
                    )
                    .into());
                }
                self.bin.recycle(now_at)?;
            }
            OperationKind::CreateFolder => {
                // Fails if anything is inside.
                fs::remove_dir(verbatim(now_at)).map_err(|e| match e.kind() {
                    io::ErrorKind::DirectoryNotEmpty => {
                        error(ErrorCode::Conflict, "The folder is no longer empty.")
                    }
                    _ => NexusError::from_io(&e),
                })?;
            }
            OperationKind::Delete | OperationKind::Undo => return Err(impossible().into()),
        }
        self.touched(now_at);
        if let Some(replaced) = &effect.replaced {
            self.restore(replaced, now_at)?;
        }
        Ok(Effect::default())
    }

    fn restore(&self, replaced: &Path, target: &Path) -> Outcome<()> {
        rename(replaced, target).map_err(|_| {
            error(
                ErrorCode::IoError,
                "The item it had replaced is still in the Recycle Bin.",
            )
        })?;
        self.bin.forget(replaced);
        Ok(())
    }
}

fn no_free_name() -> NexusError {
    error(ErrorCode::Conflict, "No unused name was found.")
}

fn original_remains(cause: NexusError) -> NexusError {
    NexusError::new(
        cause.code,
        format!(
            "It was copied, but the original could not be fully removed. {}",
            cause.message
        ),
    )
}

/// A name beside the final one. Short, because names are limited in length.
fn staging_path(target: &Path, operation: i64, position: u32) -> PathBuf {
    target.with_file_name(format!("{operation}-{position}.nexus-partial"))
}

struct Transfer {
    mode: TransferMode,
    folder: PathBuf,
    /// Identities of the destination and the folders above it.
    lineage: Vec<FileIdentity>,
    allow_hydration: bool,
    /// The user's answer for all remaining conflicts.
    standing: Option<ConflictAction>,
}

impl Transfer {
    fn run(&mut self, run: &mut Run<'_>, items: &[Item]) -> Result<(), Cancelled> {
        let mut found = Survey::default();
        for item in items {
            if self.copies_data(&item.path) {
                survey(&item.path, &mut found, run.job)?;
            }
            if found.cloud_only && !self.allow_hydration {
                // Nothing has changed yet, so the user can agree and repeat.
                let message = "It includes files stored online, which must be downloaded first.";
                run.job.fail(
                    display_name(&item.path),
                    error(ErrorCode::HydrationRequired, message),
                );
                return Ok(());
            }
        }
        run.job
            .update(|operation| operation.total_bytes = found.bytes);
        run.each(items, |run, position, item| self.one(run, position, item))
    }

    fn copies_data(&self, source: &Path) -> bool {
        self.mode == TransferMode::Copy
            || identity(source).ok().map(|id| id.volume) != self.lineage.first().map(|id| id.volume)
    }

    fn one(&mut self, run: &mut Run<'_>, position: u32, item: &Item) -> Outcome<Effect> {
        let source = &item.path;
        let incoming = inspect(item)?;
        let directory = is_directory(incoming.file_attributes());
        let (Some(name), Some(parent)) = (source.file_name(), source.parent()) else {
            return Err(error(ErrorCode::Unsupported, "A drive can’t be copied or moved.").into());
        };
        if directory && !incoming.is_symlink() && is_within(&self.folder, &self.lineage, source) {
            return Err(error(
                ErrorCode::Unsupported,
                "A folder can’t be placed inside itself.",
            )
            .into());
        }
        let parents = lineage(parent);
        let same_folder = match (parents.first(), self.lineage.first()) {
            (Some(parent), Some(folder)) => parent == folder,
            _ => parent == self.folder,
        };
        if same_folder && self.mode == TransferMode::Move {
            return Err(Stop::Skipped);
        }

        let mut numbering = same_folder.then_some(Numbering::Duplicate);
        let mut attempt = 0;
        let mut target = self.folder.join(name);
        let staged_path = staging_path(&target, run.id, position);
        let mut staged: Option<Manifest> = None;
        let result = loop {
            let mut replace = false;
            if exists(&target) {
                if numbering.is_none() {
                    match self.decide(run, &incoming, &target) {
                        Ok(ConflictAction::KeepBoth) => numbering = Some(Numbering::Another),
                        Ok(ConflictAction::Replace) => replace = true,
                        Ok(ConflictAction::Skip) => break Err(Stop::Skipped),
                        Err(cancelled) => break Err(cancelled.into()),
                    }
                }
                if let Some(numbering) = numbering {
                    attempt += 1;
                    if attempt > MAX_NAME_ATTEMPTS {
                        break Err(no_free_name().into());
                    }
                    target.set_file_name(alternative(name, directory, numbering, attempt));
                    continue;
                }
                if replace && is_within(parent, &parents, &target) {
                    break Err(error(
                        ErrorCode::Unsupported,
                        "The existing item contains the one you are adding, so it can’t be \
                         replaced.",
                    )
                    .into());
                }
            }
            if let Err(error) = run.start(position, Some(&target)) {
                break Err(error.into());
            }
            if staged.is_none() && self.copies_data(source) {
                let moving = self.mode == TransferMode::Move;
                match run.stage(source, &staged_path, self.allow_hydration, moving) {
                    Ok(copy) => staged = Some(copy),
                    Err(stop) => break Err(stop),
                }
            }
            let ready = if staged.is_some() {
                &staged_path
            } else {
                source
            };
            match publish(run, ready, &target, replace) {
                Ok(replaced) => break Ok(replaced),
                // Something took the name in the meantime: decide again.
                Err(e) if e.code == ErrorCode::Conflict => {}
                Err(e) => break Err(e.into()),
            }
        };
        let replaced = match result {
            Ok(replaced) => replaced,
            Err(stop) => {
                if staged.is_some() {
                    // Nexus created this copy under its own name just now.
                    let _ = delete_tree(&staged_path);
                }
                return Err(stop);
            }
        };
        run.appeared(&target);
        let mut effect = Effect {
            identity: identity(&target).ok(),
            replaced,
            ..Effect::default()
        };
        if self.mode == TransferMode::Move {
            run.touched(source);
            if let Some(manifest) = &staged {
                remove_originals(manifest).map_err(original_remains)?;
            }
        } else {
            effect.fingerprint = fingerprint(&target).ok();
            if effect.fingerprint.is_none() {
                // Undo would mistake the copy for a move.
                effect.identity = None;
            }
        }
        effect.target = Some(target);
        Ok(effect)
    }

    fn decide(
        &mut self,
        run: &Run<'_>,
        incoming: &Metadata,
        target: &Path,
    ) -> Result<ConflictAction, Cancelled> {
        if let Some(action) = self.standing {
            return Ok(action);
        }
        let existing = metadata(target).map_or(
            ItemDetails {
                kind: EntryKind::File,
                size: None,
                modified_ms: None,
            },
            |metadata| details(&metadata),
        );
        let (action, for_all) = run
            .job
            .ask(display_name(target), details(incoming), existing)?;
        if for_all {
            self.standing = Some(action);
        }
        Ok(action)
    }
}

/// Gives a finished item its final name. With `replace`, the existing item is
/// recycled first, and put back if the new one cannot take its place.
fn publish(
    run: &Run<'_>,
    ready: &Path,
    target: &Path,
    replace: bool,
) -> Result<Option<PathBuf>, NexusError> {
    let replaced = replace.then(|| run.bin.recycle(target)).transpose()?;
    match rename(ready, target) {
        Ok(()) => Ok(replaced),
        Err(e) => {
            if let Some(replaced) = &replaced {
                let _ = run.restore(replaced, target);
            }
            Err(NexusError::from_io(&e))
        }
    }
}
