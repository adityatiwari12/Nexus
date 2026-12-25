#![expect(unsafe_code, reason = "Windows file API")]

use std::{
    ffi::{OsString, c_void},
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
};

use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, COPY_FILE_COPY_SYMLINK, COPY_FILE_FAIL_IF_EXISTS,
            COPYPROGRESSROUTINE_PROGRESS, CopyFileExW, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_FLAGS_AND_ATTRIBUTES, FILE_ID_INFO, FileIdInfo,
            GetFileInformationByHandle, GetFileInformationByHandleEx,
            LPPROGRESS_ROUTINE_CALLBACK_REASON, MOVE_FILE_FLAGS, MoveFileExW, PROGRESS_CANCEL,
            PROGRESS_CONTINUE, SetFileAttributesW,
        },
    },
    core::PCWSTR,
};

/// Identifies one file or folder, whatever its name, while it exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileIdentity {
    pub volume: u64,
    pub id: [u8; 16],
}

/// The `\\?\` form of an absolute path. Windows uses it exactly as written, so
/// long paths and names ending with a dot refer to the intended item.
pub fn verbatim(path: &Path) -> PathBuf {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return path.to_path_buf();
    };
    let (start, skipped) = match prefix.kind() {
        Prefix::Disk(_) => (r"\\?\", 0),
        Prefix::UNC(..) => (r"\\?\UNC\", 2),
        _ => return path.to_path_buf(),
    };
    // Windows would treat a forward slash as part of a name in this form.
    let units: Vec<u16> = start
        .encode_utf16()
        .chain(path.as_os_str().encode_wide().skip(skipped))
        .map(|unit| if unit == 0x2f { 0x5c } else { unit })
        .collect();
    OsString::from_wide(&units).into()
}

fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let mut wide: Vec<u16> = verbatim(path).as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    wide.push(0);
    Ok(wide)
}

/// Renames or moves within one volume. Fails if the target exists, and fails
/// rather than copying if the target is on another volume.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe {
        MoveFileExW(
            PCWSTR(from.as_ptr()),
            PCWSTR(to.as_ptr()),
            MOVE_FILE_FLAGS(0),
        )
    }
    .map_err(|_| io::Error::last_os_error())
}

type Progress<'a> = &'a mut dyn FnMut(u64) -> bool;

/// Copies one file with its attributes and alternate data streams. A symbolic
/// link is copied as a link. Fails if the target exists.
///
/// `progress` receives the bytes copied so far and returns whether to go on.
/// Windows removes the incomplete target after a failure or cancellation.
pub fn copy_file(from: &Path, to: &Path, mut progress: Progress<'_>) -> io::Result<()> {
    let (from, to) = (wide(from)?, wide(to)?);
    let data: *mut Progress<'_> = &mut progress;
    // SAFETY: both strings are NUL-terminated. `data` points to `progress`,
    // which outlives the call, and only `on_progress` uses it, on this thread.
    unsafe {
        CopyFileExW(
            PCWSTR(from.as_ptr()),
            PCWSTR(to.as_ptr()),
            Some(on_progress),
            Some(data.cast_const().cast()),
            None,
            COPY_FILE_FAIL_IF_EXISTS | COPY_FILE_COPY_SYMLINK,
        )
    }
    .map_err(|_| io::Error::last_os_error())
}

