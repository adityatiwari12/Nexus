#![expect(unsafe_code, reason = "Windows volume API")]

use std::path::{Component, Path, Prefix};

use nexus_shared_types::{Volume, VolumeKind};
use windows::{
    Win32::{
        Storage::FileSystem::{
            GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
        },
        System::{
            Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode},
            WindowsProgramming::{
                DRIVE_CDROM, DRIVE_FIXED, DRIVE_NO_ROOT_DIR, DRIVE_RAMDISK, DRIVE_REMOTE,
                DRIVE_REMOVABLE,
            },
        },
    },
    core::HSTRING,
};

/// All mounted drive letters. Network drives are listed without being
/// contacted, because an unreachable server can block for many seconds.
pub fn volumes() -> Vec<Volume> {
    // Prevents "insert a disk" dialogs for empty drives on this thread.
    // SAFETY: only changes this thread's error mode.
    let _ = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, None) };
    // SAFETY: takes no arguments.
    let mask = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(|(bit, _)| mask & (1 << bit) != 0)
        .filter_map(|(_, letter)| describe(&format!("{letter}:\\")))
        .collect()
}

/// Nothing for paths that are not on a drive with a letter.
fn drive_type(path: &Path) -> Option<u32> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return None;
    };
    let root = HSTRING::from(format!("{}:\\", char::from(letter)));
    // SAFETY: `root` is a valid NUL-terminated string that outlives the call.
    Some(unsafe { GetDriveTypeW(&root) })
}

/// Changes are reported by the drive itself only for fixed local drives.
/// Watching a removable one would keep it from being ejected.
pub fn can_watch(path: &Path) -> bool {
    matches!(drive_type(path), Some(DRIVE_FIXED | DRIVE_RAMDISK))
}

/// Whether reading a file means asking another computer.
pub fn is_network(path: &Path) -> bool {
    !matches!(drive_type(path), Some(kind) if kind != DRIVE_REMOTE)
}

fn describe(root: &str) -> Option<Volume> {
    let wide = HSTRING::from(root);
    // SAFETY: `wide` is a valid NUL-terminated string that outlives the call.
    let kind = match unsafe { GetDriveTypeW(&wide) } {
        DRIVE_NO_ROOT_DIR => return None,
        DRIVE_REMOVABLE => VolumeKind::Removable,
        DRIVE_FIXED => VolumeKind::Fixed,
        DRIVE_REMOTE => VolumeKind::Network,
        DRIVE_CDROM => VolumeKind::Optical,
        DRIVE_RAMDISK => VolumeKind::Ram,
        _ => VolumeKind::Unknown,
    };
    let mut volume = Volume {
        path: root.to_owned(),
        label: String::new(),
        kind,
        file_system: String::new(),
        total_bytes: None,
        free_bytes: None,
        ready: None,
    };
    if kind == VolumeKind::Network {
        return Some(volume);
    }

    // MAX_PATH + 1, the documented maximum for both strings.
    let (mut label, mut file_system) = ([0u16; 261], [0u16; 261]);
    // SAFETY: the string and both buffers are valid for the whole call, and the
    // binding passes the buffer lengths.
    let information = unsafe {
        GetVolumeInformationW(
            &wide,
            Some(&mut label),
            None,
            None,
            None,
            Some(&mut file_system),
        )
    };
    volume.ready = Some(information.is_ok());
    if information.is_err() {
        return Some(volume);
    }
    volume.label = until_nul(&label);
    volume.file_system = until_nul(&file_system);

    let (mut free, mut total) = (0u64, 0u64);
    // SAFETY: the string and both out-pointers are valid for the whole call.
    if unsafe { GetDiskFreeSpaceExW(&wide, Some(&mut free), Some(&mut total), None) }.is_ok() {
        volume.free_bytes = Some(free);
        volume.total_bytes = Some(total);
    }
    Some(volume)
}

fn until_nul(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&buffer[..end.unwrap_or(buffer.len())])
}

#[cfg(test)]
mod tests {
    use nexus_shared_types::VolumeKind;

    use super::*;

    #[test]
    fn system_volume_reports_real_capacity() {
        let root = format!("{}\\", std::env::var("SystemDrive").unwrap());
        let volumes = volumes();
        let system = volumes.iter().find(|v| v.path == root).unwrap();
        assert_eq!((system.kind, system.ready), (VolumeKind::Fixed, Some(true)));
        assert!(!system.file_system.is_empty());
        let (total, free) = (system.total_bytes.unwrap(), system.free_bytes.unwrap());
        assert!(total > 0 && free <= total);
    }

    #[test]
    fn shares_are_on_the_network_and_the_system_drive_is_not() {
        let system = std::env::var("SystemDrive").unwrap();
        assert!(!is_network(Path::new(&format!("{system}\\a"))));
        assert!(is_network(Path::new(r"\\server\share\a")));
        assert!(can_watch(Path::new(&format!("{system}\\a"))));
    }
}
