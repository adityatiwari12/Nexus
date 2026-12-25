//! Uses the real clipboard API on a private window station, so the clipboard
//! of the person running the tests is never read or changed.
#![cfg(windows)]
#![expect(unsafe_code, reason = "creates the private window station")]

use std::path::PathBuf;

use nexus_platform_win::{clear_files, clipboard_files, copy_files};
use windows::Win32::System::StationsAndDesktops::{
    CreateWindowStationW, GetProcessWindowStation, SetProcessWindowStation,
};

// The only test in this process: window stations are process-wide.
#[test]
fn files_round_trip_and_clear_only_when_unchanged() {
    // SAFETY: the station stays open until the process ends.
    unsafe {
        let original = GetProcessWindowStation().unwrap();
        // WINSTA_ALL_ACCESS
        let station = CreateWindowStationW(None, 0, 0x37f, None).unwrap();
        SetProcessWindowStation(station).unwrap();
        assert_ne!(GetProcessWindowStation().unwrap(), original);
    }
    // Programs on unnamed stations of one sign-in share a station, so an earlier
    // test may have left files on it.
    if let Some(left) = clipboard_files(0).unwrap() {
        clear_files(0, left.sequence).unwrap();
    }
    assert_eq!(clipboard_files(0).unwrap(), None);

    let paths = vec![PathBuf::from(r"C:\données\a.txt"), PathBuf::from(r"D:\b")];
    let sequence = copy_files(0, &paths, true).unwrap();
    let files = clipboard_files(0).unwrap().unwrap();
    assert_eq!((&files.paths, files.cut), (&paths, true));
    assert_eq!(files.sequence, sequence);

    copy_files(0, &paths[..1], false).unwrap();
    clear_files(0, sequence).unwrap();
    let files = clipboard_files(0).unwrap().unwrap();
    assert_eq!((files.paths.len(), files.cut), (1, false));

    clear_files(0, files.sequence).unwrap();
    assert_eq!(clipboard_files(0).unwrap(), None);
}