unsafe extern "system" fn on_progress(
    _total: i64,
    transferred: i64,
    _stream_size: i64,
    _stream_transferred: i64,
    _stream: u32,
    _reason: LPPROGRESS_ROUTINE_CALLBACK_REASON,
    _source: HANDLE,
    _target: HANDLE,
    data: *const c_void,
) -> COPYPROGRESSROUTINE_PROGRESS {
    // SAFETY: `copy_file` passes a pointer to its own live `Progress`, and
    // Windows calls back synchronously on the same thread.
    let progress = unsafe { &mut *data.cast_mut().cast::<Progress<'_>>() };
    if progress(u64::try_from(transferred).unwrap_or(0)) {
        PROGRESS_CONTINUE
    } else {
        PROGRESS_CANCEL
    }
}

/// Reads the identity of the item itself, never of a link's target.
pub fn identity(path: &Path) -> io::Result<FileIdentity> {
    let file = OpenOptions::new()
        .access_mode(0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(verbatim(path))?;
    full_identity(&file).or_else(|_| short_identity(&file))
}

fn full_identity(file: &File) -> io::Result<FileIdentity> {
    let mut info = FILE_ID_INFO::default();
    // SAFETY: the handle is open and the buffer has the size given.
    unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileIdInfo,
            (&raw mut info).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    }
    .map_err(|_| io::Error::last_os_error())?;
    Ok(FileIdentity {
        volume: info.VolumeSerialNumber,
        id: info.FileId.Identifier,
    })
}

/// FAT and some network filesystems only know 64-bit identifiers.
pub(crate) fn short_identity(file: &File) -> io::Result<FileIdentity> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open and `info` is a valid output buffer.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
        .map_err(|_| io::Error::last_os_error())?;
    let index = (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow);
    let mut id = [0; 16];
    id[..8].copy_from_slice(&index.to_le_bytes());
    Ok(FileIdentity {
        volume: u64::from(info.dwVolumeSerialNumber),
        id,
    })
}

/// The file identifier and creation time, as [`crate::read_directory`]
/// reports them.
pub fn file_key(path: &Path) -> io::Result<(u64, i64)> {
    let file = OpenOptions::new()
        .access_mode(0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).0)
        .open(verbatim(path))?;
    let identity = short_identity(&file)?;
    let mut id = [0; 8];
    id.copy_from_slice(&identity.id[..8]);
    Ok((
        u64::from_le_bytes(id),
        file.metadata()?.creation_time().cast_signed(),
    ))
}

pub fn set_attributes(path: &Path, attributes: u32) -> io::Result<()> {
    let path = wide(path)?;
    // SAFETY: the string is NUL-terminated and outlives the call.
    unsafe { SetFileAttributesW(PCWSTR(path.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(attributes)) }
        .map_err(|_| io::Error::last_os_error())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn verbatim_paths_keep_drive_and_share_roots() {
        let text = |path: &str| verbatim(Path::new(path)).display().to_string();
        assert_eq!(text(r"C:\a\b."), r"\\?\C:\a\b.");
        assert_eq!(text(r"\\server\share\a"), r"\\?\UNC\server\share\a");
        assert_eq!(text(r"C:/a\b"), r"\\?\C:\a\b");
        assert_eq!(text(r"\\?\C:\a"), r"\\?\C:\a");
    }

    #[test]
    fn rename_never_replaces_and_keeps_identity() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        assert_eq!(rename(&a, &b).unwrap_err().raw_os_error(), Some(183));
        assert_eq!(fs::read(&b).unwrap(), b"b");

        let before = identity(&a).unwrap();
        rename(&a, &dir.path().join("c")).unwrap();
        assert_eq!(identity(&dir.path().join("c")).unwrap(), before);
        assert_ne!(identity(&b).unwrap(), before);
    }

    #[test]
    fn rename_can_change_only_the_case() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("name.txt"), "").unwrap();
        rename(&dir.path().join("name.txt"), &dir.path().join("NAME.txt")).unwrap();
        let entry = fs::read_dir(dir.path()).unwrap().next().unwrap().unwrap();
        assert_eq!(entry.file_name(), "NAME.txt");
    }

    #[test]
    fn copy_keeps_streams_and_never_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.txt"), dir.path().join("b.txt"));
        fs::write(&a, "content").unwrap();
        fs::write(dir.path().join("a.txt:mark"), "stream").unwrap();
        let mut copied = 0;
        copy_file(&a, &b, &mut |bytes| {
            copied = bytes;
            true
        })
        .unwrap();
        assert_eq!(fs::read(&b).unwrap(), b"content");
        assert_eq!(fs::read(dir.path().join("b.txt:mark")).unwrap(), b"stream");
        assert!(copied >= 7);
        assert_eq!(
            copy_file(&a, &b, &mut |_| true).unwrap_err().raw_os_error(),
            Some(80)
        );
    }

    #[test]
    fn cancelled_copy_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&a, vec![7; 8 << 20]).unwrap();
        assert!(copy_file(&a, &b, &mut |_| false).is_err());
        assert!(!b.exists());
        assert!(a.exists());
    }
}
