use std::{
    fs::{self, Metadata},
    hash::{DefaultHasher, Hash, Hasher},
    io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

use nexus_filesystem::{is_cloud_only, is_directory};
use nexus_platform_win::{copy_file, set_attributes, verbatim};
use nexus_shared_types::{ErrorCode, NexusError};

use crate::job::{Cancelled, Job};

const READ_ONLY: u32 = 0x1;
/// `READONLY`, `HIDDEN` and `SYSTEM`.
const KEPT_FOLDER_ATTRIBUTES: u32 = 0x1 | 0x2 | 0x4;

fn failed(error: &io::Error) -> NexusError {
    NexusError::from_io(error)
}

/// A file as it was when it was copied.
struct CopiedFile {
    path: PathBuf,
    size: u64,
    modified: u64,
}

/// What a copy contains, so that a move can remove exactly that.
#[derive(Default)]
pub struct Manifest {
    files: Vec<CopiedFile>,
    /// Parents come before their children.
    folders: Vec<PathBuf>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Survey {
    pub bytes: u64,
    /// Copying would download files from a cloud provider.
    pub cloud_only: bool,
}

impl Survey {
    fn add(&mut self, file: &Metadata) {
        self.bytes += file.file_size();
        self.cloud_only |= is_cloud_only(file.file_attributes());
    }
}

/// Looks at what a copy would transfer. Links are not followed; unreadable
/// folders count as empty and are reported later, by the copy itself.
pub fn survey(path: &Path, survey: &mut Survey, job: &Job) -> Result<(), Cancelled> {
    let mut pending = vec![verbatim(path)];
    while let Some(path) = pending.pop() {
        job.check()?;
        let Ok(metadata) = fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.is_symlink() {
            continue;
        }
        if !metadata.is_dir() {
            survey.add(&metadata);
            continue;
        }
        for entry in fs::read_dir(&path).into_iter().flatten().flatten() {
            job.check()?;
            match entry.metadata() {
                Ok(metadata) if metadata.is_symlink() => {}
                Ok(metadata) if metadata.is_dir() => pending.push(entry.path()),
                Ok(metadata) => survey.add(&metadata),
                Err(_) => {}
            }
        }
    }
    Ok(())
}

/// Copies a file or a whole folder to a path that does not exist yet.
///
/// Problems inside a folder are collected in `failures` with the path below
/// `source`, and the rest of the folder is still copied. An empty path means
/// `source` itself could not be copied.
pub fn copy_tree(
    source: &Path,
    target: &Path,
    allow_hydration: bool,
    job: &Job,
    failures: &mut Vec<(PathBuf, NexusError)>,
) -> Result<Manifest, Cancelled> {
    let root = verbatim(source);
    let mut manifest = Manifest::default();
    // Applied last: a read-only folder may refuse new files on some systems.
    let mut attributes = Vec::new();
    let mut pending = vec![(root.clone(), verbatim(target))];
    while let Some((source, target)) = pending.pop() {
        job.check()?;
        let mut fail = |path: &Path, error: NexusError| {
            let below = path.strip_prefix(&root).unwrap_or(path);
            failures.push((below.to_path_buf(), error));
        };
        let metadata = match fs::symlink_metadata(&source) {
            Ok(metadata) => metadata,
            Err(error) => {
                fail(&source, failed(&error));
                continue;
            }
        };
        if !is_directory(metadata.file_attributes()) {
            match copy_one(&source, &target, &metadata, allow_hydration, job) {
                Ok(()) => manifest.files.push(CopiedFile {
                    path: source,
                    size: metadata.file_size(),
                    modified: metadata.last_write_time(),
                }),
                Err(error) => {
                    job.check()?;
                    fail(&source, error);
                }
            }
            continue;
        }
        if metadata.is_symlink() {
            fail(
                &source,
                NexusError::new(ErrorCode::Unsupported, "Links to folders can’t be copied."),
            );
            continue;
        }
        let entries = fs::read_dir(&source).and_then(|entries| {
            fs::create_dir(&target)?;
            Ok(entries)
        });
        match entries {
            Err(error) => fail(&source, failed(&error)),
            Ok(entries) => {
                for entry in entries {
                    match entry {
                        Ok(entry) => pending.push((entry.path(), target.join(entry.file_name()))),
                        Err(error) => fail(&source, failed(&error)),
                    }
                }
                let kept = metadata.file_attributes() & KEPT_FOLDER_ATTRIBUTES;
                if kept != 0 {
                    attributes.push((target, kept));
                }
                manifest.folders.push(source);
            }
        }
    }
    for (path, kept) in attributes {
        // Cosmetic: the contents are complete either way.
        let _ = set_attributes(&path, kept);
    }
    Ok(manifest)
}

fn copy_one(
    source: &Path,
    target: &Path,
    metadata: &Metadata,
    allow_hydration: bool,
    job: &Job,
) -> Result<(), NexusError> {
    if is_cloud_only(metadata.file_attributes()) && !allow_hydration {
        return Err(NexusError::new(
            ErrorCode::HydrationRequired,
            "This file is stored online and must be downloaded first.",
        ));
    }
    let before = job.operation().done_bytes;
    let size = metadata.file_size();
    let result = copy_file(source, target, &mut |copied| {
        // Alternate data streams can exceed the size of the file.
        job.advance(|operation| operation.done_bytes = before + copied.min(size));
        !job.is_cancelled()
    });
    job.advance(|operation| operation.done_bytes = before + size);
    result.map_err(|error| failed(&error))?;
    // Reports success only for a copy that is as long as the original.
    let copied = fs::symlink_metadata(target).map_err(|error| failed(&error))?;
    if copied.file_size() != size && !metadata.is_symlink() {
        let _ = fs::remove_file(target);
        return Err(NexusError::new(
            ErrorCode::IoError,
            "The file changed while it was being copied.",
        ));
    }
    Ok(())
}

/// Removes the originals after a verified copy to another volume. Anything
/// that changed or appeared since it was copied is kept.
pub fn remove_originals(manifest: &Manifest) -> Result<(), NexusError> {
    let mut first_error = None;
    for file in &manifest.files {
        let removed = fs::symlink_metadata(&file.path)
            .map_err(|error| failed(&error))
            .and_then(|metadata| {
                if metadata.file_size() != file.size || metadata.last_write_time() != file.modified
                {
                    return Err(NexusError::new(
                        ErrorCode::StaleEntry,
                        "It changed while it was being moved.",
                    ));
                }
                remove_file(&file.path, &metadata)
            });
        first_error = first_error.or(removed.err());
    }
    for folder in manifest.folders.iter().rev() {
        // Fails, as it should, if the folder is not empty.
        let removed = fs::symlink_metadata(folder)
            .and_then(|metadata| {
                clear_read_only(folder, &metadata)?;
                fs::remove_dir(folder)
            })
            .map_err(|error| failed(&error));
        first_error = first_error.or(removed.err());
    }
    first_error.map_or(Ok(()), Err)
}

fn clear_read_only(path: &Path, metadata: &Metadata) -> io::Result<()> {
    let attributes = metadata.file_attributes();
    if attributes & READ_ONLY != 0 {
        set_attributes(path, attributes & !READ_ONLY)?;
    }
    Ok(())
}

fn remove_file(path: &Path, metadata: &Metadata) -> Result<(), NexusError> {
    clear_read_only(path, metadata)
        .and_then(|()| fs::remove_file(path))
        .map_err(|error| {
            // Leave a file that could not be deleted as it was.
            let _ = set_attributes(path, metadata.file_attributes());
            failed(&error)
        })
}

/// Deletes a file, a link or a whole folder for good. Links are not followed.
pub fn delete_tree(path: &Path) -> Result<(), NexusError> {
    let path = verbatim(path);
    let metadata = fs::symlink_metadata(&path).map_err(|error| failed(&error))?;
    if !is_directory(metadata.file_attributes()) {
        return remove_file(&path, &metadata);
    }
    if metadata.is_symlink() {
        return fs::remove_dir(&path).map_err(|error| failed(&error));
    }
    fs::remove_dir_all(&path).map_err(|error| failed(&error))
}

/// Changes when anything is added, removed, resized or modified inside.
pub fn fingerprint(path: &Path) -> io::Result<u64> {
    let root = verbatim(path);
    let mut hasher = DefaultHasher::new();
    let mut pending = vec![root.clone()];
    while let Some(path) = pending.pop() {
        let metadata = fs::symlink_metadata(&path)?;
        path.strip_prefix(&root).unwrap_or(&path).hash(&mut hasher);
        if is_directory(metadata.file_attributes()) && !metadata.is_symlink() {
            let mut children = fs::read_dir(&path)?
                .map(|entry| Ok(entry?.path()))
                .collect::<io::Result<Vec<_>>>()?;
            children.sort_unstable();
            children.len().hash(&mut hasher);
            pending.append(&mut children);
        } else {
            metadata.file_size().hash(&mut hasher);
            metadata.last_write_time().hash(&mut hasher);
        }
    }
    Ok(hasher.finish())
}
