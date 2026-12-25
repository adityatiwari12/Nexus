#![expect(unsafe_code, reason = "NTFS change journal API")]

use std::{
    collections::HashSet,
    ffi::{OsString, c_void},
    fs::{File, OpenOptions},
    io,
    mem::offset_of,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};

use windows::Win32::{
    Foundation::{ERROR_JOURNAL_ENTRY_DELETED, HANDLE},
    Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_TRAVERSE, GetFinalPathNameByHandleW, VOLUME_NAME_GUID,
    },
    System::{
        IO::DeviceIoControl,
        Ioctl::{
            FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL, READ_USN_JOURNAL_DATA_V1,
            USN_JOURNAL_DATA_V0, USN_REASON_REPARSE_POINT_CHANGE, USN_REASON_SECURITY_CHANGE,
            USN_RECORD_V2,
        },
    },
};

use crate::{files::short_identity, verbatim};

/// In 8-byte units, because records are aligned to 8 bytes.
const BUFFER_UNITS: usize = 32 * 1024;

/// A moment in the change journal of a volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JournalPosition {
    /// Changes when the journal is deleted and created again.
    pub journal: u64,
    pub next: i64,
}

/// The change journal of the volume that holds one folder.
///
/// Windows lets every user read which items changed, without their names. No
/// administrator rights are asked for or needed. The volume stays open only
/// as long as this value lives.
#[derive(Debug)]
pub struct Journal {
    volume: File,
    /// Serial number of the volume.
    pub serial: u64,
    /// Identifier of the folder this was opened for.
    pub folder_id: u64,
}

impl Journal {
    /// Follows links, so the journal is that of the volume `folder` leads to.
    pub fn open(folder: &Path) -> io::Result<Self> {
        let folder = OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(verbatim(folder))?;
        let identity = short_identity(&folder)?;
        let mut id = [0; 8];
        id.copy_from_slice(&identity.id[..8]);
        let volume = OpenOptions::new()
            .access_mode(FILE_TRAVERSE.0)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(volume_name(&folder)?)?;
        Ok(Self {
            volume,
            serial: identity.volume,
            folder_id: u64::from_le_bytes(id),
        })
    }

    /// Fails if the volume keeps no journal.
    pub fn position(&self) -> io::Result<JournalPosition> {
        self.query().map(|data| JournalPosition {
            journal: data.UsnJournalID,
            next: data.NextUsn,
        })
    }

    fn query(&self) -> io::Result<USN_JOURNAL_DATA_V0> {
        // Windows may append fields of later versions.
        let mut buffer = [0u64; 16];
        let length = self.control(FSCTL_QUERY_USN_JOURNAL, None::<&()>, &mut buffer)?;
        if length < size_of::<USN_JOURNAL_DATA_V0>() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        // SAFETY: the buffer is aligned, initialised and large enough, and
        // the structure consists of integers only.
        Ok(unsafe { buffer.as_ptr().cast::<USN_JOURNAL_DATA_V0>().read() })
    }

    /// Identifiers of the folders in which something changed since then, and
    /// where to go on next time. Fails if the journal no longer reaches back
    /// that far, so an incomplete answer is never mistaken for a complete one.
    pub fn changed_folders(
        &self,
        since: JournalPosition,
    ) -> io::Result<(HashSet<u64>, JournalPosition)> {
        let data = self.query()?;
        if data.UsnJournalID != since.journal
            || since.next < data.FirstUsn
            || since.next > data.NextUsn
        {
            return Err(io::Error::from_raw_os_error(
                ERROR_JOURNAL_ENTRY_DELETED.0.cast_signed(),
            ));
        }
        let mut folders = HashSet::new();
        let mut buffer = vec![0u64; BUFFER_UNITS];
        let mut next = since.next;
        // Other programs go on writing, so the end is where it was at first.
        while next < data.NextUsn {
            let request = READ_USN_JOURNAL_DATA_V1 {
                StartUsn: next,
                ReasonMask: u32::MAX,
                UsnJournalID: since.journal,
                // The version with 64-bit identifiers, as folders report them.
                MinMajorVersion: 2,
                MaxMajorVersion: 2,
                ..Default::default()
            };
            let length = self.control(
                FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
                Some(&request),
                &mut buffer,
            )?;
            let after = buffer[0].cast_signed();
            if length < size_of::<i64>() || after <= next {
                return Err(io::ErrorKind::InvalidData.into());
            }
            collect(&buffer[1..], length - size_of::<i64>(), &mut folders)?;
            next = after;
        }
        let journal = since.journal;
        Ok((folders, JournalPosition { journal, next }))
    }

