#![expect(unsafe_code, reason = "Windows directory enumeration API")]

use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io,
    mem::offset_of,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};

use windows::Win32::{
    Foundation::{ERROR_NO_MORE_FILES, HANDLE},
    Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY, FileIdBothDirectoryInfo,
        FileIdBothDirectoryRestartInfo, GetFileInformationByHandleEx,
    },
};

use crate::verbatim;

/// Set in the reparse tag of links: symbolic links, junctions, mount points.
const NAME_SURROGATE: u32 = 0x2000_0000;
/// In 8-byte units, because records are aligned to 8 bytes.
const BUFFER_UNITS: usize = 8 * 1024;

/// One item of a folder, as the filesystem recorded it. Times are in
/// 100-nanosecond intervals since 1601, and zero when unknown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryItem {
    pub name: OsString,
    /// Names the same item for as long as it exists, on most filesystems.
    pub file_id: u64,
    pub attributes: u32,
    pub link: bool,
    pub size: u64,
    pub modified: i64,
    pub created: i64,
}

/// Reads one folder without opening the items in it. If `path` itself has
/// become a link, reads nothing instead of following it, unless `follow`.
pub fn read_directory(path: &Path, follow: bool) -> io::Result<Vec<DirectoryItem>> {
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS;
    if !follow {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT;
    }
    let folder = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0)
        .custom_flags(flags.0)
        .open(verbatim(path))?;
    let mut items = Vec::new();
    let mut buffer = vec![0u64; BUFFER_UNITS];
    let mut class = FileIdBothDirectoryRestartInfo;
    loop {
        let read = unsafe {
            // SAFETY: the handle is open, and the buffer is writable for the
            // length given for the whole call.
            GetFileInformationByHandleEx(
                handle(&folder),
                class,
                buffer.as_mut_ptr().cast(),
                (BUFFER_UNITS * size_of::<u64>()) as u32,
            )
        };
        if let Err(error) = read {
            if error.code() == ERROR_NO_MORE_FILES.to_hresult() {
                return Ok(items);
            }
            return Err(io::Error::last_os_error());
        }
        class = FileIdBothDirectoryInfo;
        parse(&buffer, &mut items);
    }
}

fn handle(file: &File) -> HANDLE {
    HANDLE(file.as_raw_handle())
}

fn parse(buffer: &[u64], items: &mut Vec<DirectoryItem>) {
    const NAME: usize = offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
    let base = buffer.as_ptr().cast::<u8>();
    let length = size_of_val(buffer);
    let mut offset = 0;
    while offset + size_of::<FILE_ID_BOTH_DIR_INFO>() <= length {
        // SAFETY: the whole record header lies inside the initialised buffer,
        // and Windows aligns records to 8 bytes, like the buffer.
        let record = unsafe { &*base.add(offset).cast::<FILE_ID_BOTH_DIR_INFO>() };
        let units = record.FileNameLength as usize / 2;
        if offset + NAME + units * 2 > length {
            return;
        }
        // SAFETY: the name directly follows the header, is made of UTF-16
        // units, and was just checked to end inside the buffer.
        let name =
            unsafe { std::slice::from_raw_parts(base.add(offset + NAME).cast::<u16>(), units) };
        if name != [0x2e] && name != [0x2e, 0x2e] {
            let attributes = record.FileAttributes;
            // For reparse points this field holds the tag.
            let link = attributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
                && record.EaSize & NAME_SURROGATE != 0;
            items.push(DirectoryItem {
                name: OsString::from_wide(name),
                file_id: record.FileId.cast_unsigned(),
                attributes,
                link,
                size: u64::try_from(record.EndOfFile).unwrap_or(0),
                modified: record.LastWriteTime,
                created: record.CreationTime,
            });
        }
        if record.NextEntryOffset == 0 {
            return;
        }
        offset += record.NextEntryOffset as usize;
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::windows::fs::MetadataExt};

    use super::*;

    #[test]
    fn agrees_with_the_standard_library() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("folder")).unwrap();
        // Enough to need several buffers.
        for i in 0..1500 {
            let name = format!("{i} – ファイル 😀 {}", "x".repeat(i % 100));
            fs::write(dir.path().join(name), vec![0; i % 7]).unwrap();
        }
        let mut found = read_directory(dir.path(), false).unwrap();
        found.sort_by(|a, b| a.name.cmp(&b.name));
        let mut expected: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (entry.file_name(), entry.metadata().unwrap())
            })
            .collect();
        expected.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(found.len(), 1501);
        for (item, (name, metadata)) in found.iter().zip(expected) {
            assert_eq!(item.name, name);
            assert_eq!(item.attributes, metadata.file_attributes());
            assert_eq!(item.modified.cast_unsigned(), metadata.last_write_time());
            assert_eq!(item.created.cast_unsigned(), metadata.creation_time());
            if !metadata.is_dir() {
                assert_eq!(item.size, metadata.file_size());
            }
        }
    }

    #[test]
    fn identifiers_survive_renames() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a"), "").unwrap();
        let before = read_directory(dir.path(), false).unwrap()[0].file_id;
        fs::rename(dir.path().join("a"), dir.path().join("b")).unwrap();
        let after = &read_directory(dir.path(), false).unwrap()[0];
        assert_eq!((after.name.to_str(), after.file_id), (Some("b"), before));
    }

    #[test]
    fn junctions_are_marked_and_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let (target, link) = (dir.path().join("target"), dir.path().join("link"));
        fs::create_dir(&target).unwrap();
        fs::write(target.join("inside"), "").unwrap();
        let status = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &target])
            .output()
            .unwrap()
            .status;
        assert!(status.success());
        let items = read_directory(dir.path(), false).unwrap();
        let link_item = items.iter().find(|item| item.name == "link").unwrap();
        assert!(link_item.link);
        assert_eq!(read_directory(&link, false).unwrap_or_default(), []);
        assert_eq!(read_directory(&link, true).unwrap().len(), 1);
    }

    #[test]
    fn missing_folders_and_files_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let error = read_directory(&dir.path().join("none"), false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        fs::write(dir.path().join("file"), "").unwrap();
        assert!(read_directory(&dir.path().join("file"), false).is_err());
    }
}