    /// Returns the number of bytes written to `output`.
    fn control<T>(&self, code: u32, input: Option<&T>, output: &mut [u64]) -> io::Result<usize> {
        let mut length = 0;
        // SAFETY: the handle is open, both buffers are valid for the sizes
        // given for the whole call, and any bit pattern is a valid u64.
        unsafe {
            DeviceIoControl(
                HANDLE(self.volume.as_raw_handle()),
                code,
                input.map(|input| std::ptr::from_ref(input).cast::<c_void>()),
                input.map_or(0, |_| size_of::<T>() as u32),
                Some(output.as_mut_ptr().cast()),
                size_of_val(output) as u32,
                Some(&mut length),
                None,
            )
        }
        .map_err(|_| io::Error::last_os_error())?;
        Ok(length as usize)
    }
}

/// `\\?\Volume{…}`, whatever drive letter, mount point or link led there.
fn volume_name(file: &File) -> io::Result<OsString> {
    let mut path = vec![0u16; 1024];
    loop {
        // SAFETY: the handle is open and the buffer is writable.
        let length = unsafe {
            GetFinalPathNameByHandleW(HANDLE(file.as_raw_handle()), &mut path, VOLUME_NAME_GUID)
        } as usize;
        match length {
            0 => return Err(io::Error::last_os_error()),
            // Also counts the terminating zero in this case.
            _ if length > path.len() => path.resize(length, 0),
            _ => break path.truncate(length),
        }
    }
    let end = path.iter().position(|&unit| unit == u16::from(b'}'));
    let end = end.ok_or(io::ErrorKind::Unsupported)?;
    Ok(OsString::from_wide(&path[..=end]))
}

/// Adds the folder of every record in the first `length` bytes.
fn collect(buffer: &[u64], length: usize, folders: &mut HashSet<u64>) -> io::Result<()> {
    const HEADER: usize = offset_of!(USN_RECORD_V2, FileName);
    let length = length.min(size_of_val(buffer));
    let mut offset = 0;
    while offset < length {
        if offset + HEADER > length {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let field = |at: usize| buffer[(offset + at) / 8];
        // Little-endian halves of the first 8 bytes: length and version.
        let record = field(0) as u32 as usize;
        let version = (field(0) >> 32) as u16;
        if version != 2 || record < HEADER || !record.is_multiple_of(8) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        folders.insert(field(offset_of!(USN_RECORD_V2, ParentFileReferenceNumber)));
        let reason = field(offset_of!(USN_RECORD_V2, Reason)) as u32;
        if reason & (USN_REASON_SECURITY_CHANGE | USN_REASON_REPARSE_POINT_CHANGE) != 0 {
            // If this is a folder, what can be seen in it may have changed.
            folders.insert(field(offset_of!(USN_RECORD_V2, FileReferenceNumber)));
        }
        offset += record;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Not every volume keeps a journal, for example on a build server.
    fn journal(folder: &Path) -> Option<(Journal, JournalPosition)> {
        let journal = Journal::open(folder).ok()?;
        let position = journal.position().ok()?;
        Some((journal, position))
    }

    fn id(folder: &Path) -> u64 {
        Journal::open(folder).unwrap().folder_id
    }

    #[test]
    fn reports_the_folders_in_which_something_changed() {
        let dir = tempfile::tempdir().unwrap();
        let [from, to, still] = ["from", "to", "still"].map(|name| dir.path().join(name));
        for folder in [&from, &to, &still] {
            fs::create_dir(folder).unwrap();
        }
        fs::write(from.join("a"), "x").unwrap();
        fs::write(still.join("b"), "x").unwrap();
        let Some((journal, start)) = journal(dir.path()) else {
            eprintln!("skipped: this volume has no change journal");
            return;
        };
        fs::rename(from.join("a"), to.join("a")).unwrap();
        let (folders, next) = journal.changed_folders(start).unwrap();
        assert!(folders.contains(&id(&from)) && folders.contains(&id(&to)));
        assert!(!folders.contains(&id(&still)));
        assert!(next.next > start.next);
        fs::write(still.join("b"), "changed").unwrap();
        let (folders, _) = journal.changed_folders(next).unwrap();
        assert!(folders.contains(&id(&still)));
    }

    #[test]
    fn a_gap_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let Some((journal, now)) = journal(dir.path()) else {
            eprintln!("skipped: this volume has no change journal");
            return;
        };
        let replaced = JournalPosition {
            journal: now.journal ^ 1,
            ..now
        };
        let overwritten = JournalPosition { next: -1, ..now };
        let ahead = JournalPosition {
            next: i64::MAX,
            ..now
        };
        for position in [replaced, overwritten, ahead] {
            assert!(journal.changed_folders(position).is_err(), "{position:?}");
        }
    }

    #[test]
    fn damaged_records_are_refused() {
        let mut found = HashSet::new();
        let record = |length: u64, version: u64| {
            let mut units = [0; 8];
            units[0] = length | version << 32;
            units[2] = 7;
            units
        };
        assert!(collect(&record(64, 2), 64, &mut found).is_ok());
        assert_eq!(found, HashSet::from([7]));
        for (length, version, size) in [(0, 2, 64), (63, 2, 64), (64, 3, 64), (64, 2, 40)] {
            assert!(collect(&record(length, version), size, &mut found).is_err());
        }
    }
}
